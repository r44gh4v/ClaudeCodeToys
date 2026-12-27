//! A skill is a folder: its main file, `SKILL.md`, and whatever it keeps
//! beside it, such as scripts, references and templates. Renaming or
//! copying a skill takes every one of those files through the write path,
//! one recorded change per file. These rules decide what can go through,
//! in what order, which folders to tidy afterwards, and how a refusal names
//! what is in the way.
//!
//! Paths inside a skill folder are relative, with `/` between parts.

use crate::pathutil::{PathStyle, is_within, join, normalize, parent};

/// The skill's main file.
pub const MAIN_FILE: &str = "SKILL.md";

/// Most files a skill folder may hold for the app to rename or copy it.
pub const MAX_FILES: usize = 200;

/// Most levels of folders below the skill's own folder.
pub const MAX_DEPTH: usize = 8;

/// Most bytes in all the files together. History keeps each file's content,
/// twice for a rename, so this keeps one change from swelling it.
pub const MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024;

/// Why a file in a skill folder cannot go through the write path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    /// Not UTF-8 text: a picture, an archive, a program.
    NotText,
    /// Larger than the write path accepts.
    TooLarge,
    /// A link to another file or folder.
    Link,
    /// Not a plain file: a pipe, a device or a socket. Reading one can wait forever.
    NotPlain,
    /// A kind of file the app never opens, such as a private key.
    Protected,
    /// Would not pass the checks made before saving a file of its kind,
    /// such as JSON with comments.
    FailsChecks,
    /// Could not be read.
    Unreadable,
}

impl Obstacle {
    /// The reason, as it follows a file name in a sentence.
    pub fn describe(self) -> &'static str {
        match self {
            Obstacle::NotText => "not a text file",
            Obstacle::TooLarge => "larger than 4 MB",
            Obstacle::Link => "a link to another place",
            Obstacle::NotPlain => "not a plain file, such as a pipe or a device",
            Obstacle::Protected => "a kind of file the app never opens",
            Obstacle::FailsChecks => "does not pass the checks made before saving",
            Obstacle::Unreadable => "could not be read",
        }
    }
}

/// Files an operating system keeps in folders for its own use, and the
/// temporary files a save that was cut off leaves behind. They are
/// not part of a skill: they are neither copied nor moved, and a folder
/// that holds nothing else counts as empty when a new name is checked.
pub fn is_system_file(name: &str) -> bool {
    name == ".DS_Store" || name.eq_ignore_ascii_case("thumbs.db") || name.eq_ignore_ascii_case("desktop.ini") || is_temporary_file(name)
}

/// The name a save writes to before renaming: `….cct-<32 hex digits>.tmp`.
fn is_temporary_file(name: &str) -> bool {
    name.strip_suffix(".tmp")
        .and_then(|rest| rest.rsplit_once(".cct-"))
        .is_some_and(|(_, id)| id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// How deep a relative path lies: the number of folders between the skill
/// folder and the file.
pub fn depth(relative: &str) -> usize {
    relative.matches('/').count()
}

/// The order to write a copy in: the other files first, the main file
/// last, so the new folder only becomes a skill once everything it needs
/// is there.
pub fn write_order(files: &[String]) -> Vec<String> {
    let mut ordered: Vec<String> = files.iter().filter(|file| *file != MAIN_FILE).cloned().collect();
    ordered.sort();
    if files.iter().any(|file| file == MAIN_FILE) {
        ordered.push(MAIN_FILE.to_owned());
    }
    ordered
}

/// The order to remove the old files in: the main file first, so the old
/// skill stops being one at once. If a removal fails part of the way, what
/// is left behind is loose files, not a second, incomplete skill.
pub fn removal_order(files: &[String]) -> Vec<String> {
    let mut ordered = write_order(files);
    ordered.rotate_right(usize::from(files.iter().any(|file| file == MAIN_FILE)));
    ordered
}

/// The folders to try removing after `removed` files were taken out of the
/// skill folder `root`: the folder of each file and every folder above it,
/// up to and including `root`, deepest first and each once. Paths outside
/// `root` are ignored, so nothing above the skill's own folder is touched.
pub fn emptied_folders(style: PathStyle, root: &str, removed: &[String]) -> Vec<String> {
    let root = normalize(style, root);
    let mut folders: Vec<String> = Vec::new();
    for path in removed {
        if !is_within(style, path, &root) {
            continue;
        }
        let mut current = parent(style, path);
        while let Some(folder) = current {
            if !is_within(style, &folder, &root) {
                break;
            }
            if !folders.contains(&folder) {
                folders.push(folder.clone());
            }
            current = parent(style, &folder);
        }
    }
    // Deeper folders have longer paths than the folders that contain them.
    folders.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    folders
}

/// The path of a file of the skill folder `root`.
pub fn path_in(style: PathStyle, root: &str, relative: &str) -> String {
    join(style, root, &[relative])
}

/// The sentence that refuses to rename or copy a skill folder because of
/// what is in it. `verb` is "rename" or "copy", `participle` "renamed" or
/// "copied". At most five files are named.
pub fn refusal(verb: &str, participle: &str, found: &[(String, Obstacle)]) -> String {
    let mut named: Vec<String> = found.iter().take(5).map(|(path, obstacle)| format!("\"{path}\" ({})", obstacle.describe())).collect();
    if found.len() > 5 {
        named.push(format!("{} more", found.len() - 5));
    }
    let list = match named.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    };
    let (what, it) = if found.len() == 1 { ("this file", "it") } else { ("these files", "them") };
    format!(
        "This skill's folder cannot be {participle} here because of {what}: {list}. Nothing was changed. Take {it} out of the folder, or {verb} the folder in your file manager instead."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pathutil::PathStyle::{Posix, Windows};

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn the_main_file_is_written_last_and_removed_first() {
        let files = strings(&["scripts/run.sh", "SKILL.md", "reference.md", "scripts/lib/util.py"]);
        assert_eq!(write_order(&files), strings(&["reference.md", "scripts/lib/util.py", "scripts/run.sh", "SKILL.md"]));
        assert_eq!(removal_order(&files), strings(&["SKILL.md", "reference.md", "scripts/lib/util.py", "scripts/run.sh"]));
        // A folder without a main file keeps the plain order.
        assert_eq!(removal_order(&strings(&["b.md", "a.md"])), strings(&["a.md", "b.md"]));
        assert_eq!(write_order(&strings(&["SKILL.md"])), strings(&["SKILL.md"]));
        assert_eq!(removal_order(&strings(&["SKILL.md"])), strings(&["SKILL.md"]));
    }

    #[test]
    fn emptied_folders_go_deepest_first_and_stop_at_the_skill_folder() {
        let root = "/home/me/.claude/skills/review";
        let removed = strings(&[
            "/home/me/.claude/skills/review/SKILL.md",
            "/home/me/.claude/skills/review/scripts/lib/util.py",
            "/home/me/.claude/skills/review/scripts/run.sh",
            "/home/me/.claude/skills/review/notes/a.md",
            "/home/me/.claude/agents/elsewhere.md",
        ]);
        assert_eq!(
            emptied_folders(Posix, root, &removed),
            strings(&[
                "/home/me/.claude/skills/review/scripts/lib",
                "/home/me/.claude/skills/review/scripts",
                "/home/me/.claude/skills/review/notes",
                "/home/me/.claude/skills/review",
            ])
        );
        assert!(emptied_folders(Posix, root, &strings(&["/home/me/.claude/skills/other/SKILL.md"])).is_empty());
    }

    #[test]
    fn emptied_folders_compare_windows_paths_without_case() {
        let root = r"C:\Users\Me\.claude\skills\review";
        let removed = strings(&[r"c:\users\me\.claude\skills\review\docs\a.md"]);
        assert_eq!(emptied_folders(Windows, root, &removed), strings(&[r"C:\users\me\.claude\skills\review\docs", r"C:\users\me\.claude\skills\review"]));
    }

    #[test]
    fn system_files_are_recognised() {
        for name in [".DS_Store", "Thumbs.db", "thumbs.db", "desktop.ini", "Desktop.ini"] {
            assert!(is_system_file(name), "{name}");
        }
        for name in ["SKILL.md", "ds_store", "notes.ini", ".ds_store.md"] {
            assert!(!is_system_file(name), "{name}");
        }
    }

    #[test]
    fn depth_counts_the_folders_in_between() {
        assert_eq!(depth("SKILL.md"), 0);
        assert_eq!(depth("scripts/run.sh"), 1);
        assert_eq!(depth("a/b/c/d.md"), 3);
    }

    #[test]
    fn paths_inside_a_skill_folder_follow_the_environment() {
        assert_eq!(path_in(Posix, "/s/review", "scripts/run.sh"), "/s/review/scripts/run.sh");
        assert_eq!(path_in(Windows, r"C:\s\review", "scripts/run.sh"), r"C:\s\review\scripts\run.sh");
    }

    #[test]
    fn a_refusal_names_what_is_in_the_way() {
        let one = refusal("rename", "renamed", &[("logo.png".to_owned(), Obstacle::NotText)]);
        assert_eq!(
            one,
            "This skill's folder cannot be renamed here because of this file: \"logo.png\" (not a text file). Nothing was changed. Take it out of the folder, or rename the folder in your file manager instead."
        );
        let two = refusal("copy", "copied", &[("a.bin".to_owned(), Obstacle::NotText), ("link.md".to_owned(), Obstacle::Link)]);
        assert!(two.contains("because of these files: \"a.bin\" (not a text file) and \"link.md\" (a link to another place)."), "{two}");
        assert!(two.contains("Take them out of the folder, or copy the folder in your file manager"), "{two}");

        let many: Vec<(String, Obstacle)> = (0..8).map(|n| (format!("f{n}.bin"), Obstacle::TooLarge)).collect();
        let text = refusal("rename", "renamed", &many);
        assert!(text.contains("\"f3.bin\" (larger than 4 MB), \"f4.bin\" (larger than 4 MB) and 3 more."), "{text}");
        assert!(!text.contains("f5.bin"));
    }
}
