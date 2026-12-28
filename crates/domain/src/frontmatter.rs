//! Markdown files with YAML frontmatter: skills, agents, commands, output
//! styles and rules.
//!
//! Reading parses the frontmatter into JSON for display and validation.
//! Writing is targeted: changing one field rewrites only that field's
//! lines, so the body, comments, key order and unknown fields are kept.

use serde::{Deserialize, Serialize};

use crate::Json;
use crate::redaction::{MASK, redact_text, secret_non_strings, secret_strings};

/// What was found at the top of a Markdown file.
#[derive(Clone, Debug, PartialEq)]
pub struct Frontmatter {
    /// The file starts with a `---` block.
    pub present: bool,
    /// Parsed fields, in file order. Empty when absent or invalid.
    pub fields: serde_json::Map<String, Json>,
    /// Why the block could not be read. Claude Code then loads the file
    /// with no fields at all.
    pub error: Option<String>,
    /// The Markdown after the block.
    pub body: String,
}

/// Byte ranges of a frontmatter block inside a file.
struct Block {
    /// The YAML text between the fences.
    yaml_start: usize,
    yaml_end: usize,
    /// Where the body begins (after the closing fence line).
    body_start: usize,
}

fn locate(text: &str) -> Option<Block> {
    let offset = if text.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
    let rest = &text[offset..];
    let first_line_end = rest.find('\n')?;
    if rest[..first_line_end].trim_end_matches('\r') != "---" {
        return None;
    }
    let yaml_start = offset + first_line_end + 1;
    let mut cursor = yaml_start;
    for line in text[yaml_start..].split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        if content == "---" || content == "..." {
            return Some(Block { yaml_start, yaml_end: cursor, body_start: cursor + line.len() });
        }
        cursor += line.len();
    }
    None
}

pub fn parse(text: &str) -> Frontmatter {
    let Some(block) = locate(text) else {
        let unclosed = text.trim_start_matches('\u{feff}').starts_with("---\n") || text.trim_start_matches('\u{feff}').starts_with("---\r\n");
        return Frontmatter {
            present: false,
            fields: serde_json::Map::new(),
            error: unclosed.then(|| "The frontmatter starts with --- but is never closed with a second --- line.".to_owned()),
            body: text.to_owned(),
        };
    };
    let yaml = &text[block.yaml_start..block.yaml_end];
    let body = text[block.body_start..].to_owned();
    if yaml.trim().is_empty() {
        return Frontmatter { present: true, fields: serde_json::Map::new(), error: None, body };
    }
    match serde_norway::from_str::<Json>(yaml) {
        Ok(Json::Object(fields)) => Frontmatter { present: true, fields, error: None, body },
        Ok(Json::Null) => Frontmatter { present: true, fields: serde_json::Map::new(), error: None, body },
        Ok(_) => Frontmatter {
            present: true,
            fields: serde_json::Map::new(),
            error: Some("The frontmatter must be a list of `name: value` lines.".to_owned()),
            body,
        },
        Err(error) => Frontmatter { present: true, fields: serde_json::Map::new(), error: Some(format!("The frontmatter is not valid YAML: {error}")), body },
    }
}

/// A document's text with everything recognised as a credential masked. The
/// frontmatter is judged by its values as well as its text: a header's value
/// is one whatever it is called, which only reading the fields tells. Lines
/// stay lines, so the result can be compared with the original one by one.
pub fn redact_document(text: &str) -> String {
    let Some(block) = locate(text) else {
        return redact_text(text);
    };
    let yaml = &text[block.yaml_start..block.yaml_end];
    let parsed = parse(text);
    // The fields cannot all be read: not valid YAML, a tag of the writer's own, or
    // a name written twice, whose first value reading loses.
    let unread = ["headers:", "headers\":", "headers':"].iter().any(|key| yaml.contains(key))
        && (parsed.error.is_some() || serde_norway::from_str::<serde_norway::Value>(yaml).is_err());
    let fields = Json::Object(parsed.fields);
    let mut secrets = secret_strings(&fields);
    // A header may also be a number or true.
    let others = secret_non_strings(&fields);
    secrets.extend(others.iter().cloned());
    if secrets.is_empty() && !unread {
        return redact_text(text);
    }
    // The longest first, so that one value inside another leaves no rest.
    secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    // A value written another way than it reads, over several lines or with
    // escapes, cannot be found: then no line of the block is shown, as when the
    // fields cannot all be read.
    let masked = (!unread && secrets.iter().all(|secret| yaml.contains(secret.as_str())))
        .then(|| secrets.iter().fold(yaml.to_owned(), |yaml, secret| mask_value(&yaml, secret)))
        // A number can be spelt another way than it reads, such as `1.50` or `0x1F`:
        // reading the result tells whether one is still there.
        .filter(|masked| others.is_empty() || serde_norway::from_str::<Json>(masked).is_ok_and(|read| secret_non_strings(&read).is_empty()))
        .unwrap_or_else(|| yaml.split_inclusive('\n').map(|line| format!("{MASK}{}", &line[line.trim_end_matches(['\r', '\n']).len()..])).collect());
    redact_text(&format!("{}{masked}{}", &text[..block.yaml_start], &text[block.yaml_end..]))
}

/// `value` masked wherever `text` holds it. A very short one, such as a version
/// number, only where it is not part of a longer word, so that unrelated text is
/// not garbled.
fn mask_value(text: &str, value: &str) -> String {
    if value.len() >= 6 {
        return text.replace(value, MASK);
    }
    let in_word = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_');
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (at, _) in text.match_indices(value) {
        let end = at + value.len();
        if !text[..at].ends_with(in_word) && !text[end..].starts_with(in_word) {
            out.push_str(&text[done..at]);
            out.push_str(MASK);
            done = end;
        }
    }
    out.push_str(&text[done..]);
    out
}

/// Whether a document holds something recognised as a credential.
pub fn holds_credentials(text: &str) -> bool {
    redact_document(text) != text
}

/// A change to one top-level frontmatter field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FieldEdit {
    pub key: String,
    /// The new value; `null` removes the field.
    pub value: Json,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FrontmatterError {
    #[error("the field name `{0}` is not valid")]
    InvalidKey(String),
    #[error("the frontmatter is not valid YAML, so it cannot be edited field by field. Fix it in the text editor first")]
    Unparseable,
    #[error("the value for `{0}` cannot be written as frontmatter")]
    UnsupportedValue(String),
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Writes a string as a YAML scalar, quoting only when needed.
fn yaml_string(value: &str) -> String {
    let needs_quotes = value.is_empty()
        || value != value.trim()
        || value.contains(": ")
        || value.contains(" #")
        || value.contains('\n')
        || value.ends_with(':')
        || value.starts_with(|c: char| "-?:,[]{}#&*!|>'\"%@`".contains(c))
        || matches!(value.to_ascii_lowercase().as_str(), "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "~")
        || value.parse::<f64>().is_ok();
    if !needs_quotes {
        return value.to_owned();
    }
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\t', "\\t");
    format!("\"{escaped}\"")
}

/// The lines that represent `key: value`.
fn render_field(key: &str, value: &Json) -> Result<Vec<String>, FrontmatterError> {
    let unsupported = || FrontmatterError::UnsupportedValue(key.to_owned());
    Ok(match value {
        Json::String(text) => vec![format!("{key}: {}", yaml_string(text))],
        Json::Bool(flag) => vec![format!("{key}: {flag}")],
        Json::Number(number) => vec![format!("{key}: {number}")],
        Json::Array(items) if items.is_empty() => vec![format!("{key}: []")],
        Json::Array(items) => {
            let mut lines = vec![format!("{key}:")];
            for item in items {
                let text = match item {
                    Json::String(text) => yaml_string(text),
                    Json::Bool(flag) => flag.to_string(),
                    Json::Number(number) => number.to_string(),
                    _ => return Err(unsupported()),
                };
                lines.push(format!("  - {text}"));
            }
            lines
        }
        // Nested structures are written by the YAML library.
        Json::Object(_) => {
            let rendered = serde_norway::to_string(&serde_json::json!({ key: value })).map_err(|_| unsupported())?;
            rendered.lines().map(str::to_owned).collect()
        }
        Json::Null => Vec::new(),
    })
}

/// Applies field edits, touching only the lines of the edited fields.
/// A file without frontmatter gets a block when a field is set.
pub fn apply_edits(text: &str, edits: &[FieldEdit]) -> Result<String, FrontmatterError> {
    for edit in edits {
        if !valid_key(&edit.key) {
            return Err(FrontmatterError::InvalidKey(edit.key.clone()));
        }
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let parsed = parse(text);
    if parsed.error.is_some() {
        return Err(FrontmatterError::Unparseable);
    }

    let Some(block) = locate(text) else {
        let mut lines = Vec::new();
        for edit in edits {
            lines.extend(render_field(&edit.key, &edit.value)?);
        }
        if lines.is_empty() {
            return Ok(text.to_owned());
        }
        let bom = if text.starts_with('\u{feff}') { "\u{feff}" } else { "" };
        let body = text.trim_start_matches('\u{feff}');
        let separator = if body.is_empty() || body.starts_with(['\n', '\r']) { "" } else { newline };
        return Ok(format!("{bom}---{newline}{}{newline}---{newline}{separator}{body}", lines.join(newline)));
    };

    let mut lines: Vec<String> = text[block.yaml_start..block.yaml_end].lines().map(str::to_owned).collect();
    for edit in edits {
        let replacement = render_field(&edit.key, &edit.value)?;
        // A field spans its `key:` line plus the indented or blank lines after it.
        let start = lines.iter().position(|line| line.strip_prefix(edit.key.as_str()).is_some_and(|rest| rest.trim_start().starts_with(':')));
        match start {
            Some(start) => {
                let mut end = start + 1;
                while end < lines.len() && (lines[end].starts_with([' ', '\t']) || lines[end].trim().is_empty()) {
                    end += 1;
                }
                // Blank lines before the next field belong to the layout, not the value.
                while end > start + 1 && lines[end - 1].trim().is_empty() {
                    end -= 1;
                }
                lines.splice(start..end, replacement);
            }
            None => lines.extend(replacement),
        }
    }
    let mut yaml = lines.join(newline);
    if !yaml.is_empty() {
        yaml.push_str(newline);
    }
    Ok(format!("{}{yaml}{}", &text[..block.yaml_start], &text[block.yaml_end..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    const SKILL: &str = "---\nname: review-pr\n# keep this comment\ndescription: Review a pull request\nallowed-tools: Bash(gh pr *), Read\nmetadata:\n  owner: me\n  tags:\n    - a\n\ncustom-field: stays\n---\n\n# Body\n\nText with --- inside.\n";

    fn edit(key: &str, value: Json) -> FieldEdit {
        FieldEdit { key: key.into(), value }
    }

    #[test]
    fn a_credential_known_only_by_its_field_is_masked() {
        for (text, value) in [
            ("---\nmcpServers:\n  - api:\n      headers:\n        X-Team: plain-value-1\n---\nBody.\n", "plain-value-1"),
            // YAML reads these as numbers and true, not as text.
            ("---\nmcpServers:\n  - api:\n      headers:\n        X-Account-Pin: 48213977\n---\nBody.\n", "48213977"),
            ("---\nheaders:\n  X-Version: 1.50\n---\nBody.\n", "1.5"),
            ("---\nheaders:\n  - true\n---\nBody.\n", "true"),
            ("---\r\nheaders:\r\n  X-Team: 'it''s-plain-value'\r\n---\r\nBody.\r\n", "plain-value"),
            ("---\nheaders:\n  X-Team: >\n    plain first\n    plain second\n---\nBody.\n", "plain "),
        ] {
            let shown = redact_document(text);
            assert!(!shown.contains(value) && shown.contains("Body."), "{shown}");
            assert_eq!(shown.lines().count(), text.lines().count(), "{shown}");
            assert!(holds_credentials(text));
        }
        for text in ["---\nname: a\ndescription: Reviews code\nmaxTurns: 3\n---\nUse ${API_KEY}.\n", "# Rules\n\nBe brief.\n", ""] {
            assert!(!holds_credentials(text), "{text}");
        }
    }

    #[test]
    fn a_header_written_as_a_number_is_masked_however_it_is_spelt() {
        let text = "---\nname: a\nheaders:\n  X-Account-Pin: 48213977\n---\nBody.\n";
        assert_eq!(redact_document(text), format!("---\nname: a\nheaders:\n  X-Account-Pin: {MASK}\n---\nBody.\n"));
        // Read as 31, which also stands elsewhere: the header itself must not stay.
        let shown = redact_document("---\ndescription: item 31\nheaders:\n  X-Pin: 0x1F\n---\nBody.\n");
        assert!(!shown.contains("0x1F") && shown.contains("Body."), "{shown}");
    }

    #[test]
    fn a_short_header_value_is_masked_only_where_it_stands_by_itself() {
        let text = "---\nname: v2-helper\nheaders:\n  X-Version: '2'\n---\nBody.\n";
        assert_eq!(redact_document(text), format!("---\nname: v2-helper\nheaders:\n  X-Version: '{MASK}'\n---\nBody.\n"));
    }

    #[test]
    fn frontmatter_that_cannot_be_read_hides_its_headers_all_the_same() {
        for text in [
            // A name written twice: reading keeps only the second value.
            "---\nname: a\nheaders:\n  X-Team: plain-value-1\n  X-Team: plain-value-2\n---\nBody.\n",
            "---\nname: [unclosed\nheaders:\n  X-Team: plain-value-1\n---\nBody.\n",
            // A tag of the writer's own: valid YAML, but its fields cannot be read.
            "---\nname: a\nheaders:\n  X-Team: !own plain-value-1\n---\nBody.\n",
        ] {
            let shown = redact_document(text);
            assert!(!shown.contains("plain-value") && shown.contains("Body."), "{shown}");
            assert_eq!(shown.lines().count(), text.lines().count(), "{shown}");
        }
        // Without headers there is nothing only a field could tell.
        assert!(!holds_credentials("---\nname: a\nname: b\n---\nBody.\n"));
    }

    #[test]
    fn parses_fields_in_order() {
        let parsed = parse(SKILL);
        assert!(parsed.present && parsed.error.is_none());
        assert_eq!(parsed.fields.keys().collect::<Vec<_>>(), vec!["name", "description", "allowed-tools", "metadata", "custom-field"]);
        assert_eq!(parsed.fields["metadata"], json!({"owner": "me", "tags": ["a"]}));
        assert_eq!(parsed.body, "\n# Body\n\nText with --- inside.\n");
    }

    #[test]
    fn absent_empty_and_broken_frontmatter() {
        let none = parse("# Just markdown\n");
        assert!(!none.present && none.error.is_none());
        assert_eq!(none.body, "# Just markdown\n");

        let empty = parse("---\n---\nbody");
        assert!(empty.present && empty.fields.is_empty() && empty.error.is_none());

        let unclosed = parse("---\nname: x\n\nbody");
        assert!(!unclosed.present);
        assert!(unclosed.error.is_some());

        let invalid = parse("---\nname: [unclosed\n---\nbody");
        assert!(invalid.present);
        assert!(invalid.error.as_deref().is_some_and(|e| e.contains("not valid YAML")));

        // The fence must be the very first line.
        assert!(!parse("\n---\nname: x\n---\n").present);
    }

    #[test]
    fn changing_one_field_leaves_everything_else_alone() {
        let out = apply_edits(SKILL, &[edit("description", json!("Review PRs: carefully"))]).expect("edit");
        assert_eq!(out, SKILL.replace("description: Review a pull request", "description: \"Review PRs: carefully\""));
    }

    #[test]
    fn adds_removes_and_replaces_multi_line_fields() {
        let out = apply_edits(SKILL, &[edit("model", json!("sonnet")), edit("metadata", Json::Null), edit("name", json!("review"))]).expect("edit");
        let parsed = parse(&out);
        assert_eq!(parsed.fields.keys().collect::<Vec<_>>(), vec!["name", "description", "allowed-tools", "custom-field", "model"]);
        assert_eq!(parsed.fields["model"], json!("sonnet"));
        assert!(out.contains("# keep this comment"));
        assert!(out.contains("\n\ncustom-field: stays"), "blank line before the next field is kept: {out}");
        assert!(out.ends_with("# Body\n\nText with --- inside.\n"));

        let listed = apply_edits(SKILL, &[edit("allowed-tools", json!(["Read", "Bash(git *)"]))]).expect("edit");
        assert_eq!(parse(&listed).fields["allowed-tools"], json!(["Read", "Bash(git *)"]));
    }

    #[test]
    fn creates_a_block_when_there_is_none() {
        let out = apply_edits("# Body\n", &[edit("description", json!("Does things"))]).expect("edit");
        assert_eq!(out, "---\ndescription: Does things\n---\n\n# Body\n");
        assert_eq!(apply_edits("# Body\n", &[edit("x", Json::Null)]).expect("edit"), "# Body\n");
        assert_eq!(apply_edits("", &[edit("name", json!("a"))]).expect("edit"), "---\nname: a\n---\n");
    }

    #[test]
    fn values_round_trip_through_yaml() {
        for value in ["plain", "true", "42", "has: colon", " padded ", "", "- dash", "it's", "say \"hi\"", "line\nbreak", "#hash", "a #b", "@import"] {
            let out = apply_edits("---\n---\n", &[edit("field", json!(value))]).expect("edit");
            assert_eq!(parse(&out).fields["field"], json!(value), "value {value:?} in {out:?}");
        }
        let out = apply_edits("---\n---\n", &[edit("flag", json!(true)), edit("turns", json!(12)), edit("nested", json!({"a": {"b": 1}}))]).expect("edit");
        let fields = parse(&out).fields;
        assert_eq!((fields["flag"].clone(), fields["turns"].clone(), fields["nested"].clone()), (json!(true), json!(12), json!({"a": {"b": 1}})));
    }

    #[test]
    fn crlf_is_preserved() {
        let text = "---\r\nname: a\r\n---\r\nbody\r\n";
        assert_eq!(apply_edits(text, &[edit("name", json!("b"))]).expect("edit"), "---\r\nname: b\r\n---\r\nbody\r\n");
    }

    #[test]
    fn refuses_bad_input() {
        assert_eq!(apply_edits(SKILL, &[edit("bad key", json!(1))]), Err(FrontmatterError::InvalidKey("bad key".into())));
        assert_eq!(apply_edits("---\nname: [x\n---\n", &[edit("name", json!("a"))]), Err(FrontmatterError::Unparseable));
        assert_eq!(apply_edits(SKILL, &[edit("x", json!([{"a": 1}]))]), Err(FrontmatterError::UnsupportedValue("x".into())));
    }
}
