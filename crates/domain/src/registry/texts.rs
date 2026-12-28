//! A plain title and one sentence for each setting, written for this project,
//! and the few small facts a row needs that the sources leave out.
//!
//! The sources say which settings exist and hold the long explanations. This
//! provider only adds to what they found: it never adds a setting, and the
//! texts are no part of the reference information, so downloading a newer
//! copy of that neither removes nor replaces them.

use std::collections::HashMap;

use serde::Deserialize;

use super::model::{AcceptedValue, CapabilityEntry, CapabilityKind};

/// What a row says about one setting.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingText {
    /// A few words naming what the setting does.
    pub title: String,
    /// One sentence on what changes for the person.
    pub summary: String,
    /// What applies when nothing sets it, where no source says.
    #[serde(default)]
    pub default: Option<serde_json::Value>,
    /// Usual values to choose from, where no source lists any. Others stay possible.
    #[serde(default)]
    pub suggestions: Vec<String>,
    /// What an empty field says.
    #[serde(default)]
    pub placeholder: Option<String>,
}

/// The texts by setting key.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct SettingTexts(HashMap<String, SettingText>);

impl SettingTexts {
    pub fn get(&self, key: &str) -> Option<&SettingText> {
        self.0.get(key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &SettingText)> {
        self.0.iter().map(|(key, text)| (key.as_str(), text))
    }

    /// Gives every setting that has a text its title and summary. The long
    /// description stays, and a setting without a text is left as it is. A
    /// fact from a source always wins over the one written here.
    pub fn annotate(&self, entries: &mut [CapabilityEntry]) {
        for entry in entries.iter_mut().filter(|entry| entry.kind == CapabilityKind::Setting) {
            if let Some(text) = self.get(&entry.name) {
                entry.title = Some(text.title.clone());
                entry.summary = Some(text.summary.clone());
                let Some(value) = entry.value.as_mut() else { continue };
                value.default = value.default.take().or_else(|| text.default.clone());
                value.placeholder = value.placeholder.take().or_else(|| text.placeholder.clone());
                if value.accepted.is_empty() && !text.suggestions.is_empty() {
                    value.accepted = text.suggestions.iter().map(AcceptedValue::plain).collect();
                    value.accepted_is_exhaustive = false;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::model::{ValueSpec, ValueType};

    #[test]
    fn a_setting_with_a_text_gets_it_and_keeps_its_description() {
        let texts: SettingTexts = serde_json::from_str(r#"{ "model": { "title": "Default model", "summary": "The model used." } }"#).expect("texts");
        let mut described = CapabilityEntry::new(CapabilityKind::Setting, &[], "model");
        described.description = "The long explanation".to_owned();
        let without = CapabilityEntry::new(CapabilityKind::Setting, &[], "somethingElse");
        // A variable of the same name is not the setting.
        let variable = CapabilityEntry::new(CapabilityKind::EnvVar, &[], "model");
        let mut entries = vec![described, without.clone(), variable.clone()];
        texts.annotate(&mut entries);
        assert_eq!(entries[0].title.as_deref(), Some("Default model"));
        assert_eq!(entries[0].summary.as_deref(), Some("The model used."));
        assert_eq!(entries[0].description, "The long explanation");
        assert_eq!(entries[1..], [without, variable]);
    }

    #[test]
    fn a_fact_written_here_fills_a_gap_and_never_replaces_one() {
        let texts: SettingTexts = serde_json::from_str(
            r#"{ "model": { "title": "Default model", "summary": "The model used.", "default": "a", "suggestions": ["a", "b"], "placeholder": "Usual" } }"#,
        )
        .expect("texts");
        let mut entry = CapabilityEntry::new(CapabilityKind::Setting, &[], "model");
        entry.value = Some(ValueSpec::of(ValueType::String));
        let mut entries = vec![entry.clone()];
        texts.annotate(&mut entries);
        let filled = entries[0].value.as_ref().expect("value");
        assert_eq!(filled.default, Some("a".into()));
        assert_eq!(filled.placeholder.as_deref(), Some("Usual"));
        assert_eq!(filled.accepted, [AcceptedValue::plain("a"), AcceptedValue::plain("b")]);
        assert!(!filled.accepted_is_exhaustive);

        let mut known = ValueSpec::of(ValueType::String);
        known.default = Some("b".into());
        known.accepted = vec![AcceptedValue::plain("c")];
        entry.value = Some(known.clone());
        let mut entries = vec![entry];
        texts.annotate(&mut entries);
        let kept = entries[0].value.as_ref().expect("value");
        assert_eq!((&kept.default, &kept.accepted), (&known.default, &known.accepted));
    }

    #[test]
    fn a_text_without_its_setting_adds_nothing() {
        let texts: SettingTexts = serde_json::from_str(r#"{ "gone": { "title": "No longer there", "summary": "Nothing." } }"#).expect("texts");
        let mut entries: Vec<CapabilityEntry> = Vec::new();
        texts.annotate(&mut entries);
        assert!(entries.is_empty());
    }
}
