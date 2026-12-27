//! Checking a value against what the registry knows about its shape.
//!
//! One check serves every place a value is chosen: the command composer
//! and the preview of a settings change. It says what is wrong; the caller
//! decides whether that refuses the change.

use serde_json::Value as Json;

use super::model::{ValueSpec, ValueType};

/// Something wrong with a value, judged by its spec.
#[derive(Clone, Debug, PartialEq)]
pub enum ValueProblem {
    /// The value is not of the expected kind. `expected` reads as "must be …".
    WrongType {
        expected: &'static str,
    },
    /// An integer was asked for and the number has a fraction.
    NotWhole,
    BelowMinimum(f64),
    AboveMaximum(f64),
    /// Not in a list of values the source called complete.
    NotListed(String),
    /// A problem with one entry of a list.
    InList(Box<ValueProblem>),
    /// A problem with one value of a map.
    InMap(Box<ValueProblem>),
}

impl ValueProblem {
    /// True when the value cannot be right. A value missing from the listed
    /// ones only warns: the list may come from an older version than the one
    /// installed.
    pub fn blocks(&self) -> bool {
        match self {
            ValueProblem::NotListed(_) => false,
            ValueProblem::InList(inner) | ValueProblem::InMap(inner) => inner.blocks(),
            _ => true,
        }
    }

    /// A stable code for the kind of problem, for tests and the interface.
    pub fn code(&self) -> &'static str {
        match self {
            ValueProblem::WrongType { .. } => "value.wrong-type",
            ValueProblem::NotWhole => "value.not-whole",
            ValueProblem::BelowMinimum(_) => "value.below-minimum",
            ValueProblem::AboveMaximum(_) => "value.above-maximum",
            ValueProblem::NotListed(_) => "value.unlisted",
            ValueProblem::InList(inner) | ValueProblem::InMap(inner) => inner.code(),
        }
    }

    /// A sentence naming the option or setting, in plain words.
    pub fn describe(&self, name: &str) -> String {
        self.describe_as(name, name)
    }

    fn describe_as(&self, name: &str, subject: &str) -> String {
        match self {
            ValueProblem::WrongType { expected } => format!("{subject} must be {expected}."),
            ValueProblem::NotWhole => format!("{subject} must be a whole number."),
            ValueProblem::BelowMinimum(min) => format!("{subject} must be at least {min}."),
            ValueProblem::AboveMaximum(max) => format!("{subject} must be at most {max}."),
            ValueProblem::NotListed(value) => format!("\"{value}\" is not one of the values {name} lists."),
            ValueProblem::InList(inner) => inner.describe_as(name, &format!("Each entry of {name}")),
            ValueProblem::InMap(inner) => inner.describe_as(name, &format!("Each value in {name}")),
        }
    }
}

/// Checks `value` against `spec`. Returns every problem found, at most one
/// per list entry or map value. `null` is not checked: it stands for "not
/// set" in the places this is used. Text patterns are not checked.
pub fn check_value(spec: &ValueSpec, value: &Json) -> Vec<ValueProblem> {
    let mut problems = Vec::new();
    check_into(spec, &spec.value_type, value, &mut problems);
    problems
}

fn check_into(spec: &ValueSpec, value_type: &ValueType, value: &Json, problems: &mut Vec<ValueProblem>) {
    if value.is_null() {
        return;
    }
    let wrong = |expected: &'static str| ValueProblem::WrongType { expected };
    match value_type {
        ValueType::Boolean if !value.is_boolean() => problems.push(wrong("true or false")),
        ValueType::String if !value.is_string() => problems.push(wrong("text")),
        ValueType::Enum => match value.as_str() {
            None => problems.push(wrong("one of its listed values")),
            Some(text) if spec.accepted_is_exhaustive && !spec.accepted.iter().any(|accepted| accepted.value == text) => {
                problems.push(ValueProblem::NotListed(text.to_owned()));
            }
            Some(_) => {}
        },
        ValueType::Number | ValueType::Integer => match value.as_f64() {
            None => problems.push(wrong(if *value_type == ValueType::Integer { "a whole number" } else { "a number" })),
            Some(number) => {
                if *value_type == ValueType::Integer && number.fract() != 0.0 {
                    problems.push(ValueProblem::NotWhole);
                }
                if let Some(min) = spec.minimum
                    && number < min
                {
                    problems.push(ValueProblem::BelowMinimum(min));
                }
                if let Some(max) = spec.maximum
                    && number > max
                {
                    problems.push(ValueProblem::AboveMaximum(max));
                }
            }
        },
        ValueType::List { item } => match value.as_array() {
            None => problems.push(wrong("a list")),
            Some(items) => {
                // Limits on the spec describe the items, as in the schema.
                let mut seen: Vec<ValueProblem> = Vec::new();
                for entry in items {
                    let mut found = Vec::new();
                    check_into(spec, item, entry, &mut found);
                    for problem in found {
                        if !seen.contains(&problem) {
                            seen.push(problem);
                        }
                    }
                }
                problems.extend(seen.into_iter().map(|problem| ValueProblem::InList(Box::new(problem))));
            }
        },
        ValueType::Map { value: item } => match value.as_object() {
            None => problems.push(wrong("a set of names with values")),
            Some(map) => {
                let mut seen: Vec<ValueProblem> = Vec::new();
                for entry in map.values() {
                    let mut found = Vec::new();
                    check_into(&ValueSpec::of((**item).clone()), item, entry, &mut found);
                    for problem in found {
                        if !seen.contains(&problem) {
                            seen.push(problem);
                        }
                    }
                }
                problems.extend(seen.into_iter().map(|problem| ValueProblem::InMap(Box::new(problem))));
            }
        },
        ValueType::Object if !value.is_object() => problems.push(wrong("a group of settings")),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::AcceptedValue;
    use serde_json::json;

    fn spec(value_type: ValueType) -> ValueSpec {
        ValueSpec::of(value_type)
    }

    fn codes(spec: &ValueSpec, value: Json) -> Vec<&'static str> {
        check_value(spec, &value).iter().map(ValueProblem::code).collect()
    }

    #[test]
    fn numbers_are_checked_for_type_wholeness_and_limits() {
        let mut turns = spec(ValueType::Integer);
        turns.minimum = Some(1.0);
        turns.maximum = Some(100.0);
        assert!(codes(&turns, json!(10)).is_empty());
        assert!(codes(&turns, json!(1)).is_empty() && codes(&turns, json!(100)).is_empty(), "the limits themselves are allowed");
        assert_eq!(codes(&turns, json!(0)), vec!["value.below-minimum"]);
        assert_eq!(codes(&turns, json!(101)), vec!["value.above-maximum"]);
        assert_eq!(codes(&turns, json!(2.5)), vec!["value.not-whole"]);
        assert_eq!(codes(&turns, json!("10")), vec!["value.wrong-type"]);
        assert_eq!(check_value(&turns, &json!(0))[0].describe("--max-turns"), "--max-turns must be at least 1.");
        assert_eq!(check_value(&turns, &json!(2.5))[0].describe("--max-turns"), "--max-turns must be a whole number.");

        let mut budget = spec(ValueType::Number);
        budget.minimum = Some(0.5);
        assert!(codes(&budget, json!(2.5)).is_empty());
        assert_eq!(check_value(&budget, &json!(0.25))[0].describe("--max-budget-usd"), "--max-budget-usd must be at least 0.5.");
        assert_eq!(check_value(&budget, &json!(true))[0].describe("--max-budget-usd"), "--max-budget-usd must be a number.");
    }

    #[test]
    fn other_shapes_are_checked_and_an_unlisted_value_only_warns() {
        assert_eq!(codes(&spec(ValueType::Boolean), json!("yes")), vec!["value.wrong-type"]);
        assert_eq!(codes(&spec(ValueType::String), json!(3)), vec!["value.wrong-type"]);
        assert_eq!(codes(&spec(ValueType::Object), json!([])), vec!["value.wrong-type"]);
        assert!(codes(&spec(ValueType::Unknown), json!({ "anything": [1, "two"] })).is_empty());
        assert!(codes(&spec(ValueType::Boolean), Json::Null).is_empty(), "null means not set");

        let mut mode = spec(ValueType::Enum);
        mode.accepted = vec![AcceptedValue::plain("default"), AcceptedValue::plain("plan")];
        mode.accepted_is_exhaustive = true;
        let unlisted = check_value(&mode, &json!("turbo"));
        assert_eq!(unlisted.iter().map(ValueProblem::code).collect::<Vec<_>>(), vec!["value.unlisted"]);
        assert!(!unlisted[0].blocks());
        mode.accepted_is_exhaustive = false;
        assert!(codes(&mode, json!("turbo")).is_empty(), "suggested values are not a closed list");
    }

    #[test]
    fn list_entries_and_map_values_are_checked_once_per_kind_of_problem() {
        let rules = spec(ValueType::list_of(ValueType::String));
        let problems = check_value(&rules, &json!(["Read", 1, 2]));
        assert_eq!(problems.len(), 1);
        assert!(problems[0].blocks());
        assert_eq!(problems[0].describe("permissions.allow"), "Each entry of permissions.allow must be text.");
        assert_eq!(codes(&rules, json!("Read")), vec!["value.wrong-type"]);

        let env = spec(ValueType::map_of(ValueType::String));
        assert!(codes(&env, json!({ "A": "1" })).is_empty());
        assert_eq!(check_value(&env, &json!({ "A": 1 }))[0].describe("env"), "Each value in env must be text.");
    }
}
