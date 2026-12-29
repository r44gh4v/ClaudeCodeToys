//! Capability discovery.
//!
//! Builds the registry for an environment from independent providers:
//! the installed CLI's own help (crawled command by command), Anthropic's
//! reference pages, the published settings schema, the keys present in
//! the user's settings, and this project's titles and summaries for the
//! settings. The result is cached per environment and rebuilt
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
use cct_domain::registry::{CapabilityEntry, DiscoveryNote, NoteLevel, RegistrySnapshot, SourceKind, annotate_hook_events, diff_snapshots, merge_entries};
use cct_domain::scope::{ClaudePaths, ConfigScope};
use cct_domain::settings::ScopeRules;
use futures::stream::{self, StreamExt};
use tokio::sync::{Mutex, RwLock};
use tokio::time::Instant;

use crate::environments::EnvironmentService;
use crate::knowledge::{Knowledge, ReferenceData, setting_texts};
use crate::ports::{Clock, EnvFs, IdGen, ProcessRunner, ProcessSpec, RegistryRepo};

const HELP_TIMEOUT: Duration = Duration::from_secs(30);
/// Help pages fetched at the same time.
const HELP_CONCURRENCY: usize = 6;
/// Safety limits for the help crawl.
const MAX_COMMAND_DEPTH: usize = 4;
const MAX_COMMANDS: usize = 250;

/// How long a list kept because discovery failed is served before the app
/// tries again by itself.
const RETRY_AFTER: Duration = Duration::from_secs(60);
const SILENT_NOTE: &str = "Claude Code is installed but did not answer, so only documented options are listed. Press Read again on the Overview to try again.";
const KEPT_NOTE: &str =
    "Claude Code did not answer this time, so the list from the last successful look is shown. Press Read again on the Overview to try again.";

#[derive(Clone)]
struct Cached {
    snapshot: Arc<RegistrySnapshot>,
    /// The installed version and reference information it was served for.
    version: Option<String>,
    stamp: String,
    /// Set when discovery failed: the entry is not saved and runs out.
    retry_at: Option<Instant>,
}

pub struct RegistryService {
    environments: Arc<EnvironmentService>,
    runner: Arc<dyn ProcessRunner>,
    fs: Arc<dyn EnvFs>,
    repo: Arc<dyn RegistryRepo>,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGen>,
    knowledge: Arc<Knowledge>,
    cache: RwLock<HashMap<EnvironmentId, Cached>>,
    /// One lock per environment, so two requests do not crawl the same CLI
    /// twice and a slow one does not hold up the others.
    building: Mutex<HashMap<EnvironmentId, Arc<Mutex<()>>>>,
}

impl RegistryService {
    pub fn new(
        environments: Arc<EnvironmentService>,
        runner: Arc<dyn ProcessRunner>,
        fs: Arc<dyn EnvFs>,
        repo: Arc<dyn RegistryRepo>,
        clock: Arc<dyn Clock>,
        ids: Arc<dyn IdGen>,
        knowledge: Arc<Knowledge>,
    ) -> Self {
        Self { environments, runner, fs, repo, clock, ids, knowledge, cache: RwLock::new(HashMap::new()), building: Mutex::default() }
    }

    /// Scope restrictions for settings keys, from the documentation.
    pub fn scope_rules(&self) -> ScopeRules {
        let mut rules = ScopeRules::default();
        for entry in self.knowledge.current().documented.of_kind(CapabilityKind::Setting) {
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

    /// The list without asking the installed program, which can take most of
    /// a minute the first time in WSL: the last one kept, or else what the
    /// bundled reference and the user's own settings say.
    pub async fn bundled(&self, query: &RegistryQuery) -> ApiResult<RegistryView> {
        let known = self.cache.read().await.get(&query.environment).map(|hit| hit.snapshot.clone());
        let known = match known {
            Some(snapshot) => Some(snapshot),
            None => self.stored(&query.environment).await?,
        };
        if let Some(snapshot) = known {
            return Ok(self.view(&snapshot, &query.kinds));
        }
        let env = self.environments.ready(&query.environment).await?;
        let (mut snapshot, _) = self.build(&self.knowledge.current(), &env, None, None, None).await;
        snapshot.notes.retain(|note| note.source != SourceKind::CliHelp);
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

    /// The list kept from last time. It may have been stored before a setting
    /// had its title and summary, so they are added again.
    async fn stored(&self, environment: &EnvironmentId) -> ApiResult<Option<Arc<RegistrySnapshot>>> {
        Ok(self.repo.latest(environment).await?.map(|mut snapshot| {
            setting_texts().annotate(&mut snapshot.entries);
            annotate_hook_events(&mut snapshot.entries);
            Arc::new(snapshot)
        }))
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
            docs_fetched_at: self.knowledge.current().documented.fetched_at.clone(),
            entries: snapshot.entries.iter().filter(|entry| kinds.is_empty() || kinds.contains(&entry.kind)).cloned().collect(),
            notes: snapshot.notes.clone(),
            totals,
        }
    }

    async fn cached(&self, environment: &EnvironmentId, version: &Option<String>, stamp: &str) -> Option<Arc<RegistrySnapshot>> {
        let cache = self.cache.read().await;
        let hit = cache.get(environment)?;
        let fresh = hit.version == *version && hit.stamp == stamp && hit.retry_at.is_none_or(|at| Instant::now() < at);
        fresh.then(|| hit.snapshot.clone())
    }

    async fn remember(&self, environment: &EnvironmentId, snapshot: Arc<RegistrySnapshot>, version: Option<String>, stamp: &str, failed: bool) {
        let retry_at = failed.then(|| Instant::now() + RETRY_AFTER);
        let entry = Cached { snapshot, version, stamp: stamp.to_owned(), retry_at };
        self.cache.write().await.insert(environment.clone(), entry);
    }

    async fn snapshot(&self, environment: &EnvironmentId, force: bool) -> ApiResult<Arc<RegistrySnapshot>> {
        let mut status = self.environments.status(environment, false).await?;
        // The environment's status is remembered too. Once a failed look has
        // waited long enough, the installed program is asked again.
        if status.active_version.is_none()
            && !status.installations.is_empty()
            && self.cache.read().await.get(environment).is_some_and(|hit| hit.retry_at.is_some_and(|at| Instant::now() >= at))
        {
            status = self.environments.status(environment, true).await?;
        }
        let version = status.active_version.clone();
        let knowledge = self.knowledge.current();
        let stamp = knowledge.stamp.as_str();

        // A stored answer is given without waiting for anyone's discovery.
        if !force && let Some(hit) = self.cached(environment, &version, stamp).await {
            return Ok(hit);
        }
        let lock = self.building.lock().await.entry(environment.clone()).or_default().clone();
        let _guard = lock.lock().await;
        if !force && let Some(hit) = self.cached(environment, &version, stamp).await {
            return Ok(hit);
        }

        let settled = self.cache.read().await.get(environment).filter(|hit| hit.retry_at.is_none()).map(|hit| hit.snapshot.clone());
        let previous = match settled {
            Some(snapshot) => Some(snapshot),
            None => self.stored(environment).await?,
        };
        if !force
            && let Some(existing) = &previous
            && existing.cli_version == version
            && existing.data_stamp == stamp
        {
            self.remember(environment, existing.clone(), version, stamp, false).await;
            return Ok(existing.clone());
        }

        // Something is installed that would not say its version: what was
        // learned before is better than what could be learned now.
        let silent = version.is_none() && !status.installations.is_empty();
        let mut built = None;
        let mut failed = silent;
        if !(silent && previous.is_some()) {
            let claude = status.installations.iter().find(|i| i.active).map(|i| i.path.clone());
            let (mut snapshot, help_failed) = self.build(&knowledge, &status.environment, version.clone(), claude, previous.as_deref()).await;
            if silent && let Some(note) = snapshot.notes.iter_mut().find(|note| note.source == SourceKind::CliHelp) {
                note.level = NoteLevel::Warning;
                note.message = SILENT_NOTE.to_owned();
            }
            failed |= help_failed;
            built = Some(snapshot);
        }
        if failed {
            let kept = match (&previous, built) {
                (Some(previous), _) => {
                    let mut kept = RegistrySnapshot::clone(previous);
                    kept.notes.retain(|note| note.message != KEPT_NOTE);
                    kept.notes.push(DiscoveryNote { source: SourceKind::CliHelp, level: NoteLevel::Warning, message: KEPT_NOTE.to_owned() });
                    Arc::new(kept)
                }
                (None, Some(built)) => Arc::new(built),
                (None, None) => return Err(ApiError::new(ErrorCode::Internal, "Nothing could be discovered.")),
            };
            self.remember(environment, kept.clone(), version, stamp, true).await;
            return Ok(kept);
        }
        let Some(built) = built.map(Arc::new) else {
            return Err(ApiError::new(ErrorCode::Internal, "Nothing could be discovered."));
        };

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
        self.remember(environment, built.clone(), version, stamp, false).await;
        Ok(built)
    }

    /// The snapshot, and whether the installed program failed to answer.
    async fn build(
        &self,
        knowledge: &ReferenceData,
        env: &EnvironmentInfo,
        version: Option<String>,
        claude: Option<String>,
        previous: Option<&RegistrySnapshot>,
    ) -> (RegistrySnapshot, bool) {
        let now = self.clock.now();
        let documented = &knowledge.documented;
        let mut failed = false;
        let mut notes = Vec::new();
        let mut groups: Vec<Vec<CapabilityEntry>> = vec![entries_from_schema(&knowledge.schema, &documented.fetched_at), documented.entries.clone()];

        match claude {
            Some(program) => {
                // Commands the documentation names may be missing from the
                // root help listing, so they seed the crawl too.
                let seeds: Vec<Vec<String>> =
                    documented.of_kind(CapabilityKind::CliCommand).filter_map(|entry| entry.command_path.first().cloned())
                    // The pages may have been downloaded: only a plain name is run.
                    .filter(|name| !name.starts_with('-') && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                    .map(|first| vec![first])
                    .collect();
                let crawl = self.crawl_help(env, &program, seeds, &now).await;
                failed = crawl.root_failed || crawl.lost.iter().any(|path| previous.is_none_or(|previous| read_from_help(previous, path)));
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
                        message: unparsed_note(crawl.unparsed),
                    });
                }
                if crawl.failed > 0 {
                    notes.push(DiscoveryNote {
                        source: SourceKind::CliHelp,
                        level: NoteLevel::Warning,
                        message: failed_note(crawl.failed),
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

        let mut entries = merge_entries(groups);
        setting_texts().annotate(&mut entries);
        annotate_hook_events(&mut entries);
        let snapshot = RegistrySnapshot { cli_version: version, data_stamp: knowledge.stamp.clone(), created_at: now, entries, notes };
        (snapshot, failed)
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
        // Commands a help page lists, and commands whose help did not come back.
        let mut listed: HashSet<Vec<String>> = HashSet::new();
        let mut silent: Vec<Vec<String>> = Vec::new();
        while !queue.is_empty() && crawl.commands < MAX_COMMANDS {
            let wave: Vec<Vec<String>> = queue.drain(..).collect();
            let results: Vec<(Vec<String>, Option<String>, bool)> = stream::iter(wave)
                .map(|path| async move {
                    let mut args: Vec<&str> = path.iter().map(String::as_str).collect();
                    args.push("--help");
                    let mut spec = ProcessSpec::new(program, &args).timeout(HELP_TIMEOUT);
                    spec.env_vars.clone_from(env_vars);
                    let result = self.runner.run(env, spec).await;
                    let unfinished = result.is_err();
                    let text = match result {
                        Ok(output) if !output.stdout.trim().is_empty() => Some(output.stdout),
                        // A few commands print their help on stderr.
                        Ok(output) if output.stderr.contains("Usage") || output.stderr.contains("USAGE") => Some(output.stderr),
                        _ => None,
                    };
                    (path, text, unfinished)
                })
                .buffer_unordered(HELP_CONCURRENCY)
                .collect()
                .await;

            for (path, text, unfinished) in results {
                let Some(text) = text else {
                    crawl.root_failed |= path.is_empty();
                    if unfinished {
                        silent.push(path);
                    }
                    crawl.failed += 1;
                    continue;
                };
                let doc = parse_help(&strip_ansi(&text));
                // An unknown command, or one without a page of its own, answers
                // with the page of a command above it. It holds nothing about
                // this one, and only a page about neither counts as no answer.
                if !path.is_empty() && !usage_names(&doc.usage, &path) {
                    if !usage_names(&doc.usage, &path[..path.len() - 1]) {
                        crawl.failed += 1;
                    }
                    continue;
                }
                crawl.commands += 1;
                crawl.options += doc.options.len();
                crawl.unparsed += doc.unparsed.len();
                if path.len() < MAX_COMMAND_DEPTH {
                    for name in subcommand_names(&doc) {
                        let mut child = path.clone();
                        child.push(name);
                        listed.insert(child.clone());
                        if seen.insert(child.clone()) {
                            queue.push_back(child);
                        }
                    }
                }
                crawl.entries.extend(entries_from_help(&path, &doc, now));
            }
        }
        silent.retain(|path| listed.contains(path));
        crawl.lost = silent;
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
    /// The help of `claude` itself did not come back.
    root_failed: bool,
    /// Listed commands whose help timed out or could not be run.
    lost: Vec<Vec<String>>,
}

fn unparsed_note(lines: usize) -> String {
    let lines = if lines == 1 { "1 help line".to_owned() } else { format!("{lines} help lines") };
    format!("{lines} could not be interpreted. Some options may be missing; they are still usable from a terminal.")
}

fn failed_note(commands: usize) -> String {
    if commands == 1 { "1 command gave no help text and was left out.".to_owned() } else { format!("{commands} commands gave no help text and were left out.") }
}

/// Whether a list holds options that this command's own help gave.
fn read_from_help(snapshot: &RegistrySnapshot, path: &[String]) -> bool {
    snapshot.entries.iter().any(|entry| {
        entry.kind == CapabilityKind::CliOption && entry.command_path == path && entry.sources.iter().any(|source| source.kind == SourceKind::CliHelp)
    })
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
    use cct_domain::registry::ValueType;

    #[test]
    fn notes_about_the_help_count_in_words_that_agree() {
        assert!(unparsed_note(1).starts_with("1 help line could"));
        assert!(unparsed_note(2).starts_with("2 help lines could"));
        assert!(failed_note(1).contains("1 command gave no help text and was left out"));
        assert!(failed_note(3).contains("3 commands gave no help text and were left out"));
    }

    #[test]
    fn bundled_knowledge_loads() {
        let knowledge = ReferenceData::bundled();
        let documented = &knowledge.documented;
        assert!(documented.count(CapabilityKind::Setting) >= 240, "bundled settings: {}", documented.count(CapabilityKind::Setting));
        assert!(documented.count(CapabilityKind::EnvVar) >= 400);
        assert!(documented.count(CapabilityKind::CliOption) >= 70);
        assert!(documented.count(CapabilityKind::HookEvent) >= 30);
        assert!(!documented.fetched_at.is_empty());
        // The app ships facts about Claude Code, never the documentation's wording.
        for entry in &documented.entries {
            assert!(entry.description.is_empty() && entry.title.is_none() && entry.raw.is_none(), "{} carries wording", entry.id);
            let notes = [cct_domain::registry::DEPRECATED_NOTE, cct_domain::registry::REMOVED_NOTE];
            assert!(entry.deprecated.as_deref().is_none_or(|note| notes.contains(&note)), "{}", entry.id);
            assert!(entry.value.iter().flat_map(|value| &value.accepted).all(|accepted| accepted.description.is_none()), "{}", entry.id);
        }
        assert!(knowledge.schema.properties.len() > 150);
    }

    /// Every hook event and every sandbox setting is explained, and no text of
    /// the project's own is left behind for something that no longer exists.
    #[test]
    fn hook_events_and_sandbox_settings_are_all_explained() {
        let knowledge = ReferenceData::bundled();
        let entries = merge_entries(vec![knowledge.documented.entries.clone(), entries_from_schema(&knowledge.schema, "2026-11-17T00:00:00Z")]);
        let silent: Vec<&str> = entries
            .iter()
            .filter(|entry| entry.kind == CapabilityKind::HookEvent || entry.kind == CapabilityKind::Setting && entry.name.starts_with("sandbox."))
            .filter(|entry| entry.description.is_empty())
            .map(|entry| entry.name.as_str())
            .collect();
        assert!(silent.is_empty(), "no description: {silent:?}");

        for (kind, name, _) in cct_domain::registry::overlay::own_descriptions() {
            assert!(entries.iter().any(|entry| entry.kind == kind && entry.name == name), "{name} is described and is not there");
        }
    }

    /// The table of settings that need another one must not outlive either of them.
    #[test]
    fn every_setting_that_needs_another_exists_and_can_have_that_value() {
        let knowledge = ReferenceData::bundled();
        let entries = merge_entries(vec![knowledge.documented.entries.clone(), entries_from_schema(&knowledge.schema, "2026-11-17T00:00:00Z")]);
        let settings: Vec<_> = entries.iter().filter(|entry| entry.kind == CapabilityKind::Setting && !entry.global_config).collect();
        let setting = |name: &str| settings.iter().find(|entry| entry.name == name);
        let under = |group: &str, name: &str| name.strip_prefix(group).is_some_and(|rest| rest.starts_with('.'));
        // As the Settings page lists them: a group with members is shown through its members.
        let has_row = |entry: &CapabilityEntry| {
            !entry.value.as_ref().is_some_and(|value| value.value_type == ValueType::Object) || !settings.iter().any(|other| under(&entry.name, &other.name))
        };
        for (key, requires) in cct_domain::registry::overlay::requirements() {
            assert!(setting(key).is_some(), "{key} is not a setting any more");
            let rows: Vec<_> = settings.iter().filter(|entry| (entry.name == key || under(key, &entry.name)) && has_row(entry)).collect();
            assert!(!rows.is_empty(), "{key} has no row on the Settings page");
            for row in rows {
                assert_eq!(row.requires.as_ref(), Some(&requires), "{} carries what {key} needs", row.name);
            }
            assert!(setting(&requires.setting).is_some_and(|entry| has_row(entry)), "{} has no row to link to", requires.setting);
            let needed =
                setting(&requires.setting).and_then(|entry| entry.value.as_ref()).unwrap_or_else(|| panic!("{} is not a setting any more", requires.setting));
            match &requires.value {
                serde_json::Value::Bool(_) => assert_eq!(needed.value_type, ValueType::Boolean, "{}", requires.setting),
                other => {
                    assert!(needed.accepted.iter().any(|accepted| other.as_str() == Some(&accepted.value)), "{} no longer accepts {other}", requires.setting);
                }
            }
        }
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
