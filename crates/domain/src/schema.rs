//! Reads a settings JSON Schema into value metadata.
//!
//! The published schema lags the CLI, so it is used for structure (types,
//! enums, item shapes) and never as the list of valid keys.

use crate::Json;
use crate::registry::{AcceptedValue, ValueSpec, ValueType};

/// One property found in a schema.
#[derive(Clone, Debug, PartialEq)]
pub struct SchemaProperty {
    /// Dotted key, e.g. `sandbox.network.allowedDomains`.
    pub key: String,
    pub description: String,
    pub value: ValueSpec,
    /// For a map whose entries may take more than one shape, each shape the
    /// app can read. The value spec calls such an entry unknown.
    pub entry_forms: Vec<ValueType>,
    pub deprecated: bool,
    /// False when the schema shape was too complex to map to a control.
    pub understood: bool,
    /// The schema fragment, kept verbatim.
    pub raw: Json,
}

/// Everything extracted from a settings schema.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SchemaCatalog {
    pub properties: Vec<SchemaProperty>,
    /// Hook event names declared under `hooks`, with descriptions.
    pub hook_events: Vec<(String, String)>,
    /// The schema expands to more than is reasonable, so reading stopped and
    /// the list is not complete.
    pub cut_off: bool,
}

const MAX_DEPTH: usize = 4;

/// References let a small file describe an enormous number of settings, so
/// reading stops at this many, or at this much kept text. The published
/// schema is far below both.
const MAX_PROPERTIES: usize = 5_000;
const MAX_KEPT: usize = 8 * 1024 * 1024;

pub fn parse_settings_schema(schema: &Json) -> SchemaCatalog {
    let mut catalog = SchemaCatalog::default();
    let Some(properties) = schema.get("properties").and_then(Json::as_object) else {
        return catalog;
    };
    let mut room = MAX_KEPT;
    for (key, fragment) in properties {
        if key == "$schema" {
            continue;
        }
        collect(schema, key, fragment, 1, &mut room, &mut catalog);
    }
    if let Some(hooks) = properties.get("hooks") {
        let resolved = resolve(schema, hooks);
        if let Some(events) = resolved.get("properties").and_then(Json::as_object) {
            for (name, fragment) in events {
                let description = description_of(resolve(schema, fragment).get("description"));
                catalog.hook_events.push((name.clone(), description));
            }
        }
    }
    catalog
}

/// About how much memory a fragment takes, counted up to `limit`.
fn weight(fragment: &Json, limit: usize) -> usize {
    let mut total = 16;
    match fragment {
        Json::String(text) => total += text.len(),
        Json::Array(items) => {
            for item in items {
                if total > limit {
                    break;
                }
                total += weight(item, limit - total.min(limit));
            }
        }
        Json::Object(map) => {
            for (name, value) in map {
                if total > limit {
                    break;
                }
                total += name.len() + weight(value, limit - total.min(limit));
            }
        }
        _ => {}
    }
    total
}

fn collect(root: &Json, key: &str, fragment: &Json, depth: usize, room: &mut usize, catalog: &mut SchemaCatalog) {
    if catalog.cut_off {
        return;
    }
    let resolved = resolve(root, fragment);
    let (value, understood) = value_spec(root, resolved);
    let description = description_of(fragment.get("description").or_else(|| resolved.get("description")));
    let deprecated = resolved.get("deprecated").and_then(Json::as_bool).unwrap_or(false) || description.to_ascii_lowercase().starts_with("deprecated");
    let is_plain_object = matches!(value.value_type, ValueType::Object);
    let entry_forms = entry_forms(root, resolved);
    let kept = key.len() + description.len() + weight(fragment, *room);
    if catalog.properties.len() >= MAX_PROPERTIES || kept > *room {
        catalog.cut_off = true;
        return;
    }
    *room -= kept;
    catalog.properties.push(SchemaProperty { key: key.to_owned(), description, value, entry_forms, deprecated, understood, raw: fragment.clone() });
    // Hooks are a keyed list of handlers, edited by their own feature.
    if is_plain_object
        && depth < MAX_DEPTH
        && key != "hooks"
        && let Some(children) = resolved.get("properties").and_then(Json::as_object)
    {
        for (child, child_fragment) in children {
            if catalog.cut_off {
                break;
            }
            collect(root, &format!("{key}.{child}"), child_fragment, depth + 1, room, catalog);
        }
    }
}

/// The shapes an entry of a map may take, when the schema gives a choice.
fn entry_forms(root: &Json, fragment: &Json) -> Vec<ValueType> {
    let Some(entries) = fragment.get("additionalProperties").map(|entries| resolve(root, entries)) else {
        return Vec::new();
    };
    let branches = ["anyOf", "oneOf"].iter().find_map(|combinator| entries.get(*combinator).and_then(Json::as_array));
    branches
        .into_iter()
        .flatten()
        .filter_map(|branch| {
            let (form, understood, _) = value_type(root, branch, 1);
            (understood && form != ValueType::Unknown).then_some(form)
        })
        .collect()
}

/// The schema's authors mark what they did not find in the documentation with
/// this word, at times with a note to themselves in brackets.
const AUTHORS_MARK: &str = "UNDOCUMENTED.";

/// A description without what its authors left for each other. Whether
/// something is documented is decided from all sources, not from the mark.
fn description_of(text: Option<&Json>) -> String {
    let lines = text.and_then(Json::as_str).unwrap_or_default().lines().map(|line| {
        let Some(rest) = line.trim_start().strip_prefix(AUTHORS_MARK) else { return line.to_owned() };
        let rest = rest.trim();
        // A note about a page of the documentation: "(x.md does not say so)".
        match (rest.rfind(" ("), rest.rfind(')')) {
            (Some(open), Some(close)) if open < close && rest[open..close].contains(".md ") => format!("{}{}", &rest[..open], &rest[close + 1..]),
            _ => rest.to_owned(),
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Follows a local `$ref` (`#/definitions/x`, `#/$defs/x`), a few levels deep.
fn resolve<'a>(root: &'a Json, fragment: &'a Json) -> &'a Json {
    let mut current = fragment;
    for _ in 0..8 {
        let Some(reference) = current.get("$ref").and_then(Json::as_str) else {
            return current;
        };
        let Some(pointer) = reference.strip_prefix('#') else {
            return current;
        };
        match root.pointer(pointer) {
            Some(target) => current = target,
            None => return current,
        }
    }
    current
}

fn type_names(fragment: &Json) -> Vec<&str> {
    match fragment.get("type") {
        Some(Json::String(name)) => vec![name.as_str()],
        Some(Json::Array(names)) => names.iter().filter_map(Json::as_str).filter(|n| *n != "null").collect(),
        _ => Vec::new(),
    }
}

fn enum_values(fragment: &Json) -> Option<Vec<AcceptedValue>> {
    if let Some(values) = fragment.get("enum").and_then(Json::as_array) {
        let accepted: Vec<AcceptedValue> = values.iter().filter_map(Json::as_str).map(AcceptedValue::plain).collect();
        return (accepted.len() == values.len() && !accepted.is_empty()).then_some(accepted);
    }
    if let Some(value) = fragment.get("const").and_then(Json::as_str) {
        return Some(vec![AcceptedValue::plain(value)]);
    }
    None
}

/// Maps a schema fragment to a value spec. The boolean is false when the
/// shape could not be mapped with confidence.
fn value_spec(root: &Json, fragment: &Json) -> (ValueSpec, bool) {
    let (value_type, understood, accepted) = value_type(root, fragment, 0);
    let mut spec = ValueSpec::of(value_type);
    if let Some(accepted) = accepted {
        spec.accepted = accepted;
        spec.accepted_is_exhaustive = true;
    }
    spec.default = fragment.get("default").cloned();
    spec.minimum = fragment.get("minimum").and_then(Json::as_f64);
    spec.maximum = fragment.get("maximum").and_then(Json::as_f64);
    spec.pattern = fragment.get("pattern").and_then(Json::as_str).map(str::to_owned);
    (spec, understood)
}

fn value_type(root: &Json, fragment: &Json, depth: usize) -> (ValueType, bool, Option<Vec<AcceptedValue>>) {
    let fragment = resolve(root, fragment);
    if depth > 6 {
        return (ValueType::Unknown, false, None);
    }
    if let Some(accepted) = enum_values(fragment) {
        return (ValueType::Enum, true, Some(accepted));
    }
    // anyOf / oneOf: an enum when every branch is a string constant or enum,
    // otherwise the single non-null branch, otherwise unknown.
    for combinator in ["anyOf", "oneOf"] {
        if let Some(branches) = fragment.get(combinator).and_then(Json::as_array) {
            let branches: Vec<&Json> = branches.iter().map(|b| resolve(root, b)).filter(|b| b.get("type").and_then(Json::as_str) != Some("null")).collect();
            let enums: Vec<Vec<AcceptedValue>> = branches.iter().filter_map(|b| enum_values(b)).collect();
            if !branches.is_empty() && enums.len() == branches.len() {
                return (ValueType::Enum, true, Some(enums.into_iter().flatten().collect()));
            }
            if branches.len() == 1 {
                return value_type(root, branches[0], depth + 1);
            }
            return (ValueType::Unknown, false, None);
        }
    }
    let names = type_names(fragment);
    if names.len() != 1 {
        return (ValueType::Unknown, false, None);
    }
    match names[0] {
        "boolean" => (ValueType::Boolean, true, None),
        "string" => (ValueType::String, true, None),
        "integer" => (ValueType::Integer, true, None),
        "number" => (ValueType::Number, true, None),
        "array" => match fragment.get("items") {
            Some(items) => {
                let (item, understood, _) = value_type(root, items, depth + 1);
                (ValueType::list_of(item), understood, None)
            }
            None => (ValueType::list_of(ValueType::Unknown), false, None),
        },
        "object" => {
            // A typed `additionalProperties` marks a free-form map (such as
            // `env`), even when some well-known keys are also listed.
            let typed_additional = fragment.get("additionalProperties").filter(|additional| additional.as_object().is_some_and(|a| !a.is_empty()));
            let has_properties = fragment.get("properties").and_then(Json::as_object).is_some_and(|p| !p.is_empty());
            if has_properties && typed_additional.is_none() {
                return (ValueType::Object, true, None);
            }
            let value_schema =
                typed_additional.or_else(|| fragment.get("patternProperties").and_then(Json::as_object).and_then(|patterns| patterns.values().next()));
            match value_schema {
                Some(schema) => {
                    let (value, understood, _) = value_type(root, schema, depth + 1);
                    (ValueType::map_of(value), understood, None)
                }
                None => (ValueType::map_of(ValueType::Unknown), false, None),
            }
        }
        _ => (ValueType::Unknown, false, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn real_schema() -> Json {
        let path = format!("{}/../../crates/application/data/claude-code-settings.schema.json", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
        serde_json::from_str(&text).expect("schema is JSON")
    }

    fn prop<'a>(catalog: &'a SchemaCatalog, key: &str) -> &'a SchemaProperty {
        catalog.properties.iter().find(|p| p.key == key).unwrap_or_else(|| panic!("{key} not in schema catalog"))
    }

    #[test]
    fn notes_the_authors_left_for_each_other_are_not_shown() {
        let schema = json!({ "properties": {
            "mode": { "type": "string", "description": "How to start.\n\"ask\": asks first.\nUNDOCUMENTED. \"manual\": like \"ask\" (modes.md is not updated yet).\n\"auto\": decides." },
            "strict": { "type": "boolean", "description": "UNDOCUMENTED. Refuses other hosts" },
        }});
        let described: Vec<_> = parse_settings_schema(&schema).properties.into_iter().map(|p| (p.key, p.description)).collect();
        assert!(
            described.contains(&("mode".into(), "How to start.\n\"ask\": asks first.\n\"manual\": like \"ask\".\n\"auto\": decides.".into())),
            "{described:?}"
        );
        assert!(described.contains(&("strict".into(), "Refuses other hosts".into())), "{described:?}");
    }

    #[test]
    fn a_map_whose_entries_take_more_than_one_shape_lists_them() {
        let catalog = parse_settings_schema(&real_schema());
        assert_eq!(prop(&catalog, "enabledPlugins").entry_forms, [ValueType::list_of(ValueType::String), ValueType::Boolean]);
        assert_eq!(prop(&catalog, "env").entry_forms, []);
    }

    #[test]
    fn reads_the_published_schema() {
        let catalog = parse_settings_schema(&real_schema());
        assert!(catalog.properties.len() > 150, "only {} properties", catalog.properties.len());
        assert!(catalog.properties.iter().all(|p| p.key != "$schema"));

        assert!(matches!(prop(&catalog, "permissions").value.value_type, ValueType::Object));
        assert!(matches!(
            &prop(&catalog, "permissions.allow").value.value_type,
            ValueType::List { item } if **item == ValueType::String
        ));
        let mode = prop(&catalog, "permissions.defaultMode");
        assert_eq!(mode.value.value_type, ValueType::Enum);
        assert!(mode.value.accepted.iter().any(|v| v.value == "acceptEdits"));
        assert!(matches!(&prop(&catalog, "env").value.value_type, ValueType::Map { .. }));
        assert_eq!(prop(&catalog, "sandbox.enabled").value.value_type, ValueType::Boolean);

        assert!(catalog.hook_events.len() >= 20, "hook events: {}", catalog.hook_events.len());
        assert!(catalog.hook_events.iter().any(|(name, _)| name == "PreToolUse"));
        // Hook handlers are not flattened into settings rows.
        assert!(catalog.properties.iter().all(|p| !p.key.starts_with("hooks.")));
    }

    #[test]
    fn maps_shapes_and_flags_what_it_cannot_map() {
        let schema = json!({
            "definitions": { "level": { "enum": ["low", "high"] } },
            "properties": {
                "a": { "type": "boolean", "default": true, "description": "A flag" },
                "b": { "$ref": "#/definitions/level" },
                "c": { "anyOf": [{ "const": "x" }, { "const": "y" }, { "type": "null" }] },
                "d": { "anyOf": [{ "type": "string" }, { "type": "array", "items": { "type": "string" } }] },
                "e": { "type": "integer", "minimum": 1, "maximum": 9 },
                "f": { "type": "object", "additionalProperties": { "type": "string" } },
                "g": { "type": "object", "properties": { "h": { "type": "number" } } },
                "old": { "type": "string", "deprecated": true }
            }
        });
        let catalog = parse_settings_schema(&schema);
        assert_eq!(prop(&catalog, "a").value.default, Some(json!(true)));
        assert_eq!(prop(&catalog, "b").value.value_type, ValueType::Enum);
        assert_eq!(prop(&catalog, "c").value.accepted.len(), 2);
        assert!(!prop(&catalog, "d").understood);
        assert_eq!(prop(&catalog, "d").value.value_type, ValueType::Unknown);
        assert_eq!(prop(&catalog, "e").value.maximum, Some(9.0));
        assert!(matches!(&prop(&catalog, "f").value.value_type, ValueType::Map { value } if **value == ValueType::String));
        assert_eq!(prop(&catalog, "g.h").value.value_type, ValueType::Number);
        assert!(prop(&catalog, "old").deprecated);
    }

    #[test]
    fn a_schema_that_expands_without_end_is_cut_off() {
        let looping = |properties: usize, extra: &str| {
            let children: serde_json::Map<_, _> =
                (0..properties).map(|n| (format!("p{n}"), json!({ "$ref": "#/definitions/loop", "description": extra }))).collect();
            let top: serde_json::Map<_, _> = (0..200).map(|n| (format!("k{n}"), json!({ "$ref": "#/definitions/loop" }))).collect();
            json!({ "definitions": { "loop": { "type": "object", "properties": children } }, "properties": top })
        };
        for schema in [looping(30, ""), looping(2, &"x".repeat(100_000))] {
            let catalog = parse_settings_schema(&schema);
            assert!(catalog.cut_off);
            assert!(catalog.properties.len() <= MAX_PROPERTIES);
            assert!(catalog.properties.iter().map(|p| p.description.len()).sum::<usize>() <= MAX_KEPT);
        }
        assert!(!parse_settings_schema(&real_schema()).cut_off);
    }

    #[test]
    fn empty_or_odd_schema_yields_nothing() {
        assert!(parse_settings_schema(&json!({})).properties.is_empty());
        assert!(parse_settings_schema(&json!({"properties": 3})).properties.is_empty());
    }
}
