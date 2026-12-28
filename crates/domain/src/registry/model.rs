//! The normalized capability registry model.
//!
//! One `CapabilityEntry` describes one thing Claude Code exposes: a CLI
//! command, a CLI option, a settings key, an environment variable or a hook
//! event. Entries are produced by discovery providers and merged into a
//! `RegistrySnapshot`. The UI renders editors from this metadata only.

use serde::{Deserialize, Serialize};

use crate::Json;
use crate::scope::ConfigScope;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum CapabilityKind {
    CliCommand,
    CliOption,
    CliArgument,
    Setting,
    EnvVar,
    HookEvent,
}

impl CapabilityKind {
    pub fn id_prefix(self) -> &'static str {
        match self {
            CapabilityKind::CliCommand => "cmd",
            CapabilityKind::CliOption => "opt",
            CapabilityKind::CliArgument => "arg",
            CapabilityKind::Setting => "setting",
            CapabilityKind::EnvVar => "env",
            CapabilityKind::HookEvent => "hook",
        }
    }
}

/// The shape of a value, used to choose an editor control.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ValueType {
    /// A flag or true/false setting.
    Boolean,
    String,
    /// Any JSON number.
    Number,
    Integer,
    /// One of `ValueSpec::accepted`.
    Enum,
    /// A flag that may be given with or without a value (`--debug [filter]`).
    OptionalString,
    List {
        item: Box<ValueType>,
    },
    /// String keys mapped to values of one type (for example `env`).
    Map {
        value: Box<ValueType>,
    },
    /// A structured object; edited through its child entries or as JSON.
    Object,
    /// Shape not determined. Rendered with the generic JSON editor.
    Unknown,
}

impl ValueType {
    pub fn list_of(item: ValueType) -> Self {
        ValueType::List { item: Box::new(item) }
    }

    pub fn map_of(value: ValueType) -> Self {
        ValueType::Map { value: Box::new(value) }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AcceptedValue {
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub description: Option<String>,
}

impl AcceptedValue {
    pub fn plain(value: impl Into<String>) -> Self {
        Self { value: value.into(), description: None }
    }
}

/// Value metadata for an option or setting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ValueSpec {
    pub value_type: ValueType,
    /// Known values. Authoritative only when `accepted_is_exhaustive`.
    pub accepted: Vec<AcceptedValue>,
    /// True when the source declared the list as the complete set of choices.
    /// False when the values were inferred from prose and are suggestions.
    pub accepted_is_exhaustive: bool,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub default: Option<Json>,
    /// Placeholder text from the source, for example `model` in `<model>`.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub placeholder: Option<String>,
    /// The option may be passed several times or takes several values.
    pub repeatable: bool,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub minimum: Option<f64>,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub maximum: Option<f64>,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub pattern: Option<String>,
}

impl ValueSpec {
    pub fn of(value_type: ValueType) -> Self {
        Self {
            value_type,
            accepted: Vec::new(),
            accepted_is_exhaustive: false,
            default: None,
            placeholder: None,
            repeatable: false,
            minimum: None,
            maximum: None,
            pattern: None,
        }
    }
}

/// A value a command takes by position, such as `<name>` in its usage line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Positional {
    pub name: String,
    pub required: bool,
    /// Takes any number of values, written `name...`.
    pub repeatable: bool,
}

/// Another setting one depends on: with any other value of it in effect, the
/// dependent one does nothing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Requirement {
    /// The key of the other setting.
    pub setting: String,
    /// The value it must have in effect. Unset counts as `false` for a switch.
    pub value: Json,
    /// Values from the organisation's files apply regardless, unless the
    /// organisation itself sets the other setting.
    pub spares_managed: bool,
}

/// Where a fact about a capability came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    /// Parsed from the installed CLI's `--help` output.
    CliHelp,
    /// Parsed from Anthropic's published reference pages.
    OfficialDocs,
    /// From the published settings JSON Schema.
    SettingsSchema,
    /// From the small curated overlay bundled with the app.
    Catalog,
    /// Seen in the user's own configuration files but not described elsewhere.
    Observed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

/// How official a capability is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum SupportStatus {
    /// Documented by Anthropic or exposed by the CLI itself.
    Official,
    /// Marked experimental, beta or preview by its source.
    Experimental,
    /// Present locally but not documented; behaviour is not guaranteed.
    Undocumented,
    /// Described only by community sources.
    Community,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SourceRef {
    pub kind: SourceKind,
    /// Human-readable origin, for example `claude mcp add --help`.
    pub detail: String,
    /// RFC 3339 timestamp of the discovery.
    pub discovered_at: String,
    pub confidence: Confidence,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CapabilityEntry {
    /// Stable identifier, unique in a snapshot. See [`entry_id`].
    pub id: String,
    pub kind: CapabilityKind,
    /// Canonical name: `--model`, `permissions.allow`, `ANTHROPIC_MODEL`, `mcp add`.
    pub name: String,
    /// Other spellings: short flags, alternate long flags, command aliases.
    pub aliases: Vec<String>,
    /// Friendly title for beginners, when the catalog provides one.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub title: Option<String>,
    /// One plain sentence on what it changes, shown in place of the longer
    /// description where there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub summary: Option<String>,
    pub description: String,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub value: Option<ValueSpec>,
    /// Command the entry belongs to: `[]` for the root, `["mcp","add"]` for a subcommand.
    pub command_path: Vec<String>,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub category: Option<String>,
    /// Settings only: the scopes whose files honour this key. Empty when
    /// unknown or not applicable.
    pub scopes: Vec<ConfigScope>,
    /// Settings only: the key lives in `~/.claude.json`, not a settings file.
    pub global_config: bool,
    /// Shown only in advanced mode.
    pub advanced: bool,
    /// For `--no-x` flags: the option this one negates.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub negates: Option<String>,
    /// Equivalent environment variable, when known.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub env_var: Option<String>,
    /// Equivalent settings key, when known.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub setting_key: Option<String>,
    /// Settings only: what else has to be set for this one to do anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub requires: Option<Requirement>,
    /// Deprecation notice, when deprecated.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub deprecated: Option<String>,
    pub status: SupportStatus,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub introduced_in: Option<String>,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub removed_in: Option<String>,
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub doc_url: Option<String>,
    /// Changing this can reduce protection (permissions, sandbox).
    pub security_sensitive: bool,
    pub sources: Vec<SourceRef>,
    pub confidence: Confidence,
    /// False when the app could not determine the value shape and falls back
    /// to the generic editor.
    pub understood: bool,
    /// Commands only: the values they take by position, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub positionals: Vec<Positional>,
    /// Source material kept verbatim (help line, schema fragment).
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub raw: Option<Json>,
}

impl CapabilityEntry {
    pub fn new(kind: CapabilityKind, command_path: &[String], name: &str) -> Self {
        Self {
            id: entry_id(kind, command_path, name),
            kind,
            name: name.to_owned(),
            aliases: Vec::new(),
            title: None,
            summary: None,
            description: String::new(),
            value: None,
            command_path: command_path.to_vec(),
            category: None,
            scopes: Vec::new(),
            global_config: false,
            advanced: false,
            negates: None,
            env_var: None,
            setting_key: None,
            requires: None,
            deprecated: None,
            status: SupportStatus::Official,
            introduced_in: None,
            removed_in: None,
            doc_url: None,
            security_sensitive: false,
            sources: Vec::new(),
            confidence: Confidence::Medium,
            understood: true,
            positionals: Vec::new(),
            raw: None,
        }
    }
}

/// Builds the stable identifier for an entry.
///
/// Examples: `opt:claude:--model`, `opt:claude mcp add:--scope`,
/// `cmd:claude mcp add`, `setting:permissions.allow`, `env:ANTHROPIC_MODEL`.
pub fn entry_id(kind: CapabilityKind, command_path: &[String], name: &str) -> String {
    let prefix = kind.id_prefix();
    let command = std::iter::once("claude").chain(command_path.iter().map(String::as_str)).collect::<Vec<_>>().join(" ");
    match kind {
        CapabilityKind::CliOption | CapabilityKind::CliArgument => format!("{prefix}:{command}:{name}"),
        CapabilityKind::CliCommand => format!("{prefix}:{command}"),
        CapabilityKind::Setting | CapabilityKind::EnvVar | CapabilityKind::HookEvent => format!("{prefix}:{name}"),
    }
}

/// The complete registry for one environment and CLI version.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RegistrySnapshot {
    /// CLI version the snapshot was built against, when a CLI was found.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub cli_version: Option<String>,
    /// Which app release and reference information built this. A stored list
    /// with another stamp is built again.
    #[serde(default)]
    pub data_stamp: String,
    /// RFC 3339 timestamp.
    pub created_at: String,
    pub entries: Vec<CapabilityEntry>,
    /// Coverage and health notes from the providers.
    pub notes: Vec<DiscoveryNote>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DiscoveryNote {
    pub source: SourceKind,
    pub level: NoteLevel,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum NoteLevel {
    Info,
    Warning,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_stable_and_distinct() {
        let root: Vec<String> = vec![];
        let mcp_add = vec!["mcp".to_owned(), "add".to_owned()];
        assert_eq!(entry_id(CapabilityKind::CliOption, &root, "--model"), "opt:claude:--model");
        assert_eq!(entry_id(CapabilityKind::CliOption, &mcp_add, "--scope"), "opt:claude mcp add:--scope");
        assert_eq!(entry_id(CapabilityKind::CliCommand, &mcp_add, "add"), "cmd:claude mcp add");
        assert_eq!(entry_id(CapabilityKind::Setting, &root, "permissions.allow"), "setting:permissions.allow");
        assert_eq!(entry_id(CapabilityKind::EnvVar, &root, "ANTHROPIC_MODEL"), "env:ANTHROPIC_MODEL");
    }
}
