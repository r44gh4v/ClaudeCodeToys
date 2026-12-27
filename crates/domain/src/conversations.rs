//! The few facts about a past conversation that a list of them needs, taken
//! from the start and the end of its transcript.
//!
//! The transcript format is internal to Claude Code and changes between
//! versions, so reading is defensive. Only the folder and the model name are
//! taken out. No message text leaves this module.

use crate::Json;

/// What could be read about one conversation. Either can be missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConversationFacts {
    /// The folder the conversation ran in.
    pub cwd: Option<String>,
    /// The model of its latest response.
    pub model: Option<String>,
}

/// The string value of the first `"cwd"` key. The text is searched rather
/// than parsed, so that a very long first message, cut off by the read, does
/// not hide it. Quotes inside a JSON string are escaped, so words in a message
/// cannot be taken for the key.
fn first_cwd(text: &str) -> Option<String> {
    const KEY: &str = "\"cwd\":";
    let rest = text[text.find(KEY)? + KEY.len()..].trim_start();
    let value = serde_json::Deserializer::from_str(rest).into_iter::<String>().next()?.ok()?;
    (!value.is_empty() && value.len() <= 4096 && !value.chars().any(char::is_control)).then_some(value)
}

/// Claude Code names a transcript's folder after the folder the conversation
/// started in, with everything but ASCII letters and digits written as `-`.
fn names(folder: &str, project_dir: &str) -> bool {
    let encoded: String = folder.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_string() } else { "-".repeat(c.len_utf16()) }).collect();
    encoded.eq_ignore_ascii_case(project_dir)
}

/// The starting folder, worked out from one the conversation was in later:
/// that folder or one above it. None when it had moved somewhere else.
fn starting_folder(mut later: &str, project_dir: &str) -> Option<String> {
    loop {
        if names(later, project_dir) {
            return Some(later.to_owned());
        }
        later = &later[..later.rfind(['/', '\\'])?];
    }
}

fn model_of(line: &str) -> Option<String> {
    if !line.contains("\"assistant\"") {
        return None;
    }
    let record: Json = serde_json::from_str(line).ok()?;
    if record.get("type").and_then(Json::as_str) != Some("assistant") {
        return None;
    }
    let model = record.get("message")?.get("model")?.as_str()?;
    // `<synthetic>` marks messages the client wrote itself.
    let plain = !model.is_empty() && model.len() <= 100 && model.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:/@[]".contains(c));
    plain.then(|| model.to_owned())
}

/// Reads the facts from the first and last part of a transcript. The same
/// text may be given twice when the file is short. `project_dir` is the name
/// of the folder that holds the transcript.
pub fn conversation_facts(head: &str, tail: &str, project_dir: &str) -> ConversationFacts {
    ConversationFacts {
        cwd: first_cwd(head).or_else(|| first_cwd(tail).and_then(|later| starting_folder(&later, project_dir))),
        model: tail.lines().rev().find_map(model_of).or_else(|| head.lines().rev().find_map(model_of)),
    }
}

/// Whether a transcript's file name can be handed to `claude --resume`.
pub fn is_session_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 100 && !id.starts_with('-') && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_folder_from_the_start_and_the_model_from_the_end() {
        let head = concat!(
            r#"{"type":"mode","mode":"normal"}"#,
            "\n",
            r#"{"type":"user","cwd":"C:\\work\\app","message":{"content":"my \"cwd\":\"/elsewhere\" words"}}"#,
            "\n",
            r#"{"type":"assistant","message":{"model":"model-old"}}"#,
        );
        let tail = concat!(
            r#"ut off"}}"#,
            "\n",
            r#"{"type":"assistant","message":{"model":"model-new"}}"#,
            "\n",
            r#"{"type":"assistant","message":{"model":"<synthetic>"}}"#,
            "\n",
            r#"{"type":"user","message":{"content":"hello"}}"#,
        );
        let facts = conversation_facts(head, tail, "C--work-app");
        assert_eq!(facts.cwd.as_deref(), Some(r"C:\work\app"));
        assert_eq!(facts.model.as_deref(), Some("model-new"));
    }

    #[test]
    fn a_folder_is_found_in_a_line_that_was_cut_off() {
        let facts = conversation_facts(r#"{"type":"user","cwd":"/work/app","message":{"content":"aaaa"#, "not json", "-work-app");
        assert_eq!(facts.cwd.as_deref(), Some("/work/app"));
        assert_eq!(facts.model, None);
    }

    #[test]
    fn a_later_folder_leads_back_to_the_one_the_conversation_started_in() {
        let found = |later: &str, dir: &str| conversation_facts("", &format!(r#"{{"cwd":"{later}"}}"#), dir).cwd;
        assert_eq!(found("/work/my app/apps/desktop", "-work-my-app").as_deref(), Some("/work/my app"));
        assert_eq!(found(r"C:\\work\\app\\src", "c--work-app").as_deref(), Some(r"C:\work\app"));
        assert_eq!(found("/elsewhere", "-work-app"), None);
        // The folder found at the start needs no such check.
        assert_eq!(conversation_facts(r#"{"cwd":"/moved/app"}"#, "", "-work-app").cwd.as_deref(), Some("/moved/app"));
    }

    #[test]
    fn unknown_formats_give_nothing() {
        for text in ["", "\0\0\0", "[1,2,3]", r#"{"cwd":7}"#, r#"{"cwd":"a\nb"}"#, r#"{"type":"assistant","message":"x"}"#] {
            assert_eq!(conversation_facts(text, text, "-work-app"), ConversationFacts::default(), "{text:?}");
        }
    }

    #[test]
    fn only_plain_ids_are_offered_to_resume() {
        assert!(is_session_id("0b8f2c1e-1111-2222-3333-444455556666"));
        for id in ["", "-rf", "a b", "a;rm", "a.jsonl", "é"] {
            assert!(!is_session_id(id), "{id:?}");
        }
    }
}
