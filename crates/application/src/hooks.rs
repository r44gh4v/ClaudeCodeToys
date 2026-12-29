//! Hooks from every place Claude Code reads them, and adding, exporting and
//! reading in hooks.
//!
//! Settings files hold most of them. Plugins bring their own, and a skill or
//! agent can declare some in its frontmatter; those belong to whoever
//! provides them and are listed read-only. What a hook runs can carry a
//! credential, so every text leaves here masked.

use std::sync::Arc;

use cct_contracts::dto::{
    ChangeRequest, ConfigScope, DocKind, DocsQuery, EnvironmentInfo, ExportedFile, FileChange, HookItem, HookPreview, HookSource, HooksAddArgs,
    HooksExportArgs, HooksImport, HooksOverview, PluginInfo, SettingsQuery,
};
use cct_contracts::error::{ApiError, ApiResult};
use cct_domain::frontmatter;
use cct_domain::hidden::hidden_note;
use cct_domain::jsondoc::{JsonEdit, PathSeg, parse_json};
use cct_domain::ownership::Owner;
use cct_domain::pathutil::{PathStyle, file_name};
use cct_domain::redaction::{redact_args, redact_text};
use cct_domain::security::destructive_reason;
use serde_json::{Value as Json, json};

use crate::config::ConfigService;
use crate::documents::DocumentService;
use crate::environments::EnvironmentService;
use crate::plugins::PluginService;
use crate::ports::EnvFs;
use crate::profiles::{credentials_in, without_secrets};
use crate::settings::SettingsService;
use cct_domain::redaction::mask_credentials;

const EXPORT_KIND: &str = "claudecodetoys.hooks";
const MAX_IMPORT_BYTES: usize = 256 * 1024;

/// The warning a command deserves before it is left to run unattended.
pub(crate) fn command_warning(command: &str) -> Option<String> {
    destructive_reason(command).map(|reason| format!("Runs without asking, and {reason}. Make sure that is what you want."))
}

/// One handler as it sits in a `hooks` value.
struct Found<'a> {
    event: &'a str,
    group_index: usize,
    handler_index: usize,
    matcher: &'a str,
    handler: &'a serde_json::Map<String, Json>,
}

impl Found<'_> {
    fn kind(&self) -> Option<&str> {
        self.handler.get("type").and_then(Json::as_str)
    }

    /// Everything that decides what it does, as it may be shown: what it
    /// runs with its arguments, then every other field, one to a line.
    fn shown(&self) -> Option<String> {
        let main =
            ["command", "url", "prompt", "tool"].into_iter().find_map(|key| Some((key, self.handler.get(key)?.as_str().filter(|text| !text.is_empty())?)));
        let mut lines = Vec::new();
        if let Some((_, text)) = main {
            let mut line = redact_text(text);
            // With `args` no shell splits the command, so a path with spaces is one program.
            if self.handler.contains_key("args") && line.contains(char::is_whitespace) && !line.contains('"') {
                line = format!("\"{line}\"");
            }
            for arg in redact_args(text, &self.args()) {
                line.push(' ');
                if arg.is_empty() || arg.contains(char::is_whitespace) {
                    line.push_str(&format!("{arg:?}"));
                } else {
                    line.push_str(&arg);
                }
            }
            lines.push(line);
        }
        let masked = mask_credentials(&Json::Object(self.handler.clone()));
        for (key, value) in masked.as_object().into_iter().flatten() {
            // Said elsewhere, or nothing to do with what runs.
            let said = matches!(key.as_str(), "type" | "timeout" | "statusMessage" | "args") || main.is_some_and(|(main, _)| main == key);
            if !said {
                lines.push(format!("{key}: {}", value.as_str().map_or_else(|| value.to_string(), str::to_owned)));
            }
        }
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    fn args(&self) -> Vec<&str> {
        self.handler.get("args").and_then(Json::as_array).map(|items| items.iter().filter_map(Json::as_str).collect()).unwrap_or_default()
    }

    fn warning(&self) -> Option<String> {
        let command = self.handler.get("command").and_then(Json::as_str);
        let runs = command.and_then(|command| command_warning(&[&[command][..], &self.args()].concat().join(" ")));
        let written = self.handler.values().map(|value| value.as_str().map_or_else(|| value.to_string(), str::to_owned));
        let hidden = hidden_note(&format!("{} {}", self.matcher, written.collect::<Vec<_>>().join(" ")));
        let warnings: Vec<String> = [runs, hidden].into_iter().flatten().collect();
        (!warnings.is_empty()).then(|| warnings.join(" "))
    }
}

/// Every handler in a `hooks` value, and what is wrong with the entries
/// Claude Code cannot use.
fn walk<'a>(hooks: &'a Json, place: &str) -> (Vec<Found<'a>>, Vec<String>) {
    let mut found = Vec::new();
    let mut problems = Vec::new();
    let Some(events) = hooks.as_object() else {
        problems.push(format!("\"hooks\" in {place} should be an object with one list for each event. Its hooks do not run."));
        return (found, problems);
    };
    for (event, groups) in events {
        let Some(groups) = groups.as_array() else {
            problems.push(format!("\"{event}\" in {place} should be a list. Its hooks do not run."));
            continue;
        };
        for (group_index, group) in groups.iter().enumerate() {
            let Some(handlers) = group.get("hooks").and_then(Json::as_array) else {
                problems.push(format!("Entry {} of \"{event}\" in {place} has no list of hooks, so it does nothing.", group_index + 1));
                continue;
            };
            let matcher = group.get("matcher").and_then(Json::as_str).unwrap_or_default();
            for (handler_index, handler) in handlers.iter().enumerate() {
                match handler.as_object() {
                    Some(handler) if handler.get("type").is_some_and(Json::is_string) => {
                        found.push(Found { event, group_index, handler_index, matcher, handler });
                    }
                    _ => problems.push(format!("A hook under \"{event}\" in {place} does not say what type it is, so it does not run.")),
                }
            }
        }
    }
    (found, problems)
}

/// Where a set of hooks comes from.
struct Origin<'a> {
    source: HookSource,
    scope: Option<ConfigScope>,
    name: Option<&'a str>,
    path: &'a str,
    active: bool,
}

fn plugin_origin<'a>(name: &'a str, path: &'a str, active: bool) -> Origin<'a> {
    Origin { source: HookSource::Plugin, scope: None, name: Some(name), path, active }
}

fn collect(hooks: &Json, origin: &Origin<'_>, out: &mut HooksOverview) {
    let place = origin.name.map_or_else(|| origin.path.to_owned(), |name| format!("\"{name}\" ({})", origin.path));
    let (found, problems) = walk(hooks, &place);
    out.problems.extend(problems);
    for item in found {
        out.hooks.push(HookItem {
            source: origin.source,
            scope: origin.scope,
            origin: origin.name.map(str::to_owned),
            path: origin.path.to_owned(),
            event: item.event.to_owned(),
            group_index: u32::try_from(item.group_index).unwrap_or(u32::MAX),
            handler_index: u32::try_from(item.handler_index).unwrap_or(u32::MAX),
            matcher: item.matcher.to_owned(),
            kind: item.kind().map(str::to_owned),
            shown: item.shown(),
            warning: item.warning(),
            timeout: item.handler.get("timeout").and_then(Json::as_f64),
            active: origin.active,
        });
    }
}

/// The relative paths a plugin's manifest gives for its hooks, when they stay
/// inside the plugin.
fn manifest_paths(declared: &Json) -> Vec<Vec<&str>> {
    let texts: Vec<&str> = match declared {
        Json::String(path) => vec![path],
        Json::Array(items) => items.iter().filter_map(Json::as_str).collect(),
        _ => Vec::new(),
    };
    texts
        .into_iter()
        .filter(|path| !path.starts_with('/') && !path.contains([':', '\\']))
        .map(|path| path.split('/').filter(|part| !part.is_empty() && *part != ".").collect::<Vec<_>>())
        .filter(|parts| !parts.is_empty() && !parts.contains(&".."))
        .collect()
}

fn join(style: PathStyle, base: &str, parts: &[&str]) -> String {
    let separator = if style == PathStyle::Windows { "\\" } else { "/" };
    let mut path = base.trim_end_matches(['/', '\\']).to_owned();
    for part in parts {
        path.push_str(separator);
        path.push_str(part);
    }
    path
}

/// The hooks a file of hooks or settings holds, checked.
fn hooks_of(value: &Json) -> ApiResult<&Json> {
    let hooks = value.get("hooks").ok_or_else(|| ApiError::invalid("There are no hooks in that file."))?;
    let (found, problems) = walk(hooks, "that file");
    if let Some(problem) = problems.first() {
        return Err(ApiError::invalid(problem.clone()));
    }
    if found.is_empty() {
        return Err(ApiError::invalid("There are no hooks in that file."));
    }
    Ok(hooks)
}

pub struct HookService {
    environments: Arc<EnvironmentService>,
    fs: Arc<dyn EnvFs>,
    config: Arc<ConfigService>,
    settings: Arc<SettingsService>,
    documents: Arc<DocumentService>,
    plugins: Arc<PluginService>,
}

/// A plugin's hook files and skills.
const MAX_PLUGIN_FILE_BYTES: u64 = 1024 * 1024;

impl HookService {
    pub fn new(
        environments: Arc<EnvironmentService>,
        fs: Arc<dyn EnvFs>,
        config: Arc<ConfigService>,
        settings: Arc<SettingsService>,
        documents: Arc<DocumentService>,
        plugins: Arc<PluginService>,
    ) -> Self {
        Self { environments, fs, config, settings, documents, plugins }
    }

    pub async fn list(&self, query: &SettingsQuery) -> ApiResult<HooksOverview> {
        let env = self.environments.ready(&query.environment).await?;
        let mut out = HooksOverview { hooks: Vec::new(), problems: Vec::new() };

        for layer in self.settings.overview(query).await?.layers.iter().filter(|layer| layer.exists) {
            if layer.parse_problem.is_some() {
                out.problems.push(format!("{} is not valid JSON, so its hooks are not listed.", layer.file.path));
                continue;
            }
            if let Some(hooks) = layer.value.get("hooks") {
                let origin = Origin { source: HookSource::Settings, scope: Some(layer.scope), name: None, path: &layer.file.path, active: true };
                collect(hooks, &origin, &mut out);
            }
        }

        let docs = DocsQuery { environment: query.environment.clone(), project_root: query.project_root.clone(), kinds: vec![DocKind::Skill, DocKind::Agent] };
        // What a plugin brings is read below, with the plugin.
        for item in self.documents.overview(&docs).await?.items.into_iter().filter(|item| item.owner != Owner::Plugin) {
            if let Some(hooks) = item.frontmatter.get("hooks") {
                let source = if item.kind == DocKind::Agent { HookSource::Agent } else { HookSource::Skill };
                collect(hooks, &Origin { source, scope: Some(item.scope), name: Some(&item.name), path: &item.file.path, active: true }, &mut out);
            }
        }

        for plugin in self.plugins.overview(query).await?.plugins {
            if plugin.present && plugin.installs.iter().any(|install| install.applies) {
                self.plugin_hooks(&env, &plugin, &mut out).await;
            }
        }
        Ok(out)
    }

    async fn read_text(&self, env: &EnvironmentInfo, path: &str) -> Option<String> {
        let bytes = self.fs.read(env, path).await.ok()??;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// A plugin's `hooks/hooks.json`, what its manifest adds, and its skills.
    /// A link leading outside the plugin is not followed.
    async fn plugin_hooks(&self, env: &EnvironmentInfo, plugin: &PluginInfo, out: &mut HooksOverview) {
        let style = env.path_style;
        let root = plugin.install_path.as_str();
        let active = plugin.enabled != Some(false);
        let name = plugin.name.as_str();

        let manifest = match self.read_inside(env, root, &[".claude-plugin", "plugin.json"]).await {
            Some((_, text)) => parse_json(&text).ok().map(|parsed| parsed.value),
            None => None,
        };
        let declared = manifest.as_ref().and_then(|manifest| manifest.get("hooks"));
        if let Some(inline) = declared.filter(|declared| declared.is_object()) {
            let path = join(style, root, &[".claude-plugin", "plugin.json"]);
            collect(inline.get("hooks").unwrap_or(inline), &plugin_origin(name, &path, active), out);
        }
        let mut files = vec![vec!["hooks", "hooks.json"]];
        // The manifest may name the default file again.
        files.extend(declared.map(manifest_paths).unwrap_or_default().into_iter().filter(|parts| parts.as_slice() != ["hooks", "hooks.json"]));
        for parts in files {
            let Some((path, text)) = self.read_inside(env, root, &parts).await else { continue };
            match parse_json(&text) {
                Ok(parsed) => {
                    if let Some(hooks) = parsed.value.get("hooks") {
                        collect(hooks, &plugin_origin(name, &path, active), out);
                    }
                }
                Err(error) => out.problems.push(format!("{path} is not valid JSON, so its hooks do not run: {error}")),
            }
        }

        let skills = join(style, root, &["skills"]);
        for entry in self.fs.list(env, &skills).await.unwrap_or_default() {
            if !entry.is_dir || entry.name.starts_with('.') {
                continue;
            }
            let Some((path, text)) = self.read_inside(env, root, &["skills", &entry.name, "SKILL.md"]).await else { continue };
            if let Some(hooks) = frontmatter::parse(&text).fields.get("hooks") {
                let name = format!("{}:{}", plugin.name, entry.name);
                collect(hooks, &Origin { source: HookSource::Skill, scope: None, name: Some(&name), path: &path, active }, out);
            }
        }
    }

    async fn read_inside(&self, env: &EnvironmentInfo, root: &str, parts: &[&str]) -> Option<(String, String)> {
        let path = join(env.path_style, root, parts);
        let real = self.fs.resolve(env, &path).await.ok()?;
        let real_root = self.fs.resolve(env, root).await.ok()?;
        cct_domain::pathutil::is_within(env.path_style, &real, &real_root).then_some(())?;
        // A pipe or an endless device is never read.
        let stat = self.fs.stat(env, &real).await.ok()?;
        (stat.is_file && stat.size <= MAX_PLUGIN_FILE_BYTES).then_some(())?;
        Some((path.clone(), self.read_text(env, &path).await?))
    }

    /// The one change that adds hooks after the ones an event already has.
    pub async fn plan_add(&self, args: &HooksAddArgs) -> ApiResult<ChangeRequest> {
        let env = self.environments.ready(&args.file.environment).await?;
        if !matches!(file_name(env.path_style, &args.file.path), "settings.json" | "settings.local.json") {
            return Err(ApiError::invalid("Hooks are added to a settings file."));
        }
        let given = json!({ "hooks": args.hooks });
        let adding = hooks_of(&given)?;
        let state = self.config.read(&args.file).await?;
        if state.parse_problem.is_some() {
            return Err(ApiError::invalid("That settings file is not valid JSON. Fix it first."));
        }
        let current = if state.exists { parse_json(&state.text).map_err(|error| ApiError::invalid(error.to_string()))?.value } else { json!({}) };
        let existing = current.get("hooks");
        if existing.is_some_and(|hooks| !hooks.is_object()) {
            return Err(ApiError::invalid("\"hooks\" in that file is not an object, so nothing can be added to it. Fix it with Edit as text first."));
        }

        let mut edits = Vec::new();
        for (event, groups) in adding.as_object().into_iter().flatten() {
            let mut merged = match existing.and_then(|hooks| hooks.get(event)) {
                None => Vec::new(),
                Some(Json::Array(groups)) => groups.clone(),
                Some(_) => return Err(ApiError::invalid(format!("\"{event}\" in that file is not a list. Fix it with Edit as text first."))),
            };
            let before = merged.len();
            for group in groups.as_array().into_iter().flatten() {
                if !merged.contains(group) {
                    merged.push(group.clone());
                }
            }
            if merged.len() > before {
                let path = vec![PathSeg::Key("hooks".to_owned()), PathSeg::Key(event.clone())];
                edits.push(JsonEdit::Set { path, value: Json::Array(merged) });
            }
        }
        if edits.is_empty() {
            return Err(ApiError::invalid("These hooks are already there."));
        }
        Ok(ChangeRequest { file: state.file, base_revision: state.revision, change: FileChange::JsonEdits { edits } })
    }

    pub async fn export(&self, args: &HooksExportArgs) -> ApiResult<ExportedFile> {
        let query = SettingsQuery { environment: args.environment.clone(), project_root: args.project_root.clone() };
        let layers = self.settings.overview(&query).await?.layers;
        let hooks = layers
            .iter()
            .find(|layer| layer.scope == args.scope && layer.value.get("hooks").is_some())
            .and_then(|layer| layer.value.get("hooks"))
            .ok_or_else(|| ApiError::invalid("There are no hooks at that level to export."))?;
        let whole = json!({ "hooks": hooks });
        let document = json!({ "kind": EXPORT_KIND, "formatVersion": 1, "hooks": without_secrets(&whole).get("hooks").cloned().unwrap_or_else(|| json!({})) });
        let mut text = serde_json::to_string_pretty(&document).map_err(|error| ApiError::invalid(error.to_string()))?;
        text.push('\n');
        Ok(ExportedFile { name: "hooks.json".to_owned(), text, left_out: u32::try_from(credentials_in(&whole)).unwrap_or(u32::MAX) })
    }

    /// Reads a hooks file, or the hooks of a settings file. Nothing is saved.
    pub fn import(text: &str) -> ApiResult<HooksImport> {
        if text.len() > MAX_IMPORT_BYTES {
            return Err(ApiError::invalid("That file is too large to be a hooks file."));
        }
        let value = parse_json(text).map_err(|error| ApiError::invalid(format!("That file is not valid JSON: {error}")))?.value;
        hooks_of(&value)?;
        let mut notes = Vec::new();
        let left_out = credentials_in(&json!({ "hooks": value.get("hooks") }));
        let stripped = without_secrets(&json!({ "hooks": value.get("hooks") }));
        if left_out > 0 {
            notes.push("Hooks that held a credential were left out. Add those yourself.".to_owned());
        }
        notes.extend(hidden_note(&stripped.to_string()).map(|note| format!("Something in this file is hidden. {note}")));
        let hooks = stripped.get("hooks").cloned().unwrap_or_else(|| json!({}));
        let entries: Vec<HookPreview> = walk(&hooks, "that file")
            .0
            .iter()
            .map(|item| HookPreview {
                event: item.event.to_owned(),
                matcher: item.matcher.to_owned(),
                shown: item.shown().unwrap_or_else(|| item.kind().unwrap_or_default().to_owned()),
                warning: item.warning(),
            })
            .collect();
        if entries.is_empty() {
            return Err(ApiError::invalid("Every hook in that file held a credential, so there is nothing to add."));
        }
        Ok(HooksImport { hooks, entries, notes })
    }
}
