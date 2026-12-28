//! Merging provider output into one registry, and comparing registries.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::model::{CapabilityEntry, CapabilityKind, Confidence, RegistrySnapshot, SourceKind, SupportStatus, ValueType};

/// How much a source is trusted for a kind of entry. Higher wins when two
/// sources disagree. The installed CLI is the authority on its own options;
/// the documentation is the authority on settings.
fn priority(kind: CapabilityKind, source: SourceKind) -> u8 {
    use CapabilityKind::{CliArgument, CliCommand, CliOption};
    match (kind, source) {
        (CliOption | CliCommand | CliArgument, SourceKind::CliHelp) => 4,
        (_, SourceKind::OfficialDocs) => 3,
        (_, SourceKind::CliHelp) => 2,
        (_, SourceKind::SettingsSchema) => 2,
        (_, SourceKind::Catalog) => 1,
        (_, SourceKind::Observed) => 0,
    }
}

fn entry_priority(entry: &CapabilityEntry) -> u8 {
    entry.sources.iter().map(|s| priority(entry.kind, s.kind)).max().unwrap_or(0)
}

/// Merges entries from all providers. Entries describing the same thing
/// (same id, or the same flag under another spelling) are combined: the most
/// trusted source provides each field and the others fill what it lacks.
pub fn merge_entries(groups: Vec<Vec<CapabilityEntry>>) -> Vec<CapabilityEntry> {
    let mut merged: Vec<CapabilityEntry> = Vec::new();
    let mut by_id: HashMap<String, usize> = HashMap::new();
    // (kind, command path, spelling) -> index, so `-p` finds `--print`.
    let mut by_spelling: HashMap<(CapabilityKind, String, String), usize> = HashMap::new();

    for entry in groups.into_iter().flatten() {
        let command = entry.command_path.join(" ");
        let spellings: Vec<String> = std::iter::once(entry.name.clone()).chain(entry.aliases.iter().cloned()).collect();
        let existing = by_id.get(&entry.id).copied().or_else(|| {
            (entry.kind == CapabilityKind::CliOption)
                .then(|| spellings.iter().find_map(|s| by_spelling.get(&(entry.kind, command.clone(), s.clone())).copied()))
                .flatten()
        });
        let index = match existing {
            Some(index) => {
                combine(&mut merged[index], entry);
                index
            }
            None => {
                by_id.insert(entry.id.clone(), merged.len());
                merged.push(entry);
                merged.len() - 1
            }
        };
        let kind = merged[index].kind;
        for spelling in spellings {
            by_spelling.entry((kind, command.clone(), spelling)).or_insert(index);
        }
    }

    for entry in &mut merged {
        finalise(entry);
    }
    merged.sort_by(|a, b| (a.kind, &a.command_path, &a.name).cmp(&(b.kind, &b.command_path, &b.name)));
    merged
}

fn combine(target: &mut CapabilityEntry, incoming: CapabilityEntry) {
    let (primary, secondary) = if entry_priority(&incoming) > entry_priority(target) {
        let old = std::mem::replace(target, incoming);
        // Keep the first-seen identity so ids stay stable across merges.
        target.id.clone_from(&old.id);
        (target, old)
    } else {
        (target, incoming)
    };

    if primary.description.is_empty() {
        primary.description = secondary.description;
    }
    for alias in secondary.aliases.into_iter().chain(std::iter::once(secondary.name)) {
        if alias != primary.name && !primary.aliases.contains(&alias) {
            primary.aliases.push(alias);
        }
    }
    match (&mut primary.value, secondary.value) {
        (None, other) => primary.value = other,
        (Some(mine), Some(theirs)) => {
            let mine_vague = matches!(mine.value_type, ValueType::Unknown) || !primary.understood;
            if mine_vague && secondary.understood && !matches!(theirs.value_type, ValueType::Unknown) {
                let kept_default = mine.default.take();
                *mine = theirs;
                if mine.default.is_none() {
                    mine.default = kept_default;
                }
                primary.understood = true;
            } else {
                if mine.accepted.is_empty() && !theirs.accepted.is_empty() {
                    mine.accepted = theirs.accepted;
                    mine.accepted_is_exhaustive = theirs.accepted_is_exhaustive && mine.value_type == ValueType::Enum;
                }
                if mine.default.is_none() {
                    mine.default = theirs.default;
                }
                if mine.placeholder.is_none() {
                    mine.placeholder = theirs.placeholder;
                }
                mine.minimum = mine.minimum.or(theirs.minimum);
                mine.maximum = mine.maximum.or(theirs.maximum);
                if mine.pattern.is_none() {
                    mine.pattern = theirs.pattern;
                }
            }
        }
        (Some(_), None) => {}
    }
    macro_rules! fill {
        ($($field:ident),*) => { $( if primary.$field.is_none() { primary.$field = secondary.$field; } )* };
    }
    fill!(title, summary, category, negates, env_var, setting_key, deprecated, introduced_in, removed_in, doc_url);
    if primary.positionals.is_empty() {
        primary.positionals = secondary.positionals;
    }
    if primary.scopes.is_empty() {
        primary.scopes = secondary.scopes;
    }
    primary.global_config |= secondary.global_config;
    primary.security_sensitive |= secondary.security_sensitive;
    primary.advanced &= secondary.advanced;
    primary.confidence = primary.confidence.max(secondary.confidence);
    if secondary.status == SupportStatus::Experimental {
        primary.status = SupportStatus::Experimental;
    }
    for source in secondary.sources {
        if !primary.sources.iter().any(|s| s.kind == source.kind && s.detail == source.detail) {
            primary.sources.push(source);
        }
    }
    // Keep every source's raw material, keyed by source.
    match (&mut primary.raw, secondary.raw) {
        (Some(serde_json::Value::Object(mine)), Some(serde_json::Value::Object(theirs))) => {
            for (key, value) in theirs {
                mine.entry(key).or_insert(value);
            }
        }
        (None, other) => primary.raw = other,
        _ => {}
    }
}

fn finalise(entry: &mut CapabilityEntry) {
    let documented = entry.sources.iter().any(|s| matches!(s.kind, SourceKind::CliHelp | SourceKind::OfficialDocs | SourceKind::SettingsSchema));
    if documented && entry.status == SupportStatus::Undocumented {
        entry.status = SupportStatus::Official;
    }
    if !documented {
        entry.status = SupportStatus::Undocumented;
        entry.confidence = Confidence::Low;
    }
    let kind = entry.kind;
    if kind == CapabilityKind::Setting {
        entry.requires = super::overlay::requirement(&entry.name);
    }
    entry.sources.sort_by_key(|source| std::cmp::Reverse(priority(kind, source.kind)));
    // Last resort: the project's own words, only where every source was silent.
    if entry.description.is_empty()
        && let Some(text) = super::overlay::own_description(kind, &entry.name)
    {
        text.clone_into(&mut entry.description);
    }
}

// ---------------------------------------------------------------------------
// Comparing snapshots
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Added,
    Removed,
    Changed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RegistryChange {
    pub id: String,
    pub kind: CapabilityKind,
    pub name: String,
    pub change: ChangeKind,
    /// For `Changed`: which aspects differ (`description`, `type`,
    /// `acceptedValues`, `default`, `deprecated`, `aliases`).
    pub fields: Vec<String>,
    /// One-line description of the entry, for the change notice.
    pub summary: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RegistryDiff {
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub from_version: Option<String>,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub to_version: Option<String>,
    pub changes: Vec<RegistryChange>,
}

impl RegistryDiff {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn count(&self, kind: ChangeKind) -> usize {
        self.changes.iter().filter(|c| c.change == kind).count()
    }
}

/// Compares two snapshots. Entries are matched by id; an option that only
/// changed its description is reported as changed, not as removed and added.
pub fn diff_snapshots(old: &RegistrySnapshot, new: &RegistrySnapshot) -> RegistryDiff {
    let old_by_id: HashMap<&str, &CapabilityEntry> = old.entries.iter().map(|e| (e.id.as_str(), e)).collect();
    let new_by_id: HashMap<&str, &CapabilityEntry> = new.entries.iter().map(|e| (e.id.as_str(), e)).collect();
    let mut changes = Vec::new();

    for entry in &new.entries {
        match old_by_id.get(entry.id.as_str()) {
            None => changes.push(change(entry, ChangeKind::Added, Vec::new())),
            Some(previous) => {
                let fields = changed_fields(previous, entry);
                if !fields.is_empty() {
                    changes.push(change(entry, ChangeKind::Changed, fields));
                }
            }
        }
    }
    for entry in &old.entries {
        if !new_by_id.contains_key(entry.id.as_str()) {
            changes.push(change(entry, ChangeKind::Removed, Vec::new()));
        }
    }
    changes.sort_by(|a, b| (a.change as u8, a.kind, &a.name).cmp(&(b.change as u8, b.kind, &b.name)));
    RegistryDiff { from_version: old.cli_version.clone(), to_version: new.cli_version.clone(), changes }
}

fn change(entry: &CapabilityEntry, kind: ChangeKind, fields: Vec<String>) -> RegistryChange {
    RegistryChange {
        id: entry.id.clone(),
        kind: entry.kind,
        name: entry.name.clone(),
        change: kind,
        fields,
        summary: entry.description.chars().take(160).collect(),
    }
}

fn changed_fields(old: &CapabilityEntry, new: &CapabilityEntry) -> Vec<String> {
    let mut fields = Vec::new();
    if old.description != new.description {
        fields.push("description".to_owned());
    }
    let old_value = old.value.as_ref();
    let new_value = new.value.as_ref();
    if old_value.map(|v| &v.value_type) != new_value.map(|v| &v.value_type) {
        fields.push("type".to_owned());
    }
    if old_value.map(|v| &v.accepted) != new_value.map(|v| &v.accepted) {
        fields.push("acceptedValues".to_owned());
    }
    if old_value.map(|v| &v.default) != new_value.map(|v| &v.default) {
        fields.push("default".to_owned());
    }
    if old.deprecated.is_some() != new.deprecated.is_some() {
        fields.push("deprecated".to_owned());
    }
    if old.aliases != new.aliases {
        fields.push("aliases".to_owned());
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli_help::parse_help;
    use crate::docs_catalog::{parse_cli_reference, parse_settings_reference};
    use crate::registry::convert::{entries_from_doc_flags, entries_from_doc_settings, entries_from_help, entries_from_observed, entries_from_schema};
    use crate::schema::parse_settings_schema;
    use serde_json::json;

    const NOW: &str = "2026-11-17T00:00:00Z";

    fn read(relative: &str) -> String {
        let path = format!("{}/../../tests/fixtures/{relative}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"))
    }

    fn find<'a>(entries: &'a [CapabilityEntry], id: &str) -> &'a CapabilityEntry {
        entries.iter().find(|e| e.id == id).unwrap_or_else(|| panic!("{id} missing"))
    }

    fn snapshot(version: &str, entries: Vec<CapabilityEntry>) -> RegistrySnapshot {
        RegistrySnapshot { cli_version: Some(version.to_owned()), data_stamp: String::new(), created_at: NOW.to_owned(), entries, notes: Vec::new() }
    }

    #[test]
    fn help_and_docs_flags_merge_by_spelling() {
        let help = entries_from_help(&[], &parse_help(&read("cli-help/2.1.322/root.txt")), NOW);
        let (_, doc_flags) = parse_cli_reference(&read("docs/cli-reference.md"));
        let docs = entries_from_doc_flags(&doc_flags, NOW);
        let merged = merge_entries(vec![docs, help]);

        // Both sources describe --print: one entry, help wins, docs URL kept.
        let print = find(&merged, "opt:claude:--print");
        assert_eq!(print.sources.len(), 2);
        assert_eq!(print.sources[0].kind, SourceKind::CliHelp);
        assert!(print.understood);
        assert!(print.doc_url.is_some());
        assert_eq!(merged.iter().filter(|e| e.name == "--print" || e.aliases.contains(&"--print".to_owned())).count(), 1);

        // Documented but absent from --help: kept, flagged as not fully understood.
        let turns = find(&merged, "opt:claude:--max-turns");
        assert_eq!(turns.sources.len(), 1);
        assert_eq!(turns.sources[0].kind, SourceKind::OfficialDocs);
        assert!(!turns.understood);

        // In --help but not in the docs table.
        let brief = find(&merged, "opt:claude:--brief");
        assert_eq!(brief.sources.len(), 1);
        assert_eq!(brief.sources[0].kind, SourceKind::CliHelp);
    }

    #[test]
    fn settings_merge_docs_schema_and_observed() {
        let docs = entries_from_doc_settings(&parse_settings_reference(&read("docs/settings-reference.md")), NOW);
        let schema_json: serde_json::Value = serde_json::from_str(&read("../../crates/application/data/claude-code-settings.schema.json")).expect("schema");
        let schema = entries_from_schema(&parse_settings_schema(&schema_json), NOW);
        let observed = entries_from_observed(&json!({"model": "opus", "someFutureKey": {"x": 1}}), "user settings", NOW);
        let merged = merge_entries(vec![schema, docs, observed]);

        let model = find(&merged, "setting:model");
        assert_eq!(model.sources[0].kind, SourceKind::OfficialDocs);
        assert!(model.sources.iter().any(|s| s.kind == SourceKind::SettingsSchema));
        assert!(model.sources.iter().any(|s| s.kind == SourceKind::Observed));
        assert_eq!(model.status, SupportStatus::Official);

        // Documented but missing from the lagging schema.
        let cache = find(&merged, "setting:promptCacheTtl");
        assert!(cache.sources.iter().all(|s| s.kind != SourceKind::SettingsSchema));

        // Only in the user's file: preserved, clearly unofficial.
        let future = find(&merged, "setting:someFutureKey");
        assert_eq!(future.status, SupportStatus::Undocumented);
        assert_eq!(future.confidence, Confidence::Low);
        assert!(!future.understood);

        // Schema structure fills in what prose could not express.
        let allowed = find(&merged, "setting:allowedMcpServers");
        assert!(allowed.sources.len() >= 2);

        let ids: std::collections::HashSet<&str> = merged.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids.len(), merged.len(), "ids must be unique");
    }

    #[test]
    fn own_descriptions_fill_only_what_every_source_left_empty() {
        let mut silent = CapabilityEntry::new(CapabilityKind::EnvVar, &[], "ANTHROPIC_API_KEY");
        silent.sources.push(crate::registry::SourceRef {
            kind: SourceKind::OfficialDocs,
            detail: "x".into(),
            discovered_at: NOW.into(),
            confidence: Confidence::High,
        });
        let mut described = CapabilityEntry::new(CapabilityKind::EnvVar, &[], "DISABLE_TELEMETRY");
        described.description = "From a source.".into();
        described.sources = silent.sources.clone();
        let mut unknown = CapabilityEntry::new(CapabilityKind::EnvVar, &[], "SOME_OTHER_VARIABLE");
        unknown.sources = silent.sources.clone();

        let merged = merge_entries(vec![vec![silent, described, unknown]]);
        assert!(find(&merged, "env:ANTHROPIC_API_KEY").description.starts_with("An API key"));
        assert_eq!(find(&merged, "env:DISABLE_TELEMETRY").description, "From a source.");
        assert!(find(&merged, "env:SOME_OTHER_VARIABLE").description.is_empty());
        // The same name under another kind gets nothing.
        assert_eq!(crate::registry::overlay::own_description(CapabilityKind::Setting, "ANTHROPIC_API_KEY"), None);
    }

    #[test]
    fn diff_reports_added_removed_and_changed() {
        let old_entries = entries_from_help(&[], &parse_help(&read("cli-help/2.1.322/root.txt")), NOW);
        // The next version adds --quantum, rewords --verbose and drops --ide.
        let next_help: String = read("cli-help/2.1.322/root.txt")
            .lines()
            .filter(|line| !line.trim_start().starts_with("--ide "))
            .map(|line| {
                if line.trim_start().starts_with("--verbose ") {
                    "  --quantum <level>  Enable quantum mode (choices: \"a\", \"b\")\n  --verbose  Reworded in the next version.\n".to_owned()
                } else {
                    format!("{line}\n")
                }
            })
            .collect();
        let new_entries = entries_from_help(&[], &parse_help(&next_help), NOW);
        assert_ne!(old_entries.len(), 0);

        let diff = diff_snapshots(&snapshot("2.1.322", old_entries.clone()), &snapshot("2.2.0", new_entries));
        assert_eq!(diff.from_version.as_deref(), Some("2.1.322"));
        assert_eq!(diff.count(ChangeKind::Added), 1);
        assert_eq!(diff.count(ChangeKind::Removed), 1);
        assert_eq!(diff.count(ChangeKind::Changed), 1);
        let added = diff.changes.iter().find(|c| c.change == ChangeKind::Added).expect("added");
        assert_eq!(added.name, "--quantum");
        let removed = diff.changes.iter().find(|c| c.change == ChangeKind::Removed).expect("removed");
        assert_eq!(removed.name, "--ide");
        let changed = diff.changes.iter().find(|c| c.change == ChangeKind::Changed).expect("changed");
        assert_eq!(changed.name, "--verbose");
        assert_eq!(changed.fields, vec!["description"]);

        assert!(diff_snapshots(&snapshot("a", old_entries.clone()), &snapshot("b", old_entries)).is_empty());
    }
}
