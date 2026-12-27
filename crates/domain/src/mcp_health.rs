//! Reading the result of Claude Code's MCP connection check.
//!
//! `claude mcp list` prints one line per server it knows: the name, a colon,
//! what it starts or contacts, a dash and the outcome, which is a symbol
//! followed by a few words and sometimes a reason. Before the servers comes
//! a heading, and after them can come notes about the configuration.
//!
//! The wording of that output is Claude Code's and may change between
//! versions, so this reader is tolerant: it looks for the shape of a server
//! line and a few key words in the outcome, and anything it does not
//! recognise is reported as unknown rather than guessed at. The text it
//! returns is as printed; masking credentials is the caller's job.

use serde::{Deserialize, Serialize};

/// What the check found out about one server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum McpHealth {
    /// Claude Code started or reached the server and it answered.
    Connected,
    /// It could not connect. The detail says why, when Claude Code said.
    Failed,
    /// The server answered but wants the user to sign in first.
    NeedsAuth,
    /// Claude Code did not try, for example because a project server is
    /// waiting for approval or the folder is not trusted yet.
    NotChecked,
    /// The line was read but its outcome is not one this version knows.
    Unknown,
}

/// One server line of the output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedServer {
    pub name: String,
    /// The command line or address, as printed.
    pub endpoint: String,
    pub health: McpHealth,
    /// The reason or the outcome's own words, when there is more to say.
    pub detail: Option<String>,
}

/// Removes terminal control sequences (colours, links) from a line.
pub fn strip_terminal_codes(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            if !c.is_control() || c == '\t' {
                out.push(c);
            }
            continue;
        }
        match chars.peek() {
            // CSI: ESC [ ... final byte in @..~
            Some('[') => {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            // OSC (hyperlinks, titles): ESC ] ... ended by BEL or ESC \
            Some(']') => {
                chars.next();
                while let Some(next) = chars.next() {
                    if next == '\u{7}' {
                        break;
                    }
                    if next == '\u{1b}' {
                        if chars.peek() == Some(&'\\') {
                            chars.next();
                        }
                        break;
                    }
                }
            }
            // Any other two-character sequence.
            Some(_) => {
                chars.next();
            }
            None => {}
        }
    }
    out
}

/// Symbols Claude Code puts in front of an outcome. They are skipped; the
/// words after them decide.
fn is_marker(c: char) -> bool {
    !c.is_alphanumeric() && !c.is_whitespace() && !matches!(c, '(' | '[' | '"' | '\'')
}

/// Splits an outcome into its first words and the reason after them. The
/// reason follows a dash or a colon, or sits in brackets.
fn split_reason(outcome: &str) -> (&str, Option<&str>) {
    for separator in [" \u{2014} ", " \u{2013} ", " -- ", ": ", " - "] {
        if let Some((head, reason)) = outcome.split_once(separator) {
            return (head.trim(), Some(reason.trim()).filter(|reason| !reason.is_empty()));
        }
    }
    if let Some(open) = outcome.find(" (")
        && outcome.ends_with(')')
    {
        let reason = outcome[open + 2..outcome.len() - 1].trim();
        return (outcome[..open].trim(), Some(reason).filter(|reason| !reason.is_empty()));
    }
    (outcome.trim(), None)
}

/// Works out what an outcome means from its words. `None` when the words
/// are not ones this reader knows.
fn classify(outcome: &str) -> Option<(McpHealth, Option<String>)> {
    let words = outcome.trim_start_matches(is_marker).trim();
    if words.is_empty() {
        return None;
    }
    let (head, reason) = split_reason(words);
    let lower = head.to_lowercase();
    let reason = reason.map(str::to_owned);
    let health = if lower == "connected" || lower.starts_with("connected ") {
        McpHealth::Connected
    } else if lower.contains("auth") || lower.contains("sign in") || lower.contains("log in") || lower.contains("login") {
        McpHealth::NeedsAuth
    } else if lower.starts_with("failed") || lower.starts_with("error") || lower.contains("unable to connect") {
        McpHealth::Failed
    } else if lower.starts_with("pending")
        || lower.starts_with("not checked")
        || lower.starts_with("skipped")
        || lower.starts_with("disabled")
        || lower.contains("approval")
    {
        // Keep the words: they say why the server was not tried.
        return Some((
            McpHealth::NotChecked,
            Some(match reason {
                Some(reason) => format!("{head} ({reason})"),
                None => head.to_owned(),
            }),
        ));
    } else {
        return None;
    };
    Some((health, reason))
}

/// How the name of a connector from the user's claude.ai account begins.
const CONNECTOR_PREFIX: &str = "claude.ai ";

/// Whether this can be the name a server line begins with.
fn plausible_name(name: &str) -> bool {
    name.len() <= 200 && name.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '@')
}

/// Whether a name alone marks its line as a server line. A name with spaces
/// could also be the start of a sentence, unless it is a connector's.
fn surely_a_name(name: &str) -> bool {
    name.starts_with(CONNECTOR_PREFIX) || !name.chars().any(char::is_whitespace)
}

/// Reads one line. `None` when it is not a server line.
fn parse_line(line: &str) -> Option<ListedServer> {
    // A server line starts at the margin; notes are indented or drawn as a tree.
    if line.starts_with(char::is_whitespace) {
        return None;
    }
    let (name, rest) = line.split_once(": ")?;
    if !plausible_name(name) {
        return None;
    }
    let rest = rest.trim_end();
    // The outcome follows the last " - " whose words are recognised. A
    // command line may itself hold " - ", so every place is tried, from the
    // end, and the first recognised one wins.
    let positions: Vec<usize> = rest.match_indices(" - ").map(|(at, _)| at).collect();
    for &at in positions.iter().rev() {
        if let Some((health, detail)) = classify(&rest[at + 3..]) {
            return Some(ListedServer { name: name.to_owned(), endpoint: rest[..at].trim().to_owned(), health, detail });
        }
    }
    // The shape of a server line with an outcome this reader does not know.
    // With spaces in the name that is too little to go on.
    if !surely_a_name(name) {
        return None;
    }
    let at = *positions.last()?;
    let outcome = rest[at + 3..].trim();
    Some(ListedServer {
        name: name.to_owned(),
        endpoint: rest[..at].trim().to_owned(),
        health: McpHealth::Unknown,
        detail: Some(outcome.to_owned()).filter(|outcome| !outcome.is_empty()),
    })
}

/// Reads the output of `claude mcp list`. Lines that are not server lines
/// (the heading, blank lines, notes about the configuration) are skipped.
/// Server lines come as one block, so reading stops at the first blank line
/// after it; notes printed below cannot then be taken for servers.
pub fn parse_mcp_list(output: &str) -> Vec<ListedServer> {
    let mut found: Vec<ListedServer> = Vec::new();
    for raw in output.lines() {
        let line = strip_terminal_codes(raw);
        if line.trim().is_empty() {
            if !found.is_empty() {
                break;
            }
            continue;
        }
        if let Some(server) = parse_line(&line) {
            // A name printed twice keeps its first outcome.
            if !found.iter().any(|known| known.name == server.name) {
                found.push(server);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::fixture;

    fn health_of(servers: &[ListedServer]) -> Vec<(&str, McpHealth)> {
        servers.iter().map(|server| (server.name.as_str(), server.health)).collect()
    }

    #[test]
    fn reads_every_outcome_in_a_typical_check() {
        let servers = parse_mcp_list(&fixture("mcp-list/mixed.txt"));
        assert_eq!(
            health_of(&servers),
            vec![
                ("notes", McpHealth::Connected),
                ("tracker", McpHealth::Failed),
                ("wiki", McpHealth::NeedsAuth),
                ("plugin:tools:lint", McpHealth::Connected),
                ("shared-db", McpHealth::NotChecked),
                ("calendar", McpHealth::Failed),
                ("claude.ai Team Chat", McpHealth::NeedsAuth),
                ("Release Notes", McpHealth::Connected),
            ]
        );
        let tracker = &servers[1];
        assert_eq!(tracker.endpoint, "node ./tracker/server.js --port 7000");
        assert_eq!(tracker.detail.as_deref(), Some("SAMPLE_CODE: the program stopped before it answered"));
        assert_eq!(servers[2].endpoint, "https://wiki.example.org/mcp (HTTP)");
        assert_eq!(servers[2].detail, None);
        assert_eq!(servers[4].detail.as_deref(), Some("Pending approval"));
        // A command line with " - " in it is not cut short.
        assert_eq!(servers[5].endpoint, "uvx calendar-tool - --verbose");
        assert_eq!(servers[5].detail.as_deref(), Some("timed out after a while"));
        // The notes printed under the list are not servers.
        assert!(servers.iter().all(|server| server.name != "Location"));
    }

    #[test]
    fn glyph_variants_and_terminal_codes_do_not_matter() {
        // The fixture spells the control characters out so that it stays readable.
        let text = fixture("mcp-list/variants.txt").replace("<ESC>", "\u{1b}").replace("<BEL>", "\u{7}");
        let servers = parse_mcp_list(&text);
        assert_eq!(
            health_of(&servers),
            vec![
                ("alpha", McpHealth::Connected),
                ("beta", McpHealth::Failed),
                ("gamma", McpHealth::NotChecked),
                ("delta", McpHealth::Connected),
                ("epsilon", McpHealth::NeedsAuth),
            ]
        );
        assert_eq!(servers[2].detail.as_deref(), Some("Not checked (this folder has not been trusted yet)"));
        assert_eq!(servers[3].endpoint, "https://delta.example.net/sse (SSE)");
        assert_eq!(servers[4].endpoint, "https://epsilon.example.net/mcp (HTTP)");
        assert_eq!(servers[1].detail.as_deref(), Some("refused by the far end"));
    }

    #[test]
    fn outcomes_it_does_not_know_are_unknown_not_guessed() {
        let servers = parse_mcp_list(&fixture("mcp-list/unfamiliar.txt"));
        assert_eq!(health_of(&servers), vec![("first", McpHealth::Unknown), ("second", McpHealth::Connected), ("third", McpHealth::Unknown)]);
        assert_eq!(servers[0].detail.as_deref(), Some("\u{2026} Warming up slowly"));
        assert_eq!(servers[2].detail.as_deref(), Some("???"));
    }

    #[test]
    fn no_servers_and_odd_input_give_an_empty_list() {
        assert!(parse_mcp_list(&fixture("mcp-list/none.txt")).is_empty());
        assert!(parse_mcp_list("").is_empty());
        assert!(parse_mcp_list("\n\n   \n").is_empty());
        assert!(parse_mcp_list("A sentence: with a colon but no outcome").is_empty());
        assert!(parse_mcp_list("two words: x - something else").is_empty());
        assert!(parse_mcp_list("  indented: x - \u{2714} Connected").is_empty());
    }

    #[test]
    fn names_with_spaces_are_servers_too() {
        let servers = parse_mcp_list("claude.ai Team Chat: https://chat.example.com/mcp - ??? Dozing\nmy notes: npx notes - \u{2714} Connected\n");
        assert_eq!(health_of(&servers), vec![("claude.ai Team Chat", McpHealth::Unknown), ("my notes", McpHealth::Connected)]);
    }

    #[test]
    fn a_name_printed_twice_keeps_its_first_outcome() {
        let servers = parse_mcp_list("one: a - \u{2714} Connected\none: b - \u{2718} Failed to connect\n");
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].health, McpHealth::Connected);
    }

    #[test]
    fn terminal_codes_are_removed() {
        assert_eq!(strip_terminal_codes("\u{1b}[32mgreen\u{1b}[0m"), "green");
        assert_eq!(strip_terminal_codes("see \u{1b}]8;;https://x.test\u{7}x.test\u{1b}]8;;\u{7} now"), "see x.test now");
        assert_eq!(strip_terminal_codes("see \u{1b}]8;id=1;https://x.test\u{1b}\\x.test\u{1b}]8;;\u{1b}\\"), "see x.test");
        assert_eq!(strip_terminal_codes("bell\u{7} gone"), "bell gone");
    }
}
