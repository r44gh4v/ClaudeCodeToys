//! Where Claude Code keeps a project's auto memory: the rules that need no
//! file system. The folder belongs to the project's git repository, so the
//! files git itself writes to point from one place to another are read here.

use crate::pathutil::{PathStyle, is_absolute, join};

/// A project folder name longer than this is cut there and given a hash.
pub const MAX_PROJECT_NAME: usize = 200;

/// The path a `.git` file points at, from the text of the file.
pub fn git_dir_line(text: &str) -> Option<&str> {
    let path = text.lines().next()?.strip_prefix("gitdir:")?.trim();
    (!path.is_empty()).then_some(path)
}

/// Whether a path starts with two separators, the way one that names another
/// computer does. Refused on every system: nothing that is followed here needs it.
pub fn leads_off(path: &str) -> bool {
    let mut chars = path.chars();
    matches!(chars.next(), Some('/' | '\\')) && matches!(chars.next(), Some('/' | '\\'))
}

/// Where a path written in one of git's files leads from `base`, the folder it
/// is relative to. `None` for one that is not followed: it names another
/// computer (or, on Windows, another WSL distribution, which is named the same
/// way), or it cannot be a path of this system.
pub fn followed(style: PathStyle, base: &str, written: &str) -> Option<String> {
    if written.is_empty() || written.chars().any(char::is_control) || leads_off(written) {
        return None;
    }
    // On Windows a path from the root of "the current drive" means nothing here.
    if style == PathStyle::Windows && written.starts_with(['/', '\\']) {
        return None;
    }
    let path = join(style, base, &[written]);
    is_absolute(style, &path).then_some(path)
}

/// The folder a setting such as `autoMemoryDirectory` names: a full path, or
/// one that starts with `~/`. The error says why it cannot be used.
pub fn named_folder(style: PathStyle, home: &str, value: &str) -> Result<String, &'static str> {
    if value.chars().any(char::is_control) {
        return Err("it holds characters that cannot be part of a folder name");
    }
    if leads_off(value) {
        return Err("it names another computer");
    }
    if let Some(rest) = value.strip_prefix("~/") {
        if home.is_empty() {
            return Err("the home folder is not known here");
        }
        // A separator straight after `~/` would start from the root instead.
        let rest = rest.trim_start_matches(['/', '\\']);
        return Ok(join(style, home, &[rest]));
    }
    if is_absolute(style, value) { Ok(join(style, value, &[])) } else { Err("it is not a full path and does not start with ~/") }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    fn a_git_file_names_one_path() {
        assert_eq!(git_dir_line("gitdir: ../.git/modules/sub\n"), Some("../.git/modules/sub"));
        assert_eq!(git_dir_line("gitdir: C:/work/app/.git/worktrees/fix\r\n"), Some("C:/work/app/.git/worktrees/fix"));
        for other in ["", "gitdir: \n", "ref: refs/heads/main\n", "\ngitdir: /x\n"] {
            assert_eq!(git_dir_line(other), None, "{other:?}");
        }
    }

    #[test]
    fn a_path_that_leaves_the_computer_is_not_followed() {
        for style in [PathStyle::Posix, PathStyle::Windows] {
            for written in ["//server/share/x", r"\\server\share\x", r"\/server\x", r"\\wsl.localhost\Other\home", "//wsl$/Other/x", "a\nb", ""] {
                assert_eq!(followed(style, "/work/app", written), None, "{written:?}");
            }
        }
        assert_eq!(followed(PathStyle::Posix, "/work/fix", "../app/.git/worktrees/fix"), Some("/work/app/.git/worktrees/fix".into()));
        assert_eq!(followed(PathStyle::Windows, r"C:\work\fix", "C:/work/app/.git"), Some(r"C:\work\app\.git".into()));
        assert_eq!(followed(PathStyle::Windows, r"C:\work\fix", "/home/me/app/.git"), None);
        assert_eq!(followed(PathStyle::Windows, r"\\wsl.localhost\Ubuntu\fix", "../app/.git"), Some(r"\\wsl.localhost\Ubuntu\app\.git".into()));
    }

    #[test]
    fn a_chosen_folder_is_a_full_path_or_under_the_home_folder() {
        let posix = |value| named_folder(PathStyle::Posix, "/home/me", value);
        assert_eq!(posix("~/notes"), Ok("/home/me/notes".into()));
        assert_eq!(posix("~//etc"), Ok("/home/me/etc".into()));
        assert_eq!(posix("~/"), Ok("/home/me".into()));
        assert_eq!(posix("/srv/notes/../memory"), Ok("/srv/memory".into()));
        for refused in ["notes", "$HOME/notes", "~other/notes", "//server/notes", "", "a\0b"] {
            assert!(posix(refused).is_err(), "{refused:?}");
        }
        assert_eq!(named_folder(PathStyle::Windows, r"C:\People\me", "~/notes"), Ok(r"C:\People\me\notes".into()));
        assert!(named_folder(PathStyle::Windows, r"C:\People\me", r"\notes").is_err());
    }
}
