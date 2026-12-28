//! A plain title and one sentence for each setting, written for this project.
//!
//! The sources say which settings exist and hold the long explanations. This
//! provider only adds to what they found: it never adds a setting, and the
//! texts are no part of the reference information, so downloading a newer
//! copy of that neither removes nor replaces them.

use std::collections::HashMap;

use serde::Deserialize;

use super::model::{CapabilityEntry, CapabilityKind};

/// What a row says about one setting.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingText {
    /// A few words naming what the setting does.
    pub title: String,
    /// One sentence on what changes for the person.
    pub summary: String,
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
    /// description stays, and a setting without a text is left as it is.
    pub fn annotate(&self, entries: &mut [CapabilityEntry]) {
        for entry in entries.iter_mut().filter(|entry| entry.kind == CapabilityKind::Setting) {
            if let Some(text) = self.get(&entry.name) {
                entry.title = Some(text.title.clone());
                entry.summary = Some(text.summary.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_text_without_its_setting_adds_nothing() {
        let texts: SettingTexts = serde_json::from_str(r#"{ "gone": { "title": "No longer there", "summary": "Nothing." } }"#).expect("texts");
        let mut entries: Vec<CapabilityEntry> = Vec::new();
        texts.annotate(&mut entries);
        assert!(entries.is_empty());
    }
}
