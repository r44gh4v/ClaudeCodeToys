//! Resolving the effective settings from the scope layers.
//!
//! Claude Code reads several settings files and combines them: objects are
//! merged key by key, lists are concatenated and de-duplicated, and for
//! everything else the highest-precedence file that sets a key wins. This
//! module reproduces that combination and records, for every key, which
//! scope contributed what. That provenance is what the settings editor shows.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::Json;
use crate::jsondoc::{JsonPath, PathSeg, display_path, get_path};
use crate::scope::ConfigScope;

/// One settings file's content.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsLayer {
    pub scope: ConfigScope,
    /// The file the layer came from, for display.
    pub source: String,
    pub value: Json,
}

/// Which scopes honour which keys. Built from the capability registry.
#[derive(Clone, Debug, Default)]
pub struct ScopeRules {
    /// Dotted key -> scopes that honour it. Keys not listed are unrestricted.
    pub allowed: HashMap<String, Vec<ConfigScope>>,
    /// Keys that belong in `~/.claude.json` and are ignored in settings files.
    pub global_config_keys: HashSet<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum MergeKind {
    /// The highest-precedence scope that sets the key wins.
    Override,
    /// Lists from every scope are concatenated and de-duplicated.
    Concat,
    /// An object whose keys are resolved individually.
    Deep,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Contribution {
    pub scope: ConfigScope,
    pub source: String,
    pub value: Json,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct IgnoredValue {
    pub scope: ConfigScope,
    pub source: String,
    /// Plain-language reason Claude Code does not honour the value there.
    pub reason: String,
}

/// How one key resolves across the scopes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    pub path: JsonPath,
    /// Dotted form of `path`, for lookups and display.
    pub key: String,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub effective: Option<Json>,
    pub merge: MergeKind,
    /// For `Override`: the scope whose value is in effect.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub winner: Option<ConfigScope>,
    /// Every scope that sets the key, lowest precedence first.
    pub contributions: Vec<Contribution>,
    /// Values present in a file but not honoured from it.
    pub ignored: Vec<IgnoredValue>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EffectiveSettings {
    /// The combined settings as Claude Code would see them.
    pub merged: Json,
    /// One entry per key at every depth, sorted by key.
    pub resolutions: Vec<Resolution>,
}

/// Keys whose list value is taken whole from the highest scope instead of
/// being concatenated.
const NO_CONCAT: &[&str] = &["fallbackModel", "availableModels"];

/// `permissions.defaultMode` values that only take effect from user or
/// managed settings.
pub(crate) const USER_ONLY_MODES: &[&str] = &["auto", "bypassPermissions"];

pub fn resolve_settings(layers: &[SettingsLayer], rules: &ScopeRules) -> EffectiveSettings {
    let mut ordered: Vec<&SettingsLayer> = layers.iter().collect();
    ordered.sort_by_key(|layer| layer.scope); // stable: keeps managed drop-in order

    // Step 1: drop values Claude Code ignores from a given scope.
    let mut ignored: Vec<(JsonPath, IgnoredValue)> = Vec::new();
    let honoured: Vec<(ConfigScope, &str, Json)> = ordered
        .iter()
        .map(|layer| {
            let mut value = layer.value.clone();
            for (path, reason) in ignored_paths(layer, rules) {
                remove_at(&mut value, &path);
                ignored.push((path, IgnoredValue { scope: layer.scope, source: layer.source.clone(), reason }));
            }
            (layer.scope, layer.source.as_str(), value)
        })
        .collect();

    // Step 2: combine.
    let mut merged = Json::Object(serde_json::Map::new());
    for (_, _, value) in &honoured {
        merge_into(&mut merged, value, &mut Vec::new());
    }

    // Step 3: provenance for every path that appears anywhere.
    let mut paths: BTreeSet<Vec<PathKey>> = BTreeSet::new();
    for (_, _, value) in &honoured {
        collect_paths(value, &mut Vec::new(), &mut paths);
    }
    for (path, _) in &ignored {
        paths.insert(path.iter().map(PathKey::from).collect());
    }

    let resolutions = paths
        .into_iter()
        .map(|keys| {
            let path: JsonPath = keys.iter().map(PathKey::to_seg).collect();
            let contributions: Vec<Contribution> = honoured
                .iter()
                .filter_map(|(scope, source, value)| {
                    get_path(value, &path).map(|found| Contribution { scope: *scope, source: (*source).to_owned(), value: found.clone() })
                })
                .collect();
            let effective = get_path(&merged, &path).cloned();
            let merge = match &effective {
                Some(Json::Object(_)) => MergeKind::Deep,
                Some(Json::Array(_)) if concatenates(&path) => MergeKind::Concat,
                _ => MergeKind::Override,
            };
            let winner = (merge == MergeKind::Override).then(|| contributions.last().map(|c| c.scope)).flatten();
            Resolution {
                key: display_path(&path),
                effective,
                merge,
                winner,
                contributions,
                ignored: ignored.iter().filter(|(p, _)| *p == path).map(|(_, note)| note.clone()).collect(),
                path,
            }
        })
        .collect();

    EffectiveSettings { merged, resolutions }
}

/// Orderable stand-in for a path segment.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PathKey(String);

impl PathKey {
    fn to_seg(&self) -> PathSeg {
        PathSeg::Key(self.0.clone())
    }
}

impl From<&PathSeg> for PathKey {
    fn from(seg: &PathSeg) -> Self {
        match seg {
            PathSeg::Key(key) => PathKey(key.clone()),
            PathSeg::Index(index) => PathKey(index.to_string()),
        }
    }
}

fn concatenates(path: &[PathSeg]) -> bool {
    !matches!(path, [PathSeg::Key(key)] if NO_CONCAT.contains(&key.as_str()))
}

fn collect_paths(value: &Json, prefix: &mut Vec<PathKey>, out: &mut BTreeSet<Vec<PathKey>>) {
    if let Json::Object(map) = value {
        for (key, child) in map {
            prefix.push(PathKey(key.clone()));
            out.insert(prefix.clone());
            collect_paths(child, prefix, out);
            prefix.pop();
        }
    }
}

fn merge_into(target: &mut Json, incoming: &Json, path: &mut Vec<PathSeg>) {
    match (target, incoming) {
        (Json::Object(target_map), Json::Object(incoming_map)) => {
            for (key, value) in incoming_map {
                path.push(PathSeg::Key(key.clone()));
                match target_map.get_mut(key) {
                    Some(existing) => merge_into(existing, value, path),
                    None => {
                        target_map.insert(key.clone(), value.clone());
                    }
                }
                path.pop();
            }
        }
        (Json::Array(target_items), Json::Array(incoming_items)) if concatenates(path) => {
            for item in incoming_items {
                if !target_items.contains(item) {
                    target_items.push(item.clone());
                }
            }
        }
        (slot, value) => *slot = value.clone(),
    }
}

fn remove_at(value: &mut Json, path: &[PathSeg]) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut current = value;
    for seg in parents {
        let PathSeg::Key(key) = seg else { return };
        match current.as_object_mut().and_then(|map| map.get_mut(key)) {
            Some(next) => current = next,
            None => return,
        }
    }
    if let (Some(map), PathSeg::Key(key)) = (current.as_object_mut(), last) {
        map.shift_remove(key);
    }
}

/// Paths in a layer that Claude Code does not honour from that scope.
fn ignored_paths(layer: &SettingsLayer, rules: &ScopeRules) -> Vec<(JsonPath, String)> {
    let mut found = Vec::new();
    if matches!(layer.scope, ConfigScope::Project | ConfigScope::Local) {
        let path: JsonPath = vec!["permissions".into(), "defaultMode".into()];
        if let Some(mode) = get_path(&layer.value, &path).and_then(Json::as_str)
            && USER_ONLY_MODES.contains(&mode)
        {
            let words = if mode == "auto" { "Auto mode" } else { "Skip all questions" };
            found.push((path, format!("Only your own settings or your organisation can turn on \"{words}\".")));
        }
    }
    for (key, allowed) in &rules.allowed {
        if allowed.contains(&layer.scope) {
            continue;
        }
        let path = crate::jsondoc::dotted_path(key);
        if get_path(&layer.value, &path).is_some() && !found.iter().any(|(p, _)| *p == path) {
            let names: Vec<&str> = allowed.iter().map(|scope| whose(*scope)).collect();
            found.push((path, format!("Only {} can set this.", join_names(&names))));
        }
    }
    for key in &rules.global_config_keys {
        let path = crate::jsondoc::dotted_path(key);
        if get_path(&layer.value, &path).is_some() {
            found.push((path, "It belongs in ~/.claude.json. In a settings file it is ignored.".to_owned()));
        }
    }
    found
}

/// Who a level belongs to, in the words the interface uses for it.
fn whose(scope: ConfigScope) -> &'static str {
    match scope {
        ConfigScope::User => "your own settings",
        ConfigScope::Project => "a project's shared settings",
        ConfigScope::Local => "your own settings for a project",
        ConfigScope::Managed => "your organisation",
    }
}

fn join_names(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first, second] => format!("{first} or {second}"),
        [rest @ .., last] => format!("{}, or {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn layer(scope: ConfigScope, value: Json) -> SettingsLayer {
        SettingsLayer { scope, source: format!("{} settings", scope.label().to_lowercase()), value }
    }

    fn resolution<'a>(effective: &'a EffectiveSettings, key: &str) -> &'a Resolution {
        effective.resolutions.iter().find(|r| r.key == key).unwrap_or_else(|| panic!("no resolution for {key}"))
    }

    #[test]
    fn scalars_override_by_precedence() {
        let effective = resolve_settings(
            &[
                layer(ConfigScope::Local, json!({"model": "haiku"})),
                layer(ConfigScope::User, json!({"model": "opus", "verbose": true})),
                layer(ConfigScope::Project, json!({"model": "sonnet"})),
            ],
            &ScopeRules::default(),
        );
        assert_eq!(effective.merged, json!({"model": "haiku", "verbose": true}));
        let model = resolution(&effective, "model");
        assert_eq!(model.winner, Some(ConfigScope::Local));
        assert_eq!(model.merge, MergeKind::Override);
        assert_eq!(model.contributions.iter().map(|c| c.scope).collect::<Vec<_>>(), vec![ConfigScope::User, ConfigScope::Project, ConfigScope::Local]);
        assert_eq!(resolution(&effective, "verbose").winner, Some(ConfigScope::User));
    }

    #[test]
    fn managed_always_wins() {
        let effective = resolve_settings(
            &[layer(ConfigScope::Managed, json!({"model": "sonnet"})), layer(ConfigScope::Local, json!({"model": "opus"}))],
            &ScopeRules::default(),
        );
        assert_eq!(effective.merged["model"], json!("sonnet"));
        assert_eq!(resolution(&effective, "model").winner, Some(ConfigScope::Managed));
    }

    #[test]
    fn lists_concatenate_and_objects_merge_deeply() {
        let effective = resolve_settings(
            &[
                layer(ConfigScope::User, json!({"permissions": {"allow": ["Read", "Bash(ls *)"], "defaultMode": "plan"}, "env": {"A": "1", "B": "user"}})),
                layer(ConfigScope::Project, json!({"permissions": {"allow": ["Bash(ls *)", "Edit"], "deny": ["Read(./.env)"]}, "env": {"B": "project"}})),
            ],
            &ScopeRules::default(),
        );
        assert_eq!(effective.merged["permissions"]["allow"], json!(["Read", "Bash(ls *)", "Edit"]));
        assert_eq!(effective.merged["permissions"]["deny"], json!(["Read(./.env)"]));
        assert_eq!(effective.merged["permissions"]["defaultMode"], json!("plan"));
        assert_eq!(effective.merged["env"], json!({"A": "1", "B": "project"}));

        let allow = resolution(&effective, "permissions.allow");
        assert_eq!(allow.merge, MergeKind::Concat);
        assert_eq!(allow.winner, None);
        assert_eq!(allow.contributions.len(), 2);
        assert_eq!(resolution(&effective, "permissions").merge, MergeKind::Deep);
        assert_eq!(resolution(&effective, "env.B").winner, Some(ConfigScope::Project));
    }

    #[test]
    fn risky_default_modes_are_ignored_from_project_files() {
        let effective = resolve_settings(
            &[
                layer(ConfigScope::User, json!({"permissions": {"defaultMode": "acceptEdits"}})),
                layer(ConfigScope::Project, json!({"permissions": {"defaultMode": "bypassPermissions"}})),
            ],
            &ScopeRules::default(),
        );
        assert_eq!(effective.merged["permissions"]["defaultMode"], json!("acceptEdits"));
        let mode = resolution(&effective, "permissions.defaultMode");
        assert_eq!(mode.winner, Some(ConfigScope::User));
        assert_eq!(mode.ignored.len(), 1);
        assert_eq!(mode.ignored[0].scope, ConfigScope::Project);
        assert!(mode.ignored[0].reason.contains("\"Skip all questions\""));

        // The same value from user settings is honoured.
        let effective = resolve_settings(&[layer(ConfigScope::User, json!({"permissions": {"defaultMode": "auto"}}))], &ScopeRules::default());
        assert_eq!(effective.merged["permissions"]["defaultMode"], json!("auto"));
    }

    #[test]
    fn scope_restrictions_from_the_registry_apply() {
        let mut rules = ScopeRules::default();
        rules.allowed.insert("modelPicker".into(), vec![ConfigScope::User, ConfigScope::Managed]);
        rules.global_config_keys.insert("autoConnectIde".into());
        let effective =
            resolve_settings(&[layer(ConfigScope::Project, json!({"modelPicker": {"options": []}, "autoConnectIde": true, "model": "opus"}))], &rules);
        assert_eq!(effective.merged, json!({"model": "opus"}));
        let picker = resolution(&effective, "modelPicker");
        assert!(picker.effective.is_none());
        assert_eq!(picker.ignored[0].reason, "Only your own settings or your organisation can set this.");
        assert!(resolution(&effective, "autoConnectIde").ignored[0].reason.contains("~/.claude.json"));
    }

    #[test]
    fn fallback_model_is_not_concatenated() {
        let effective = resolve_settings(
            &[layer(ConfigScope::User, json!({"fallbackModel": ["sonnet"]})), layer(ConfigScope::Local, json!({"fallbackModel": ["haiku"]}))],
            &ScopeRules::default(),
        );
        assert_eq!(effective.merged["fallbackModel"], json!(["haiku"]));
        assert_eq!(resolution(&effective, "fallbackModel").merge, MergeKind::Override);
    }

    #[test]
    fn unknown_keys_flow_through() {
        let effective = resolve_settings(&[layer(ConfigScope::User, json!({"someFutureKey": {"deep": [1, 2]}}))], &ScopeRules::default());
        assert_eq!(effective.merged["someFutureKey"]["deep"], json!([1, 2]));
        assert!(effective.resolutions.iter().any(|r| r.key == "someFutureKey.deep"));
    }

    #[test]
    fn empty_input_is_empty_output() {
        let effective = resolve_settings(&[], &ScopeRules::default());
        assert_eq!(effective.merged, json!({}));
        assert!(effective.resolutions.is_empty());
    }
}
