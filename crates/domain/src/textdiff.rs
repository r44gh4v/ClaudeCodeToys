//! Line-based text diffs for change previews and history.

use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum DiffLineKind {
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: DiffLineKind,
    /// 1-based line number in the old text, when the line exists there.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub old_line: Option<u32>,
    /// 1-based line number in the new text, when the line exists there.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub new_line: Option<u32>,
    /// The line without its line ending.
    pub text: String,
}

/// A run of changes with surrounding context.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DiffHunk {
    pub lines: Vec<DiffLine>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TextDiffResult {
    pub hunks: Vec<DiffHunk>,
    pub added: u32,
    pub removed: u32,
    /// True when the texts are identical.
    pub identical: bool,
}

const CONTEXT_LINES: usize = 3;

/// Diffs two texts line by line, keeping three lines of context.
pub fn diff_text(old: &str, new: &str) -> TextDiffResult {
    if old == new {
        return TextDiffResult { identical: true, ..TextDiffResult::default() };
    }
    let diff = TextDiff::from_lines(old, new);
    let mut result = TextDiffResult::default();
    for group in diff.grouped_ops(CONTEXT_LINES) {
        let mut lines = Vec::new();
        for op in &group {
            for change in diff.iter_changes(op) {
                let kind = match change.tag() {
                    ChangeTag::Equal => DiffLineKind::Context,
                    ChangeTag::Insert => {
                        result.added += 1;
                        DiffLineKind::Added
                    }
                    ChangeTag::Delete => {
                        result.removed += 1;
                        DiffLineKind::Removed
                    }
                };
                lines.push(DiffLine {
                    kind,
                    old_line: change.old_index().map(|i| i as u32 + 1),
                    new_line: change.new_index().map(|i| i as u32 + 1),
                    text: change.value().trim_end_matches(['\n', '\r']).to_owned(),
                });
            }
        }
        if !lines.is_empty() {
            result.hunks.push(DiffHunk { lines });
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_texts() {
        let result = diff_text("a\nb\n", "a\nb\n");
        assert!(result.identical);
        assert!(result.hunks.is_empty());
    }

    #[test]
    fn single_line_change_with_context() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let new = "1\n2\n3\n4\nfive\n6\n7\n8\n9\n";
        let result = diff_text(old, new);
        assert_eq!((result.added, result.removed), (1, 1));
        assert_eq!(result.hunks.len(), 1);
        let lines = &result.hunks[0].lines;
        assert_eq!(lines.first().map(|l| l.text.as_str()), Some("2"));
        assert_eq!(lines.last().map(|l| l.text.as_str()), Some("8"));
        let removed = lines.iter().find(|l| l.kind == DiffLineKind::Removed).expect("removed");
        assert_eq!((removed.old_line, removed.new_line, removed.text.as_str()), (Some(5), None, "5"));
        let added = lines.iter().find(|l| l.kind == DiffLineKind::Added).expect("added");
        assert_eq!((added.old_line, added.new_line, added.text.as_str()), (None, Some(5), "five"));
    }

    #[test]
    fn distant_changes_make_separate_hunks() {
        let old: String = (1..=30).map(|n| format!("{n}\n")).collect();
        let new = old.replace("\n2\n", "\ntwo\n").replace("\n28\n", "\ntwenty-eight\n");
        assert_eq!(diff_text(&old, &new).hunks.len(), 2);
    }

    #[test]
    fn creation_and_crlf() {
        let result = diff_text("", "{\r\n  \"a\": 1\r\n}\r\n");
        assert_eq!((result.added, result.removed), (3, 0));
        assert_eq!(result.hunks[0].lines[1].text, "  \"a\": 1");
    }
}
