//! Path arithmetic that does not depend on the operating system the app runs
//! on. The host may be Windows while the path belongs to a WSL distribution,
//! so `std::path` (which follows the host's rules) cannot be used.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum PathStyle {
    Windows,
    Posix,
}

impl PathStyle {
    pub fn separator(self) -> char {
        match self {
            PathStyle::Windows => '\\',
            PathStyle::Posix => '/',
        }
    }

    fn is_sep(self, c: char) -> bool {
        match self {
            PathStyle::Windows => c == '\\' || c == '/',
            PathStyle::Posix => c == '/',
        }
    }
}

/// Splits a path into its root prefix (`C:\`, `\\server\share\`, `/` or
/// empty for relative paths) and the remainder.
fn split_root(style: PathStyle, path: &str) -> (String, &str) {
    match style {
        PathStyle::Posix => match path.strip_prefix('/') {
            Some(rest) => ("/".to_owned(), rest.trim_start_matches('/')),
            None => (String::new(), path),
        },
        PathStyle::Windows => {
            let bytes = path.as_bytes();
            // UNC: \\server\share\...
            if bytes.len() >= 2 && style.is_sep(bytes[0] as char) && style.is_sep(bytes[1] as char) {
                let rest = &path[2..];
                let mut parts = rest.splitn(3, |c| style.is_sep(c));
                let server = parts.next().unwrap_or("");
                let share = parts.next().unwrap_or("");
                let tail = parts.next().unwrap_or("");
                return (format!("\\\\{server}\\{share}\\"), tail);
            }
            // Drive: C:\...
            if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
                let drive = (bytes[0] as char).to_ascii_uppercase();
                let rest = &path[2..];
                return if rest.starts_with(|c| style.is_sep(c)) {
                    (format!("{drive}:\\"), rest.trim_start_matches(|c| style.is_sep(c)))
                } else {
                    (format!("{drive}:"), rest)
                };
            }
            match path.strip_prefix(|c| style.is_sep(c)) {
                Some(rest) => ("\\".to_owned(), rest),
                None => (String::new(), path),
            }
        }
    }
}

/// True for a Windows path that names another computer or a device
/// (`\\server\share`, `\\?\...`, `\\.\...`, `\??\...`), in either slash
/// style. Merely looking at such a path makes Windows connect to that
/// computer and sign in to it, so a path a file names is checked with this
/// before anything touches it. Elsewhere two leading slashes are an ordinary
/// path.
pub fn is_network(style: PathStyle, path: &str) -> bool {
    if style != PathStyle::Windows {
        return false;
    }
    let lead: Vec<char> = path.chars().take(4).map(|c| if c == '/' { '\\' } else { c }).collect();
    lead.starts_with(&['\\', '\\']) || lead == ['\\', '?', '?', '\\']
}

pub fn is_absolute(style: PathStyle, path: &str) -> bool {
    let (root, _) = split_root(style, path);
    match style {
        PathStyle::Posix => root == "/",
        PathStyle::Windows => root.ends_with('\\') && root.len() > 1,
    }
}

/// Resolves `.` and `..`, collapses repeated separators and uses the style's
/// separator. `..` never climbs above the root.
pub fn normalize(style: PathStyle, path: &str) -> String {
    let (root, rest) = split_root(style, path);
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split(|c| style.is_sep(c)) {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else if root.is_empty() {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let sep = style.separator().to_string();
    let joined = parts.join(&sep);
    if root.is_empty() {
        if joined.is_empty() { ".".to_owned() } else { joined }
    } else if joined.is_empty() {
        // Keep "/" and "C:\" as they are; trim nothing.
        root
    } else {
        format!("{root}{joined}")
    }
}

/// Joins `parts` onto `base`. An absolute part replaces everything before it.
pub fn join(style: PathStyle, base: &str, parts: &[&str]) -> String {
    let mut current = base.to_owned();
    for part in parts {
        if is_absolute(style, part) || current.is_empty() {
            current = (*part).to_owned();
        } else {
            if !current.ends_with(|c| style.is_sep(c)) {
                current.push(style.separator());
            }
            current.push_str(part);
        }
    }
    normalize(style, &current)
}

pub fn parent(style: PathStyle, path: &str) -> Option<String> {
    let normal = normalize(style, path);
    let (root, rest) = split_root(style, &normal);
    if rest.is_empty() {
        return None;
    }
    match rest.rfind(|c| style.is_sep(c)) {
        Some(idx) => Some(format!("{root}{}", &rest[..idx])),
        None if root.is_empty() => None,
        None => Some(root),
    }
}

pub fn file_name(style: PathStyle, path: &str) -> &str {
    let trimmed = path.trim_end_matches(|c| style.is_sep(c));
    match trimmed.rfind(|c| style.is_sep(c)) {
        Some(idx) => &trimmed[idx + 1..],
        None => trimmed,
    }
}

/// True when `path` is `root` or lies inside it. Comparison is
/// case-insensitive for Windows paths. Both paths are normalised first, so
/// `..` segments cannot be used to escape.
pub fn is_within(style: PathStyle, path: &str, root: &str) -> bool {
    let path = normalize(style, path);
    let root = normalize(style, root);
    let (path_cmp, root_cmp) = match style {
        PathStyle::Windows => (path.to_lowercase(), root.to_lowercase()),
        PathStyle::Posix => (path, root),
    };
    if path_cmp == root_cmp {
        return true;
    }
    let root_with_sep = if root_cmp.ends_with(style.separator()) { root_cmp } else { format!("{root_cmp}{}", style.separator()) };
    path_cmp.starts_with(&root_with_sep)
}

/// True when both paths name the same place: equal once normalised, and
/// for Windows paths regardless of case.
pub fn same_path(style: PathStyle, a: &str, b: &str) -> bool {
    is_within(style, a, b) && is_within(style, b, a)
}

/// The path of `path` relative to `root`, using `/` separators, when it lies
/// inside `root`.
pub fn relative_to(style: PathStyle, path: &str, root: &str) -> Option<String> {
    if !is_within(style, path, root) {
        return None;
    }
    let path = normalize(style, path);
    let root = normalize(style, root);
    let rest = &path[root.len().min(path.len())..];
    Some(rest.trim_start_matches(|c| style.is_sep(c)).replace('\\', "/"))
}

/// Converts a Windows drive path to the WSL mount path (`C:\a\b` →
/// `/mnt/c/a/b`). Returns `None` for UNC and relative paths.
pub fn windows_to_wsl_mount(path: &str) -> Option<String> {
    let normal = normalize(PathStyle::Windows, path);
    let bytes = normal.as_bytes();
    if bytes.len() >= 3 && bytes[1] == b':' && bytes[2] == b'\\' {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let rest = normal[3..].replace('\\', "/");
        Some(if rest.is_empty() { format!("/mnt/{drive}") } else { format!("/mnt/{drive}/{rest}") })
    } else {
        None
    }
}

/// The distribution and the path inside it that a share path of WSL names,
/// in either spelling of the share.
pub fn unc_to_wsl(path: &str) -> Option<(String, String)> {
    let path = path.replace('\\', "/");
    let mut rest = path.strip_prefix("//")?;
    // The long form, `\\?\UNC\server\share`, names the same place.
    if let Some(long) = rest.strip_prefix("?/")
        && long.get(..4).is_some_and(|prefix| prefix.eq_ignore_ascii_case("UNC/"))
    {
        rest = &long[4..];
    }
    let mut parts = rest.splitn(3, '/');
    let server = parts.next()?;
    if !server.eq_ignore_ascii_case("wsl.localhost") && !server.eq_ignore_ascii_case("wsl$") {
        return None;
    }
    let distro = parts.next().filter(|distro| !distro.is_empty())?;
    let inside = normalize(PathStyle::Posix, &format!("/{}", parts.next().unwrap_or("")));
    Some((distro.to_owned(), inside))
}

/// The Windows UNC path that exposes a path inside a WSL distribution, or
/// `None` when Windows would read it as another file: in a Linux name `\` is an
/// ordinary character, `:` starts a stream on Windows, and a dot or space at
/// the end is dropped.
pub fn wsl_to_unc(distro: &str, posix_path: &str) -> Option<String> {
    let normal = normalize(PathStyle::Posix, posix_path);
    if normal.split('/').any(|part| part.contains(['\\', ':']) || (part != "." && part.ends_with(['.', ' ']))) {
        return None;
    }
    let tail = normal.trim_start_matches('/').replace('/', "\\");
    Some(if tail.is_empty() { format!("\\\\wsl.localhost\\{distro}\\") } else { format!("\\\\wsl.localhost\\{distro}\\{tail}") })
}

#[cfg(test)]
mod tests {
    use super::PathStyle::{Posix, Windows};
    use super::*;

    #[test]
    fn normalizes_posix() {
        assert_eq!(normalize(Posix, "/home//me/./x/../y/"), "/home/me/y");
        assert_eq!(normalize(Posix, "/../.."), "/");
        assert_eq!(normalize(Posix, "a/../../b"), "../b");
        assert_eq!(normalize(Posix, ""), ".");
    }

    #[test]
    fn normalizes_windows() {
        assert_eq!(normalize(Windows, "c:/Users/me\\.claude\\..\\x"), "C:\\Users\\me\\x");
        assert_eq!(normalize(Windows, "C:\\"), "C:\\");
        assert_eq!(normalize(Windows, "C:\\..\\.."), "C:\\");
        assert_eq!(normalize(Windows, "\\\\wsl.localhost\\Ubuntu\\home\\me\\..\\x"), "\\\\wsl.localhost\\Ubuntu\\home\\x");
    }

    #[test]
    fn joins_and_parents() {
        assert_eq!(join(Posix, "/home/me", &[".claude", "settings.json"]), "/home/me/.claude/settings.json");
        assert_eq!(join(Windows, "C:\\Users\\Jörg Müller", &[".claude"]), "C:\\Users\\Jörg Müller\\.claude");
        assert_eq!(join(Posix, "/a", &["/b"]), "/b");
        assert_eq!(parent(Posix, "/a/b").as_deref(), Some("/a"));
        assert_eq!(parent(Posix, "/a").as_deref(), Some("/"));
        assert_eq!(parent(Posix, "/"), None);
        assert_eq!(parent(Windows, "C:\\a").as_deref(), Some("C:\\"));
        assert_eq!(file_name(Windows, "C:\\a\\b.json"), "b.json");
        assert_eq!(file_name(Posix, "/a/b/"), "b");
    }

    #[test]
    fn containment_resists_traversal() {
        assert!(is_within(Posix, "/home/me/.claude/x.json", "/home/me/.claude"));
        assert!(!is_within(Posix, "/home/me/.claude/../.ssh/id", "/home/me/.claude"));
        assert!(!is_within(Posix, "/home/me/.claude-evil/x", "/home/me/.claude"));
        assert!(is_within(Windows, "c:\\users\\ME\\.claude\\a", "C:\\Users\\me\\.claude"));
        assert!(!is_within(Windows, "C:\\Users\\me\\.claude\\..\\..\\x", "C:\\Users\\me\\.claude"));
        assert_eq!(relative_to(Windows, "C:\\p\\.claude\\agents\\a.md", "C:\\p").as_deref(), Some(".claude/agents/a.md"));
        assert_eq!(relative_to(Posix, "/x", "/p"), None);
    }

    #[test]
    fn same_path_ignores_spelling_but_not_place() {
        assert!(same_path(Posix, "/a/b/../c/", "/a/c"));
        assert!(!same_path(Posix, "/a/C", "/a/c"), "Linux names differ by case");
        assert!(!same_path(Posix, "/a/c/d", "/a/c"));
        assert!(same_path(Windows, "c:\\Users\\ME\\x", "C:/users/me/X"));
        assert!(!same_path(Windows, "C:\\a\\b", "C:\\a"));
    }

    #[test]
    fn reads_a_share_path_of_wsl_in_every_spelling() {
        let found = |path: &str| unc_to_wsl(path).map(|(distro, inside)| format!("{distro}:{inside}"));
        for spelling in [
            "\\\\wsl.localhost\\Ubuntu\\home\\me\\app",
            "\\\\WSL.LocalHost\\Ubuntu\\home\\me\\app\\",
            "\\\\wsl$\\Ubuntu\\home\\me\\app",
            "//wsl$/Ubuntu/home/me/app",
            "//wsl.localhost/Ubuntu\\home/me/x/../app",
            "\\\\?\\UNC\\wsl.localhost\\Ubuntu\\home\\me\\app",
        ] {
            assert_eq!(found(spelling).as_deref(), Some("Ubuntu:/home/me/app"), "{spelling}");
        }
        assert_eq!(found("\\\\wsl.localhost\\Ubuntu-24.04").as_deref(), Some("Ubuntu-24.04:/"));
        for other in ["\\\\server\\share\\x", "\\\\wsl.localhost\\", "\\\\wsl.localhost", "C:\\wsl$\\Ubuntu", "/home/me", "//wsl.localhost.evil/Ubuntu/x", ""] {
            assert_eq!(found(other), None, "{other}");
        }
    }

    #[test]
    fn knows_a_path_on_another_computer() {
        for path in
            [r"\\server\share\x", "//server/share/x", r"\/server\share", r"\\?\UNC\server\share", r"\\.\pipe\x", r"\??\UNC\server\share", r"\\host@80\x"]
        {
            assert!(is_network(Windows, path), "{path}");
            assert!(!is_network(Posix, path), "{path}");
        }
        for path in [r"C:\x", r"\x\y", "x/y", "", r"\?x"] {
            assert!(!is_network(Windows, path), "{path}");
        }
    }

    #[test]
    fn converts_between_windows_and_wsl() {
        assert_eq!(windows_to_wsl_mount("D:\\My Projects\\app").as_deref(), Some("/mnt/d/My Projects/app"));
        assert_eq!(windows_to_wsl_mount("C:\\").as_deref(), Some("/mnt/c"));
        assert_eq!(windows_to_wsl_mount("\\\\server\\share\\x"), None);
        assert_eq!(wsl_to_unc("Ubuntu", "/home/me/.claude").as_deref(), Some("\\\\wsl.localhost\\Ubuntu\\home\\me\\.claude"));
        assert_eq!(wsl_to_unc("Ubuntu", "/").as_deref(), Some("\\\\wsl.localhost\\Ubuntu\\"));
        for misread in [r"/home/me/.claude/a\..\..\.ssh\id", "/home/me/a:b", "/home/me/dir./file", "/home/me/file "] {
            assert_eq!(wsl_to_unc("Ubuntu", misread), None, "{misread}");
        }
    }
}
