//! Lossless editing of JSON configuration files.
//!
//! Edits are applied to a concrete syntax tree, so everything the edit does
//! not touch (key order, indentation, unknown keys, comments if present) is
//! kept byte-for-byte. Every edit is then verified: the edited text must
//! parse to exactly the value the same edits produce on a plain JSON value.
//! If verification fails the result falls back to a clean re-serialisation
//! and says so, which keeps the data correct even if formatting is lost.

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstNode, CstObject, CstRootNode};
use serde::{Deserialize, Serialize};

use crate::Json;

/// One step in a path through a JSON document.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(untagged)]
pub enum PathSeg {
    Key(String),
    Index(usize),
}

impl From<&str> for PathSeg {
    fn from(key: &str) -> Self {
        PathSeg::Key(key.to_owned())
    }
}

impl From<usize> for PathSeg {
    fn from(index: usize) -> Self {
        PathSeg::Index(index)
    }
}

pub type JsonPath = Vec<PathSeg>;

/// Builds a path from object keys.
pub fn key_path(keys: &[&str]) -> JsonPath {
    keys.iter().map(|k| PathSeg::from(*k)).collect()
}

/// Splits a dotted settings key such as `permissions.allow` into a path.
pub fn dotted_path(key: &str) -> JsonPath {
    key.split('.').map(PathSeg::from).collect()
}

/// Human-readable form of a path, for messages: `permissions.allow[2]`.
pub fn display_path(path: &[PathSeg]) -> String {
    let mut out = String::new();
    for seg in path {
        match seg {
            PathSeg::Key(key) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(key);
            }
            PathSeg::Index(index) => out.push_str(&format!("[{index}]")),
        }
    }
    out
}

pub fn get_path<'a>(value: &'a Json, path: &[PathSeg]) -> Option<&'a Json> {
    let mut current = value;
    for seg in path {
        current = match seg {
            PathSeg::Key(key) => current.as_object()?.get(key)?,
            PathSeg::Index(index) => current.as_array()?.get(*index)?,
        };
    }
    Some(current)
}

/// A targeted change to a JSON document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum JsonEdit {
    /// Sets the value at `path`, creating parent objects as needed.
    Set { path: JsonPath, value: Json },
    /// Removes the value at `path`. Parent objects left empty by the removal
    /// are removed too. Removing something absent is not an error.
    Remove { path: JsonPath },
    /// Appends `value` to the array at `path` (created if absent) unless an
    /// equal element is already present.
    ArrayAdd { path: JsonPath, value: Json },
    /// Removes every element equal to `value` from the array at `path`.
    ArrayRemove { path: JsonPath, value: Json },
}

impl JsonEdit {
    pub fn path(&self) -> &JsonPath {
        match self {
            JsonEdit::Set { path, .. } | JsonEdit::Remove { path } | JsonEdit::ArrayAdd { path, .. } | JsonEdit::ArrayRemove { path, .. } => path,
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum JsonDocError {
    #[error("the file is not valid JSON (line {line}, column {column}): {message}")]
    Malformed { line: usize, column: usize, message: String },
    #[error(
        "the key \"{key}\" appears twice in one object (line {line}), so saving a change could lose one of its values. Open the file as text, remove one of them and try again"
    )]
    DuplicateKey { key: String, line: usize },
    #[error("cannot edit `{path}`: {reason}")]
    InvalidEdit { path: String, reason: String },
}

/// What is known about a JSON file after parsing it.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedJson {
    pub value: Json,
    /// The file is empty or whitespace only and is read as `{}`.
    pub was_empty: bool,
    /// The file parses only with extensions (comments, trailing commas).
    /// Claude Code requires strict JSON, so this is reported to the user.
    pub lenient: bool,
}

/// Parses configuration text. Strict JSON is tried first; JSON with comments
/// or trailing commas is accepted but flagged.
pub fn parse_json(text: &str) -> Result<ParsedJson, JsonDocError> {
    let trimmed = text.trim_start_matches('\u{feff}');
    if trimmed.trim().is_empty() {
        return Ok(ParsedJson { value: Json::Object(serde_json::Map::new()), was_empty: true, lenient: false });
    }
    match serde_json::from_str::<Json>(trimmed) {
        Ok(value) => Ok(ParsedJson { value, was_empty: false, lenient: false }),
        Err(strict_err) => match jsonc_parser::parse_to_serde_value::<Json>(trimmed, &ParseOptions::default()) {
            Ok(value) => Ok(ParsedJson { value, was_empty: false, lenient: true }),
            Err(_) => Err(JsonDocError::Malformed { line: strict_err.line(), column: strict_err.column(), message: strip_position(&strict_err.to_string()) }),
        },
    }
}

fn strip_position(message: &str) -> String {
    match message.find(" at line ") {
        Some(idx) => message[..idx].to_owned(),
        None => message.to_owned(),
    }
}

/// Result of applying edits to a document.
#[derive(Clone, Debug, PartialEq)]
pub struct EditOutcome {
    pub text: String,
    pub value: Json,
    /// True when nothing changed.
    pub unchanged: bool,
    /// True when the lossless path could not be verified and the document
    /// was re-serialised instead. Formatting outside the edit may differ.
    pub reformatted: bool,
}

/// The first key written twice in one object, with the line of the second.
/// Readers keep one of the two values, so a rewrite would drop the other.
fn duplicate_key(text: &str) -> Option<(String, usize)> {
    fn walk(value: &jsonc_parser::ast::Value<'_>) -> Option<(String, usize)> {
        match value {
            jsonc_parser::ast::Value::Object(object) => {
                let mut seen = std::collections::HashSet::new();
                object.properties.iter().find_map(|property| {
                    if seen.insert(property.name.as_str()) { walk(&property.value) } else { Some((property.name.as_str().to_owned(), property.range.start)) }
                })
            }
            jsonc_parser::ast::Value::Array(array) => array.elements.iter().find_map(walk),
            _ => None,
        }
    }
    let ast = jsonc_parser::parse_to_ast(text, &Default::default(), &ParseOptions::default()).ok()?;
    let (key, at) = walk(ast.value.as_ref()?)?;
    Some((key, text[..at].matches('\n').count() + 1))
}

/// Applies `edits` to `text`, preserving everything the edits do not touch.
pub fn apply_edits(text: &str, edits: &[JsonEdit]) -> Result<EditOutcome, JsonDocError> {
    let parsed = parse_json(text)?;
    if let Some((key, line)) = duplicate_key(text.trim_start_matches('\u{feff}')) {
        return Err(JsonDocError::DuplicateKey { key, line });
    }
    let mut expected = parsed.value.clone();
    for edit in edits {
        apply_to_value(&mut expected, edit)?;
    }
    if expected == parsed.value {
        return Ok(EditOutcome { text: text.to_owned(), value: expected, unchanged: true, reformatted: false });
    }

    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lossless = apply_to_cst(text, &parsed, edits).filter(|candidate| {
        serde_json::from_str::<Json>(candidate.trim_start_matches('\u{feff}'))
            .or_else(|_| jsonc_parser::parse_to_serde_value::<Json>(candidate, &ParseOptions::default()))
            .is_ok_and(|value| value == expected)
    });
    let (text, reformatted) = match lossless {
        Some(candidate) => (candidate, false),
        None => {
            let mut pretty = serde_json::to_string_pretty(&expected).unwrap_or_else(|_| "{}".to_owned());
            pretty.push('\n');
            (pretty.replace('\n', newline), true)
        }
    };
    Ok(EditOutcome { text, value: expected, unchanged: false, reformatted })
}

// ---------------------------------------------------------------------------
// Plain-value edits (the specification the lossless edit is checked against)
// ---------------------------------------------------------------------------

fn invalid(path: &[PathSeg], reason: &str) -> JsonDocError {
    JsonDocError::InvalidEdit { path: display_path(path), reason: reason.to_owned() }
}

pub fn apply_to_value(root: &mut Json, edit: &JsonEdit) -> Result<(), JsonDocError> {
    match edit {
        JsonEdit::Set { path, value } => {
            if path.is_empty() {
                *root = value.clone();
                return Ok(());
            }
            let slot = ensure_slot(root, path)?;
            *slot = value.clone();
        }
        JsonEdit::Remove { path } => {
            if path.is_empty() {
                return Err(invalid(path, "the document root cannot be removed"));
            }
            remove_value(root, path);
        }
        JsonEdit::ArrayAdd { path, value } => {
            let slot = ensure_slot(root, path)?;
            if slot.is_null() {
                *slot = Json::Array(Vec::new());
            }
            let Some(items) = slot.as_array_mut() else {
                return Err(invalid(path, "the existing value is not a list"));
            };
            if !items.contains(value) {
                items.push(value.clone());
            }
        }
        JsonEdit::ArrayRemove { path, value } => match get_path_mut(root, path) {
            Some(Json::Array(items)) => items.retain(|item| item != value),
            Some(_) => return Err(invalid(path, "the existing value is not a list")),
            None => {}
        },
    }
    Ok(())
}

fn get_path_mut<'a>(value: &'a mut Json, path: &[PathSeg]) -> Option<&'a mut Json> {
    let mut current = value;
    for seg in path {
        current = match seg {
            PathSeg::Key(key) => current.as_object_mut()?.get_mut(key)?,
            PathSeg::Index(index) => current.as_array_mut()?.get_mut(*index)?,
        };
    }
    Some(current)
}

/// Returns the slot at `path`, creating missing objects on the way. A newly
/// created slot holds `null`.
fn ensure_slot<'a>(root: &'a mut Json, path: &[PathSeg]) -> Result<&'a mut Json, JsonDocError> {
    let mut current = root;
    for (depth, seg) in path.iter().enumerate() {
        let here = &path[..=depth];
        match seg {
            PathSeg::Key(key) => {
                if current.is_null() {
                    *current = Json::Object(serde_json::Map::new());
                }
                let Some(map) = current.as_object_mut() else {
                    return Err(invalid(here, "a parent value is not an object"));
                };
                current = map.entry(key.clone()).or_insert(Json::Null);
            }
            PathSeg::Index(index) => {
                let Some(items) = current.as_array_mut() else {
                    return Err(invalid(here, "a parent value is not a list"));
                };
                let len = items.len();
                current = items.get_mut(*index).ok_or_else(|| invalid(here, &format!("index {index} is outside the list (length {len})")))?;
            }
        }
    }
    Ok(current)
}

/// Removes the value at `path` and then any parent objects it left empty.
fn remove_value(root: &mut Json, path: &[PathSeg]) {
    let Some((last, parent_path)) = path.split_last() else {
        return;
    };
    let removed = match (get_path_mut(root, parent_path), last) {
        (Some(Json::Object(map)), PathSeg::Key(key)) => map.shift_remove(key).is_some(),
        (Some(Json::Array(items)), PathSeg::Index(index)) if *index < items.len() => {
            items.remove(*index);
            true
        }
        _ => false,
    };
    if !removed || parent_path.is_empty() {
        return;
    }
    let parent_is_empty_object = get_path(root, parent_path).and_then(Json::as_object).is_some_and(serde_json::Map::is_empty);
    if parent_is_empty_object {
        remove_value(root, parent_path);
    }
}

// ---------------------------------------------------------------------------
// Lossless edits on the syntax tree
// ---------------------------------------------------------------------------

fn to_input(value: &Json) -> CstInputValue {
    match value {
        Json::Null => CstInputValue::Null,
        Json::Bool(b) => CstInputValue::Bool(*b),
        Json::Number(n) => CstInputValue::Number(n.to_string()),
        Json::String(s) => CstInputValue::String(s.clone()),
        Json::Array(items) => CstInputValue::Array(items.iter().map(to_input).collect()),
        Json::Object(map) => CstInputValue::Object(map.iter().map(|(k, v)| (k.clone(), to_input(v))).collect()),
    }
}

/// Applies the edits to the syntax tree. Returns `None` when an edit cannot
/// be expressed losslessly; the caller then falls back to re-serialisation.
fn apply_to_cst(text: &str, parsed: &ParsedJson, edits: &[JsonEdit]) -> Option<String> {
    let (bom, body) = match text.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", text),
    };
    let source = if parsed.was_empty { "{}\n" } else { body };
    let root = CstRootNode::parse(source, &ParseOptions::default()).ok()?;
    for edit in edits {
        apply_one_to_cst(&root, edit)?;
    }
    Some(format!("{bom}{root}"))
}

fn apply_one_to_cst(root: &CstRootNode, edit: &JsonEdit) -> Option<()> {
    match edit {
        JsonEdit::Set { path, value } => {
            let Some((last, parent_path)) = path.split_last() else {
                root.set_value(to_input(value));
                return Some(());
            };
            match last {
                PathSeg::Key(key) => {
                    let parent = object_at(root, parent_path, true)?;
                    match parent.get(key) {
                        Some(prop) => prop.set_value(to_input(value)),
                        None => {
                            parent.append(key, to_input(value));
                        }
                    }
                }
                PathSeg::Index(index) => {
                    let array = node_at(root, parent_path)?.as_array()?;
                    let existing = array.elements().into_iter().nth(*index)?;
                    existing.remove();
                    array.insert(*index, to_input(value));
                }
            }
        }
        JsonEdit::Remove { path } => remove_from_cst(root, path)?,
        JsonEdit::ArrayAdd { path, value } => {
            let (last, parent_path) = path.split_last()?;
            let PathSeg::Key(key) = last else {
                return None;
            };
            let parent = object_at(root, parent_path, true)?;
            match parent.get(key) {
                None => {
                    parent.append(key, CstInputValue::Array(vec![to_input(value)]));
                }
                Some(prop) => {
                    let array = prop.value()?.as_array()?;
                    let present = array.elements().iter().any(|element| element.to_serde_value().as_ref() == Some(value));
                    if !present {
                        array.append(to_input(value));
                    }
                }
            }
        }
        JsonEdit::ArrayRemove { path, value } => {
            if let Some(array) = node_at(root, path).and_then(|node| node.as_array()) {
                for element in array.elements() {
                    if element.to_serde_value().as_ref() == Some(value) {
                        element.remove();
                    }
                }
            }
        }
    }
    Some(())
}

fn remove_from_cst(root: &CstRootNode, path: &[PathSeg]) -> Option<()> {
    let (last, parent_path) = path.split_last()?;
    let Some(parent) = node_at(root, parent_path) else {
        return Some(()); // nothing to remove
    };
    let removed = match last {
        PathSeg::Key(key) => match parent.as_object().and_then(|object| object.get(key)) {
            Some(prop) => {
                prop.remove();
                true
            }
            None => false,
        },
        PathSeg::Index(index) => match parent.as_array().and_then(|array| array.elements().into_iter().nth(*index)) {
            Some(element) => {
                element.remove();
                true
            }
            None => false,
        },
    };
    if removed && !parent_path.is_empty() {
        let now_empty = node_at(root, parent_path).and_then(|node| node.as_object()).is_some_and(|object| object.properties().is_empty());
        if now_empty {
            return remove_from_cst(root, parent_path);
        }
    }
    Some(())
}

fn node_at(root: &CstRootNode, path: &[PathSeg]) -> Option<CstNode> {
    let mut current = root.value()?;
    for seg in path {
        current = match seg {
            PathSeg::Key(key) => current.as_object()?.get(key)?.value()?,
            PathSeg::Index(index) => current.as_array()?.elements().into_iter().nth(*index)?,
        };
    }
    Some(current)
}

/// The object at `path`. With `create`, missing objects are created; only
/// key segments can be created.
fn object_at(root: &CstRootNode, path: &[PathSeg], create: bool) -> Option<CstObject> {
    let mut current = if create { root.object_value_or_create()? } else { root.object_value()? };
    let mut i = 0;
    while i < path.len() {
        let PathSeg::Key(key) = &path[i] else {
            return None; // an index directly under an object is never valid
        };
        i += 1;
        if matches!(path.get(i), Some(PathSeg::Index(_))) {
            // Descend through one or more existing array levels
            // (`hooks.PreToolUse[0].hooks`). Array elements are never created.
            let mut node = current.get(key)?.value()?;
            while let Some(PathSeg::Index(index)) = path.get(i) {
                node = node.as_array()?.elements().into_iter().nth(*index)?;
                i += 1;
            }
            current = node.as_object()?;
        } else if create {
            current = current.object_value_or_create(key)?;
        } else {
            current = current.object_value(key)?;
        }
    }
    Some(current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    const SAMPLE: &str = r#"{
  "$schema": "https://json.schemastore.org/claude-code-settings.json",
  "model": "opus",
  "futureKey": { "nested": [1, 2, 3], "keep": true },
  "permissions": {
    "allow": [
      "Bash(npm run *)",
      "Read(~/.zshrc)"
    ],
    "deny": ["Read(./.env)"]
  },
  "env": { "FOO": "1" }
}
"#;

    fn edit(text: &str, edits: &[JsonEdit]) -> EditOutcome {
        apply_edits(text, edits).expect("edit applies")
    }

    fn set(keys: &[&str], value: Json) -> JsonEdit {
        JsonEdit::Set { path: key_path(keys), value }
    }

    #[test]
    fn scalar_change_touches_only_that_value() {
        let out = edit(SAMPLE, &[set(&["model"], json!("sonnet"))]);
        assert!(!out.reformatted);
        assert_eq!(out.text, SAMPLE.replace("\"opus\"", "\"sonnet\""));
    }

    #[test]
    fn unknown_keys_and_formatting_survive() {
        let out = edit(SAMPLE, &[set(&["permissions", "defaultMode"], json!("plan"))]);
        assert!(!out.reformatted);
        assert!(out.text.contains(r#""futureKey": { "nested": [1, 2, 3], "keep": true }"#));
        assert!(out.text.contains(r#""deny": ["Read(./.env)"]"#));
        assert_eq!(out.value["permissions"]["defaultMode"], json!("plan"));
        assert_eq!(out.value["futureKey"], json!({"nested": [1, 2, 3], "keep": true}));
    }

    #[test]
    fn no_op_edit_returns_identical_text() {
        let out = edit(SAMPLE, &[set(&["model"], json!("opus"))]);
        assert!(out.unchanged);
        assert_eq!(out.text, SAMPLE);
    }

    #[test]
    fn creates_nested_objects() {
        let out = edit(SAMPLE, &[set(&["sandbox", "network", "allowedDomains"], json!(["example.com"]))]);
        assert!(!out.reformatted, "{}", out.text);
        assert_eq!(out.value["sandbox"]["network"]["allowedDomains"], json!(["example.com"]));
        assert!(out.text.starts_with("{\n  \"$schema\""));
    }

    #[test]
    fn array_add_is_idempotent_and_remove_works() {
        let add = JsonEdit::ArrayAdd { path: key_path(&["permissions", "allow"]), value: json!("Bash(git status)") };
        let once = edit(SAMPLE, std::slice::from_ref(&add));
        assert!(!once.reformatted, "{}", once.text);
        assert_eq!(once.value["permissions"]["allow"].as_array().map(Vec::len), Some(3));
        let twice = edit(&once.text, std::slice::from_ref(&add));
        assert!(twice.unchanged);

        let removed = edit(&once.text, &[JsonEdit::ArrayRemove { path: key_path(&["permissions", "allow"]), value: json!("Bash(npm run *)") }]);
        assert_eq!(removed.value["permissions"]["allow"], json!(["Read(~/.zshrc)", "Bash(git status)"]));
    }

    #[test]
    fn replacing_a_list_entry_changes_only_that_entry() {
        let index = |list: &str, at: usize| vec![PathSeg::from("permissions"), PathSeg::from(list), PathSeg::Index(at)];
        for at in 0..2 {
            let old = ["\"Bash(npm run *)\"", "\"Read(~/.zshrc)\""][at];
            let out = edit(SAMPLE, &[JsonEdit::Set { path: index("allow", at), value: json!("Bash(git status)") }]);
            assert!(!out.reformatted, "{}", out.text);
            assert_eq!(out.text, SAMPLE.replace(old, "\"Bash(git status)\""));
        }
        let out = edit(SAMPLE, &[JsonEdit::Set { path: index("deny", 0), value: json!("Read(a \"b\" \\ c)") }]);
        assert_eq!(out.text, SAMPLE.replace("\"Read(./.env)\"", r#""Read(a \"b\" \\ c)""#));
    }

    #[test]
    fn array_add_creates_missing_array() {
        let out = edit("{}", &[JsonEdit::ArrayAdd { path: key_path(&["permissions", "ask"]), value: json!("Bash(rm *)") }]);
        assert_eq!(out.value, json!({"permissions": {"ask": ["Bash(rm *)"]}}));
    }

    #[test]
    fn remove_prunes_emptied_parents_only() {
        let out = edit(SAMPLE, &[JsonEdit::Remove { path: key_path(&["env", "FOO"]) }]);
        assert!(out.value.get("env").is_none());
        assert!(out.value.get("permissions").is_some());

        let out = edit(SAMPLE, &[JsonEdit::Remove { path: key_path(&["permissions", "deny"]) }]);
        assert!(out.value["permissions"].get("allow").is_some());
        assert!(out.value["permissions"].get("deny").is_none());
    }

    #[test]
    fn removing_absent_key_is_a_no_op() {
        let out = edit(SAMPLE, &[JsonEdit::Remove { path: key_path(&["nope", "deeper"]) }]);
        assert!(out.unchanged);
    }

    #[test]
    fn empty_file_becomes_an_object() {
        for text in ["", "  \n", "\u{feff}"] {
            let out = edit(text, &[set(&["model"], json!("opus"))]);
            assert_eq!(out.value, json!({"model": "opus"}), "input {text:?}");
            assert!(out.text.trim_start_matches('\u{feff}').trim_start().starts_with('{'));
        }
    }

    #[test]
    fn malformed_file_is_rejected_with_position() {
        let err = apply_edits("{\n  \"model\": \"opus\",\n  oops\n}", &[set(&["x"], json!(1))]).expect_err("must fail");
        match err {
            JsonDocError::Malformed { line, .. } => assert_eq!(line, 3),
            other => panic!("unexpected error {other:?}"),
        }
    }

    #[test]
    fn comments_are_preserved_and_flagged() {
        let text = "{\n  // keep me\n  \"model\": \"opus\", // trailing\n}\n";
        let parsed = parse_json(text).expect("lenient parse");
        assert!(parsed.lenient);
        let out = edit(text, &[set(&["model"], json!("haiku"))]);
        assert!(out.text.contains("// keep me"));
        assert!(out.text.contains("// trailing"));
        assert_eq!(out.value["model"], json!("haiku"));
    }

    #[test]
    fn crlf_and_tabs_are_preserved() {
        let text = "{\r\n\t\"a\": 1,\r\n\t\"b\": 2\r\n}\r\n";
        let out = edit(text, &[set(&["b"], json!(3))]);
        assert_eq!(out.text, "{\r\n\t\"a\": 1,\r\n\t\"b\": 3\r\n}\r\n");
        let out = edit(text, &[set(&["c"], json!(true))]);
        assert!(!out.reformatted);
        assert!(out.text.contains("\r\n\t\"c\": true"), "{:?}", out.text);
    }

    #[test]
    fn type_conflicts_are_reported() {
        let err = apply_edits(SAMPLE, &[set(&["model", "nested"], json!(1))]).expect_err("must fail");
        assert!(matches!(err, JsonDocError::InvalidEdit { .. }));
        let err = apply_edits(SAMPLE, &[JsonEdit::ArrayAdd { path: key_path(&["model"]), value: json!("x") }]).expect_err("must fail");
        assert!(matches!(err, JsonDocError::InvalidEdit { .. }));
    }

    #[test]
    fn edits_inside_array_elements() {
        let text = r#"{"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"a"}]}]}}"#;
        let path: JsonPath = vec!["hooks".into(), "PreToolUse".into(), 0usize.into(), "hooks".into(), 0usize.into(), "command".into()];
        let out = edit(text, &[JsonEdit::Set { path, value: json!("b") }]);
        assert_eq!(out.value["hooks"]["PreToolUse"][0]["hooks"][0]["command"], json!("b"));
        // Correctness is guaranteed either way; the minified layout is kept when possible.
        if !out.reformatted {
            assert_eq!(out.text, text.replace("\"a\"", "\"b\""));
        }
    }

    #[test]
    fn several_edits_apply_in_order() {
        let out =
            edit(SAMPLE, &[set(&["model"], json!("haiku")), JsonEdit::Remove { path: key_path(&["futureKey", "keep"]) }, set(&["effortLevel"], json!("high"))]);
        assert_eq!(out.value["model"], json!("haiku"));
        assert_eq!(out.value["futureKey"], json!({"nested": [1, 2, 3]}));
        assert_eq!(out.value["effortLevel"], json!("high"));
    }
}
