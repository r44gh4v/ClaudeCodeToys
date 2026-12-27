//! Capability discovery.
//!
//! Builds the registry for an environment from independent providers:
//! the installed CLI's own help (crawled command by command), Anthropic's
//! reference pages, the published settings schema, and the keys present in
//! the user's settings. The result is cached per environment and rebuilt
//! when the installed Claude Code version changes, at which point the
//! difference is recorded as a change notice.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use cct_contracts::dto::{CapabilityKind, EnvironmentId, EnvironmentInfo, KindCount, RegistryChangeNotice, RegistryQuery, RegistryView};
use cct_contracts::error::{ApiError, ApiResult, ErrorCode};
use cct_domain::cli_help::parse_help;
use cct_domain::jsondoc::parse_json;
use cct_domain::registry::convert::{entries_from_help, entries_from_observed, entries_from_schema, subcommand_names};
use cct_domain::registry::{CapabilityEntry, DiscoveryNote, DocumentedCapabilities, NoteLevel, RegistrySnapshot, SourceKind, diff_snapshots, merge_entries};
use cct_domain::schema::{SchemaCatalog, parse_settings_schema};
use cct_domain::scope::{ClaudePaths, ConfigScope};
use cct_domain::settings::ScopeRules;
use futures::stream::{self, StreamExt};
use tokio::sync::{Mutex, RwLock};

use crate::environments::EnvironmentService;
use crate::ports::{Clock, EnvFs, IdGen, ProcessRunner, ProcessSpec, RegistryRepo};

const HELP_TIMEOUT: Duration = Duration::from_secs(30);
/// Help pages fetched at the same time.
const HELP_CONCURRENCY: usize = 6;
/// Safety limits for the help crawl.
const MAX_COMMAND_DEPTH: usize = 4;
const MAX_COMMANDS: usize = 250;

/// Facts read from Anthropic's reference pages; none of their wording.
/// Rebuilt with `cargo run -p cct-application --bin reference-data -- documented`.
const BUNDLED_DOCUMENTED: &str = include_str!("../data/documented-capabilities.json");
/// The settings schema from JSON Schema Store, Apache-2.0.
const BUNDLED_SCHEMA: &str = include_str!("../data/claude-code-settings.schema.json");

/// The reference data shipped with the application.
pub struct BundledKnowledge {
    pub documented: DocumentedCapabilities,
    pub schema: SchemaCatalog,
}

impl BundledKnowledge {
    pub fn load() -> Self {
        let documented: DocumentedCapabilities = serde_json::from_str(BUNDLED_DOCUMENTED).unwrap_or_default();
        let schema = serde_json::from_str::<serde_json::Value>(BUNDLED_SCHEMA).map(|json| parse_settings_schema(&json)).unwrap_or_default();
        Self { documented, schema }
    }
}

pub struct RegistryService {
    environments: Arc<EnvironmentService>,
    runner: Arc<dyn ProcessRunner>,
    fs: Arc<dyn EnvFs>,
    repo: Arc<dyn RegistryRepo>,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGen>,
    knowledge: BundledKnowledge,
    cache: RwLock<HashMap<EnvironmentId, Arc<RegistrySnapshot>>>,
    /// Serialises discovery so two requests do not crawl the CLI twice.
    building: Mutex<()>,
}

impl RegistryService {
    pub fn new(
        environments: Arc<EnvironmentService>,
        runner: Arc<dyn ProcessRunner>,
        fs: Arc<dyn EnvFs>,
        repo: Arc<dyn RegistryRepo>,
        clock: Arc<dyn Clock>,
        ids: Arc<dyn IdGen>,
        knowledge: BundledKnowledge,
    ) -> Self {
        Self { environments, runner, fs, repo, clock, ids, knowledge, cache: RwLock::new(HashMap::new()), building: Mutex::new(()) }
    }

    /// Scope restrictions for settings keys, from the documentation.
    pub fn scope_rules(&self) -> ScopeRules {
        let mut rules = ScopeRules::default();
        for entry in self.knowledge.documented.of_kind(CapabilityKind::Setting) {
            if entry.global_config {
                rules.global_config_keys.insert(entry.name.clone());
            } else if !entry.scopes.is_empty() && entry.scopes.len() < ConfigScope::ALL.len() {
                rules.allowed.insert(entry.name.clone(), entry.scopes.clone());
            }
        }
        rules
    }

    pub async fn get(&self, query: &RegistryQuery) -> ApiResult<RegistryView> {
        let snapshot = self.snapshot(&query.environment, false).await?;
        Ok(self.view(&snapshot, &query.kinds))
    }

    pub async fn refresh(&self, environment: &EnvironmentId) -> ApiResult<RegistryView> {
        // Re-check the installation first so a just-updated CLI is noticed.
        self.environments.status(environment, true).await?;
        let snapshot = self.snapshot(environment, true).await?;
        Ok(self.view(&snapshot, &[]))
    }

    pub async fn changes(&self, environment: &EnvironmentId) -> ApiResult<Vec<RegistryChangeNotice>> {
        Ok(self.repo.changes(environment).await?)
    }

    pub async fn acknowledge(&self, id: &str) -> ApiResult<()> {
        Ok(self.repo.acknowledge(id).await?)
    }

    /// One entry by id, for services that act on registry metadata.
    pub async fn entries(&self, environment: &EnvironmentId) -> ApiResult<Arc<RegistrySnapshot>> {
        self.snapshot(environment, false).await
    }

    fn view(&self, snapshot: &RegistrySnapshot, kinds: &[CapabilityKind]) -> RegistryView {
        let mut counts: HashMap<CapabilityKind, u32> = HashMap::new();
        for entry in &snapshot.entries {
            *counts.entry(entry.kind).or_default() += 1;
        }
        let mut totals: Vec<KindCount> = counts.into_iter().map(|(kind, count)| KindCount { kind, count }).collect();
        totals.sort_by_key(|t| t.kind);
        RegistryView {
            cli_version: snapshot.cli_version.clone(),
            created_at: snapshot.created_at.clone(),
            docs_fetched_at: self.knowledge.documented.fetched_at.clone(),
            entries: snapshot.entries.iter().filter(|entry| kinds.is_empty() || kinds.contains(&entry.kind)).cloned().collect(),
            notes: snapshot.notes.clone(),
            totals,
        }
    }

    async fn snapshot(&self, environment: &EnvironmentId, force: bool) -> ApiResult<Arc<RegistrySnapshot>> {
        let status = self.environments.status(environment, false).await?;
        let version = status.active_version.clone();

        let _guard = self.building.lock().await;
        let previous = match self.cache.read().await.get(environment).cloned() {
            Some(cached) => Some(cached),
            None => self.repo.latest(environment).await?.map(Arc::new),
        };
        if !force
            && let Some(existing) = &previous
            && existing.cli_version == version
        {
            self.cache.write().await.insert(environment.clone(), existing.clone());
            return Ok(existing.clone());
        }

        let claude = status.installations.iter().find(|i| i.active).map(|i| i.path.clone());
        let built = Arc::new(self.build(&status.environment, version, claude).await);
        self.repo.save(environment, &built).await?;
        if let Some(previous) = previous {
            let diff = diff_snapshots(&previous, &built);
            if !diff.is_empty() {
                self.repo
                    .add_change(&RegistryChangeNotice {
                        id: self.ids.new_id(),
                        environment: environment.clone(),
                        created_at: self.clock.now(),
                        diff,
                        acknowledged: false,
                    })
                    .await?;
            }
        }
        self.cache.write().await.insert(environment.clone(), built.clone());
        Ok(built)
    }

    async fn build(&self, env: &EnvironmentInfo, version: Option<String>, claude: Option<String>) -> RegistrySnapshot {
        let now = self.clock.now();
        let documented = &self.knowledge.documented;
        let mut notes = Vec::new();
        let mut groups: Vec<Vec<CapabilityEntry>> = vec![entries_from_schema(&self.knowledge.schema, &documented.fetched_at), documented.entries.clone()];

        match claude {
            Some(program) => {
                // Commands the documentation names may be missing from the
                // root help listing, so they seed the crawl too.
                let seeds: Vec<Vec<String>> =
                    documented.of_kind(CapabilityKind::CliCommand).filter_map(|entry| entry.command_path.first().cloned()).map(|first| vec![first]).collect();
                let crawl = self.crawl_help(env, &program, seeds, &now).await;
                notes.push(DiscoveryNote {
                    source: SourceKind::CliHelp,
                    level: NoteLevel::Info,
                    message: format!(
                        "Read the help of {} commands from Claude Code {} and found {} options.",
                        crawl.commands,
                        version.as_deref().unwrap_or("(unknown version)"),
                        crawl.options
                    ),
                });
                if crawl.unparsed > 0 {
                    notes.push(DiscoveryNote {
                        source: SourceKind::CliHelp,
                        level: NoteLevel::Warning,
                        message: format!(
                            "{} help lines could not be interpreted. Some options may be missing; they are still usable from a terminal.",
                            crawl.unparsed
                        ),
                    });
                }
                if crawl.failed > 0 {
                    notes.push(DiscoveryNote {
                        source: SourceKind::CliHelp,
                        level: NoteLevel::Warning,
                        message: format!("{} commands did not answer --help and were skipped.", crawl.failed),
                    });
                }
                groups.push(crawl.entries);
            }
            None => notes.push(DiscoveryNote {
                source: SourceKind::CliHelp,
                level: NoteLevel::Warning,
                message: format!(
                    "Claude Code was not found in {}, so only documented options are listed. Options specific to your version will appear once it is installed.",
                    env.label
                ),
            }),
        }
        notes.push(DiscoveryNote {
            source: SourceKind::OfficialDocs,
            level: NoteLevel::Info,
            message: format!(
                "Documentation captured on {} describes {} settings, {} environment variables and {} flags. It may describe a newer version than the one installed.",
                documented.fetched_at.get(..10).unwrap_or(&documented.fetched_at),
                documented.count(CapabilityKind::Setting),
                documented.count(CapabilityKind::EnvVar),
                documented.count(CapabilityKind::CliOption)
            ),
        });

        // Keys in the user's own settings keep unknown settings visible.
        let user_settings = ClaudePaths::new(env).settings_file(ConfigScope::User, None).unwrap_or_default();
        if let Ok(Some(bytes)) = self.fs.read(env, &user_settings).await
            && let Ok(parsed) = parse_json(&String::from_utf8_lossy(&bytes))
        {
            groups.push(entries_from_observed(&parsed.value, "your user settings", &now));
        }

        RegistrySnapshot { cli_version: version, created_at: now, entries: merge_entries(groups), notes }
    }

    /// Runs `--help` for the root command and every subcommand it lists.
    async fn crawl_help(&self, env: &EnvironmentInfo, program: &str, seeds: Vec<Vec<String>>, now: &str) -> HelpCrawl {
        let mut crawl = HelpCrawl::default();
        let mut seen: HashSet<Vec<String>> = HashSet::new();
        let mut queue: VecDeque<Vec<String>> = VecDeque::new();
        queue.push_back(Vec::new());
        seen.insert(Vec::new());
        for seed in seeds {
            if seen.insert(seed.clone()) {
                queue.push_back(seed);
            }
        }

        let env_vars = self.environments.claude_env(env).await;
        let env_vars = &env_vars;
        while !queue.is_empty() && crawl.commands < MAX_COMMANDS {
            let wave: Vec<Vec<String>> = queue.drain(..).collect();
            let results: Vec<(Vec<String>, Option<String>)> = stream::iter(wave)
                .map(|path| async move {
                    let mut args: Vec<&str> = path.iter().map(String::as_str).collect();
                    args.push("--help");
                    let mut spec = ProcessSpec::new(program, &args).timeout(HELP_TIMEOUT);
                    spec.env_vars.clone_from(env_vars);
                    let text = match self.runner.run(env, spec).await {
                        Ok(output) if !output.stdout.trim().is_empty() => Some(output.stdout),
                        // A few commands print their help on stderr.
                        Ok(output) if output.stderr.contains("Usage") || output.stderr.contains("USAGE") => Some(output.stderr),
                        _ => None,
                    };
                    (path, text)
                })
                .buffer_unordered(HELP_CONCURRENCY)
                .collect()
                .await;

            for (path, text) in results {
                let Some(text) = text else {
                    crawl.failed += 1;
                    continue;
                };
                let doc = parse_help(&strip_ansi(&text));
                // An unknown command falls back to the parent's help; skip it.
                if !path.is_empty() && !usage_names(&doc.usage, &path) {
                    crawl.failed += 1;
                    continue;
                }
                crawl.commands += 1;
                crawl.options += doc.options.len();
                crawl.unparsed += doc.unparsed.len();
                if path.len() < MAX_COMMAND_DEPTH {
                    for name in subcommand_names(&doc) {
                        let mut child = path.clone();
                        child.push(name);
                        if seen.insert(child.clone()) {
                            queue.push_back(child);
                        }
                    }
                }
                crawl.entries.extend(entries_from_help(&path, &doc, now));
            }
        }
        crawl
    }
}

#[derive(Default)]
struct HelpCrawl {
    entries: Vec<CapabilityEntry>,
    commands: usize,
    options: usize,
    unparsed: usize,
    failed: usize,
}

/// True when a help page's usage line is for the command asked about.
fn usage_names(usage: &Option<String>, path: &[String]) -> bool {
    let Some(usage) = usage else { return false };
    let Some(last) = path.last() else { return true };
    usage.split_whitespace().any(|token| token.split('|').any(|name| name == last))
}

/// Removes ANSI escape sequences so help text parses as plain text.
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            } else {
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Error for callers that need an entry that is not in the registry.
pub fn unknown_entry(id: &str) -> ApiError {
    ApiError::new(ErrorCode::InvalidInput, format!("\"{id}\" is not a known option."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_knowledge_loads() {
        let knowledge = BundledKnowledge::load();
        let documented = &knowledge.documented;
        assert!(documented.count(CapabilityKind::Setting) >= 240, "bundled settings: {}", documented.count(CapabilityKind::Setting));
        assert!(documented.count(CapabilityKind::EnvVar) >= 400);
        assert!(documented.count(CapabilityKind::CliOption) >= 70);
        assert!(documented.count(CapabilityKind::HookEvent) >= 30);
        assert!(!documented.fetched_at.is_empty());
        // The app ships facts about Claude Code, never the documentation's wording.
        for entry in &documented.entries {
            assert!(entry.description.is_empty() && entry.title.is_none() && entry.raw.is_none(), "{} carries wording", entry.id);
            assert!(entry.deprecated.as_deref().is_none_or(|note| note == cct_domain::registry::DEPRECATED_NOTE), "{}", entry.id);
            assert!(entry.value.iter().flat_map(|value| &value.accepted).all(|accepted| accepted.description.is_none()), "{}", entry.id);
        }
        assert!(knowledge.schema.properties.len() > 150);
    }

    #[test]
    fn strips_ansi_sequences() {
        assert_eq!(strip_ansi("\u{1b}[1mUsage:\u{1b}[0m claude"), "Usage: claude");
        assert_eq!(strip_ansi("plain"), "plain");
    }

    #[test]
    fn usage_must_name_the_command() {
        assert!(usage_names(&Some("claude plugin|plugins [options]".into()), &["plugins".to_owned()]));
        assert!(usage_names(&Some("claude mcp add [options] <name>".into()), &["mcp".to_owned(), "add".to_owned()]));
        assert!(!usage_names(&Some("claude [options] [command] [prompt]".into()), &["nope".to_owned()]));
    }
}
