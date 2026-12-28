//! Finding the program a hook, status line or MCP server names, without
//! running anything: the text is read, and the folders on the `PATH` are
//! looked into.
//!
//! When in doubt there is no finding. A shell builtin, a variable, a relative
//! path or a `PATH` that is not known all count as "cannot say".

use cct_contracts::dto::{EnvironmentInfo, OsFamily, PathStyle};
use cct_domain::pathutil::join;

use crate::ports::{EnvFs, PortError};

/// Words a shell runs itself, which are no file to look for.
const BUILTINS: &[&str] = &[
    "[",
    "alias",
    "bg",
    "bind",
    "break",
    "builtin",
    "caller",
    "case",
    "cd",
    "compgen",
    "complete",
    "compopt",
    "coproc",
    "dirs",
    "disown",
    "enable",
    "fg",
    "getopts",
    "hash",
    "help",
    "history",
    "jobs",
    "logout",
    "mapfile",
    "popd",
    "pushd",
    "readarray",
    "readonly",
    "select",
    "shopt",
    "suspend",
    "times",
    "command",
    "continue",
    "declare",
    "do",
    "done",
    "echo",
    "elif",
    "else",
    "esac",
    "eval",
    "exec",
    "exit",
    "export",
    "false",
    "fi",
    "for",
    "function",
    "if",
    "kill",
    "let",
    "local",
    "printf",
    "pwd",
    "read",
    "return",
    "set",
    "shift",
    "source",
    "test",
    "then",
    "time",
    "trap",
    "true",
    "type",
    "ulimit",
    "umask",
    "unset",
    "until",
    "wait",
    "while",
];

/// Tools that come with Git Bash, which runs hooks on Windows, and are not on
/// the Windows `PATH`.
const GIT_BASH_TOOLS: &[&str] = &[
    "awk",
    "basename",
    "bash",
    "cat",
    "chmod",
    "cmp",
    "cp",
    "curl",
    "cut",
    "date",
    "dirname",
    "du",
    "env",
    "expr",
    "find",
    "grep",
    "gzip",
    "head",
    "less",
    "ln",
    "ls",
    "md5sum",
    "mkdir",
    "mktemp",
    "mv",
    "perl",
    "rm",
    "rmdir",
    "sed",
    "seq",
    "sh",
    "sha256sum",
    "sleep",
    "sort",
    "stat",
    "tail",
    "tar",
    "tee",
    "touch",
    "tr",
    "uname",
    "uniq",
    "wc",
    "which",
    "xargs",
];

/// The program a command line starts with, when it can be told for sure.
pub fn first_program(command: &str) -> Option<String> {
    let mut rest = command.trim_start();
    loop {
        let (word, tail) = match rest.chars().next()? {
            quote @ ('"' | '\'') => {
                let (word, tail) = rest[1..].split_once(quote)?;
                (word, tail)
            }
            _ => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        // `NAME=value program` sets a variable for the program.
        let assignment = word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        if assignment && !word.contains(['"', '\'', '$', '`', '(']) {
            rest = tail.trim_start();
            continue;
        }
        let unclear =
            word.is_empty() || word.contains(['$', '%', '~', '(', ')', ';', '|', '&', '<', '>', '`', '{', '}', '[', ']', '*', '?', '!', '#', '=', '"', '\'']);
        return (!unclear && !BUILTINS.contains(&word) && word != "." && word != ":").then(|| word.to_owned());
    }
}

/// Whether a hook or status line program is one the shell brings along, so
/// that its absence from the `PATH` says nothing.
pub fn shell_brings(env: &EnvironmentInfo, program: &str) -> bool {
    let cmdlet = program
        .split_once('-')
        .is_some_and(|(verb, noun)| verb.starts_with(|c: char| c.is_ascii_uppercase()) && noun.starts_with(|c: char| c.is_ascii_uppercase()));
    env.os == OsFamily::Windows && (cmdlet || GIT_BASH_TOOLS.contains(&program))
}

/// What looking for a program came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lookup {
    Found,
    /// Certainly not there.
    Missing,
    /// It could not be looked for, so nothing is known.
    Unsure,
    /// Not one this check looks for: where it is depends on the folder a
    /// command runs in, or it is a Windows program named inside WSL.
    Skipped,
}

pub async fn look_up(fs: &dyn EnvFs, env: &EnvironmentInfo, search_path: Option<&str>, program: &str) -> Lookup {
    let windows = env.os == OsFamily::Windows;
    let endings: &[&str] = if windows { &["", ".exe", ".cmd", ".bat", ".com"] } else { &[""] };
    let absolute = match env.path_style {
        PathStyle::Windows => program.starts_with("\\\\") || program.get(1..3).is_some_and(|rest| rest == ":\\" || rest == ":/"),
        PathStyle::Posix => program.starts_with('/'),
    };
    // A distribution can run Windows programs, which its folders do not show.
    if env.wsl.is_some() && program.to_ascii_lowercase().ends_with(".exe") {
        return Lookup::Skipped;
    }
    let candidates: Vec<String> = if absolute {
        vec![program.to_owned()]
    } else if program.contains(['/', '\\']) {
        return Lookup::Skipped;
    } else {
        let Some(search_path) = search_path else { return Lookup::Unsure };
        let separator = if windows { ';' } else { ':' };
        search_path.split(separator).map(str::trim).filter(|dir| !dir.is_empty()).map(|dir| join(env.path_style, dir, &[program])).collect()
    };
    // A folder left alone because it is on another computer does not end the
    // search: the program may well be in a later one.
    let (mut unsure, mut left_alone) = (false, false);
    for candidate in candidates {
        for ending in endings {
            match fs.stat(env, &format!("{candidate}{ending}")).await {
                Ok(stat) if stat.is_file => return Lookup::Found,
                Ok(_) => {}
                // On another computer, which this never asks.
                Err(PortError::Elsewhere(_)) => left_alone = true,
                Err(_) => unsure = true,
            }
        }
    }
    match (left_alone, unsure) {
        (true, _) => Lookup::Skipped,
        (false, true) => Lookup::Unsure,
        (false, false) => Lookup::Missing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{MemoryFs, linux_env};

    #[test]
    fn only_a_plain_program_is_read_from_a_command() {
        assert_eq!(first_program("prettier --write .").as_deref(), Some("prettier"));
        assert_eq!(first_program("  MODE=1 node x.js").as_deref(), Some("node"));
        assert_eq!(first_program("\"C:/Program Files/x/y.exe\" -a").as_deref(), Some("C:/Program Files/x/y.exe"));
        for unclear in [
            "",
            "cd /tmp && make",
            "$CLAUDE_PROJECT_DIR/x.sh",
            "\"$CLAUDE_PROJECT_DIR\"/x.sh",
            "~/x.sh",
            "if true; then x; fi",
            "(a; b)",
            "FOO=$(date) x",
            "echo hi",
            "shopt -s nullglob; ./lint.sh",
            "pushd frontend && npm test",
            "readonly MODE; mapfile -t x",
        ] {
            assert_eq!(first_program(unclear), None, "{unclear}");
        }
    }

    #[tokio::test]
    async fn a_search_path_folder_on_another_computer_does_not_end_the_search() {
        let env = EnvironmentInfo { os: OsFamily::Windows, path_style: PathStyle::Windows, ..linux_env() };
        let fs = MemoryFs::new();
        fs.put(&env, r"C:\bin\tool.exe", "");
        fs.on_another_computer(r"\\server\tools");
        let path = Some(r"\\server\tools;C:\bin");
        assert_eq!(look_up(&fs, &env, path, "tool").await, Lookup::Found);
        // It may be in the folder that was left alone, so it is not said to be missing.
        assert_eq!(look_up(&fs, &env, path, "absent").await, Lookup::Skipped);
    }
}
