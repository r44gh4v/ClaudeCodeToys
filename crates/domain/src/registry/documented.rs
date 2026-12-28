//! What Anthropic's reference pages establish about Claude Code, as
//! registry entries.
//!
//! The pages are Anthropic's writing and are not redistributed with this
//! project. What ships with the app is the facts read out of them: which
//! settings, variables, flags, commands and hook events exist, what values
//! they take, where they apply, and where each is documented. Descriptions
//! shown in the app come from sources that may be shown: the installed
//! program's own help, and the openly licensed settings schema.

use serde::{Deserialize, Serialize};

use super::convert::{entries_from_doc_commands, entries_from_doc_env_vars, entries_from_doc_flags, entries_from_doc_hook_events, entries_from_doc_settings};
use super::model::{CapabilityEntry, CapabilityKind};
use crate::docs_catalog::DocsCatalog;

/// Replaces the documentation's own sentence about a deprecation.
pub const DEPRECATED_NOTE: &str = "Marked as deprecated in Anthropic's documentation.";
/// The same for something the documentation says is gone.
pub const REMOVED_NOTE: &str = "Anthropic's documentation says this has been removed, so it no longer does anything.";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentedCapabilities {
    /// When the pages were read, RFC 3339.
    pub fetched_at: String,
    pub entries: Vec<CapabilityEntry>,
}

impl DocumentedCapabilities {
    /// Everything the pages say, wording included. For use on the machine
    /// that holds the pages; see [`Self::facts_only`] before storing it.
    pub fn from_catalog(catalog: &DocsCatalog) -> Self {
        let at = &catalog.fetched_at;
        let mut entries = entries_from_doc_settings(&catalog.settings, at);
        entries.extend(entries_from_doc_env_vars(&catalog.env_vars, at));
        entries.extend(entries_from_doc_flags(&catalog.flags, at));
        entries.extend(entries_from_doc_commands(&catalog.commands, at));
        entries.extend(entries_from_doc_hook_events(&catalog.hook_events, at));
        Self { fetched_at: at.clone(), entries }
    }

    /// The same entries with the pages' wording removed.
    pub fn facts_only(mut self) -> Self {
        self.entries.iter_mut().for_each(strip_wording);
        self
    }

    pub fn of_kind(&self, kind: CapabilityKind) -> impl Iterator<Item = &CapabilityEntry> {
        self.entries.iter().filter(move |entry| entry.kind == kind)
    }

    pub fn count(&self, kind: CapabilityKind) -> usize {
        self.of_kind(kind).count()
    }
}

/// Removes everything in an entry that is a sentence somebody wrote, and
/// keeps what is a fact: names, types, accepted values, defaults, ranges,
/// scopes, versions, links.
pub fn strip_wording(entry: &mut CapabilityEntry) {
    entry.description.clear();
    entry.title = None;
    entry.summary = None;
    // Holds the source text the entry was read from.
    entry.raw = None;
    if let Some(said) = &entry.deprecated {
        let lower = said.to_ascii_lowercase();
        let gone = said == REMOVED_NOTE || lower.starts_with("removed ") || lower.starts_with("does nothing ");
        entry.deprecated = Some(if gone { REMOVED_NOTE } else { DEPRECATED_NOTE }.to_owned());
    }
    if let Some(value) = &mut entry.value {
        value.accepted.iter_mut().for_each(|accepted| accepted.description = None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::ValueType;
    use crate::scope::ConfigScope;
    use crate::testing::fixture;
    use serde_json::json;

    fn sample() -> DocumentedCapabilities {
        let catalog = DocsCatalog::parse(
            "2026-01-02T00:00:00Z",
            &fixture("docs/settings-reference.md"),
            &fixture("docs/env-vars.md"),
            &fixture("docs/cli-reference.md"),
            &fixture("docs/hooks.md"),
        );
        DocumentedCapabilities::from_catalog(&catalog)
    }

    #[test]
    fn facts_survive_and_wording_does_not() {
        let full = sample();
        let facts = full.clone().facts_only();
        assert_eq!(facts.entries.len(), full.entries.len());
        assert_eq!(facts.fetched_at, "2026-01-02T00:00:00Z");

        for (before, after) in full.entries.iter().zip(&facts.entries) {
            assert_eq!(after.id, before.id);
            assert!(after.description.is_empty() && after.title.is_none() && after.raw.is_none(), "{}", after.id);
            // Everything that is not wording is untouched.
            let mut expected = before.clone();
            strip_wording(&mut expected);
            assert_eq!(after, &expected);
            assert_eq!(
                after.value.as_ref().map(|v| (&v.value_type, &v.default, v.minimum, v.maximum)),
                before.value.as_ref().map(|v| (&v.value_type, &v.default, v.minimum, v.maximum))
            );
            assert_eq!(after.scopes, before.scopes);
            assert_eq!(after.doc_url, before.doc_url);
            assert_eq!(after.removed_in, before.removed_in);
        }

        let mode = facts.entries.iter().find(|entry| entry.id == "setting:permissions.defaultMode").expect("defaultMode");
        let spec = mode.value.as_ref().expect("value");
        assert_eq!(spec.value_type, ValueType::Enum);
        assert!(spec.accepted.len() >= 3 && spec.accepted.iter().all(|accepted| accepted.description.is_none()));

        let old = facts.entries.iter().find(|entry| entry.id == "setting:includeCoAuthoredBy").expect("deprecated setting");
        assert_eq!(old.deprecated.as_deref(), Some(DEPRECATED_NOTE));
        let managed = facts.entries.iter().find(|entry| entry.id == "setting:allowManagedHooksOnly").expect("managed setting");
        assert_eq!(managed.scopes, vec![ConfigScope::Managed]);

        // None of the fixture's sentences is left anywhere in what would be stored.
        let stored = serde_json::to_string(&facts).expect("json");
        for sentence in ["Choose the model", "written for this project's tests", "Accepts file edits", "Runs before a tool"] {
            assert!(!stored.contains(sentence), "{sentence:?} is still in the stored data");
        }
        assert!(full.entries.iter().any(|entry| !entry.description.is_empty()), "the fixture has descriptions to remove");
    }

    #[test]
    fn counts_by_kind() {
        let facts = sample().facts_only();
        assert!(facts.count(CapabilityKind::Setting) >= 10);
        assert!(facts.count(CapabilityKind::EnvVar) >= 3);
        assert!(facts.count(CapabilityKind::HookEvent) >= 3);
        assert_eq!(facts.of_kind(CapabilityKind::CliCommand).filter(|entry| entry.command_path == ["doctor"]).count(), 1);
        let json = json!(facts);
        assert!(json["fetchedAt"].is_string() && json["entries"].is_array());
    }
}
