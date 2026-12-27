//! Rebuilds what the repository derives from material it must not contain.
//!
//! Anthropic's reference pages and real `--help` captures are kept outside
//! the repository: in the folder named by `CCT_REFERENCE_DIR`, or in
//! `reference` beside the repository. This tool reads them and writes only
//! facts back:
//!
//! ```text
//! cargo run -p cct-application --bin reference-data -- documented
//! cargo run -p cct-application --bin reference-data -- help
//! ```
//!
//! `documented` writes `crates/application/data/documented-capabilities.json`.
//! `help` writes `tests/fixtures/cli-help/<version>/`, one structure-only
//! file per capture.

use std::path::{Path, PathBuf};

use cct_domain::cli_help::scrub_help;
use cct_domain::docs_catalog::DocsCatalog;
use cct_domain::registry::{CapabilityKind, DocumentedCapabilities};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn main() -> Outcome {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let reference = match std::env::var_os("CCT_REFERENCE_DIR").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => root.join("../reference"),
    };
    if !reference.is_dir() {
        return Err(
            format!("no reference folder at {}. Set CCT_REFERENCE_DIR to the folder holding the saved pages and help captures.", reference.display()).into()
        );
    }
    match std::env::args().nth(1).as_deref() {
        Some("documented") => documented(&root, &reference),
        Some("help") => help(&root, &reference),
        _ => Err("say what to rebuild: `documented` or `help`".into()),
    }
}

fn documented(root: &Path, reference: &Path) -> Outcome {
    let pages = reference.join("claude-code-docs");
    let read = |name: &str| std::fs::read_to_string(pages.join(name)).map_err(|error| format!("{}: {error}", pages.join(name).display()));
    let fetched_at = read("FETCHED_AT")?.trim().to_owned();
    let catalog = DocsCatalog::parse(&fetched_at, &read("settings-reference.md")?, &read("env-vars.md")?, &read("cli-reference.md")?, &read("hooks.md")?);
    let facts = DocumentedCapabilities::from_catalog(&catalog).facts_only();

    let out = root.join("crates/application/data/documented-capabilities.json");
    std::fs::write(&out, serde_json::to_string(&facts)? + "\n")?;
    println!(
        "wrote {}: {} settings, {} environment variables, {} flags, {} commands, {} hook events, as facts without the pages' wording",
        out.display(),
        facts.count(CapabilityKind::Setting),
        facts.count(CapabilityKind::EnvVar),
        facts.count(CapabilityKind::CliOption),
        facts.count(CapabilityKind::CliCommand),
        facts.count(CapabilityKind::HookEvent)
    );
    Ok(())
}

/// Descriptions written for this project, for the options and commands a
/// sample screen is most likely to show. Everything else gets a neutral
/// stand-in. Matched against a whole word of the term as printed.
const OWN_DESCRIPTIONS: &[(&str, &str)] = &[
    ("--print", "Answer once and leave, without the interactive screen."),
    ("--continue", "Carry on with the last conversation held in this folder."),
    ("--resume", "Reopen an earlier conversation."),
    ("--model", "Choose the model for this session."),
    ("--add-dir", "Let Claude work in more folders than the current one."),
    ("--permission-mode", "How strictly Claude asks before acting."),
    ("--dangerously-skip-permissions", "Ask about nothing at all. For throwaway environments only."),
    ("--output-format", "The shape of the answer when answering once."),
    ("--verbose", "Show more of what is happening."),
    ("--debug", "Print diagnostic messages, optionally only some kinds."),
    ("--settings", "Load more settings from a file or from JSON text."),
    ("--mcp-config", "Load MCP servers from files or from JSON text."),
    ("--effort", "How much thinking to spend on each answer."),
    ("--version", "Print the version number."),
    ("--help", "Show this help."),
    ("mcp", "Set up and manage MCP servers."),
    ("plugin", "Install and manage plugins."),
    ("update", "Install the newest version."),
    ("doctor", "Check that the installation is healthy."),
    ("auth", "Sign in, sign out, and see who is signed in."),
];

fn own_description(term: &str) -> Option<String> {
    let words: Vec<&str> = term.split([' ', ',', '|']).collect();
    OWN_DESCRIPTIONS.iter().find(|(name, _)| words.contains(name)).map(|(_, text)| (*text).to_owned())
}

fn help(root: &Path, reference: &Path) -> Outcome {
    let captures = reference.join("cli-help");
    let fixtures = root.join("tests/fixtures/cli-help");
    let mut written = 0;
    for version in std::fs::read_dir(&captures).map_err(|error| format!("{}: {error}", captures.display()))? {
        let version = version?;
        if !version.file_type()?.is_dir() {
            continue;
        }
        let out_dir = fixtures.join(version.file_name());
        if out_dir.exists() {
            std::fs::remove_dir_all(&out_dir)?;
        }
        std::fs::create_dir_all(&out_dir)?;
        for capture in std::fs::read_dir(version.path())? {
            let capture = capture?;
            let text = std::fs::read_to_string(capture.path())?;
            std::fs::write(out_dir.join(capture.file_name()), scrub_help(&text, &own_description))?;
            written += 1;
        }
    }
    println!("wrote {written} structure-only help files under {}", fixtures.display());
    Ok(())
}
