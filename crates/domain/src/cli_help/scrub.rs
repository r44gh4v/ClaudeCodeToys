//! Reduces captured `--help` output to its structure.
//!
//! The wording of another program's help is its author's. What this project
//! needs from it for tests and sample data is only the structure: which
//! commands and options exist, what values they take, their defaults. This
//! turns a capture into a file that keeps exactly that and replaces every
//! description. The result parses to the same commands, options and value
//! shapes as the original; a test checks this against real captures when
//! they are available on the developer's machine.

use super::{Section, classify_header, default_value, header_title, indent_of, is_command_name, join_text, parenthesised_groups, split_term};
use crate::registry::convert::suggestions_from_description;

/// Stands in for the paragraph that introduces a command.
pub const SUMMARY: &str = "Structure-only sample of a help screen. The program's own wording is not reproduced.";
/// Stands in for an option's description.
pub const OPTION: &str = "Explained by Claude Code's own help.";
/// Stands in for a subcommand's description.
pub const COMMAND: &str = "A subcommand.";
/// Stands in for a positional argument's description.
pub const ARGUMENT: &str = "A value given on the command line.";

struct Pending {
    indent: usize,
    term: String,
    description: Vec<String>,
    kind: Section,
    blank_after: bool,
}

/// Returns `text` with every description replaced. `describe` may supply a
/// description written for this project, given an option's or command's
/// term as printed (`-p, --print`, `mcp`); anything it declines gets a
/// neutral stand-in.
pub fn scrub_help(text: &str, describe: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut section = Section::Preamble;
    let mut entry_indent: Option<usize> = None;
    let mut current: Option<Pending> = None;
    let mut wrote_summary = false;

    let flush = |current: &mut Option<Pending>, out: &mut Vec<String>| {
        if let Some(pending) = current.take() {
            let original = join_text(&pending.description);
            let replacement = match pending.kind {
                Section::Options => option_text(&pending.term, &original, describe),
                Section::Commands => describe(&pending.term).unwrap_or_else(|| COMMAND.to_owned()),
                _ => ARGUMENT.to_owned(),
            };
            out.push(format!("{}{}  {}", " ".repeat(pending.indent), pending.term, replacement));
            if pending.blank_after {
                out.push(String::new());
            }
        }
    };

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.starts_with("Usage:") {
            flush(&mut current, &mut out);
            out.push(line.to_owned());
            section = Section::Preamble;
            entry_indent = None;
            continue;
        }
        if let Some(title) = header_title(line) {
            flush(&mut current, &mut out);
            out.push(line.to_owned());
            section = classify_header(title);
            entry_indent = None;
            continue;
        }
        if line.trim().is_empty() {
            // A blank line may sit inside a wrapped description, so it must
            // not end the entry; it is written after the entry instead.
            match current.as_mut() {
                Some(pending) => pending.blank_after = true,
                None => out.push(String::new()),
            }
            continue;
        }
        let indent = indent_of(line);
        let content = line.trim_start();

        match section {
            // Usage lines are syntax, not prose.
            Section::Usage => out.push(line.to_owned()),
            // Examples and notes carry nothing the parser reads.
            Section::Text => {}
            Section::Preamble => {
                if indent >= 2 && content.starts_with('-') {
                    flush(&mut current, &mut out);
                    let (term, description) = split_term(content);
                    current =
                        Some(Pending { indent, term: term.to_owned(), description: vec![description.to_owned()], kind: Section::Options, blank_after: false });
                } else if let Some(pending) = current.as_mut() {
                    pending.description.push(content.to_owned());
                } else if !wrote_summary {
                    out.push(SUMMARY.to_owned());
                    wrote_summary = true;
                }
            }
            Section::Arguments | Section::Options | Section::Commands => {
                let base = *entry_indent.get_or_insert(indent);
                let (term, description) = split_term(content);
                let first_token = term.split(' ').next().unwrap_or("");
                let starts_entry = indent <= base
                    && match section {
                        Section::Options => content.starts_with('-') || (is_command_name(first_token) && !description.is_empty()),
                        Section::Commands => is_command_name(first_token),
                        _ => true,
                    };
                if starts_entry {
                    flush(&mut current, &mut out);
                    let kind = if section == Section::Options && !content.starts_with('-') { Section::Commands } else { section };
                    current = Some(Pending { indent, term: term.to_owned(), description: vec![description.to_owned()], kind, blank_after: false });
                } else if let Some(pending) = current.as_mut() {
                    pending.description.push(content.to_owned());
                }
            }
        }
    }
    flush(&mut current, &mut out);

    // No runs of blank lines, none at the end.
    let mut text = String::new();
    let mut blank = false;
    for line in out {
        if line.is_empty() {
            blank = !text.is_empty();
            continue;
        }
        if blank {
            text.push('\n');
            blank = false;
        }
        text.push_str(&line);
        text.push('\n');
    }
    text
}

/// A description for an option that keeps what the parser and the registry
/// read out of the original: declared choices, defaults, presets, the
/// environment variable, value suggestions, and the three markers that
/// change how an option is shown.
fn option_text(term: &str, original: &str, describe: &dyn Fn(&str) -> Option<String>) -> String {
    let mut parts = vec![describe(term).unwrap_or_else(|| OPTION.to_owned())];
    let suggestions = suggestions_from_description(original);
    if !suggestions.is_empty() {
        parts.push(format!("({})", suggestions.join(", ")));
    }
    for group in parenthesised_groups(original) {
        if group.starts_with("choices:") {
            parts.push(format!("({group})"));
            continue;
        }
        // "(default: off; a sentence about when that applies)" and
        // "(default: hostname; env: NAME)": keep the labelled values, drop
        // the sentence. A default that is itself a sentence is not a value
        // and goes too.
        let kept: Vec<&str> = group
            .split(';')
            .map(str::trim)
            .filter(|part| match part.strip_prefix("default:") {
                Some(value) => default_value(value).is_some(),
                None => part.starts_with("preset:") || part.starts_with("env:"),
            })
            .collect();
        if !kept.is_empty() && ["default:", "preset:", "env:"].iter().any(|keyword| group.starts_with(keyword)) {
            parts.push(format!("({})", kept.join("; ")));
        }
    }
    let lower = original.to_ascii_lowercase();
    for (marker, needles) in
        [("deprecated", &["deprecated"][..]), ("experimental", &["experimental", "research preview"][..]), ("repeatable", &["repeatable"][..])]
    {
        if needles.iter().any(|needle| lower.contains(needle)) {
            parts.push(format!("[{marker}]"));
        }
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli_help::{HelpDoc, parse_help};
    use crate::registry::convert::entries_from_help;

    /// The parsed structure with every description removed, for comparing
    /// an original with its scrubbed form.
    fn structure(text: &str) -> HelpDoc {
        let mut doc = parse_help(text);
        doc.description.clear();
        doc.arguments.iter_mut().for_each(|argument| argument.description.clear());
        doc.commands.iter_mut().for_each(|command| command.description.clear());
        doc.options.iter_mut().for_each(|option| option.description.clear());
        doc
    }

    /// What the registry makes of a help screen, without the wording.
    fn facts(text: &str) -> String {
        let mut entries = entries_from_help(&["x".to_owned()], &parse_help(text), "2026-01-01T00:00:00Z");
        for entry in &mut entries {
            entry.description.clear();
            entry.deprecated = entry.deprecated.as_ref().map(|_| String::new());
        }
        format!("{entries:#?}")
    }

    const ORIGINAL: &str = "Usage: tool run [options] <target> [more...]

Runs the secret sauce pipeline, a sentence nobody else wrote.

Arguments:
  target                       The thing the sauce is poured on

Options:
  -m, --mode <mode>            Pick how spicy it gets (mild, medium, or hot) (default: \"mild\")
  --format <format>            Shape of the menu (choices: \"text\", \"json\")
  --keep [filter]              Keep leftovers, optionally only
                               those matching a filter (env: SAUCE_KEEP)
  --heat <level>               How hot (default: low; a kitchen with children follows the house rule)
  --name <name>                What to call it (default: hostname; env: SAUCE_NAME)
  --old-way                    Deprecated: use --mode instead
  --tag <tags...>              Label the dish; repeatable
  --[no-]garnish               Add parsley on top
  -h, --help                   Show the kitchen manual

Commands:
  taste|try [options] <dish>   Sample a dish before serving
  clean                        Wash up afterwards

Examples:
  tool run --mode hot dinner
";

    #[test]
    fn keeps_the_structure_and_none_of_the_wording() {
        let scrubbed = scrub_help(ORIGINAL, &|_| None);

        assert_eq!(structure(&scrubbed), structure(ORIGINAL));
        assert_eq!(facts(&scrubbed), facts(ORIGINAL));

        for phrase in ["secret sauce", "spicy", "menu", "leftovers", "parsley", "kitchen", "Sample a dish", "Wash up", "poured", "dinner", "use --mode instead"]
        {
            assert!(!scrubbed.contains(phrase), "{phrase:?} survived:\n{scrubbed}");
        }
        // What the registry reads out of descriptions is still there.
        assert!(scrubbed.contains("(mild, medium, hot) (default: \"mild\")"));
        assert!(scrubbed.contains("(choices: \"text\", \"json\")"));
        assert!(scrubbed.contains("(env: SAUCE_KEEP)"));
        // A sentence after a default is dropped; a second labelled value is kept.
        assert!(scrubbed.contains("--heat <level>  Explained by Claude Code's own help. (default: low)"), "{scrubbed}");
        assert!(scrubbed.contains("(default: hostname; env: SAUCE_NAME)"));
        assert!(!scrubbed.contains("house rule"));
        assert!(scrubbed.contains("[deprecated]"));
        assert!(scrubbed.contains("[repeatable]"));
        assert!(scrubbed.contains("Usage: tool run [options] <target> [more...]"));
        assert!(scrubbed.contains(SUMMARY));
    }

    #[test]
    fn a_supplied_description_is_used_and_scrubbing_twice_changes_nothing() {
        let describe = |term: &str| term.contains("--mode").then(|| "Our own words about the mode.".to_owned());
        let once = scrub_help(ORIGINAL, &describe);
        assert!(once.contains("-m, --mode <mode>  Our own words about the mode. (mild, medium, hot) (default: \"mild\")"));
        assert_eq!(structure(&scrub_help(&once, &|_| None)), structure(ORIGINAL));
    }

    #[test]
    fn bare_and_grouped_layouts_survive() {
        let bare = "Usage: tool rm [--force] <id>\n\nRemoves a thing for good.\n\n  --force            skip the question\n                     and the second question\n  --keep-files <n>   leave this many behind\n";
        assert_eq!(structure(&scrub_help(bare, &|_| None)), structure(bare));

        let grouped = "USAGE\n  tool serve [options]\n\nCONNECTION\n  --port <port>      Where to listen (default: 8080; env: TOOL_PORT)\n\nService lifecycle:\n  start              Bring it up\n  stop               Take it down\n";
        let scrubbed = scrub_help(grouped, &|_| None);
        assert_eq!(structure(&scrubbed), structure(grouped));
        assert!(!scrubbed.contains("Where to listen") && !scrubbed.contains("Bring it up"));
    }

    /// Runs only where the real captures exist: beside the repository, or
    /// in the folder named by `CCT_REFERENCE_DIR`. They are not in the
    /// repository because their wording is not ours to publish.
    #[test]
    fn real_captures_and_the_committed_fixtures_agree() {
        let Some(reference) = crate::testing::reference_dir() else {
            eprintln!("skipped: no reference folder on this machine");
            return;
        };
        let fixtures = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/cli-help");
        let mut compared = 0;
        for version in std::fs::read_dir(reference.join("cli-help")).into_iter().flatten().flatten() {
            for file in std::fs::read_dir(version.path()).into_iter().flatten().flatten() {
                let real = std::fs::read_to_string(file.path()).expect("read capture");
                let committed = fixtures.join(version.file_name()).join(file.file_name());
                let fixture = std::fs::read_to_string(&committed).unwrap_or_else(|_| panic!("{} has no fixture; run the scrub tool", committed.display()));
                assert_eq!(structure(&fixture), structure(&real), "{}", committed.display());
                assert_eq!(facts(&fixture), facts(&real), "{}", committed.display());
                assert!(parse_help(&real).unparsed.is_empty(), "{}: the real help has lines the parser cannot read", file.path().display());
                compared += 1;
            }
        }
        assert!(compared >= 60, "only {compared} captures compared");
    }
}
