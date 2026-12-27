//! Paths inside the app's own data folder.
//!
//! The app keeps a few files of its own next to its database: user themes
//! and document templates. They are addressed by a path relative to the
//! data folder, such as `themes/harbour/theme.css`. This module decides
//! which such paths are acceptable, so that no caller can reach outside the
//! folder or name something the operating system treats specially.

/// Longest relative path accepted.
pub const MAX_PATH_CHARS: usize = 200;
/// Longest single name in a path.
pub const MAX_PART_CHARS: usize = 80;

/// Names Windows reserves for devices, with or without an extension.
const DEVICE_NAMES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7",
    "lpt8", "lpt9",
];

/// Checks a path relative to the data folder and returns its parts. A path
/// is plain names joined by `/`: no leading `/`, no drive, no `\`, no `.`
/// or `..`, no hidden names, and only letters, digits, `-`, `_` and `.`.
pub fn relative_parts(path: &str) -> Result<Vec<&str>, String> {
    if path.is_empty() || path.chars().count() > MAX_PATH_CHARS {
        return Err(format!("\"{path}\" is not a usable path inside the data folder."));
    }
    if path.starts_with('/') || path.contains(['\\', ':']) {
        return Err(format!("\"{path}\" must be relative to the data folder."));
    }
    let parts: Vec<&str> = path.split('/').collect();
    for part in &parts {
        let device = part.split('.').next().is_some_and(|stem| DEVICE_NAMES.contains(&stem.to_ascii_lowercase().as_str()));
        let plain = !part.is_empty()
            && part.len() <= MAX_PART_CHARS
            && !part.starts_with('.')
            // Windows drops a trailing dot, so "theme.css." would name "theme.css".
            && !part.ends_with('.')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && !device;
        if !plain {
            return Err(format!("\"{path}\" contains \"{part}\", which is not a usable name inside the data folder."));
        }
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_relative_paths_are_accepted() {
        assert_eq!(relative_parts("themes/harbour/theme.css"), Ok(vec!["themes", "harbour", "theme.css"]));
        assert_eq!(relative_parts("templates/output-style/terse_v2.md"), Ok(vec!["templates", "output-style", "terse_v2.md"]));
        assert_eq!(relative_parts("themes"), Ok(vec!["themes"]));
    }

    #[test]
    fn paths_that_leave_the_folder_or_trick_the_system_are_refused() {
        for path in [
            "",
            "/etc/passwd",
            "../outside",
            "themes/../../outside",
            "themes/./x",
            "themes//x",
            "themes/x/",
            "C:/Windows",
            "C:theme.css",
            r"themes\..\x",
            "themes/.hidden",
            "themes/theme.css.",
            "themes/con",
            "themes/NUL.json",
            "themes/lpt1.css",
            "themes/with space",
            "themes/ünïcödé",
            "themes/a\u{0}b",
            "themes/x%2e%2e",
            &format!("themes/{}", "a".repeat(81)),
            &"a/".repeat(101),
        ] {
            assert!(relative_parts(path).is_err(), "{path:?} should be refused");
        }
    }
}
