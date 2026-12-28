//! Passwords given to well-known programs with a one-letter option, as in
//! `mysql -pVALUE` or `curl -u name:VALUE`.
//!
//! The same letters are harmless after other programs (`mkdir -p`,
//! `ssh -p 22`), so the text is read the way a shell reads it: where a command
//! starts, which words belong to it, and where it ends. The texts are also
//! prose, Markdown, permission rules and raw lines of JSON files, so a quote,
//! a backtick or a bracket around a command ends it too.

use std::ops::Range;

use super::{MASK, is_quote, is_variable_reference, is_wildcard, is_wrapping};

/// Programs with such an option.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Program {
    /// `-pVALUE`, never with a space: `-p name` asks for the password.
    MySql,
    /// `-p VALUE` or `-pVALUE`.
    LoginP,
    /// Its own `-p` comes first, then the command it runs.
    SshPass,
    /// Only its `login` takes a password.
    Container,
    /// `docker exec`: the word after the container is a command.
    Exec,
    /// `-a VALUE` or `--pass VALUE`.
    Redis,
    /// `-P VALUE` or `-PVALUE`.
    SqlCmd,
    /// `-u name:VALUE`.
    Curl,
}

impl Program {
    fn named(name: &str) -> Option<Self> {
        let name = name.to_ascii_lowercase();
        Some(match name.strip_suffix(".exe").unwrap_or(&name) {
            "mysql" | "mysqldump" | "mysqladmin" | "mysqlimport" | "mysqlcheck" | "mysqlshow" | "mysqlpump" | "mysqlslap" | "mysqlsh" | "mariadb"
            | "mariadb-dump" | "mariadb-admin" | "mariadb-import" | "mariadb-check" => Self::MySql,
            "mongo" | "mongosh" | "mongodump" | "mongorestore" => Self::LoginP,
            "sshpass" => Self::SshPass,
            "docker" | "podman" | "docker-compose" | "podman-compose" => Self::Container,
            "redis-cli" => Self::Redis,
            "sqlcmd" => Self::SqlCmd,
            "curl" => Self::Curl,
            _ => return None,
        })
    }
}

/// What the next word is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Awaited {
    Password,
    /// `name:password`.
    Login,
}

/// Programs that run the command after them.
const WRAPPERS: [&str; 14] = ["sudo", "doas", "env", "exec", "command", "time", "nohup", "nice", "ionice", "timeout", "stdbuf", "xargs", "watch", "wsl"];

/// What can stand before the first command of a line: signs of a prompt or a
/// list, and the words of a shell script.
const LEADS: [&str; 15] = ["$", ">", "#", "&", "-", "*", "+", "!", "if", "elif", "then", "else", "do", "while", "until"];

/// Words after which a sentence is about something else.
const ENDS: [&str; 14] = ["and", "then", "or", "before", "docker", "podman", "kubectl", "ssh", "scp", "rsync", "mkdir", "cp", "ls", "tar"];

/// Options of `docker exec` that take a value.
const EXEC_VALUES: [&str; 9] = ["-e", "--env", "--env-file", "-u", "--user", "-w", "--workdir", "--detach-keys", "--index"];

/// `-password VALUE`, which must not be read as `-p` and the rest of the word.
const LONG: [&str; 4] = ["-password", "-passwd", "-pass", "-pwd"];

/// Options of curl that take no value and can stand before `u` in one word.
const CURL_SWITCHES: &str = "#012346aBfgGiIjJklLMnNOpqRsSvVZ";

/// One command, fed word by word.
#[derive(Default)]
pub(super) struct Command {
    program: Option<Program>,
    /// The program's name stood where any word could, as in a sentence: an
    /// option has to follow before it counts, after this many words at most.
    /// Zero when there is no doubt.
    doubtful: u8,
    awaited: Option<Awaited>,
    /// A command name can no longer stand here for certain.
    begun: bool,
    wrapped: bool,
    previous: String,
}

fn is_option(word: &str) -> bool {
    word.len() > 1 && word.starts_with('-') && word != "--"
}

/// The name of a program without the Markdown, HTML or `@` in front of it.
fn undecorated(word: &str) -> &str {
    let word = word.trim_start_matches(['*', '_', '@']);
    if word.starts_with('<') { word.rfind('>').map_or(word, |end| &word[end + 1..]) } else { word }
}

/// Whether a path is one of a program and not, say, of a volume.
fn in_program_folder(folder: &str, name: &str) -> bool {
    let last = folder.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default();
    matches!(last, "bin" | "sbin") || name.to_ascii_lowercase().ends_with(".exe")
}

impl Command {
    /// Takes the next word, quotes and all, and returns where in it a
    /// password stands.
    pub(super) fn feed(&mut self, word: &str) -> Option<Range<usize>> {
        let bare = word.trim_start_matches(is_wrapping);
        let previous = std::mem::replace(&mut self.previous, bare.to_owned());
        if let Some(awaited) = self.awaited.take()
            && !is_option(bare)
        {
            return match awaited {
                Awaited::Password => password_in(word, 0),
                Awaited::Login => login_in(word, 0),
            };
        }
        let option = is_option(bare);
        let name = bare.trim_end_matches(is_wrapping);
        if name == "--" && (self.program.is_none() || self.doubtful > 0) {
            // A command follows, as in `kubectl exec pod -- mysql`.
            *self = Self::default();
            return None;
        }
        let subcommand = self.program == Some(Program::Container) && matches!(name, "login" | "exec" | "compose" | "container");
        if self.doubtful > 0 && !option && !subcommand {
            let other = self.program == Some(Program::Container) || ENDS.contains(&name) || Program::named(name).is_some();
            if self.doubtful > 1 && !other {
                // `mysqladmin ping -u root`, `mysql shop -u root`.
                self.doubtful -= 1;
                return None;
            }
            self.program = None;
        }
        self.doubtful = 0;
        match self.program {
            Some(Program::SshPass) if !option && !matches!(previous.as_str(), "-f" | "-d" | "-P") => {
                // From here on it is the command that sshpass runs.
                *self = Self::default();
            }
            Some(Program::Exec) if !option => {
                if !EXEC_VALUES.contains(&previous.as_str()) {
                    *self = Self::default();
                }
                return None;
            }
            Some(Program::Container) if subcommand => {
                match name {
                    "login" => self.program = Some(Program::LoginP),
                    "exec" => self.program = Some(Program::Exec),
                    _ => {}
                }
                return None;
            }
            Some(Program::Container) if !option && !is_option(&previous) => self.program = None,
            Some(_) if !option && !is_option(&previous) && ENDS.contains(&name) => self.program = None,
            Some(program) => return self.option(program, word, word.len() - bare.len()),
            None => {}
        }
        self.begin(name, &previous);
        None
    }

    /// Looks whether `word` is the name of a program.
    fn begin(&mut self, word: &str, previous: &str) {
        let certain = !self.begun || self.wrapped;
        let assignment = word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
        let numbered = word.strip_suffix('.').is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()));
        if !self.begun && (assignment || numbered || LEADS.contains(&word)) {
            return;
        }
        // `test: mysqladmin ping`, `Then run: mysql -u root`.
        self.begun = !word.ends_with(':') || is_option(previous);
        if self.wrapped {
            // `sudo -u name`, `env -u NAME`.
            if matches!(previous, "-u" | "-g" | "--user" | "--group") {
                return;
            }
            // The first word that is not the wrapper's own is the command.
            // Which of its options take a value is not known.
            self.wrapped = assignment || is_option(word) || is_option(previous) || word.starts_with(|c: char| c.is_ascii_digit());
        }
        if word.contains("://") {
            return;
        }
        let word = undecorated(word);
        let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
        self.wrapped |= certain && WRAPPERS.contains(&name.strip_suffix(".exe").unwrap_or(name));
        // Elsewhere a path has to look like one of a program, and the value of
        // an option is none: `--name mysql`.
        if certain || (!is_option(previous) && (name == word || in_program_folder(&word[..word.len() - name.len()], name))) {
            self.program = Program::named(name);
            self.wrapped &= self.program.is_none();
            self.doubtful = if certain || matches!(self.program, None | Some(Program::Curl)) { 0 } else { 2 };
        }
    }

    fn option(&mut self, program: Program, word: &str, lead: usize) -> Option<Range<usize>> {
        let bare = &word[lead..];
        let whole = bare.trim_end_matches(is_wrapping);
        let name = whole.split(['=', ':']).next().unwrap_or(whole);
        if program != Program::Curl && LONG.iter().any(|long| name.eq_ignore_ascii_case(long)) {
            // With `=` or `:` its own name tells what it is.
            self.awaited = (name == whole).then_some(Awaited::Password);
            return None;
        }
        let (option, awaited) = match program {
            Program::MySql | Program::LoginP | Program::SshPass => ("-p", Awaited::Password),
            Program::Redis if whole == "--pass" => ("--pass", Awaited::Password),
            Program::Redis => ("-a", Awaited::Password),
            Program::SqlCmd => ("-P", Awaited::Password),
            Program::Container | Program::Exec => return None,
            Program::Curl => {
                if let Some(long) = ["--user", "--proxy-user"].into_iter().find(|long| bare.starts_with(long)) {
                    if whole == long {
                        self.awaited = Some(Awaited::Login);
                    }
                    return bare[long.len()..].starts_with('=').then(|| login_in(word, lead + long.len() + 1)).flatten();
                }
                let letters = bare.strip_prefix('-')?;
                let at = letters.find(|c| !CURL_SWITCHES.contains(c))?;
                if !letters[at..].starts_with(['u', 'U']) {
                    return None;
                }
                (&bare[..at + 2], Awaited::Login)
            }
        };
        if whole == option {
            // `mysql -p name` is a prompt and the name of a database.
            self.awaited = (program != Program::MySql).then_some(awaited);
            return None;
        }
        // Redis knows no glued form.
        if !bare.starts_with(option) || program == Program::Redis {
            return None;
        }
        match awaited {
            Awaited::Password => password_in(word, lead + option.len()),
            Awaited::Login => login_in(word, lead + option.len()),
        }
    }
}

/// `$(cat file)`, `` `cat file` ``, `<password>`, `[password]`, and the ways
/// Compose, Windows, PowerShell and templates name a variable: something that
/// stands for a password.
fn is_stand_in(text: &str) -> bool {
    let escaped = text.strip_prefix('$').filter(|rest| rest.starts_with('$'));
    let percent = text.strip_prefix('%').and_then(|rest| rest.strip_suffix('%'));
    is_variable_reference(escaped.unwrap_or(text))
        || percent.is_some_and(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        || is_powershell_variable(text)
        || text.starts_with("{{") && text.ends_with("}}")
        || text.starts_with("$(")
        || text.starts_with('`')
        || text.starts_with('<') && text.ends_with('>')
        || text.starts_with('[') && text.ends_with(']')
}

fn is_powershell_variable(text: &str) -> bool {
    text.get(..5).is_some_and(|start| start.eq_ignore_ascii_case("$env:"))
}

/// `8080:80`, `127.0.0.1:3306:3306/tcp`: the `-p` of `docker run`.
fn is_port_mapping(text: &str) -> bool {
    let ports = text.strip_suffix("/tcp").or_else(|| text.strip_suffix("/udp")).unwrap_or(text);
    ports.contains(':') && ports.bytes().all(|b| b.is_ascii_digit() || matches!(b, b':' | b'.'))
}

/// The password that starts at `from`, without the quotes and the punctuation
/// around it.
fn password_in(word: &str, from: usize) -> Option<Range<usize>> {
    let rest = &word[from..];
    let inner = rest.trim_start_matches(is_wrapping);
    let start = word.len() - inner.len();
    // In quotes, also ones that opened earlier in the word.
    let quoted = inner.ends_with(is_quote);
    let mut core = inner.trim_end_matches(is_wrapping);
    if !quoted {
        // `<code>mysql -pVALUE</code>`
        core = core.find("</").map_or(core, |tag| &core[..tag]);
        core = core.trim_end_matches(['.', ',', ':', ';', '!', '?', ')', '*', '`']);
    }
    let holds_something = if quoted { !core.is_empty() } else { core.contains(char::is_alphanumeric) };
    (holds_something && core != MASK && !is_stand_in(core) && !is_wildcard(core) && !is_port_mapping(core)).then(|| start..start + core.len())
}

/// The colon between a name and its password. The ones inside `$(...)`,
/// `{{...}}` and `$env:NAME` belong to the name.
fn colon_after_name(login: &str) -> Option<usize> {
    let name = if login.starts_with("$(") {
        let mut open = 0usize;
        login
            .char_indices()
            .find(|(_, c)| {
                match c {
                    '(' => open += 1,
                    ')' => open = open.saturating_sub(1),
                    _ => return false,
                }
                open == 0
            })
            .map_or(0, |(at, _)| at)
    } else if login.starts_with("{{") {
        login.find("}}").unwrap_or(0)
    } else if is_powershell_variable(login) {
        5
    } else {
        0
    };
    Some(name + login[name..].find(':')?)
}

/// The password of a `name:password`. Without a colon the program asks for it.
fn login_in(word: &str, from: usize) -> Option<Range<usize>> {
    let rest = &word[from..];
    let brace = rest.trim_start_matches(is_wrapping).starts_with("${").then(|| rest.find('}')).flatten();
    let Some(brace) = brace else {
        let start = from + rest.len() - rest.trim_start_matches(is_wrapping).len();
        let name = &word[start..];
        let colon = start + colon_after_name(name)?;
        // With an empty password the name itself can be the key.
        let key = &word[start..colon];
        let holds_key = key.len() >= 10
            && key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            && key.bytes().any(|b| b.is_ascii_digit())
            && key.bytes().any(|b| b.is_ascii_alphabetic())
            && word[colon + 1..].chars().all(is_wrapping);
        return if holds_key { Some(start..colon) } else { password_in(word, colon + 1) };
    };
    // The colon of `${NAME:-default}` is not the one looked for, unless the
    // default is a whole `name:password`.
    if let Some(colon) = rest[brace..].find(':') {
        return password_in(word, from + brace + colon + 1);
    }
    let default = rest[..brace].find([':', '-', '='])? + 2;
    let colon = rest.get(default..brace)?.find(':')?;
    password_in(&word[..from + brace], from + default + colon + 1)
}

/// How far a closing quote is looked for, how much is read for that in one
/// text, and how deep commands inside commands are followed: odd input must
/// not take long.
const MAX_QUOTED: usize = 16 * 1024;
const MAX_READ: usize = 4 * 1024 * 1024;
const MAX_NESTED: usize = 6;
const MAX_AROUND: usize = 64;

/// How many backslashes stand right before `at`.
fn backslashes(text: &str, at: usize) -> usize {
    text.as_bytes()[..at].iter().rev().take_while(|b| **b == b'\\').count()
}

/// The end of the quoted part that opens at `at`: the same quote, escaped
/// alike, or the bracket that closes `$(`.
fn closing(text: &str, at: usize, opener: char, budget: &mut usize) -> Option<usize> {
    let depth = backslashes(text, at);
    let mut open = 0usize;
    for (offset, c) in text[at + 1..].char_indices().take_while(|(offset, _)| *offset < MAX_QUOTED) {
        *budget = budget.checked_sub(1)?;
        let here = at + 1 + offset;
        match c {
            '(' if opener == '(' => open += 1,
            ')' if opener == '(' && open > 0 => open -= 1,
            ')' if opener == '(' => return Some(here),
            c if c == opener && backslashes(text, here) == depth => return Some(here),
            _ => {}
        }
    }
    None
}

/// Where in `text` such passwords stand, in order.
fn passwords(text: &str, nested: usize) -> Vec<Range<usize>> {
    let mut scan =
        Scan { text, nested, budget: MAX_READ, command: Command::default(), around: Vec::new(), word: None, bare: 0, continued: false, found: Vec::new() };
    scan.run();
    scan.found.sort_by_key(|range| range.start);
    scan.found
}

struct Scan<'a> {
    text: &'a str,
    /// How many commands this one is inside of.
    nested: usize,
    budget: usize,
    command: Command,
    /// The quotes and brackets that were open when the command began, with the
    /// number of backslashes before each.
    around: Vec<(char, usize)>,
    /// Where the present word starts, and whether it holds a quoted part.
    word: Option<(usize, bool)>,
    /// Up to here, the present word is only quotes and backslashes.
    bare: usize,
    /// PowerShell's backtick stood at the end of the line.
    continued: bool,
    found: Vec<Range<usize>>,
}

impl Scan<'_> {
    /// Whether the present word, read up to `at`, begins with a dash.
    fn in_option(&mut self, at: usize) -> bool {
        let Some((start, _)) = self.word else { return false };
        let bytes = self.text.as_bytes();
        self.bare = self.bare.max(start);
        while self.bare < at && is_wrapping(bytes[self.bare].into()) {
            self.bare += 1;
        }
        self.bare < at && bytes[self.bare] == b'-'
    }

    fn end_word(&mut self, end: usize) {
        let Some((start, quoted)) = self.word.take() else { return };
        let word = &self.text[start..end];
        // Alone at the end of a line, they continue it.
        if matches!(word, "\\" | "^") {
            return;
        }
        if let Some(range) = self.command.feed(word) {
            self.found.push(start + range.start..start + range.end);
        } else if quoted && self.nested < MAX_NESTED && word.contains(char::is_whitespace) {
            // A quoted argument can hold a command of its own.
            let opening = word.find(|c| is_quote(c) || matches!(c, '(' | '`')).map_or(0, |at| at + 1);
            let inner = start + opening;
            self.found.extend(passwords(&self.text[inner..end], self.nested + 1).into_iter().map(|range| inner + range.start..inner + range.end));
        }
    }

    fn end_command(&mut self, end: usize) {
        self.end_word(end);
        self.command = Command::default();
    }

    /// The end of a quoted path to a program, as in
    /// `"C:/Program Files/MySQL/mysql.exe" -u root`.
    fn quoted_program(&mut self, at: usize, quote: char) -> Option<usize> {
        if !is_quote(quote) {
            return None;
        }
        let end = closing(self.text, at, quote, &mut self.budget)?;
        let path = self.text[at + 1..end].trim_end_matches('\\');
        let name = path.rsplit(['/', '\\']).next().filter(|name| *name != path)?;
        (Program::named(name).is_some() && self.text[end + 1..].starts_with(char::is_whitespace)).then_some(end)
    }

    fn run(&mut self) {
        let text = self.text;
        let mut chars = text.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            let next = chars.peek().map(|(_, c)| *c);
            let before = text[..at].chars().next_back();
            match c {
                '\n' => {
                    let line = text[..at].trim_end_matches('\r');
                    let continued = std::mem::take(&mut self.continued) || line.ends_with(['\\', '^']);
                    self.end_word(at);
                    if !continued {
                        self.end_command(at);
                        self.around.clear();
                    }
                }
                c if c.is_whitespace() => self.end_word(at),
                ';' | '|' => self.end_command(at),
                '&' if before == Some('&') || next.is_none_or(|next| next == '&' || next.is_whitespace()) => self.end_command(at),
                '"' | '\'' | '`' | '(' | ')' => {
                    let depth = if is_quote(c) { backslashes(text, at) } else { 0 };
                    let closes = if c == ')' { '(' } else { c };
                    if c != '('
                        && let Some(open) = self.around.iter().rposition(|around| *around == (closes, depth))
                    {
                        self.end_command(at);
                        self.around.truncate(open);
                        continue;
                    }
                    if c == ')' {
                        self.word.get_or_insert((at, false));
                        continue;
                    }
                    if c == '`' && text[at + 1..].trim_start_matches('\r').starts_with('\n') {
                        self.end_word(at);
                        self.continued = true;
                        continue;
                    }
                    // An apostrophe inside a word opens nothing, but in
                    // `-p'two words'` the quote follows the option.
                    let lead = text[..at - depth].chars().next_back();
                    let in_option = self.in_option(at);
                    let opens = c == '(' || in_option || !lead.is_some_and(char::is_alphanumeric);
                    if self.command.program.is_some() {
                        let start = self.word.map_or(at, |(start, _)| start);
                        let end = if opens { closing(text, at, c, &mut self.budget) } else { None };
                        self.word = Some((start, end.is_some() || self.word.is_some_and(|(_, quoted)| quoted)));
                        if let Some(end) = end {
                            while chars.next_if(|(at, _)| *at <= end).is_some() {}
                        }
                    } else if opens && let Some(end) = self.quoted_program(at, c) {
                        self.word.get_or_insert((at, false));
                        while chars.next_if(|(at, _)| *at <= end).is_some() {}
                    } else if opens {
                        // Whatever stood before it, a command can start here.
                        self.end_word(at - depth);
                        if self.command.program.is_none() {
                            self.command = Command::default();
                        }
                        if self.around.len() < MAX_AROUND {
                            self.around.push((c, depth));
                        }
                    } else {
                        self.word.get_or_insert((at, false));
                    }
                }
                _ => {
                    self.word.get_or_insert((at, false));
                }
            }
        }
        self.end_word(text.len());
    }
}

/// `text` with those passwords masked and everything else as it was.
pub(super) fn mask(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for range in passwords(text, 0) {
        if range.start < done {
            continue;
        }
        out.push_str(&text[done..range.start]);
        out.push_str(MASK);
        done = range.end;
    }
    out.push_str(&text[done..]);
    out
}

/// Where in each argument of `command` such a password stands. No shell reads
/// them, so each is one word.
pub(super) fn in_arguments<'a>(command: &str, args: impl Iterator<Item = &'a str>) -> Vec<Option<Range<usize>>> {
    let mut reader = Command::default();
    reader.feed(command);
    args.map(|arg| reader.feed(arg)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redaction::redact_text;

    /// `⟦` and `⟧` mark the password in each line.
    fn check(line: &str) {
        let text = line.replace(['⟦', '⟧'], "");
        let mut shown = String::new();
        let mut rest = line;
        while let Some((before, after)) = rest.split_once('⟦') {
            let (_, after) = after.split_once('⟧').expect("closed");
            shown.push_str(before);
            shown.push_str(MASK);
            rest = after;
        }
        shown.push_str(rest);
        assert_eq!(mask(&text), shown, "{text}");
        assert_eq!(mask(&shown), shown, "masked twice: {text}");
    }

    #[test]
    fn a_password_after_its_program_is_masked() {
        for line in [
            "Bash(mysql -u admin -p⟦hunter2⟧ shop)",
            "Bash(mysql -u admin -p⟦hunter2⟧)",
            "Bash(mysql -p⟦hunter2⟧*)",
            r#""Bash(/usr/bin/mysqldump -p⟦hunter2⟧ shop)","#,
            "mysql.exe -p'⟦two words⟧' shop",
            r#""C:/Program Files/MySQL/bin/mysql.exe" -u root -p⟦hunter2⟧"#,
            r#""command": "\"C:\\Program Files\\MySQL\\mysql.exe\" -u root -p⟦hunter2⟧""#,
            "MYSQL.EXE -p⟦hunter2⟧",
            "cat x | mysql -p⟦hunter2⟧",
            "cat x|mysql -p⟦hunter2⟧ shop",
            "cd /srv;mysql -p⟦hunter2⟧ shop",
            "cd /srv&&curl -u me:⟦hunter2⟧ https://x.test",
            "mysql -u admin \\\n  -p⟦hunter2⟧",
            "mysql -u admin\\\n  -p⟦hunter2⟧",
            "mysql -u admin `\r\n  -p⟦hunter2⟧ `\r\n  shop",
            "mysql -u admin ^\r\n  -p⟦hunter2⟧",
            "mysql -u root -p⟦${DB_PASSWORD:-hunter2}⟧ shop",
            "mysql -h docker -u root -p⟦hunter2⟧ shop",
            "mysql -e 'SELECT 1; SELECT 2' -p⟦hunter2⟧ shop",
            "mysql -e 'SELECT a || b' -p⟦hunter2⟧ shop",
            "sudo -E mysql -p⟦hunter2⟧",
            "MODE=1 mysql -p⟦hunter2⟧",
            "ssh -p 22 host mysql -u root -p⟦hunter2⟧",
            "ssh host 'mysql -p⟦hunter2⟧ shop'",
            "bash -c \"mysql -p'⟦two words⟧' shop\"",
            "docker exec -it db mysql -uroot -p⟦hunter2⟧",
            "docker exec db sh -c 'mysql -p⟦hunter2⟧'",
            "kubectl exec -it pod -- mysql -p⟦hunter2⟧",
            "mysql -p⟦hunter2⟧ -e \"$(curl -u me:⟦hunter3⟧ https://x.test)\"",
            "sshpass -p ⟦hunter2⟧ ssh -p 22 host",
            "sshpass -p⟦hunter2⟧ ssh host",
            "sshpass -p '⟦${SSH_PASSWORD:-hunter2}⟧' ssh host",
            "docker login -u me -p ⟦hunter2⟧ registry.test",
            "docker login -u docker -p ⟦hunter2⟧",
            "docker --context x login -u mysql -p ⟦hunter2⟧",
            "redis-cli -a ⟦hunter2⟧ ping",
            "redis-cli --pass ⟦hunter2⟧ ping",
            "SQLCMD -S host -U sa -P ⟦hunter2⟧",
            "curl -u me:⟦hunter2⟧ https://example.com",
            "curl -sSu me:⟦hunter2⟧ https://example.com",
            "curl -sume:⟦hunter2⟧ https://example.com",
            "curl -ume:⟦hunter2⟧ https://example.com",
            "curl --user=me:⟦hunter2⟧ https://example.com",
            "curl --user 'me:⟦two words⟧' https://example.com",
            "curl -u me:⟦${API_TOKEN:-hunter2}⟧ https://example.com",
            "curl -u ${API_USER:-me}:⟦hunter2⟧ https://example.com",
            "curl -u ${CREDENTIALS:-me:⟦hunter2⟧} https://example.com",
            "curl https://x.test/docker -u me:⟦hunter2⟧",
            "curl -o docker -u me:⟦hunter2⟧ https://x.test/docker",
            "curl -H 'Content-Type: application/json; charset=utf-8' -u me:⟦hunter2⟧ https://x.test",
            "curl -d '{\n \"a\": 1\n}' -u me:⟦hunter2⟧ https://x.test",
            "curl \"https://x.test/?a=1&b=2\" -u me:⟦hunter2⟧|jq .",
            r#""command": "curl -u \"me:⟦hunter2⟧\" https://example.com""#,
            r#""command": "curl -H \"a: b; c\" -u me:⟦hunter2⟧ https://example.com", "timeout": 5"#,
            "Run `mysql -u root -p⟦hunter2⟧`, then go on.",
            "Then run mysql -u root -p⟦hunter2⟧.",
            "Use curl https://x.test -u me:⟦hunter2⟧ for it",
            "mysql -u root -password ⟦hunter2⟧ shop",
            "mysql -u root -passwd \"⟦two words⟧\" shop",
            "docker login -u me -password ⟦hunter2⟧",
            "sshpass -password ⟦hunter2⟧ ssh host",
            "- mysql -u root -p⟦hunter2⟧ shop",
            "- curl -u me:⟦hunter2⟧ https://x.test",
            "- docker login -u me -p ⟦hunter2⟧ ghcr.io",
            "1. redis-cli -a ⟦hunter2⟧ ping",
            "Local DB - mysql -u root -p⟦hunter2⟧ shop",
            "docker exec db mysqladmin ping -h localhost -u root -p⟦hunter2⟧",
            "test: mysqladmin ping -h localhost -u root -p⟦hunter2⟧",
            "until mysqladmin ping -h db -p⟦hunter2⟧; do sleep 1; done",
            "docker exec -i -e A=b db mysql shop -uroot -p⟦hunter2⟧ < dump.sql",
            "docker compose -f x.yml exec mongo mongosh admin -u root -p ⟦hunter2⟧",
            "kubectl exec -it mysql -- mysql shop -uroot -p⟦hunter2⟧",
            "Use mysql shop -uroot -p⟦hunter2⟧",
            "docker exec -it sql /opt/mssql-tools18/bin/sqlcmd -S localhost -U sa -P \"⟦Hunter2!⟧\" -C",
            "0 3 * * * /usr/bin/mysqldump -u root -p⟦hunter2⟧ shop > /b.sql",
            r"Run C:\xampp\mysql\bin\mysql.exe -u root -p⟦hunter2⟧ to connect",
            "Run /usr/bin/curl -u me:⟦hunter2⟧ https://x.test",
            "sudo docker exec -it mysql redis-cli -a ⟦hunter2⟧ ping",
            "sudo -u mysql redis-cli -a ⟦hunter2⟧ ping",
            "timeout -s KILL 5 mysql -p⟦hunter2⟧",
            "wsl -d Ubuntu -e mysql -p⟦hunter2⟧",
            "curl -u ⟦9f8a7b6c5d⟧: https://api.x.test/v1/charges",
            "**mysql -u root -p⟦hunter2⟧**",
            "<code>mysql -u root -p⟦hunter2⟧</code>",
            "\t@mysql -u root -p⟦hunter2⟧",
            "Ünïcode ✓ `mysql -p⟦pässwörd✓⟧` ✓",
        ] {
            check(line);
        }
    }

    #[test]
    fn everything_else_is_left_as_it_is() {
        for line in [
            "mkdir -p src/lib && mkdir -pv out",
            "ssh -p 22 host",
            "docker run -p 8080:80 -u 1000:1000 nginx",
            "docker run -d -v db:/var/lib/mysql -p3306:3306 mysql:8",
            "docker run --name mysql -p3306:3306 mysql:8",
            "docker run --name \"mysql\" -p3306:3306 mysql:8",
            "docker login --password-stdin",
            "mysql -u admin -p shop",
            "mysql -p$MYSQL_PASSWORD shop",
            "mysql -p\"$MYSQL_PASSWORD\" shop",
            "mysql -p$(cat /run/secret) shop",
            "mysql -p`cat /run/secret` shop",
            "mysql -p<password> shop",
            "Bash(mysql -p*)",
            "Bash(curl -u *)",
            "Bash(mysql:*)",
            "\"allow\": [\"Bash(docker login *)\", \"Bash(mkdir -p out)\"]",
            "allowed-tools: Bash(curl *), Bash(redis-cli *), Bash(ls -a src)",
            "curl -u me https://example.com:8080/x",
            "curl -u me:$TOKEN https://example.com",
            "curl -u \"$NAME:$TOKEN\" https://example.com",
            "curl --user-agent me:x https://example.com",
            "mysql shop && mkdir -pv out",
            "mysql shop\nmkdir -pv out",
            "grep -a mysql log; tar -pxf a.tar",
            "chown -u me:staff",
            "sshpass -p $PASS ssh-copy-id -p 2222 root@host",
            "sshpass -e mosh -p 2222 host",
            "Connect with `mysql -u root -p`. Then type it.",
            "Do not use `docker login -p`: it leaks.",
            "Do not use `sshpass -p`!",
            "(see `mysql -p`).",
            "Is it `redis-cli -a`?",
            "Connect with mysql -u root -p.",
            "Run `docker login`, then `mkdir -p build`.",
            "Back up /var/lib/mysql with `cp -pr` first.",
            "Install mysql, then run mkdir -pv out and don't stop",
            "| mysql | `cp -pr` |",
            "sudo docker run -d --name mongo -p 27017:27017 mongo:7",
            "sudo podman run --restart always --name mongo -p 27017 mongo:7",
            "sudo docker run -d -v db:/var/lib/mysql -p3306:3306 mysql:8",
            "Run docker login before mkdir -p build",
            "docker login first, then docker run -p 8080:80 app",
            "mongo runs in Docker: docker run -p 27017:27017 mongo",
            "redis-cli and ls -a src",
            "Use curl for checks and docker run -u 1000:1000 for images",
            "curl -u \"$(op read op://dev/x/user):$(op read op://dev/x/pass)\" https://x.test",
            "mysqladmin ping -h localhost -p$$MYSQL_ROOT_PASSWORD",
            "mysql -p%DB_PASS% shop",
            "curl -u \"me:$env:TOKEN\" https://x.test",
            "curl -u \"$env:NAME:$env:TOKEN\" https://x.test",
            "curl -u {{user}}:{{pass}} https://x.test",
            "curl -u longname123 https://x.test",
            "",
            "-",
            "\"",
            "`",
            "mysql '",
            "mysql \\",
            "curl -u",
            "curl -u ${",
            "curl -u ${A:",
            "curl -u ${é}",
        ] {
            check(line);
        }
    }

    #[test]
    fn arguments_given_as_a_list_are_read_with_their_command() {
        let hidden = |command: &str, args: &[&str]| in_arguments(command, args.iter().copied()).iter().map(Option::is_some).collect::<Vec<_>>();
        assert_eq!(hidden("curl", &["-u", "me:hunter2", "https://x.test"]), [false, true, false]);
        assert_eq!(hidden("C:\\Program Files\\mysql.exe", &["-phunter2", "shop"]), [true, false]);
        assert_eq!(hidden("docker", &["login", "-p", "hunter2"]), [false, false, true]);
        assert_eq!(hidden("docker", &["run", "-p", "80:80", "-phunter2"]), [false; 4]);
        assert_eq!(hidden("npx", &["-p", "pkg", "-u", "a:b"]), [false; 4]);
        assert_eq!(hidden("claude", &["mcp", "add", "db", "--", "mysql", "-phunter2"]), [false, false, false, false, false, true]);
    }

    /// Words, signs and quotes in any order: nothing may panic, take long or
    /// change more than passwords.
    #[test]
    fn odd_input_is_safe() {
        let parts = [
            "mysql", "curl", "docker", "login", "sshpass", "sudo", "-p", "-u", "-a", "me:pw", "pw", "${A:-b}", "$A", "\"", "'", "`", "\\", "(", ")", ";", "|",
            "&", " ", " ", " ", "\n", "\r\n", "é", "✓", "-", ":", "=", "*", ".", "/",
        ];
        let mut seed = 7u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 3) as usize
        };
        for _ in 0..60_000 {
            let text: String = (0..next() % 24).map(|_| parts[next() % parts.len()]).collect();
            let masked = mask(&text);
            let mut rest = text.as_str();
            // What is not masked is there in the same order.
            for (index, piece) in masked.split(MASK).enumerate() {
                let at = rest.find(piece).unwrap_or_else(|| panic!("{text:?} became {masked:?}"));
                assert!(index > 0 || at == 0, "{text:?} became {masked:?}");
                rest = &rest[at + piece.len()..];
            }
            redact_text(&text);
        }
        for text in [
            "mysql ".to_owned() + &"(".repeat(200_000),
            "mysql ".to_owned() + &"' \"".repeat(100_000),
            "\"'".repeat(100_000),
            "curl ".to_owned() + &"\"".repeat(200_000),
            "(".repeat(300) + "curl " + &"\"".repeat(200_000),
            "(".repeat(100_000) + &"`".repeat(100_000),
        ] {
            let started = std::time::Instant::now();
            mask(&text);
            assert!(started.elapsed() < std::time::Duration::from_secs(5));
        }
    }
}
