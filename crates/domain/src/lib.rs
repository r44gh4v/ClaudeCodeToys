//! Pure domain logic for ClaudeCodeToys.
//!
//! Nothing in this crate performs I/O. Every function takes data in and
//! returns data out, which keeps the rules testable with plain fixtures and
//! independent of Tauri, SQLite and the operating system.

pub mod appdata;
pub mod cli_help;
pub mod conversations;
pub mod distribution;
pub mod docs_catalog;
pub mod documents;
pub mod environment;
pub mod frontmatter;
pub mod hidden;
pub mod history;
pub mod jsondoc;
pub mod loaded;
pub mod mcp_health;
pub mod memory;
mod outside;
pub mod ownership;
pub mod pathutil;
pub mod permissions;
pub mod plugins;
pub mod precedence;
pub mod preferences;
mod protection;
pub mod redaction;
pub mod registry;
pub mod schema;
pub mod scope;
pub mod security;
pub mod settings;
pub mod skill_files;
#[cfg(test)]
pub(crate) mod testing;
pub mod textdiff;
pub mod theme;
pub mod usage;

/// JSON value used across the domain. Key order is preserved.
pub type Json = serde_json::Value;
