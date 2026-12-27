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
use cct_domain::jsondoc::parse_json;
use cct_domain::pathutil::{is_absolute, is_within, join, same_path};
use cct_domain::plugins::{MAX_MANIFEST_BYTES, Manifest, ManifestPlugin, dependencies, is_plugin_name, parse_marketplace};
use cct_domain::redaction::redact_text;
use cct_domain::scope::ClaudePaths;
use serde_json::Value as Json;

use crate::environments::EnvironmentService;
use crate::ports::{EnvFs, ProjectRepo};
use crate::settings::SettingsService;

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

    async fn read_json(&self, env: &EnvironmentInfo, path: &str) -> Option<Result<Json, String>> {
        let bytes = self.fs.read(env, path).await.ok()??;
        Some(parse_json(&String::from_utf8_lossy(&bytes)).map(|parsed| parsed.value).map_err(|e| e.to_string()))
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

    async fn exists(&self, env: &EnvironmentInfo, path: &str) -> bool {
        self.fs.stat(env, path).await.map(|stat| stat.exists).unwrap_or(false)
    }

    pub async fn overview(&self, query: &SettingsQuery) -> ApiResult<PluginsOverview> {
        let env = self.environments.ready(&query.environment).await?;
        let style = env.path_style;
        let plugins_dir = ClaudePaths::new(&env).plugins_dir();
        let settings = self.settings.overview(query).await?;
        let mut overview = PluginsOverview { plugins: Vec::new(), marketplaces: Vec::new(), missing: Vec::new(), notes: Vec::new() };

        let installed = match self.read_json(&env, &join(style, &plugins_dir, &["installed_plugins.json"])).await {
            Some(Ok(value)) => value,
            Some(Err(error)) => {
                overview.notes.push(format!("Claude Code's list of installed plugins could not be read: {error}"));
                Json::Null
            }
            None => Json::Null,
        };

        let known_projects = self.projects.list(Some(&env.id)).await?;
        for (id, records) in installed.get("plugins").and_then(Json::as_object).into_iter().flatten() {
            // One record for each level and folder it is installed for.
            let mut records: Vec<(&Json, PluginInstall)> = records
                .as_array()
                .into_iter()
                .flatten()
                .map(|record| {
                    let scope = scope_of(record);
                    let project_path = text(record, "projectPath");
                    let folder_is = |other: &str| project_path.as_deref().is_some_and(|path| same_path(style, path, other));
                    let install = PluginInstall {
                        scope,
                        project_root: known_projects.iter().find(|known| folder_is(&known.path)).map(|known| known.path.clone()),
                        applies: matches!(scope, ConfigScope::User | ConfigScope::Managed) || query.project_root.as_deref().is_some_and(folder_is),
                        automatic: record.get("auto").and_then(Json::as_bool).unwrap_or(false),
                        version: text(record, "version"),
                        project_path,
                    };
                    (record, install)
                })
                .collect();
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
            let manifest =
                if present { self.read_json(&env, &join(style, &install_path, &[".claude-plugin", "plugin.json"])).await.and_then(Result::ok) } else { None };

            let enablement: Vec<PluginEnablement> = settings
                .layers
                .iter()
                .filter_map(|layer| layer.value.get("enabledPlugins")?.get(id)?.as_bool().map(|enabled| PluginEnablement { scope: layer.scope, enabled }))
                .collect();
            let enabled = settings.effective.merged.get("enabledPlugins").and_then(|map| map.get(id)).and_then(Json::as_bool);

            overview.plugins.push(PluginInfo {
                id: id.clone(),
                name: name.to_owned(),
                marketplace: marketplace.to_owned(),
                version: text(record, "version").or_else(|| manifest.as_ref().and_then(|m| text(m, "version"))),
                description: manifest.as_ref().and_then(|m| text(m, "description")),
                installs: records.into_iter().map(|(_, install)| install).collect(),
                last_updated: text(record, "lastUpdated").or_else(|| text(record, "installedAt")),
                present,
                enabled,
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

        if let Some(Ok(known)) = self.read_json(&env, &join(style, &plugins_dir, &["known_marketplaces.json"])).await {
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

        // Turned on in settings but not installed: Claude Code skips these.
        for (id, value) in settings.effective.merged.get("enabledPlugins").and_then(Json::as_object).into_iter().flatten() {
            let installed_here = overview.plugins.iter().any(|plugin| plugin.id == *id && plugin.installs.iter().any(|install| install.applies));
            if value.as_bool() == Some(true) && !installed_here {
                let scope = settings
                    .layers
                    .iter()
                    .filter(|layer| layer.value.get("enabledPlugins").and_then(|map| map.get(id)).and_then(Json::as_bool) == Some(true))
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
            .take(100)
            .collect();
        names.sort();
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
            skills: entry.skills,
            agents: Vec::new(),
            commands: Vec::new(),
            has_hooks: entry.has_hooks,
            has_mcp_servers: entry.has_mcp_servers,
        };
        let Some(parts) = entry.folder else { return plugin };
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        let dir = join(style, root, &parts);
        if !self.exists(env, &dir).await || !self.stays_inside(env, root, &dir).await {
            return plugin;
        }
        plugin.downloaded = true;
        if plugin.skills.is_empty() {
            plugin.skills = self.names(env, root, &join(style, &dir, &["skills"]), true).await;
        }
        plugin.agents = self.names(env, root, &join(style, &dir, &["agents"]), false).await;
        plugin.commands = self.names(env, root, &join(style, &dir, &["commands"]), false).await;
        plugin.has_hooks |= self.exists(env, &join(style, &dir, &["hooks", "hooks.json"])).await;
        plugin.has_mcp_servers |= self.exists(env, &join(style, &dir, &[".mcp.json"])).await;
        if let Some(Ok(text_)) = self.manifest(env, root, &join(style, &dir, &[".claude-plugin", "plugin.json"])).await
            && let Ok(own) = serde_json::from_str::<Json>(&text_)
        {
            plugin.description = plugin.description.or_else(|| text(&own, "description"));
            plugin.version = plugin.version.or_else(|| text(&own, "version"));
            if plugin.dependencies.is_empty() {
                plugin.dependencies = dependencies(&own);
            }
            plugin.has_hooks |= own.get("hooks").is_some();
            plugin.has_mcp_servers |= own.get("mcpServers").is_some();
        }
        plugin
    }

    /// What the marketplaces Claude Code has downloaded offer.
    pub async fn catalog(&self, query: &SettingsQuery) -> ApiResult<PluginCatalog> {
        let env = self.environments.ready(&query.environment).await?;
        let style = env.path_style;
        let plugins_dir = ClaudePaths::new(&env).plugins_dir();
        let mut catalog = PluginCatalog { plugins: Vec::new(), notes: Vec::new() };
        let Some(Ok(known)) = self.read_json(&env, &join(style, &plugins_dir, &["known_marketplaces.json"])).await else {
            return Ok(catalog);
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
            let manifest: Result<Manifest, String> = match self.manifest(&env, &root, &file).await {
                Some(Ok(content)) => parse_marketplace(&content),
                Some(Err(error)) => Err(error),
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
                Err(error) => catalog.notes.push(format!("The list of \"{name}\" could not be read: {error}.")),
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
