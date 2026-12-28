//! What a program can be started with, worked out before it is started. A
//! change made of two commands, such as removing a server and adding it again,
//! must not get half way because the second one cannot be started.

/// What `CreateProcess` takes, less the closing NUL.
const WINDOWS_LINE: usize = 32_766;
/// What `cmd.exe`, which runs a `.cmd` or `.bat`, takes in one line.
const BATCH_LINE: usize = 8_191;
/// What Linux takes in one argument, less the closing NUL.
const UNIX_ARGUMENT: usize = 131_071;
/// What the line a `.cmd` shim expands to holds besides its own two paths
/// and the arguments it passes on.
const SHIM_LINE: usize = 256;

fn is_batch(program: &str) -> bool {
    let end = program.len().checked_sub(4).and_then(|from| program.get(from..));
    end.is_some_and(|end| end.eq_ignore_ascii_case(".cmd") || end.eq_ignore_ascii_case(".bat"))
}

/// A share of another computer, a distribution's share, or a long-form path:
/// `cmd.exe` cannot have any of them as its folder.
fn is_network_folder(path: &str) -> bool {
    path.chars().take(2).filter(|c| matches!(c, '\\' | '/')).count() == 2
}

/// How long the standard library writes one argument of an ordinary program,
/// in UTF-16 units: quoted when it holds a blank, with the backslashes before
/// a quote doubled.
fn quoted_length(arg: &str) -> usize {
    let quote = arg.is_empty() || arg.contains([' ', '\t']);
    let (mut length, mut backslashes) = (0, 0);
    for c in arg.chars() {
        if c == '"' {
            length += backslashes + 1;
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
        length += c.len_utf16();
    }
    if quote { length + backslashes + 2 } else { length }
}

/// The same for an argument of a `.cmd` or `.bat`: as written on the line for
/// `cmd.exe`, and as the script passes it on. Quotes are doubled, and every
/// `%` is written as eight characters that `cmd.exe` turns back into one.
fn batch_lengths(arg: &str) -> (usize, usize) {
    const PLAIN: &str = r"#$*+-./:?@\_";
    let quote =
        arg.is_empty() || arg.ends_with('\\') || arg.chars().any(|c| c.is_control() || (c.is_ascii() && !c.is_ascii_alphanumeric() && !PLAIN.contains(c)));
    let (mut length, mut percents, mut backslashes) = (0, 0, 0);
    for c in arg.chars() {
        match c {
            '"' => length += backslashes + 1,
            '%' | '\r' => percents += 1,
            _ => {}
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
        length += c.len_utf16();
    }
    if quote {
        length += backslashes + 2;
    }
    (length + percents * 7, length)
}

/// Whether the line for a `.cmd` or `.bat` fits, both as `cmd.exe` is given it
/// and as the script writes it again for the program behind it.
fn batch_fits(program: &str, args: &[String]) -> bool {
    let path = program.encode_utf16().count();
    // `cmd.exe /e:ON /v:OFF /d /c ""<program>" <arguments>"`
    let mut given = r#"cmd.exe /e:ON /v:OFF /d /c """""#.len() + path;
    let mut passed_on = SHIM_LINE + 2 * path;
    for arg in args {
        let (written, passed) = batch_lengths(arg);
        given += 1 + written;
        passed_on += 1 + passed;
    }
    given <= BATCH_LINE && passed_on <= BATCH_LINE
}

/// Why `program` cannot be started with `args` in the folder `cwd`, if it
/// cannot. `windows` says which system's rules hold.
pub(crate) fn cannot_start(windows: bool, program: &str, args: &[String], cwd: Option<&str>) -> Option<String> {
    let too_long =
        "Nothing was started: the command is too long for this system to pass on. This happens with a very large entry; change it by editing its file instead.";
    if !windows {
        return args.iter().any(|arg| arg.len() > UNIX_ARGUMENT).then(|| too_long.to_owned());
    }
    if !is_batch(program) {
        // The program's name is always quoted.
        let length = program.encode_utf16().count() + 2 + args.iter().map(|arg| 1 + quoted_length(arg)).sum::<usize>();
        return (length > WINDOWS_LINE).then(|| too_long.to_owned());
    }
    if cwd.is_some_and(is_network_folder) {
        return Some(
            "Nothing was started: this folder is on the network or inside WSL, and Windows cannot run a .cmd file there; it would run it in the Windows folder instead. Connect a network share as a drive letter, or add a WSL folder under its WSL environment."
                .to_owned(),
        );
    }
    if args.iter().any(|arg| arg.contains(['\r', '\n', '\0'])) {
        return Some("Nothing was started: a value holds a line break, which Windows cannot pass to a .cmd file.".to_owned());
    }
    (!batch_fits(program, args)).then(|| too_long.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn a_batch_file_is_not_started_in_a_folder_that_begins_with_two_separators() {
        let folders =
            [r"\\server\share\app", "//server/share/app", r"\/server/share", r"/\server\share", r"\\wsl.localhost\Ubuntu\home\me", r"\\?\UNC\server\share"];
        for folder in folders {
            for program in [r"C:\npm\claude.cmd", r"C:\npm\CLAUDE.BAT"] {
                let why = cannot_start(true, program, &[], Some(folder)).unwrap_or_else(|| panic!("{program} in {folder}"));
                assert!(why.contains(".cmd") && why.starts_with("Nothing was started"), "{why}");
            }
            // Other programs take such a folder, and other systems have no `.cmd`.
            assert_eq!(cannot_start(true, r"C:\bin\claude.exe", &[], Some(folder)), None, "{folder}");
            assert_eq!(cannot_start(false, "/usr/bin/claude.cmd", &[], Some(folder)), None, "{folder}");
        }
        for folder in [r"C:\work\app", r"Z:\app", r"\app", "/work"] {
            assert_eq!(cannot_start(true, r"C:\npm\claude.cmd", &[], Some(folder)), None, "{folder}");
        }
    }

    #[test]
    fn arguments_are_measured_as_windows_will_get_them() {
        assert_eq!(quoted_length("plain"), 5);
        assert_eq!(quoted_length(""), 2);
        assert_eq!(quoted_length("a b"), 5);
        // `a\"b` without quotes around it, and a doubled backslash before the closing one.
        assert_eq!(quoted_length(r#"a\"b"#), 6);
        assert_eq!(quoted_length(r"a b\"), 7);
        assert_eq!(batch_lengths("plain"), (5, 5));
        assert_eq!(batch_lengths(r#"a"b"#), (6, 6));
        assert_eq!(batch_lengths("%20"), (12, 5));
        // `"a\\"`: the backslash is doubled in front of the closing quote.
        assert_eq!(batch_lengths(r"a\"), (5, 5));
    }

    #[test]
    fn a_line_that_is_too_long_is_refused_before_it_is_started() {
        let long = |text: &str, times: usize| args(&["mcp", "add-json", "a", &text.repeat(times), "-s", "user"]);
        let refused = |program: &str, arguments: &[String]| cannot_start(true, program, arguments, None).is_some();
        assert!(!refused(r"C:\npm\claude.cmd", &long("x", 7500)));
        assert!(refused(r"C:\npm\claude.cmd", &long("x", 8100)));
        // 800 percent signs are 6,400 characters more on the line for `cmd.exe`.
        assert!(!refused(r"C:\npm\claude.cmd", &long("%20", 600)));
        assert!(refused(r"C:\npm\claude.cmd", &long("%20", 900)));
        assert!(refused(r"C:\npm\claude.cmd", &long("\"", 4100)));
        assert!(!refused(r"C:\bin\claude.exe", &long("x", 32_000)));
        assert!(refused(r"C:\bin\claude.exe", &long("x", 32_800)));
        assert!(refused(r"C:\bin\claude.exe", &long("\"", 16_400)));
        assert!(refused(r"C:\npm\claude.cmd", &args(&["a\nb"])));
        assert!(!refused(r"C:\bin\claude.exe", &args(&["a\nb"])));
        assert_eq!(cannot_start(false, "claude", &long("x", 100_000), None), None);
        assert!(cannot_start(false, "claude", &long("x", 140_000), None).is_some());
    }
}
