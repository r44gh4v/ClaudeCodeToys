//! Building `claude` command lines from registry metadata.

use cct_contracts::dto::{CapabilityEntry, CapabilityKind, ChangeWarning, ComposeArgs, ComposedCommand, Severity, ShellKind, ValueType};
use cct_contracts::error::{ApiError, ApiResult};
use cct_domain::registry::{ValueProblem, check_value};
use serde_json::Value as Json;

use crate::registry::unknown_entry;

/// Composes a command from the options the user selected. The option list
/// comes from the registry, so flags from a newer CLI work without changes
/// here.
pub fn compose(entries: &[CapabilityEntry], args: &ComposeArgs) -> ApiResult<ComposedCommand> {
    let mut argv: Vec<String> = vec!["claude".to_owned()];
    for part in &args.command_path {
        if part.is_empty() || part.starts_with('-') || !part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err(ApiError::invalid("The command name is not valid."));
        }
        argv.push(part.clone());
    }
    let mut warnings = Vec::new();
    let options_start = argv.len();
    // Set when an option could take the words after it as more of its values.
    let mut open_ended = false;

    for selection in &args.selections {
        let entry = entries.iter().find(|e| e.id == selection.id && e.kind == CapabilityKind::CliOption).ok_or_else(|| unknown_entry(&selection.id))?;
        if entry.command_path != args.command_path {
            return Err(ApiError::invalid(format!("{} does not belong to this command.", entry.name)));
        }
        let value = checked_number(entry, &selection.value)?;
        let before = argv.len();
        push_option(&mut argv, entry, value.as_ref().unwrap_or(&selection.value))?;
        open_ended |= match entry.value.as_ref().map(|spec| &spec.value_type) {
            Some(ValueType::List { .. }) => argv.len() > before,
            Some(ValueType::OptionalString | ValueType::Unknown) | None => argv.len() == before + 1,
            Some(_) => false,
        };

        if let Some(notice) = &entry.deprecated {
            warnings.push(ChangeWarning {
                severity: Severity::Warning,
                code: "cli.deprecated".to_owned(),
                message: format!("{} is deprecated. {notice}", entry.name),
            });
        }
        if entry.name.contains("dangerously") {
            warnings.push(ChangeWarning {
                severity: Severity::Danger,
                code: "cli.dangerous-flag".to_owned(),
                message: format!("{} removes permission checks. Use it only inside a sandbox with no internet access.", entry.name),
            });
        }
        if let (Some(spec), Some(text)) = (&entry.value, selection.value.as_str())
            && spec.accepted_is_exhaustive
            && !spec.accepted.iter().any(|a| a.value == text)
        {
            warnings.push(ChangeWarning {
                severity: Severity::Warning,
                code: "cli.unlisted-value".to_owned(),
                message: format!("\"{text}\" is not one of the values {} lists.", entry.name),
            });
        }
        if !entry.understood {
            warnings.push(ChangeWarning {
                severity: Severity::Info,
                code: "cli.unverified-shape".to_owned(),
                message: format!("{} is not described by your installed version's help, so its value format could not be checked.", entry.name),
            });
        }
    }

    if args.positionals.iter().any(|positional| positional.contains('\0')) {
        return Err(ApiError::invalid("An argument contains an invalid character."));
    }
    // Repeating a flag does not end a list option (`--env`, `--add-dir`): it
    // would take a name or a prompt that follows. Those go before the options.
    let leading = if open_ended { args.positionals.iter().take_while(|positional| !positional.starts_with('-')).count() } else { 0 };
    let (before, after) = args.positionals.split_at(leading);
    argv.splice(options_start..options_start, before.iter().cloned());

    let mut flags_ended = false;
    for positional in after {
        // Without this, `-y` in the command of an MCP server would be read as
        // an option of `claude`.
        if positional.starts_with('-') && !flags_ended {
            argv.push("--".to_owned());
            flags_ended = true;
        }
        argv.push(positional.clone());
    }

    let command_line = command_line(&argv, args.shell)?;
    Ok(ComposedCommand { argv, command_line, warnings })
}

/// For an option that takes a number: the value as a number, checked
/// against the registry's limits. Text that reads as a number is accepted,
/// since a command line carries text anyway. `None` for other options.
fn checked_number(entry: &CapabilityEntry, value: &Json) -> ApiResult<Option<Json>> {
    let Some(spec) = entry.value.as_ref().filter(|spec| matches!(spec.value_type, ValueType::Number | ValueType::Integer)) else {
        return Ok(None);
    };
    let number = match value {
        // Read as JSON so "3" stays a whole number and is written back as 3, not 3.0.
        Json::String(text) => match serde_json::from_str::<serde_json::Number>(text.trim()).ok() {
            Some(number) => Json::Number(number),
            None if text.trim().is_empty() => return Err(ApiError::invalid(format!("{} needs a value.", entry.name))),
            None => return Err(ApiError::invalid(format!("{} takes a number, and \"{}\" is not one.", entry.name, text.trim()))),
        },
        other => other.clone(),
    };
    if let Some(problem) = check_value(spec, &number).into_iter().find(ValueProblem::blocks) {
        return Err(ApiError::invalid(problem.describe(&entry.name)));
    }
    Ok(Some(number))
}

fn scalar_text(value: &Json) -> Option<String> {
    match value {
        Json::String(text) => Some(text.clone()),
        Json::Number(number) => Some(number.to_string()),
        Json::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn push_option(argv: &mut Vec<String>, entry: &CapabilityEntry, value: &Json) -> ApiResult<()> {
    let name = entry.name.clone();
    let bad = || ApiError::invalid(format!("The value given for {} has the wrong type.", entry.name));
    let value_type = entry.value.as_ref().map(|spec| &spec.value_type);
    match value_type {
        Some(ValueType::Boolean) => match value {
            Json::Bool(true) => argv.push(name),
            Json::Bool(false) | Json::Null => {}
            _ => return Err(bad()),
        },
        Some(ValueType::List { .. }) => {
            let items: Vec<String> = match value {
                Json::Array(items) => items.iter().map(scalar_text).collect::<Option<Vec<_>>>().ok_or_else(bad)?,
                other => vec![scalar_text(other).ok_or_else(bad)?],
            };
            // One flag per value: a variadic flag followed by a prompt would
            // otherwise swallow the prompt as another value.
            for item in items.into_iter().filter(|item| !item.is_empty()) {
                argv.push(name.clone());
                argv.push(item);
            }
        }
        // A flag that may or may not take a value, or whose shape is unknown.
        Some(ValueType::OptionalString | ValueType::Unknown) | None => match value {
            Json::Null | Json::Bool(true) => argv.push(name),
            Json::Bool(false) => {}
            Json::String(text) if text.is_empty() => argv.push(name),
            other => {
                argv.push(name);
                argv.push(scalar_text(other).ok_or_else(bad)?);
            }
        },
        Some(_) => {
            let text = scalar_text(value).ok_or_else(bad)?;
            if text.is_empty() {
                return Err(ApiError::invalid(format!("{} needs a value.", entry.name)));
            }
            argv.push(name);
            argv.push(text);
        }
    }
    if argv.iter().any(|arg| arg.contains('\0')) {
        return Err(ApiError::invalid("An argument contains an invalid character."));
    }
    Ok(())
}

/// The line to type in `shell` to run `argv`, with every argument arriving
/// as it is here.
pub fn command_line(argv: &[String], shell: ShellKind) -> ApiResult<String> {
    if shell == ShellKind::Cmd && argv.iter().any(|arg| arg.contains(['\n', '\r'])) {
        return Err(ApiError::invalid("Command Prompt cannot take a line break inside an argument. Choose another shell, or write the text on one line."));
    }
    if shell == ShellKind::PowerShell && argv.iter().any(|arg| differs_by_edition(arg)) && opens_a_batch_file(argv) {
        return Err(ApiError::invalid(
            "PowerShell cannot pass this on safely: a quote after a backslash in an argument with spaces, together with & | < > or ^. Choose another shell.",
        ));
    }
    let line = argv.iter().map(|arg| quote(arg, shell)).collect::<Vec<_>>().join(" ");
    // Windows PowerShell and newer versions hand arguments to programs
    // differently. Asking for the old way, for this line only, makes the
    // quoting above come out the same in both.
    if shell == ShellKind::PowerShell && argv.iter().any(|arg| needs_own_quotes(arg)) {
        return Ok(format!("& {{ $PSNativeCommandArgumentPassing = 'Legacy'; {line} }}"));
    }
    Ok(line)
}

/// Arguments PowerShell would not pass on as they are: it drops an empty
/// one, loses the quotes inside one, and leaves `&` or `|` bare for a
/// batch file such as an npm `claude.cmd`.
fn needs_own_quotes(arg: &str) -> bool {
    arg.is_empty() || arg.contains(['"', '&', '|', '<', '>', '^']) || (arg.ends_with('\\') && arg.contains(char::is_whitespace))
}

/// Windows PowerShell and PowerShell 7 count the quotes in an argument to
/// decide whether to put their own around it, and only PowerShell 7 leaves
/// out one that follows a backslash. With such a quote and a space, no one
/// spelling suits both.
fn differs_by_edition(arg: &str) -> bool {
    arg.contains(r#"\""#) && arg.contains(char::is_whitespace)
}

/// Whether `cmd`, reading the PowerShell 7 spelling a second time for a
/// batch file, would find `& | < > ^` outside quotes and act on it.
fn opens_a_batch_file(argv: &[String]) -> bool {
    let mut quoted = false;
    argv.iter().any(|arg| {
        let text = if differs_by_edition(arg) {
            core_quote(arg)
        } else if needs_own_quotes(arg) {
            windows_quote(arg)
        } else {
            return false;
        };
        text.chars().any(|c| {
            quoted ^= c == '"';
            !quoted && matches!(c, '&' | '|' | '<' | '>' | '^')
        })
    })
}

/// The argument between double quotes, as Windows programs split their
/// command line. A quote inside is written twice rather than with a
/// backslash, so that `cmd` sees quotes in pairs when a batch file reads
/// the line a second time.
fn windows_quote(arg: &str) -> String {
    quoted_for_windows(arg, false)
}

/// As [`windows_quote`], for PowerShell 7: a quote that follows backslashes
/// is written with one more backslash, so that PowerShell does not count it.
fn core_quote(arg: &str) -> String {
    quoted_for_windows(arg, true)
}

fn quoted_for_windows(arg: &str, escape_after_backslash: bool) -> String {
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in arg.chars() {
        // Backslashes before a quote are doubled.
        if c == '\\' {
            backslashes += 1;
            continue;
        }
        if c == '"' && escape_after_backslash && backslashes > 0 {
            out.push_str(&"\\".repeat(backslashes * 2 + 1));
            out.push(c);
        } else {
            let times = if c == '"' { 2 } else { 1 };
            out.push_str(&"\\".repeat(backslashes * times));
            out.extend(std::iter::repeat_n(c, times));
        }
        backslashes = 0;
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

/// Quotes one argument so the given shell passes it through unchanged. A
/// whole line comes from [`command_line`].
fn quote(arg: &str, shell: ShellKind) -> String {
    // `@` and `,` mean something to PowerShell, so there they are quoted.
    let plain = !arg.is_empty()
        && arg.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '=' | '+') || (matches!(c, '@' | ',') && shell != ShellKind::PowerShell)
        });
    // PowerShell splits a bare `-name.rest` in two, and drops a bare `--` when
    // it starts a script, such as the `claude.ps1` that npm installs.
    let changed = shell == ShellKind::PowerShell && (arg == "--" || (arg.starts_with('-') && arg.contains(['.', ':'])));
    if plain && !changed {
        return arg.to_owned();
    }
    match shell {
        ShellKind::Posix => format!("'{}'", arg.replace('\'', r"'\''")),
        // The line finds out which PowerShell is running it.
        ShellKind::PowerShell if differs_by_edition(arg) => {
            format!("$(if ($PSVersionTable.PSVersion.Major -lt 6) {{ {} }} else {{ {} }})", single_quoted(&windows_quote(arg)), single_quoted(&core_quote(arg)))
        }
        ShellKind::PowerShell => single_quoted(&if needs_own_quotes(arg) { windows_quote(arg) } else { arg.to_owned() }),
        // Inside quotes `cmd` still acts on `%`, and quotes can be unbalanced
        // by the argument, so every character it reads is escaped with `^`.
        ShellKind::Cmd => {
            let mut out = String::new();
            for c in windows_quote(arg).chars() {
                if matches!(c, '(' | ')' | '%' | '!' | '^' | '"' | '<' | '>' | '&' | '|') {
                    out.push('^');
                }
                out.push(c);
            }
            out
        }
    }
}

/// A literal PowerShell string. PowerShell reads the typographic single
/// quotes as quotes too.
pub(crate) fn single_quoted(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        out.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cct_contracts::dto::{EnvironmentId, OptionSelection};
    use cct_contracts::error::ErrorCode;
    use cct_domain::cli_help::parse_help;
    use cct_domain::registry::convert::entries_from_help;
    use serde_json::json;

    fn root_entries() -> Vec<CapabilityEntry> {
        let path = format!("{}/../../tests/fixtures/cli-help/2.1.322/root.txt", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).expect("fixture");
        entries_from_help(&[], &parse_help(&text), "2026-11-17T00:00:00Z")
    }

    fn args(selections: Vec<(&str, Json)>, positionals: &[&str], shell: ShellKind) -> ComposeArgs {
        ComposeArgs {
            environment: EnvironmentId::host(),
            command_path: Vec::new(),
            selections: selections.into_iter().map(|(name, value)| OptionSelection { id: format!("opt:claude:{name}"), value }).collect(),
            positionals: positionals.iter().map(|p| (*p).to_owned()).collect(),
            shell,
        }
    }

    #[test]
    fn composes_typed_options() {
        let composed = compose(
            &root_entries(),
            &args(
                vec![
                    ("--print", json!(true)),
                    ("--model", json!("opus")),
                    ("--add-dir", json!(["../lib", "/tmp/my dir"])),
                    ("--debug", Json::Null),
                    ("--max-budget-usd", json!(2.5)),
                    ("--verbose", json!(false)),
                ],
                &["fix the build"],
                ShellKind::Posix,
            ),
        )
        .expect("composes");
        assert_eq!(
            composed.argv,
            vec![
                "claude",
                "fix the build",
                "--print",
                "--model",
                "opus",
                "--add-dir",
                "../lib",
                "--add-dir",
                "/tmp/my dir",
                "--debug",
                "--max-budget-usd",
                "2.5"
            ]
        );
        assert_eq!(composed.command_line, "claude 'fix the build' --print --model opus --add-dir ../lib --add-dir '/tmp/my dir' --debug --max-budget-usd 2.5");
        assert!(composed.warnings.is_empty());
    }

    #[test]
    fn warns_about_dangerous_and_unlisted_values() {
        let composed =
            compose(&root_entries(), &args(vec![("--dangerously-skip-permissions", json!(true)), ("--output-format", json!("xml"))], &[], ShellKind::Posix))
                .expect("composes");
        let codes: Vec<&str> = composed.warnings.iter().map(|w| w.code.as_str()).collect();
        assert_eq!(codes, vec!["cli.dangerous-flag", "cli.unlisted-value"]);
    }

    #[test]
    fn refuses_an_option_of_another_command_and_warns_about_a_deprecated_one() {
        let mut entries = root_entries();
        let print = entries.iter_mut().find(|entry| entry.name == "--print").expect("print option");
        print.deprecated = Some("Use something else.".to_owned());

        let warned = compose(&entries, &args(vec![("--print", json!(true))], &[], ShellKind::Posix)).expect("still composes");
        assert!(warned.warnings.iter().any(|warning| warning.code == "cli.deprecated" && warning.message.contains("--print")));

        let mut elsewhere = args(vec![("--print", json!(true))], &[], ShellKind::Posix);
        elsewhere.command_path = vec!["mcp".to_owned()];
        assert_eq!(compose(&entries, &elsewhere).map_err(|e| e.code), Err(ErrorCode::InvalidInput));
    }

    #[test]
    fn rejects_unknown_options_and_wrong_types() {
        let entries = root_entries();
        let unknown = compose(&entries, &args(vec![("--not-a-flag", json!(true))], &[], ShellKind::Posix));
        assert_eq!(unknown.map_err(|e| e.code), Err(ErrorCode::InvalidInput));
        let wrong = compose(&entries, &args(vec![("--print", json!("yes"))], &[], ShellKind::Posix));
        assert_eq!(wrong.map_err(|e| e.code), Err(ErrorCode::InvalidInput));
        let empty = compose(&entries, &args(vec![("--model", json!(""))], &[], ShellKind::Posix));
        assert_eq!(empty.map_err(|e| e.code), Err(ErrorCode::InvalidInput));
    }

    #[test]
    fn checks_a_number_against_the_registry_limits() {
        // A number option with limits, as the registry would hold it once a
        // source gives them, and one that must be whole.
        let mut entries = root_entries();
        let budget = entries.iter_mut().find(|entry| entry.name == "--max-budget-usd").expect("budget option");
        let spec = budget.value.as_mut().expect("value spec");
        assert_eq!(spec.value_type, ValueType::Number, "the help describes a number");
        spec.minimum = Some(0.5);
        spec.maximum = Some(100.0);
        let mut whole = budget.clone();
        whole.id = "opt:claude:--whole".to_owned();
        whole.name = "--whole".to_owned();
        if let Some(spec) = whole.value.as_mut() {
            spec.value_type = ValueType::Integer;
        }
        entries.push(whole);

        let refused =
            |name: &str, value: Json| compose(&entries, &args(vec![(name, value)], &[], ShellKind::Posix)).map(|_| ()).map_err(|e| (e.code, e.message));
        assert_eq!(refused("--max-budget-usd", json!(0.25)), Err((ErrorCode::InvalidInput, "--max-budget-usd must be at least 0.5.".to_owned())));
        assert_eq!(refused("--max-budget-usd", json!(250)), Err((ErrorCode::InvalidInput, "--max-budget-usd must be at most 100.".to_owned())));
        assert_eq!(refused("--max-budget-usd", json!(true)), Err((ErrorCode::InvalidInput, "--max-budget-usd must be a number.".to_owned())));
        assert_eq!(
            refused("--max-budget-usd", json!("lots")),
            Err((ErrorCode::InvalidInput, "--max-budget-usd takes a number, and \"lots\" is not one.".to_owned()))
        );
        assert_eq!(refused("--whole", json!(2.5)), Err((ErrorCode::InvalidInput, "--whole must be a whole number.".to_owned())));

        // Inside the limits, and text that reads as a number.
        let fine = compose(&entries, &args(vec![("--max-budget-usd", json!(" 2.5 ")), ("--whole", json!("3"))], &[], ShellKind::Posix)).expect("composes");
        assert_eq!(fine.argv, vec!["claude", "--max-budget-usd", "2.5", "--whole", "3"], "a whole number typed as text stays whole");
        let edge = compose(&entries, &args(vec![("--max-budget-usd", json!(100))], &[], ShellKind::Posix)).expect("the limit itself is allowed");
        assert_eq!(edge.argv, vec!["claude", "--max-budget-usd", "100"]);
    }

    #[test]
    fn a_value_that_looks_like_an_option_follows_two_dashes() {
        let composed = compose(&root_entries(), &args(Vec::new(), &["name", "npx", "-y", "--flag"], ShellKind::Posix)).expect("composes");
        assert_eq!(composed.argv, ["claude", "name", "npx", "--", "-y", "--flag"]);
    }

    #[test]
    fn powershell_is_handed_the_two_dashes_in_quotes() {
        let composed = compose(&root_entries(), &args(Vec::new(), &["files", "npx", "-y"], ShellKind::PowerShell)).expect("composes");
        assert_eq!(composed.command_line, "claude files npx '--' -y");
    }

    #[test]
    fn a_list_option_does_not_swallow_what_is_given_by_position() {
        let compose_with =
            |selections, positionals: &[&str]| compose(&root_entries(), &args(selections, positionals, ShellKind::Posix)).expect("composes").argv;
        assert_eq!(
            compose_with(vec![("--add-dir", json!(["../lib"]))], &["files", "npx", "-y", "pkg"]),
            ["claude", "files", "npx", "--add-dir", "../lib", "--", "-y", "pkg"]
        );
        // With nothing open-ended, or an empty list, the order stays as typed.
        assert_eq!(compose_with(vec![("--model", json!("opus")), ("--add-dir", json!([]))], &["prompt"]), ["claude", "--model", "opus", "prompt"]);
    }

    #[test]
    fn quotes_for_each_shell() {
        assert_eq!(quote("plain-arg_1.txt", ShellKind::Posix), "plain-arg_1.txt");
        assert_eq!(quote("it's here", ShellKind::Posix), r"'it'\''s here'");
        assert_eq!(quote("it's here", ShellKind::PowerShell), "'it''s here'");
        assert_eq!(quote("$HOME; rm -rf /", ShellKind::Posix), "'$HOME; rm -rf /'");
        assert_eq!(quote(r#"say "hi" 100%"#, ShellKind::Cmd), r#"^"say ^"^"hi^"^" 100^%^""#);
        assert_eq!(quote(r"C:\dir with space\", ShellKind::Cmd), r#"^"C:\dir with space\\^""#);
        assert_eq!(quote("@notes", ShellKind::PowerShell), "'@notes'");
        assert_eq!(quote("it\u{2019}s", ShellKind::PowerShell), "'it\u{2019}\u{2019}s'");
        assert_eq!(quote("", ShellKind::Posix), "''");
    }
}
