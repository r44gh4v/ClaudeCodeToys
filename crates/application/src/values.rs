//! Setting values checked against the registry before a save.
//!
//! The settings form, the JSON view and every other feature that writes a
//! settings file go through the same preview, so the check lives there. It
//! uses the settings the app ships knowledge of (the schema and the facts
//! from the reference pages), which needs no installed Claude Code. A key no
//! source knows is left alone, and so is a value the change does not touch:
//! an old mistake elsewhere in the file does not block an unrelated save.

use std::collections::BTreeMap;

use cct_contracts::dto::{ChangeWarning, Severity};
use cct_domain::registry::convert::entries_from_schema;
use cct_domain::registry::{CapabilityKind, DocumentedCapabilities, ValueProblem, ValueSpec, ValueType, check_value, merge_entries};
use cct_domain::schema::SchemaCatalog;
use serde_json::Value as Json;

/// Objects that Claude Code rejects a settings file over when a member is
/// missing, and a form saves one member at a time. The published schema says
/// this differently in places, so the list is what the program itself was seen
/// to reject; `apps/desktop/tests/claude-code` tries every such field again.
const NEEDED_TOGETHER: &[(&str, &[&str])] =
    &[("fileSuggestion", &["type", "command"]), ("sandbox.ripgrep", &["command"]), ("spinnerVerbs", &["mode", "verbs"]), ("statusLine", &["type", "command"])];

/// What a change to a settings file does wrong, by the registry's rules.
#[derive(Debug, Default, PartialEq)]
pub struct ValueFindings {
    /// Sentences that refuse the save.
    pub problems: Vec<String>,
    /// Shown in the review; the save may go ahead.
    pub warnings: Vec<ChangeWarning>,
}

/// The value shape of every setting the app knows, by dotted name.
#[derive(Debug, Default)]
pub struct SettingValues {
    specs: BTreeMap<String, ValueSpec>,
    /// Maps whose entries the schema lets take more than one shape, such as
    /// a plugin turned on with `true` or with a list of versions.
    forms: BTreeMap<String, Vec<ValueSpec>>,
}

impl SettingValues {
    pub fn from_sources(schema: &SchemaCatalog, documented: &DocumentedCapabilities) -> Self {
        let entries = merge_entries(vec![entries_from_schema(schema, &documented.fetched_at), documented.entries.clone()]);
        let specs = entries
            .into_iter()
            // Only shapes the sources state clearly; `~/.claude.json` keys are not settings-file keys.
            .filter(|entry| entry.kind == CapabilityKind::Setting && entry.understood && !entry.global_config)
            .filter_map(|entry| entry.value.map(|spec| (entry.name, spec)))
            .collect();
        let forms = schema
            .properties
            .iter()
            .filter(|property| !property.entry_forms.is_empty())
            .map(|property| (property.key.clone(), property.entry_forms.iter().cloned().map(ValueSpec::of).collect()))
            .collect();
        Self { specs, forms }
    }

    /// Checks the values that differ between two versions of a settings file.
    pub fn check_change(&self, before: &Json, after: &Json) -> ValueFindings {
        let mut findings = ValueFindings::default();
        for (name, problem) in self.problems(before, after) {
            let message = self.describe(name, &problem);
            if problem.blocks() {
                findings.problems.push(message);
            } else {
                findings.warnings.push(ChangeWarning { severity: Severity::Warning, code: format!("settings.{}", problem.code()), message });
            }
        }
        findings.problems.extend(incomplete_objects(before, after));
        findings
    }

    /// What is wrong with the values that differ between two versions, each
    /// with the name of its setting.
    pub fn problems(&self, before: &Json, after: &Json) -> Vec<(&str, ValueProblem)> {
        let mut problems = Vec::new();
        for (name, spec) in &self.specs {
            let Some(value) = value_at(after, name) else { continue };
            let Some(mut touched) = touched_part(&spec.value_type, value_at(before, name), value) else { continue };
            // An entry that has one of the other shapes the schema allows is
            // not measured against the one the reference describes.
            if let (Some(forms), Json::Object(entries)) = (self.forms.get(name), &mut touched) {
                entries.retain(|_, entry| !forms.iter().any(|form| check_value(form, entry).iter().all(|problem| !problem.blocks())));
            }
            problems.extend(check_value(spec, &touched).into_iter().map(|problem| (name.as_str(), problem)));
        }
        problems
    }

    /// One of those problems in plain words. A choice of shapes is named
    /// whole, not only the one the reference describes.
    pub fn describe(&self, name: &str, problem: &ValueProblem) -> String {
        match self.forms.get(name).and_then(|forms| choice_of(forms)) {
            Some(choice) if problem.blocks() => format!("Each value in {name} must be {choice}."),
            _ => problem.describe(name),
        }
    }

    #[cfg(test)]
    fn spec(&self, name: &str) -> Option<&ValueSpec> {
        self.specs.get(name)
    }
}

/// The shapes of an entry in plain words, or `None` when one of them has no
/// words here.
fn choice_of(forms: &[ValueSpec]) -> Option<String> {
    let described = forms.iter().map(|form| match &form.value_type {
        ValueType::Boolean => Some("true or false"),
        ValueType::String => Some("text"),
        ValueType::List { item } if **item == ValueType::String => Some("a list of text"),
        _ => None,
    });
    described.collect::<Option<Vec<_>>>().map(|words| words.join(", or "))
}

/// The part of `after` that a change touched, or `None` when it left the value
/// as it was. A list or a map is taken entry by entry: adding one rule to a
/// list must not bring an older bad entry of the same list into the check.
fn touched_part(value_type: &ValueType, before: Option<&Json>, after: &Json) -> Option<Json> {
    if before == Some(after) {
        return None;
    }
    match (value_type, before, after) {
        (ValueType::List { .. }, Some(Json::Array(old)), Json::Array(new)) => {
            let added: Vec<Json> = new.iter().filter(|entry| !old.contains(entry)).cloned().collect();
            (!added.is_empty()).then_some(Json::Array(added))
        }
        (ValueType::Map { .. }, Some(Json::Object(old)), Json::Object(new)) => {
            let changed: serde_json::Map<String, Json> =
                new.iter().filter(|(key, entry)| old.get(*key) != Some(*entry)).map(|(key, entry)| (key.clone(), entry.clone())).collect();
            (!changed.is_empty()).then_some(Json::Object(changed))
        }
        _ => Some(after.clone()),
    }
}

/// The objects a change leaves without something they need. A member that was
/// already missing is left alone, like any other old mistake in the file.
fn incomplete_objects(before: &Json, after: &Json) -> impl Iterator<Item = String> {
    NEEDED_TOGETHER.iter().filter_map(|(name, members)| {
        let object = value_at(after, name)?.as_object()?;
        let old = value_at(before, name).and_then(Json::as_object);
        let missing: Vec<&str> =
            members.iter().copied().filter(|member| !object.contains_key(*member) && old.is_none_or(|old| old.contains_key(*member))).collect();
        (!missing.is_empty()).then(|| {
            format!(
                "{name} also needs {}, or Claude Code rejects the settings file. Set {name} as a whole, so that everything is saved together.",
                missing.join(" and ")
            )
        })
    })
}

/// The value at a dotted settings name such as `permissions.defaultMode`.
fn value_at<'a>(root: &'a Json, name: &str) -> Option<&'a Json> {
    name.split('.').try_fold(root, |value, part| value.as_object()?.get(part))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn values() -> SettingValues {
        crate::knowledge::ReferenceData::bundled().values
    }

    #[test]
    fn a_changed_value_of_the_wrong_shape_is_refused_and_an_unknown_key_is_not() {
        let values = values();
        assert!(matches!(values.spec("cleanupPeriodDays").map(|spec| &spec.value_type), Some(ValueType::Integer | ValueType::Number)));

        let before = json!({ "cleanupPeriodDays": "soon", "model": "opus" });
        let after = json!({
            "cleanupPeriodDays": "soon",
            "model": "sonnet",
            "includeCoAuthoredBy": "yes",
            "permissions": { "allow": ["Read", 3], "defaultMode": "turbo" },
            "env": { "DEBUG": 1 },
            "aKeyNobodyKnows": { "any": "thing" }
        });
        let findings = values.check_change(&before, &after);
        assert_eq!(
            findings.problems,
            vec!["Each value in env must be text.", "includeCoAuthoredBy must be true or false.", "Each entry of permissions.allow must be text."],
            "the untouched bad value and the unknown key are not reported"
        );
        assert_eq!(findings.warnings.len(), 1);
        assert_eq!(findings.warnings[0].code, "settings.value.unlisted");
        assert!(findings.warnings[0].message.contains("permissions.defaultMode"));
    }

    #[test]
    fn an_old_bad_entry_of_a_list_or_map_does_not_block_a_good_new_one() {
        let values = values();
        let before = json!({ "permissions": { "allow": ["Read", 7] }, "env": { "MAX_THINKING_TOKENS": 31999 } });
        let after = json!({ "permissions": { "allow": ["Read", 7, "Bash(ls)"] }, "env": { "MAX_THINKING_TOKENS": 31999, "DEBUG": "1" } });
        assert_eq!(values.check_change(&before, &after), ValueFindings::default());

        // A new bad entry is still refused, and so is an old one that is changed.
        let worse = json!({ "permissions": { "allow": ["Read", 7, 8] }, "env": { "MAX_THINKING_TOKENS": 5 } });
        assert_eq!(values.check_change(&before, &worse).problems, vec!["Each value in env must be text.", "Each entry of permissions.allow must be text."]);
    }

    #[test]
    fn an_entry_may_take_any_shape_the_schema_allows() {
        let listed = json!({ "enabledPlugins": { "a@m": ["^1.2.0"], "b@m": false, "c@m": [] } });
        assert_eq!(values().check_change(&json!({}), &listed), ValueFindings::default());

        for wrong in [json!([1]), json!("yes")] {
            let problems = values().check_change(&json!({}), &json!({ "enabledPlugins": { "a@m": wrong } })).problems;
            assert_eq!(problems, ["Each value in enabledPlugins must be a list of text, or true or false."]);
        }
    }

    #[test]
    fn an_object_is_refused_without_what_claude_code_needs_in_it() {
        let values = values();
        let refused = |before: serde_json::Value, after: serde_json::Value| values.check_change(&before, &after).problems;
        let none = json!({});

        // One field of an object, as the settings form saves it.
        for (after, needs) in [
            (json!({ "statusLine": { "command": "line" } }), "statusLine also needs type,"),
            (json!({ "statusLine": { "padding": 1 } }), "statusLine also needs type and command,"),
            (json!({ "fileSuggestion": { "type": "command" } }), "fileSuggestion also needs command,"),
            (json!({ "spinnerVerbs": { "mode": "append" } }), "spinnerVerbs also needs verbs,"),
            (json!({ "spinnerVerbs": { "verbs": ["Testing"] } }), "spinnerVerbs also needs mode,"),
            (json!({ "sandbox": { "ripgrep": { "args": [] } } }), "sandbox.ripgrep also needs command,"),
        ] {
            let problems = refused(none.clone(), after.clone());
            assert!(problems.len() == 1 && problems[0].starts_with(needs), "{after}: {problems:?}");
        }

        // All of it together is fine, and so is taking the whole object away.
        let complete = json!({ "statusLine": { "type": "command", "command": "line" }, "spinnerVerbs": { "mode": "replace", "verbs": ["Testing"] } });
        assert_eq!(refused(none.clone(), complete.clone()), Vec::<String>::new());
        assert_eq!(refused(complete.clone(), none), Vec::<String>::new());
        // A change may not take away what is needed.
        let without = json!({ "statusLine": { "type": "command" }, "spinnerVerbs": { "mode": "replace", "verbs": ["Testing"] } });
        assert!(refused(complete, without)[0].starts_with("statusLine also needs command,"));
        // What was already missing does not block another change to the file or the object.
        let old = json!({ "statusLine": { "command": "line" } });
        assert_eq!(refused(old.clone(), json!({ "statusLine": { "command": "other" }, "model": "opus" })), Vec::<String>::new());
    }

    #[test]
    fn limits_from_the_registry_apply() {
        let values = values();
        let spec = values.spec("cleanupPeriodDays").expect("known setting");
        let min = spec.minimum.expect("a lower limit is known");
        let findings = values.check_change(&json!({}), &json!({ "cleanupPeriodDays": min - 1.0 }));
        assert_eq!(findings.problems, vec![format!("cleanupPeriodDays must be at least {min}.")]);
        assert!(values.check_change(&json!({}), &json!({ "cleanupPeriodDays": min + 1.0 })).problems.is_empty());
    }

    #[test]
    fn every_documented_default_passes_its_own_check() {
        // A shape read wrongly from a source would refuse good values. A
        // default that fails its own spec is the cheapest sign of that.
        let values = values();
        let mut wrong = Vec::new();
        for (name, spec) in &values.specs {
            if let Some(default) = &spec.default
                && check_value(spec, default).iter().any(|problem| problem.blocks())
            {
                wrong.push(format!("{name} = {default}"));
            }
        }
        assert!(wrong.is_empty(), "defaults that fail their own spec: {wrong:?}");
    }

    #[test]
    fn a_typical_settings_file_passes() {
        let typical = json!({
            "$schema": "https://json.schemastore.org/claude-code-settings.json",
            "model": "opus",
            "effortLevel": "high",
            "cleanupPeriodDays": 30,
            "permissions": { "allow": ["Bash(npm run *)"], "deny": ["Read(./.env)"], "ask": ["Bash(git push *)"], "defaultMode": "acceptEdits" },
            "env": { "NODE_ENV": "development" },
            "hooks": { "PostToolUse": [{ "matcher": "Edit|Write", "hooks": [{ "type": "command", "command": "prettier --write .", "timeout": 30 }] }] },
            "enabledPlugins": { "formatter@claude-plugins-official": true },
            "enableAllProjectMcpServers": false,
            "sandbox": { "enabled": true }
        });
        let findings = values().check_change(&json!({}), &typical);
        assert_eq!(findings, ValueFindings::default());
    }
}
