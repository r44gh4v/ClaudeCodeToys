//! Settings across scopes: every layer, and the effective values with
//! their origin.

use std::sync::Arc;

use cct_contracts::dto::{EnvironmentInfo, FileRef, Owner, SettingsLayerInfo, SettingsOverview, SettingsQuery};
use cct_contracts::error::ApiResult;
use cct_domain::jsondoc::parse_json;
use cct_domain::pathutil::file_name;
use cct_domain::redaction::{MASK, redact_text, secret_paths};
use cct_domain::scope::{ClaudePaths, ConfigScope, is_managed_dropin};
use cct_domain::settings::ScopeRules;
use cct_domain::settings::{SettingsLayer, resolve_settings};
use serde_json::Value as Json;

use crate::config::ConfigService;
use crate::environments::EnvironmentService;
use crate::ports::{EnvFs, ProjectRepo};
use crate::projects::registered_root;
use crate::registry::RegistryService;

pub struct SettingsService {
    environments: Arc<EnvironmentService>,
    config: Arc<ConfigService>,
    registry: Arc<RegistryService>,
    projects: Arc<dyn ProjectRepo>,
    fs: Arc<dyn EnvFs>,
}

impl SettingsService {
    pub fn new(
        environments: Arc<EnvironmentService>,
        config: Arc<ConfigService>,
        registry: Arc<RegistryService>,
        projects: Arc<dyn ProjectRepo>,
        fs: Arc<dyn EnvFs>,
    ) -> Self {
        Self { environments, config, registry, projects, fs }
    }

    pub async fn overview(&self, query: &SettingsQuery) -> ApiResult<SettingsOverview> {
        let env = self.environments.ready(&query.environment).await?;
        let project_root = match &query.project_root {
            Some(root) => Some(registered_root(&*self.projects, &env, root).await?),
            None => None,
        };
        let paths = ClaudePaths::new(&env);

        let mut files: Vec<(ConfigScope, String)> = Vec::new();
        for scope in [ConfigScope::User, ConfigScope::Project, ConfigScope::Local, ConfigScope::Managed] {
            if let Some(path) = paths.settings_file(scope, project_root.as_deref()) {
                files.push((scope, path));
            }
        }
        // Managed drop-in files are merged after the base file, alphabetically.
        let dropin_dir = paths.managed_dropin_dir();
        let mut dropins: Vec<String> = self
            .fs
            .list(&env, &dropin_dir)
            .await
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| !entry.is_dir && is_managed_dropin(&entry.name))
            .map(|entry| entry.name)
            .collect();
        dropins.sort();
        for name in dropins {
            files.push((ConfigScope::Managed, cct_domain::pathutil::join(env.path_style, &dropin_dir, &[&name])));
        }

        let mut layers = Vec::new();
        let mut resolvable = Vec::new();
        for (scope, path) in files {
            let file = FileRef { environment: env.id.clone(), path };
            let state = self.config.read(&file).await?;
            let value = if state.parse_problem.is_none() {
                parse_json(&state.text).map(|parsed| parsed.value).unwrap_or_default()
            } else {
                serde_json::Value::Object(serde_json::Map::new())
            };
            let is_object = value.is_object();
            if state.exists && state.parse_problem.is_none() && is_object {
                resolvable.push(SettingsLayer { scope, source: file_name(env.path_style, &state.file.path).to_owned(), value: value.clone() });
            }
            layers.push(SettingsLayerInfo {
                scope,
                owner: Owner::at(scope, state.writable),
                secret_keys: secret_paths(&value),
                file: state.file,
                exists: state.exists,
                revision: state.revision,
                value: if is_object { value } else { serde_json::Value::Object(serde_json::Map::new()) },
                parse_problem: state.parse_problem,
                lenient: state.lenient,
                writable: state.writable && scope.is_writable(),
                read_only_reason: state.read_only_reason,
            });
        }

        let rules = self.registry.scope_rules();
        let global_values = self.global_values(&env, &paths, &rules).await;
        let effective = resolve_settings(&resolvable, &rules);
        let effective_secret_keys = secret_paths(&effective.merged);
        Ok(SettingsOverview { environment: env.id.clone(), project_root, effective_secret_keys, effective, layers, global_values })
    }

    /// The settings Claude Code keeps in `~/.claude.json`. Only the named keys
    /// the references list are taken from it, masked like any other value.
    /// `null` means the file is there and could not be read, so that nothing
    /// is known about those settings.
    async fn global_values(&self, env: &EnvironmentInfo, paths: &ClaudePaths<'_>, rules: &ScopeRules) -> Json {
        let mut values = serde_json::Map::new();
        let bytes = match self.fs.read(env, &paths.global_config_file()).await {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Json::Object(values),
            Err(_) => return Json::Null,
        };
        let Ok(parsed) = parse_json(&String::from_utf8_lossy(&bytes)) else {
            return Json::Null;
        };
        let file = parsed.value;
        for key in &rules.global_config_keys {
            if let Some(value) = key.split('.').try_fold(&file, |value, part| value.get(part)) {
                // Judged under its own name, which is what tells a credential apart.
                let mut wrapped = serde_json::Map::new();
                wrapped.insert(key.clone(), value.clone());
                let wrapped = Json::Object(wrapped);
                let value = if secret_paths(&wrapped).is_empty() && redact_text(&value.to_string()) == *value.to_string() {
                    value.clone()
                } else {
                    Json::String(MASK.to_owned())
                };
                values.insert(key.clone(), value);
            }
        }
        Json::Object(values)
    }
}
