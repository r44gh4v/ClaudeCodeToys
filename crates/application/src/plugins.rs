//! Installed plugins and marketplaces.
//!
//! Claude Code owns its plugin state files, so they are only read here.
//! Installing, updating and removing go through `claude plugin ...`.
//! Turning a plugin on or off is a settings change (`enabledPlugins`) and
//! uses the normal change flow.

use std::sync::Arc;

use cct_contracts::dto::{ConfigScope, EnvironmentInfo, MarketplaceInfo, PluginEnablement, PluginInfo, PluginsOverview, SettingsQuery};
use cct_contracts::error::ApiResult;
use cct_domain::jsondoc::parse_json;
use cct_domain::pathutil::join;
use cct_domain::scope::ClaudePaths;
use serde_json::Value as Json;

use crate::environments::EnvironmentService;
use crate::ports::EnvFs;
use crate::settings::SettingsService;

pub struct PluginService {
    environments: Arc<EnvironmentService>,
    fs: Arc<dyn EnvFs>,
    settings: Arc<SettingsService>,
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
        Some(detail) => format!("{kind}: {detail}"),
        None => kind.to_owned(),
    }
}

impl PluginService {
    pub fn new(environments: Arc<EnvironmentService>, fs: Arc<dyn EnvFs>, settings: Arc<SettingsService>) -> Self {
        Self { environments, fs, settings }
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

        for (id, records) in installed.get("plugins").and_then(Json::as_object).into_iter().flatten() {
            // One record per install scope; the first is shown.
            let Some(record) = records.as_array().and_then(|list| list.first()) else {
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
                install_scope: text(record, "scope").unwrap_or_else(|| "user".to_owned()),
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
            if value.as_bool() == Some(true) && !overview.plugins.iter().any(|plugin| plugin.id == *id) {
                overview.missing.push(id.clone());
            }
        }
        if overview.plugins.iter().any(|plugin| plugin.enablement.iter().any(|e| e.scope == ConfigScope::Managed)) {
            overview.notes.push("Some plugins are turned on or off by your organisation and cannot be changed here.".to_owned());
        }
        Ok(overview)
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
