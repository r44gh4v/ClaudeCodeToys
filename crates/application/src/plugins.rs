//! Installed plugins and marketplaces.
//!
//! Claude Code owns its plugin state files, so they are only read here.
//! Installing, updating and removing go through `claude plugin ...`.
//! Turning a plugin on or off is a settings change (`enabledPlugins`) and
//! uses the normal change flow.

use std::sync::Arc;

use cct_contracts::dto::{
    CatalogPlugin, ConfigScope, EnvironmentInfo, MarketplaceInfo, MissingPlugin, PluginCatalog, PluginEnablement, PluginInfo, PluginInstall, PluginsOverview,
    SettingsQuery,
};
use cct_contracts::error::ApiResult;
use cct_domain::jsondoc::{JsonDocError, parse_json};
use cct_domain::pathutil::{is_absolute, is_within, join, same_path};
use cct_domain::plugins::{
    Declared, Enablement, MAX_COMPONENTS, MAX_MANIFEST_BYTES, Manifest, ManifestPlugin, declared, dependencies, enablement, is_plugin_name, parse_marketplace,
    text as shown_text,
};
use cct_domain::redaction::redact_text;
use cct_domain::scope::ClaudePaths;
use serde_json::Value as Json;

use crate::environments::EnvironmentService;
use crate::policy::{Checked, read_checked};
use crate::ports::{EnvFs, PortError, ProjectRepo};
use crate::settings::SettingsService;

/// Claude Code's lists of plugins and marketplaces.
const MAX_RECORD_BYTES: u64 = 4 * 1024 * 1024;

pub struct PluginService {
    environments: Arc<EnvironmentService>,
    fs: Arc<dyn EnvFs>,
    settings: Arc<SettingsService>,
    projects: Arc<dyn ProjectRepo>,
}

fn scope_of(record: &Json) -> ConfigScope {
    match record.get("scope").and_then(Json::as_str) {
        Some("project") => ConfigScope::Project,
        Some("local") => ConfigScope::Local,
        Some("managed") => ConfigScope::Managed,
        _ => ConfigScope::User,
    }
}

fn text(value: &Json, key: &str) -> Option<String> {
    value.get(key).and_then(Json::as_str).map(str::to_owned)
}

/// A kind of component a plugin brings.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Skills,
    Agents,
    Commands,
}

impl Part {
    /// The default folder, which is also the manifest field.
    fn key(self) -> &'static str {
        match self {
            Part::Skills => "skills",
            Part::Agents => "agents",
            Part::Commands => "commands",
        }
    }
}

/// Says which of Claude Code's own lists cannot be read, where and what to do,
/// without the parser's words: they are no help, and the file can hold
/// credentials.
fn unreadable(list: &str, path: &str, error: &JsonDocError, again: &str) -> String {
    let at = match error {
        JsonDocError::Malformed { line, .. } => format!(" (line {line})"),
        _ => String::new(),
    };
    format!("Claude Code's list of {list} could not be read: {path} is not valid JSON{at}. Correct that line, or move the file aside and {again}.")
}

/// What one settings file, or the merged settings, say about a plugin.
fn enablement_in(settings: &Json, id: &str) -> Option<Enablement> {
    enablement(settings.get("enabledPlugins")?.get(id)?)
}

/// Describes where a marketplace comes from in a few words.
fn source_summary(source: Option<&Json>) -> String {
    let Some(source) = source else {
        return "unknown source".to_owned();
    };
    let kind = source.get("source").and_then(Json::as_str).unwrap_or("unknown");
    let detail = ["repo", "url", "path", "package"].iter().find_map(|key| source.get(*key).and_then(Json::as_str));
    match detail {
        Some(detail) => redact_text(&format!("{kind}: {detail}")),
        None => kind.to_owned(),
    }
}

impl PluginService {
    pub fn new(environments: Arc<EnvironmentService>, fs: Arc<dyn EnvFs>, settings: Arc<SettingsService>, projects: Arc<dyn ProjectRepo>) -> Self {
        Self { environments, fs, settings, projects }
    }

    /// One of Claude Code's own records about plugins. `None` when there is no
    /// such file; `list` names it in what is said when it cannot be read.
    async fn read_record(&self, env: &EnvironmentInfo, path: &str, list: &str, again: &str) -> Result<Option<Json>, String> {
        let unread = || format!("Claude Code's list of {list} could not be read: {path} could not be opened.");
        let projects = self.projects.list(Some(&env.id)).await.map_err(|_| unread())?;
        match read_checked(self.fs.as_ref(), env, &projects, path, MAX_RECORD_BYTES).await {
            Checked::Content(bytes, _) => {
                parse_json(&String::from_utf8_lossy(&bytes)).map(|parsed| Some(parsed.value)).map_err(|error| unreadable(list, path, &error, again))
            }
            // A file that could not be opened also reads as missing.
            Checked::Missing if self.fs.stat(env, path).await.is_ok_and(|stat| !stat.exists) => Ok(None),
            _ => Err(unread()),
        }
    }

    async fn count(&self, env: &EnvironmentInfo, dir: &str, folders: bool) -> u32 {
        self.fs
            .list(env, dir)
            .await
            .unwrap_or_default()
            .iter()
            .filter(|entry| !entry.name.starts_with('.') && if folders { entry.is_dir } else { entry.name.to_ascii_lowercase().ends_with(".md") })
            .count() as u32
    }

    /// The path with links followed, or as written when that fails.
    async fn resolved(&self, env: &EnvironmentInfo, path: &str) -> String {
        self.fs.resolve(env, path).await.unwrap_or_else(|_| path.to_owned())
    }

    async fn exists(&self, env: &EnvironmentInfo, path: &str) -> bool {
        self.fs.stat(env, path).await.map(|stat| stat.exists).unwrap_or(false)
    }

    /// Whether a path was refused because it is on another computer, which
    /// says nothing about whether it is there.
    async fn is_elsewhere(&self, env: &EnvironmentInfo, path: &str) -> bool {
        matches!(self.fs.stat(env, path).await, Err(PortError::Elsewhere(_)))
    }

    pub async fn overview(&self, query: &SettingsQuery) -> ApiResult<PluginsOverview> {
        let env = self.environments.ready(&query.environment).await?;
        let style = env.path_style;
        let plugins_dir = ClaudePaths::new(&env).plugins_dir();
        let settings = self.settings.overview(query).await?;
        let mut overview = PluginsOverview { plugins: Vec::new(), marketplaces: Vec::new(), missing: Vec::new(), notes: Vec::new() };

        let record = join(style, &plugins_dir, &["installed_plugins.json"]);
        let (installed, listed) = match self.read_record(&env, &record, "installed plugins", "install your plugins again").await {
            Ok(installed) => (installed.unwrap_or_default(), true),
            Err(note) => {
                overview.notes.push(note);
                (Json::Null, false)
            }
        };

        // Claude Code records the folder it ran in with links followed, while a
        // project keeps the path the user typed, so both are compared resolved.
        let chosen = match query.project_root.as_deref() {
            Some(root) => Some(self.resolved(&env, root).await),
            None => None,
        };
        let mut known_projects = Vec::new();
        for project in self.projects.list(Some(&env.id)).await? {
            let real = self.resolved(&env, &project.path).await;
            known_projects.push((project.path, real));
        }
        for (id, records) in installed.get("plugins").and_then(Json::as_object).into_iter().flatten() {
            // One record for each level and folder it is installed for.
            let mut copies: Vec<(&Json, PluginInstall)> = Vec::new();
            for record in records.as_array().into_iter().flatten() {
                let scope = scope_of(record);
                let project_path = text(record, "projectPath");
                let real = match project_path.as_deref() {
                    Some(path) => Some(self.resolved(&env, path).await),
                    None => None,
                };
                let is_real = |other: &str| real.as_deref().is_some_and(|real| same_path(style, real, other));
                // The project registered under the recorded path wins over one that
                // only leads to the same folder.
                let registered = known_projects
                    .iter()
                    .find(|(typed, _)| project_path.as_deref().is_some_and(|path| same_path(style, path, typed)))
                    .or_else(|| known_projects.iter().find(|(_, known)| is_real(known)));
                let install = PluginInstall {
                    scope,
                    project_root: registered.map(|(typed, _)| typed.clone()),
                    applies: matches!(scope, ConfigScope::User | ConfigScope::Managed) || chosen.as_deref().is_some_and(is_real),
                    automatic: record.get("auto").and_then(Json::as_bool).unwrap_or(false),
                    version: text(record, "version"),
                    project_path,
                };
                copies.push((record, install));
            }
            let mut records = copies;
            // The copy that counts here comes first: the narrowest level that applies.
            records.sort_by_key(|(_, install)| {
                let rank = match install.scope {
                    ConfigScope::Local => 0,
                    ConfigScope::Project => 1,
                    ConfigScope::User => 2,
                    ConfigScope::Managed => 3,
                };
                (!install.applies, rank, install.project_path.clone())
            });
            let Some(&(record, _)) = records.first() else {
                continue;
            };
            let (name, marketplace) = id.rsplit_once('@').unwrap_or((id.as_str(), ""));
            let install_path = text(record, "installPath").unwrap_or_default();
            let present = !install_path.is_empty() && self.exists(&env, &install_path).await;
            let elsewhere = !install_path.is_empty() && self.is_elsewhere(&env, &install_path).await;
            let manifest = if present {
                let path = join(style, &install_path, &[".claude-plugin", "plugin.json"]);
                self.manifest(&env, &install_path, &path).await.and_then(Result::ok).and_then(|text| parse_json(&text).ok()).map(|parsed| parsed.value)
            } else {
                None
            };

            let enablement: Vec<PluginEnablement> = settings
                .layers
                .iter()
                .filter_map(|layer| {
                    let found = enablement_in(&layer.value, id)?;
                    Some(PluginEnablement { scope: layer.scope, enabled: found.on, versions: found.versions })
                })
                .collect();
            let effective = enablement_in(&settings.effective.merged, id);

            overview.plugins.push(PluginInfo {
                id: id.clone(),
                name: name.to_owned(),
                marketplace: marketplace.to_owned(),
                version: text(record, "version").or_else(|| manifest.as_ref().and_then(|m| shown_text(m, "version"))),
                description: manifest.as_ref().and_then(|m| shown_text(m, "description")),
                installs: records.into_iter().map(|(_, install)| install).collect(),
                last_updated: text(record, "lastUpdated").or_else(|| text(record, "installedAt")),
                present,
                elsewhere,
                enabled: effective.as_ref().map(|found| found.on),
                versions: effective.and_then(|found| found.versions),
                enablement,
                skills: if present { self.count(&env, &join(style, &install_path, &["skills"]), true).await } else { 0 },
                agents: if present { self.count(&env, &join(style, &install_path, &["agents"]), false).await } else { 0 },
                commands: if present { self.count(&env, &join(style, &install_path, &["commands"]), false).await } else { 0 },
                has_hooks: present && self.exists(&env, &join(style, &install_path, &["hooks", "hooks.json"])).await,
                has_mcp_servers: present && self.exists(&env, &join(style, &install_path, &[".mcp.json"])).await,
                install_path,
            });
        }
        overview.plugins.sort_by_key(|a| a.name.to_lowercase());

        // What is wrong with this list is said by the catalogue.
        let record = join(style, &plugins_dir, &["known_marketplaces.json"]);
        if let Ok(Some(known)) = self.read_record(&env, &record, "marketplaces", "add your marketplaces again").await {
            for (name, entry) in known.as_object().into_iter().flatten() {
                overview.marketplaces.push(MarketplaceInfo {
                    name: name.clone(),
                    source: source_summary(entry.get("source")),
                    last_updated: text(entry, "lastUpdated"),
                    installed_plugins: overview.plugins.iter().filter(|plugin| plugin.marketplace == *name).count() as u32,
                });
            }
            overview.marketplaces.sort_by_key(|a| a.name.to_lowercase());
        }

        // Turned on in settings but not installed: Claude Code skips these. Without
        // the list of installed plugins, which those are is not known.
        let turned_on = settings.effective.merged.get("enabledPlugins").and_then(Json::as_object).filter(|_| listed);
        for (id, value) in turned_on.into_iter().flatten() {
            let on = enablement(value).is_some_and(|found| found.on);
            let installed_here = overview.plugins.iter().any(|plugin| plugin.id == *id && plugin.installs.iter().any(|install| install.applies));
            // A `@builtin` one is part of Claude Code and is never installed.
            if on && !installed_here && !id.ends_with("@builtin") {
                let scope = settings
                    .layers
                    .iter()
                    .filter(|layer| enablement_in(&layer.value, id).is_some_and(|found| found.on))
                    .map(|layer| layer.scope)
                    .max()
                    .unwrap_or(ConfigScope::User);
                overview.missing.push(MissingPlugin { id: id.clone(), scope });
            }
        }
        if overview.plugins.iter().any(|plugin| plugin.enablement.iter().any(|e| e.scope == ConfigScope::Managed)) {
            overview.notes.push("Some plugins are turned on or off by your organisation and cannot be changed here.".to_owned());
        }
        Ok(overview)
    }

    /// A manifest file's text, when it is a plain file of a sensible size
    /// that really lies inside `root`.
    async fn manifest(&self, env: &EnvironmentInfo, root: &str, path: &str) -> Option<Result<String, String>> {
        let stat = self.fs.stat(env, path).await.ok()?;
        if !stat.exists {
            return None;
        }
        if !stat.is_file || stat.size > MAX_MANIFEST_BYTES {
            return Some(Err("it is not a file of a sensible size".to_owned()));
        }
        if !self.stays_inside(env, root, path).await {
            return Some(Err("it leads outside the marketplace".to_owned()));
        }
        let bytes = self.fs.read(env, path).await.ok()??;
        Some(Ok(String::from_utf8_lossy(&bytes).into_owned()))
    }

    /// Whether the path still lies inside `root` once links are followed.
    async fn stays_inside(&self, env: &EnvironmentInfo, root: &str, path: &str) -> bool {
        match (self.fs.resolve(env, root).await, self.fs.resolve(env, path).await) {
            (Ok(root), Ok(path)) => is_within(env.path_style, &path, &root),
            _ => false,
        }
    }

    /// Names of the skill folders, or of the Markdown files, in a folder.
    async fn names(&self, env: &EnvironmentInfo, root: &str, dir: &str, folders: bool) -> Vec<String> {
        if !self.stays_inside(env, root, dir).await {
            return Vec::new();
        }
        let mut names: Vec<String> = self
            .fs
            .list(env, dir)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| !entry.name.starts_with('.') && entry.is_dir == folders)
            .filter_map(|entry| if folders { Some(entry.name) } else { entry.name.strip_suffix(".md").map(str::to_owned) })
            .take(MAX_COMPONENTS)
            .collect();
        names.sort();
        names
    }

    /// The names behind the paths a manifest declares. Without the plugin's
    /// folder, only what the paths themselves say is known.
    async fn declared_names(&self, env: &EnvironmentInfo, root: &str, plugin: &str, dir: Option<&str>, part: Part, declared: &Declared) -> Vec<String> {
        let style = env.path_style;
        let mut names = declared.names.clone();
        for path in &declared.paths {
            let last = path.last().map(String::as_str);
            let file = last.and_then(|name| name.strip_suffix(".md")).filter(|_| part != Part::Skills);
            let Some(dir) = dir else {
                names.extend(if part == Part::Skills { last } else { file }.map(str::to_owned));
                continue;
            };
            let full = join(style, dir, &path.iter().map(String::as_str).collect::<Vec<_>>());
            if let Some(file) = file {
                if self.exists(env, &full).await && self.stays_inside(env, root, &full).await {
                    names.push(file.to_owned());
                }
            } else if part == Part::Skills && self.exists(env, &join(style, &full, &["SKILL.md"])).await {
                if self.stays_inside(env, root, &full).await {
                    names.push(last.unwrap_or(plugin).to_owned());
                }
            } else {
                names.extend(self.names(env, root, &full, part == Part::Skills).await);
            }
        }
        names
    }

    async fn catalog_entry(&self, env: &EnvironmentInfo, marketplace: &str, root: &str, entry: ManifestPlugin) -> CatalogPlugin {
        let style = env.path_style;
        let mut plugin = CatalogPlugin {
            id: format!("{}@{marketplace}", entry.name),
            name: entry.name,
            marketplace: marketplace.to_owned(),
            description: entry.description,
            version: entry.version,
            category: entry.category,
            author: entry.author,
            dependencies: entry.dependencies,
            downloaded: false,
            skills: Vec::new(),
            agents: Vec::new(),
            commands: Vec::new(),
            has_hooks: entry.has_hooks,
            has_mcp_servers: entry.has_mcp_servers,
        };
        let is_root = entry.folder.as_ref().is_some_and(Vec::is_empty);
        let mut dir = None;
        if let Some(parts) = &entry.folder {
            let path = join(style, root, &parts.iter().map(String::as_str).collect::<Vec<_>>());
            if self.exists(env, &path).await && self.stays_inside(env, root, &path).await {
                dir = Some(path);
            }
        }
        let mut own = None;
        if let Some(dir) = &dir {
            plugin.downloaded = true;
            plugin.has_hooks |= self.exists(env, &join(style, dir, &["hooks", "hooks.json"])).await;
            plugin.has_mcp_servers |= self.exists(env, &join(style, dir, &[".mcp.json"])).await;
            if let Some(Ok(content)) = self.manifest(env, root, &join(style, dir, &[".claude-plugin", "plugin.json"])).await {
                own = serde_json::from_str::<Json>(&content).ok();
            }
        }
        if let Some(own) = &own {
            plugin.description = plugin.description.or_else(|| shown_text(own, "description"));
            // The plugin's own version is the one Claude Code goes by.
            plugin.version = shown_text(own, "version").or(plugin.version);
            if plugin.dependencies.is_empty() {
                plugin.dependencies = dependencies(own);
            }
            plugin.has_hooks |= own.get("hooks").is_some();
            plugin.has_mcp_servers |= own.get("mcpServers").is_some();
        }

        for (part, listed) in [(Part::Skills, entry.skills), (Part::Agents, entry.agents), (Part::Commands, entry.commands)] {
            let manifest = own.as_ref().and_then(|own| declared(own, part.key()));
            // Skills add to the default folder, unless the plugin is the whole
            // marketplace and the entry picks some. Agents and commands named in
            // plugin.json, or in the entry when there is none, replace it.
            let default_folder = match part {
                Part::Skills => !(is_root && listed.is_some()),
                _ => manifest.is_none() && (own.is_some() || listed.is_none()),
            };
            let mut names = Vec::new();
            if let Some(dir) = &dir
                && default_folder
            {
                names = self.names(env, root, &join(style, dir, &[part.key()]), part == Part::Skills).await;
            }
            for field in [manifest, listed].iter().flatten() {
                names.extend(self.declared_names(env, root, &plugin.name, dir.as_deref(), part, field).await);
            }
            names.sort();
            names.dedup();
            names.truncate(MAX_COMPONENTS);
            match part {
                Part::Skills => plugin.skills = names,
                Part::Agents => plugin.agents = names,
                Part::Commands => plugin.commands = names,
            }
        }
        plugin
    }

    /// What the marketplaces Claude Code has downloaded offer.
    pub async fn catalog(&self, query: &SettingsQuery) -> ApiResult<PluginCatalog> {
        let env = self.environments.ready(&query.environment).await?;
        let style = env.path_style;
        let plugins_dir = ClaudePaths::new(&env).plugins_dir();
        let mut catalog = PluginCatalog { plugins: Vec::new(), notes: Vec::new() };
        let record = join(style, &plugins_dir, &["known_marketplaces.json"]);
        let known = match self.read_record(&env, &record, "marketplaces", "add your marketplaces again").await {
            Ok(Some(known)) => known,
            Ok(None) => return Ok(catalog),
            Err(note) => {
                catalog.notes.push(note);
                return Ok(catalog);
            }
        };
        for (name, entry) in known.as_object().into_iter().flatten() {
            if !is_plugin_name(name) {
                continue;
            }
            // A marketplace added as a single file is recorded as that file.
            let location =
                text(entry, "installLocation").filter(|path| is_absolute(style, path)).unwrap_or_else(|| join(style, &plugins_dir, &["marketplaces", name]));
            let (root, file) = if location.ends_with(".json") {
                (cct_domain::pathutil::parent(style, &location).unwrap_or_else(|| location.clone()), location)
            } else {
                let file = join(style, &location, &[".claude-plugin", "marketplace.json"]);
                (location, file)
            };
            if self.is_elsewhere(&env, &root).await {
                catalog.notes.push(format!("\"{name}\" is on another computer, at {root}, so it was not checked."));
                continue;
            }
            // A marketplace on this computer has nothing to download again.
            let local = matches!(entry.get("source").and_then(|source| source.get("source")).and_then(Json::as_str), Some("directory" | "file"));
            let manifest: Result<Manifest, String> = match self.manifest(&env, &root, &file).await {
                Some(Ok(content)) => parse_marketplace(&content).map_err(|error| format!("{error}. The file is {file}")),
                Some(Err(error)) => Err(format!("{error}. The file is {file}")),
                None if local => {
                    let folder_is_there = self.exists(&env, &root).await;
                    let (what, path) = if folder_is_there { ("list file", &file) } else { ("folder", &root) };
                    catalog.notes.push(format!("The {what} of \"{name}\", {path}, is no longer there. Put it back, or remove the marketplace."));
                    continue;
                }
                None => Err("it has not been downloaded. Refresh the marketplace".to_owned()),
            };
            match manifest {
                Ok(manifest) => {
                    if manifest.skipped > 0 {
                        catalog.notes.push(format!("{} entries of \"{name}\" are not shown: their names are missing, repeated or unsafe.", manifest.skipped));
                    }
                    for plugin in manifest.plugins {
                        catalog.plugins.push(self.catalog_entry(&env, name, &root, plugin).await);
                    }
                }
                Err(error) => {
                    let advice = if local {
                        "Correct the file, or remove the marketplace"
                    } else {
                        "Refresh the marketplace to download it again. If that does not help, whoever publishes it has to correct it"
                    };
                    catalog.notes.push(format!("The list of \"{name}\" could not be read: {error}. {advice}."));
                }
            }
        }
        catalog.plugins.sort_by_key(|plugin| (plugin.name.to_lowercase(), plugin.marketplace.to_lowercase()));
        Ok(catalog)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn summarises_marketplace_sources() {
        assert_eq!(source_summary(Some(&json!({"source": "github", "repo": "owner/repo"}))), "github: owner/repo");
        assert_eq!(source_summary(Some(&json!({"source": "url", "url": "https://x.test/m.json"}))), "url: https://x.test/m.json");
        assert_eq!(source_summary(Some(&json!({"source": "settings"}))), "settings");
        assert_eq!(source_summary(None), "unknown source");
    }
}
