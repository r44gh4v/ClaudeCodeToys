//! Use cases for ClaudeCodeToys.
//!
//! This crate orchestrates the domain rules through ports. It knows nothing
//! about Tauri, SQLite or the operating system.

pub mod api;
pub mod cli;
pub mod config;
pub mod conversations;
pub mod diagnostics;
pub mod documents;
pub mod elsewhere;
pub mod environments;
pub mod history;
pub mod hooks;
pub mod knowledge;
pub mod mcp;
pub mod plugins;
pub mod policy;
pub mod ports;
pub mod preferences;
pub mod profiles;
pub mod projects;
pub mod recovered;
pub mod reference;
pub mod registry;
pub mod runs;
pub mod settings;
pub mod templates;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod usage;
pub mod values;

#[cfg(test)]
mod batch_tests;
#[cfg(test)]
mod feature_tests;
#[cfg(test)]
mod pipeline_tests;
#[cfg(test)]
mod tests_commands;
#[cfg(test)]
mod tests_diagnostics;
#[cfg(test)]
mod tests_discovery;
#[cfg(test)]
mod tests_distribution;
#[cfg(test)]
mod tests_documents;
#[cfg(test)]
mod tests_drafts;
#[cfg(test)]
mod tests_elsewhere;
#[cfg(test)]
mod tests_history_search;
#[cfg(test)]
mod tests_listing;
#[cfg(test)]
mod tests_mcp_hooks;
#[cfg(test)]
mod tests_memory;
#[cfg(test)]
mod tests_names;
#[cfg(test)]
mod tests_plugins;
#[cfg(test)]
mod tests_processes;
#[cfg(test)]
mod tests_reference;
#[cfg(test)]
mod tests_secrets;
#[cfg(test)]
mod tests_seeded;
#[cfg(test)]
mod tests_setting_texts;
#[cfg(test)]
mod tests_write_safety;
#[cfg(test)]
mod tests_wsl_files;

pub use api::{AppApi, Ports};
