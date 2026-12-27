//! User themes: which design tokens a theme may set, what values they may
//! hold, and a strict reader for a theme's files.
//!
//! A user theme is data, never code. It may assign the documented tokens and
//! nothing else: no at-rules, no `url()`, no selector but its own, no nested
//! rules, no escapes, no comments inside a value. What passes is handed on
//! as name and value pairs, and the interface writes them out again itself,
//! so the text of a theme file never reaches the window as it was written.
//!
//! The catalogue below is the list of tokens a user theme may set. The
//! design system defines the tokens (`apps/desktop/src/design-system/tokens.css`)
//! and the built-in themes assign them; a test reads both and fails when the
//! catalogue and the design system disagree.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Json;

/// Largest `theme.css` read.
pub const MAX_CSS_BYTES: usize = 64 * 1024;
/// Largest `theme.json` read.
pub const MAX_MANIFEST_BYTES: usize = 16 * 1024;
/// Largest exported theme file read on import.
pub const MAX_EXPORT_BYTES: usize = 128 * 1024;
/// Longest value of one token. The longest built-in value is about 130.
pub const MAX_VALUE_CHARS: usize = 240;
pub const MAX_NAME_CHARS: usize = 60;
pub const MAX_DESCRIPTION_CHARS: usize = 200;
/// Longest folder name of a user theme.
pub const MAX_ID_CHARS: usize = 40;

/// What marks a file as a theme exported by this app.
pub const EXPORT_KIND: &str = "claudecodetoys.theme";
/// Raised when the file's layout changes in a way an older version cannot read.
pub const EXPORT_FORMAT: u64 = 1;
const EXPORT_FIELDS: [&str; 6] = ["kind", "formatVersion", "name", "description", "modes", "tokens"];

/// The `data-theme` value of a user theme is this prefix and its id, so a
/// user theme can never stand in for a built-in one.
pub const USER_PREFIX: &str = "user:";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 2] = [ThemeMode::Light, ThemeMode::Dark];

    pub fn as_str(self) -> &'static str {
        match self {
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "light" => Some(ThemeMode::Light),
            "dark" => Some(ThemeMode::Dark),
            _ => None,
        }
    }
}

/// The kind of value a token holds, which decides what is accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum TokenKind {
    /// A colour: `#rgb`, `#rrggbb` (with alpha too), a colour function such
    /// as `oklch()` or `rgb()`, or `transparent`, `black`, `white`.
    Colour,
    /// `0` or a number in `px`, `rem`, `em` or `%`.
    Length,
    /// A plain number.
    Number,
    /// A duration in `ms` or `s`.
    Time,
    /// A named easing or `cubic-bezier()`.
    Easing,
    /// `none`, or shadows separated by commas.
    Shadow,
    /// Font family names separated by commas.
    FontStack,
}

/// A design token a user theme may set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenSpec {
    pub name: &'static str,
    /// What it colours or shapes, in a few plain words.
    pub label: &'static str,
    /// The heading it is listed under.
    pub group: &'static str,
    pub kind: TokenKind,
    /// A theme must set it in every mode it supports. The others have a
    /// default in the design system.
    pub required: bool,
}

const fn token(name: &'static str, label: &'static str, group: &'static str, kind: TokenKind, required: bool) -> TokenSpec {
    TokenSpec { name, label, group, kind, required }
}

const BACKGROUNDS: &str = "Backgrounds";
const TEXT: &str = "Text";
const LINES: &str = "Lines";
const ACCENT: &str = "Accent";
const STATUS: &str = "Status";
const LEVELS: &str = "Configuration levels";
const SHAPE: &str = "Shape";
const SHADOWS: &str = "Shadows";
const TYPE: &str = "Type";
const MOTION: &str = "Motion";

use TokenKind::{Colour, Easing, FontStack, Length, Number, Shadow, Time};

/// Every token a user theme may set, in the order an editor shows them.
///
/// Two tokens of the design system are left out on purpose: `--density`
/// belongs to the density setting, and the `--layout-*` sizes are layout,
/// not appearance, so a theme cannot squeeze the navigation out of view.
pub const TOKENS: &[TokenSpec] = &[
    token("--bg-app", "Page background", BACKGROUNDS, Colour, true),
    token("--bg-sidebar", "Sidebar", BACKGROUNDS, Colour, true),
    token("--bg-surface", "Panels and cards", BACKGROUNDS, Colour, true),
    token("--bg-raised", "Menus and dialogs", BACKGROUNDS, Colour, true),
    token("--bg-sunken", "Recessed areas", BACKGROUNDS, Colour, true),
    token("--bg-overlay", "Shade behind dialogs", BACKGROUNDS, Colour, true),
    token("--bg-hover", "Under the pointer", BACKGROUNDS, Colour, true),
    token("--bg-active", "Pressed", BACKGROUNDS, Colour, true),
    token("--bg-selected", "Selected", BACKGROUNDS, Colour, true),
    token("--fg", "Text", TEXT, Colour, true),
    token("--fg-muted", "Quieter text", TEXT, Colour, true),
    token("--fg-subtle", "Quietest text", TEXT, Colour, true),
    token("--fg-disabled", "Unavailable text", TEXT, Colour, true),
    token("--fg-on-brand", "Text on the accent colour", TEXT, Colour, true),
    token("--line-subtle", "Faint lines", LINES, Colour, true),
    token("--line", "Lines", LINES, Colour, true),
    token("--line-strong", "Strong lines", LINES, Colour, true),
    token("--focus", "Keyboard focus ring", LINES, Colour, true),
    token("--brand", "Accent", ACCENT, Colour, true),
    token("--brand-hover", "Accent under the pointer", ACCENT, Colour, true),
    token("--brand-active", "Accent when pressed", ACCENT, Colour, true),
    token("--brand-subtle", "Accent tint", ACCENT, Colour, true),
    token("--brand-fg", "Accent text", ACCENT, Colour, true),
    token("--success", "Success", STATUS, Colour, true),
    token("--success-subtle", "Success tint", STATUS, Colour, true),
    token("--success-fg", "Success text", STATUS, Colour, true),
    token("--warning", "Warning", STATUS, Colour, true),
    token("--warning-subtle", "Warning tint", STATUS, Colour, true),
    token("--warning-fg", "Warning text", STATUS, Colour, true),
    token("--danger", "Danger", STATUS, Colour, true),
    token("--danger-subtle", "Danger tint", STATUS, Colour, true),
    token("--danger-fg", "Danger text", STATUS, Colour, true),
    token("--info", "Information", STATUS, Colour, true),
    token("--info-subtle", "Information tint", STATUS, Colour, true),
    token("--info-fg", "Information text", STATUS, Colour, true),
    token("--scope-user", "User level", LEVELS, Colour, true),
    token("--scope-project", "Project level", LEVELS, Colour, true),
    token("--scope-local", "Local level", LEVELS, Colour, true),
    token("--scope-managed", "Organisation level", LEVELS, Colour, true),
    token("--shape-control", "Corners of controls", SHAPE, Length, true),
    token("--shape-surface", "Corners of panels", SHAPE, Length, true),
    token("--shape-overlay", "Corners of dialogs", SHAPE, Length, true),
    token("--shape-pill", "Corners of pills", SHAPE, Length, false),
    token("--border-w", "Border width", SHAPE, Length, false),
    token("--elev-raised", "Shadow of raised things", SHADOWS, Shadow, true),
    token("--elev-floating", "Shadow of menus", SHADOWS, Shadow, true),
    token("--elev-modal", "Shadow of dialogs", SHADOWS, Shadow, true),
    token("--font-ui", "Interface font", TYPE, FontStack, true),
    token("--font-heading", "Heading font", TYPE, FontStack, true),
    token("--font-code", "Code font", TYPE, FontStack, true),
    token("--type-xs", "Smallest text", TYPE, Length, false),
    token("--type-sm", "Body text", TYPE, Length, false),
    token("--type-base", "Emphasised text", TYPE, Length, false),
    token("--type-lg", "Section titles", TYPE, Length, false),
    token("--type-xl", "Large text", TYPE, Length, false),
    token("--type-2xl", "Page titles", TYPE, Length, false),
    token("--type-3xl", "Largest text", TYPE, Length, false),
    token("--tracking-display", "Heading letter spacing", TYPE, Length, false),
    token("--weight-display", "Heading weight", TYPE, Number, false),
    token("--dur-fast", "Quick changes", MOTION, Time, false),
    token("--dur-base", "Ordinary changes", MOTION, Time, false),
    token("--dur-slow", "Slow changes", MOTION, Time, false),
    token("--curve-out", "Easing as things appear", MOTION, Easing, false),
    token("--curve-in-out", "Easing as things move", MOTION, Easing, false),
];

/// The catalogue entry for a token name.
pub fn token_spec(name: &str) -> Option<&'static TokenSpec> {
    TOKENS.iter().find(|spec| spec.name == name)
}

// ---------------------------------------------------------------------------
// Values
// ---------------------------------------------------------------------------

const COLOUR_FUNCTIONS: [&str; 9] = ["rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch"];
const COLOUR_WORDS: [&str; 4] = ["transparent", "currentcolor", "black", "white"];
const EASING_WORDS: [&str; 7] = ["linear", "ease", "ease-in", "ease-out", "ease-in-out", "step-start", "step-end"];
const GENERIC_FAMILIES: [&str; 13] = [
    "serif",
    "sans-serif",
    "monospace",
    "cursive",
    "fantasy",
    "system-ui",
    "ui-serif",
    "ui-sans-serif",
    "ui-monospace",
    "ui-rounded",
    "math",
    "emoji",
    "fangsong",
];
/// Words CSS gives a meaning of its own in any property.
const CSS_WIDE: [&str; 6] = ["inherit", "initial", "unset", "revert", "revert-layer", "default"];

/// Characters a value may contain at all. Everything that could end a
/// declaration or a block, start a comment, an at-rule or an escape, or
/// mark markup is missing on purpose.
fn allowed_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, ' ' | '#' | '.' | ',' | '%' | '-' | '+' | '(' | ')' | '/' | '"' | '\'' | '_')
}

fn describe_char(c: char) -> String {
    match c {
        ';' => "a semicolon".to_owned(),
        '{' | '}' => "a curly bracket".to_owned(),
        '\\' => "a backslash".to_owned(),
        '@' => "an @ sign".to_owned(),
        '<' | '>' => "an angle bracket".to_owned(),
        '!' => "an exclamation mark".to_owned(),
        ':' => "a colon".to_owned(),
        '*' => "an asterisk".to_owned(),
        c if c.is_control() => "a control character".to_owned(),
        c if !c.is_ascii() => format!("\"{c}\", which is not a plain ASCII character"),
        c => format!("\"{c}\""),
    }
}

/// Turns every run of white space into one space and trims the ends.
fn collapse_space(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Splits at `separator` where it is not inside brackets or quotes.
fn split_top(value: &str, separator: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut start = 0;
    for (index, c) in value.char_indices() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            (None, c) if c == separator && depth == 0 => {
                parts.push(&value[start..index]);
                start = index + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&value[start..]);
    parts
}

/// A number with an optional unit: `-0.015em`, `12px`, `.5`, `90%`.
/// Returns the number and the unit as written (possibly empty).
fn number_with_unit(text: &str) -> Option<(f64, &str)> {
    let digits_end = text
        .char_indices()
        .find(|(index, c)| !(c.is_ascii_digit() || *c == '.' || (*index == 0 && matches!(c, '-' | '+'))))
        .map_or(text.len(), |(index, _)| index);
    let (number, unit) = text.split_at(digits_end);
    let unsigned = number.trim_start_matches(['-', '+']);
    if unsigned.is_empty() || !unsigned.chars().any(|c| c.is_ascii_digit()) || unsigned.matches('.').count() > 1 || unsigned.ends_with('.') {
        return None;
    }
    if !(unit.is_empty() || unit == "%" || unit.chars().all(|c| c.is_ascii_alphabetic())) {
        return None;
    }
    number.parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| (n, unit))
}

/// `name(arguments)` as one whole value, with no brackets inside.
fn function_call(text: &str) -> Option<(&str, &str)> {
    let open = text.find('(')?;
    let name = &text[..open];
    let inner = text[open + 1..].strip_suffix(')')?;
    let plain_name = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic() || c == '-');
    (plain_name && !inner.contains(['(', ')'])).then_some((name, inner))
}

/// Functions that fetch something. Named in the refusal, so the reason is clear.
const LOADING_FUNCTIONS: [&str; 7] = ["url", "image", "image-set", "-webkit-image-set", "cross-fade", "element", "src"];

fn refuse_function(name: &str) -> String {
    let name = name.to_ascii_lowercase();
    if LOADING_FUNCTIONS.contains(&name.as_str()) {
        return format!("{name}() is not allowed: a theme cannot load files or web addresses.");
    }
    match name.as_str() {
        "var" | "env" | "attr" => format!("{name}() is not allowed: give the value itself."),
        _ => format!("{name}() is not allowed here."),
    }
}

/// The names written right before an opening bracket, such as `url` in `url(x)`.
fn function_names(lower: &str) -> Vec<&str> {
    lower
        .match_indices('(')
        .map(|(index, _)| {
            let before = &lower[..index];
            let start = before.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).map_or(0, |at| at + 1);
            &before[start..]
        })
        .filter(|name| !name.is_empty())
        .collect()
}

fn check_colour(value: &str) -> Result<(), String> {
    let lower = value.to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix('#') {
        return if matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            Ok(())
        } else {
            Err(format!("\"{value}\" is not a colour. Write a colour as #rrggbb, for example #1f6f68."))
        };
    }
    if COLOUR_WORDS.contains(&lower.as_str()) {
        return Ok(());
    }
    if let Some((name, inner)) = function_call(&lower) {
        if !COLOUR_FUNCTIONS.contains(&name) {
            return Err(refuse_function(name));
        }
        let slashes = inner.matches('/').count();
        let parts: Vec<&str> = inner.split([' ', ',', '/']).filter(|part| !part.is_empty()).collect();
        let parts_ok = parts
            .iter()
            .all(|part| *part == "none" || number_with_unit(part).is_some_and(|(_, unit)| matches!(unit, "" | "%" | "deg" | "rad" | "grad" | "turn")));
        return if parts_ok && (3..=4).contains(&parts.len()) && slashes <= 1 && (slashes == 0 || parts.len() == 4) {
            Ok(())
        } else {
            Err(format!("\"{value}\" is not a colour {name}() can describe."))
        };
    }
    if let Some(open) = lower.find('(') {
        return Err(refuse_function(&lower[..open]));
    }
    Err(format!("\"{value}\" is not a colour. Write a colour as #rrggbb, for example #1f6f68."))
}

fn check_length(value: &str) -> Result<(), String> {
    match number_with_unit(value) {
        Some((0.0, "")) => Ok(()),
        Some((_, "px" | "rem" | "em" | "%")) => Ok(()),
        _ => Err(format!("\"{value}\" is not a size. Write a number with px, rem or em, for example 6px.")),
    }
}

fn check_shadow(value: &str) -> Result<(), String> {
    if value.eq_ignore_ascii_case("none") {
        return Ok(());
    }
    for shadow in split_top(value, ',') {
        let parts = split_top(shadow.trim(), ' ');
        let mut lengths = 0;
        let mut colours = 0;
        let mut insets = 0;
        for part in parts.iter().map(|part| part.trim()).filter(|part| !part.is_empty()) {
            if part.eq_ignore_ascii_case("inset") {
                insets += 1;
            } else if check_length(part).is_ok() {
                lengths += 1;
            } else if check_colour(part).is_ok() {
                colours += 1;
            } else {
                return Err(check_colour(part).err().unwrap_or_else(|| format!("\"{part}\" does not belong in a shadow.")));
            }
        }
        if !(2..=4).contains(&lengths) || colours > 1 || insets > 1 {
            return Err(format!(
                "\"{}\" is not a shadow. Write offsets, blur and spread as sizes and one colour, for example 0 2px 6px #00000033.",
                shadow.trim()
            ));
        }
    }
    Ok(())
}

fn check_font_stack(value: &str) -> Result<(), String> {
    let families = split_top(value, ',');
    if families.len() > 12 {
        return Err("Name at most 12 fonts.".to_owned());
    }
    for family in families.iter().map(|family| family.trim()) {
        let quoted = family.len() >= 2 && ((family.starts_with('"') && family.ends_with('"')) || (family.starts_with('\'') && family.ends_with('\'')));
        let fine = if quoted {
            let inner = &family[1..family.len() - 1];
            !inner.trim().is_empty() && inner.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        } else {
            !family.is_empty()
                && family.split(' ').all(|word| {
                    word.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                        && word.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                        && !CSS_WIDE.contains(&word.to_ascii_lowercase().as_str())
                })
        };
        if !fine {
            return Err(format!("\"{family}\" is not a font name. A font name that contains spaces needs quotes, for example \"Segoe UI\"."));
        }
    }
    let last = families.last().map(|family| family.trim().to_ascii_lowercase()).unwrap_or_default();
    if !GENERIC_FAMILIES.contains(&last.as_str()) {
        return Err(format!("End the list with a general family such as sans-serif or monospace, so text still shows when \"{last}\" is not installed."));
    }
    Ok(())
}

/// Checks a value for a token of `kind`. Returns the value with its white
/// space tidied, which is the form that is kept.
pub fn check_value(kind: TokenKind, raw: &str) -> Result<String, String> {
    let value = collapse_space(raw);
    if value.is_empty() {
        return Err("It has no value.".to_owned());
    }
    if value.chars().count() > MAX_VALUE_CHARS {
        return Err(format!("The value is longer than {MAX_VALUE_CHARS} characters."));
    }
    let lower = value.to_ascii_lowercase();
    // Said first, because an address also holds characters refused below.
    if let Some(loader) = function_names(&lower).into_iter().find(|name| LOADING_FUNCTIONS.contains(name)) {
        return Err(refuse_function(loader));
    }
    if let Some(bad) = value.chars().find(|c| !allowed_char(*c)) {
        return Err(format!("The value contains {}, which a theme value cannot have.", describe_char(bad)));
    }
    if CSS_WIDE.contains(&lower.as_str()) {
        return Err(format!("\"{value}\" is not a value a theme can give."));
    }
    // Quotes belong to font names only.
    if kind != FontStack && value.contains(['"', '\'']) {
        return Err("Only font names can be in quotes.".to_owned());
    }
    let allowed_functions: &[&str] = match kind {
        Colour | Shadow => &COLOUR_FUNCTIONS,
        Easing => &["cubic-bezier"],
        _ => &[],
    };
    if let Some(foreign) = function_names(&lower).into_iter().find(|name| !allowed_functions.contains(name)) {
        return Err(refuse_function(foreign));
    }
    let checked = match kind {
        Colour => check_colour(&value),
        Length => check_length(&value),
        Number => match number_with_unit(&value) {
            Some((_, "")) => Ok(()),
            _ => Err(format!("\"{value}\" is not a plain number.")),
        },
        Time => match number_with_unit(&value) {
            Some((number, "ms" | "s")) if number >= 0.0 => Ok(()),
            _ => Err(format!("\"{value}\" is not a duration. Write it in ms, for example 150ms.")),
        },
        Easing => {
            let lower = value.to_ascii_lowercase();
            if EASING_WORDS.contains(&lower.as_str()) {
                Ok(())
            } else {
                match function_call(&lower) {
                    Some(("cubic-bezier", inner)) => {
                        let numbers: Vec<Option<f64>> =
                            inner.split(',').map(|part| number_with_unit(part.trim()).filter(|(_, unit)| unit.is_empty()).map(|(n, _)| n)).collect();
                        let fine = numbers.len() == 4
                            && numbers.iter().all(Option::is_some)
                            && [numbers[0], numbers[2]].iter().all(|x| x.is_some_and(|x| (0.0..=1.0).contains(&x)));
                        if fine {
                            Ok(())
                        } else {
                            Err(format!("\"{value}\" is not a cubic-bezier() curve: it takes four numbers, the first and third between 0 and 1."))
                        }
                    }
                    Some((name, _)) => Err(refuse_function(name)),
                    None => Err(format!("\"{value}\" is not an easing. Use ease-out or cubic-bezier(…).")),
                }
            }
        }
        Shadow => check_shadow(&value),
        FontStack => check_font_stack(&value),
    };
    checked.map(|()| value)
}

/// Checks one assignment: the token must be in the catalogue and its value
/// must suit it.
pub fn check_assignment(name: &str, raw: &str) -> Result<String, String> {
    let spec = token_spec(name).ok_or_else(|| unknown_token(name))?;
    check_value(spec.kind, raw).map_err(|reason| format!("{name}: {reason}"))
}

fn unknown_token(name: &str) -> String {
    if name.starts_with("--") {
        format!("{name} is not a design token this version of ClaudeCodeToys knows, so a theme cannot set it.")
    } else {
        format!("\"{name}\" is not a design token. A theme only sets tokens, whose names start with --.")
    }
}

// ---------------------------------------------------------------------------
// Theme folders: theme.css
// ---------------------------------------------------------------------------

/// Why a theme file was refused, with the line it was found on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CssProblem {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for CssProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "theme.css, line {}: {}", self.line, self.message)
    }
}

/// Which modes a block of a theme file applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockMode {
    /// `[data-theme="user:<id>"]`: every mode, unless a mode's own block says otherwise.
    Every,
    /// `[data-theme="user:<id>"][data-mode="light"]` or `"dark"`.
    Only(ThemeMode),
}

/// The assignments of a theme file, block by block, in file order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThemeCss {
    pub blocks: Vec<(BlockMode, Vec<(String, String)>)>,
}

impl ThemeCss {
    /// The values in effect in `mode`: the blocks for every mode, then the
    /// mode's own, later assignments winning as they do in CSS.
    pub fn tokens_for(&self, mode: ThemeMode) -> BTreeMap<String, String> {
        let mut tokens = BTreeMap::new();
        for wanted in [BlockMode::Every, BlockMode::Only(mode)] {
            for (block, assignments) in &self.blocks {
                if *block == wanted {
                    for (name, value) in assignments {
                        tokens.insert(name.clone(), value.clone());
                    }
                }
            }
        }
        tokens
    }

    pub fn covers(&self, mode: ThemeMode) -> bool {
        self.blocks.iter().any(|(block, _)| matches!(block, BlockMode::Every) || *block == BlockMode::Only(mode))
    }
}

struct Scanner {
    chars: Vec<char>,
    pos: usize,
    line: usize,
}

impl Scanner {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn at_comment(&self) -> bool {
        self.peek() == Some('/') && self.chars.get(self.pos + 1) == Some(&'*')
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn problem(&self, message: impl Into<String>) -> CssProblem {
        CssProblem { line: self.line, message: message.into() }
    }

    fn skip_comment(&mut self) -> Result<(), CssProblem> {
        let start = self.line;
        self.pos += 2;
        loop {
            match self.bump() {
                None => return Err(CssProblem { line: start, message: "A comment starts here and is never closed with */.".to_owned() }),
                Some('*') if self.peek() == Some('/') => {
                    self.pos += 1;
                    return Ok(());
                }
                Some(_) => {}
            }
        }
    }

    fn skip_space_and_comments(&mut self) -> Result<(), CssProblem> {
        loop {
            if self.at_comment() {
                self.skip_comment()?;
            } else if self.peek().is_some_and(char::is_whitespace) {
                self.bump();
            } else {
                return Ok(());
            }
        }
    }

    /// A quoted string, kept with its quotes. Nothing that could end a
    /// declaration or escape may be inside.
    fn quoted(&mut self, into: &mut String) -> Result<(), CssProblem> {
        let Some(quote) = self.bump() else { return Ok(()) };
        into.push(quote);
        loop {
            match self.bump() {
                None | Some('\n') => return Err(self.problem("A quoted text is not closed on the line it starts.")),
                Some(c) if c == quote => {
                    into.push(c);
                    return Ok(());
                }
                Some(c @ ('\\' | ';' | '{' | '}')) => {
                    return Err(self.problem(format!("A quoted text contains {}, which a theme cannot have.", describe_char(c))));
                }
                Some(c) => into.push(c),
            }
        }
    }
}

const AT_RULE: &str = "@-rules such as @import, @font-face or @media are not allowed in a theme. It can only set design tokens.";

/// Which block a selector names. Only the theme's own selectors are accepted.
fn block_for(selector: &str, id: &str) -> Option<BlockMode> {
    let compact: String = selector.chars().filter(|c| !c.is_whitespace()).collect::<String>().replace('\'', "\"");
    let own = format!("[data-theme=\"{USER_PREFIX}{id}\"]");
    let rest = compact.strip_prefix(&own)?;
    if rest.is_empty() {
        return Some(BlockMode::Every);
    }
    let mode = rest.strip_prefix("[data-mode=\"")?.strip_suffix("\"]")?;
    ThemeMode::parse(mode).map(BlockMode::Only)
}

/// Reads a theme file strictly. `id` is the theme's folder name: its blocks
/// must be `[data-theme="user:<id>"]`, optionally followed by
/// `[data-mode="light"]` or `[data-mode="dark"]`, and hold only assignments
/// of catalogue tokens with acceptable values. Comments are allowed between
/// assignments and are dropped.
pub fn parse_css(css: &str, id: &str) -> Result<ThemeCss, CssProblem> {
    if css.len() > MAX_CSS_BYTES {
        return Err(CssProblem { line: 1, message: format!("The file is larger than {} KB.", MAX_CSS_BYTES / 1024) });
    }
    let mut scanner = Scanner { chars: css.chars().collect(), pos: 0, line: 1 };
    let mut parsed = ThemeCss::default();
    let own = format!("[data-theme=\"{USER_PREFIX}{id}\"]");
    loop {
        scanner.skip_space_and_comments()?;
        match scanner.peek() {
            None => break,
            Some('@') => return Err(scanner.problem(AT_RULE)),
            Some('}') => return Err(scanner.problem("There is a } here without a { before it.")),
            Some('{') => return Err(scanner.problem("A block starts here without a selector before it.")),
            Some(_) => {}
        }

        let selector_line = scanner.line;
        let mut selector = String::new();
        loop {
            if scanner.at_comment() {
                scanner.skip_comment()?;
                selector.push(' ');
                continue;
            }
            match scanner.peek() {
                None => return Err(CssProblem { line: selector_line, message: "A selector here is not followed by {.".to_owned() }),
                Some('{') => {
                    scanner.bump();
                    break;
                }
                Some('"' | '\'') => scanner.quoted(&mut selector)?,
                Some(c @ ('}' | ';' | '@' | '\\' | '<')) => {
                    return Err(scanner.problem(format!("The selector contains {}. Only the theme's own selector, {own}, is allowed.", describe_char(c))));
                }
                Some(c) => {
                    selector.push(c);
                    scanner.bump();
                }
            }
            if selector.len() > 200 {
                return Err(CssProblem { line: selector_line, message: "A selector here is too long.".to_owned() });
            }
        }
        let selector = collapse_space(&selector);
        let block = block_for(&selector, id).ok_or_else(|| CssProblem {
            line: selector_line,
            message: format!(
                "\"{selector}\" is not this theme's selector. A theme only sets tokens under {own}, or {own}[data-mode=\"light\"] and {own}[data-mode=\"dark\"]."
            ),
        })?;

        let mut assignments = Vec::new();
        loop {
            scanner.skip_space_and_comments()?;
            match scanner.peek() {
                None => return Err(CssProblem { line: selector_line, message: "The block that starts here is never closed with }.".to_owned() }),
                Some('}') => {
                    scanner.bump();
                    break;
                }
                Some(';') => {
                    scanner.bump();
                    continue;
                }
                Some('@') => return Err(scanner.problem(AT_RULE)),
                Some('{') => return Err(scanner.problem("Nested blocks are not allowed. A block only holds token assignments.")),
                Some(_) => {}
            }

            let line = scanner.line;
            let mut name = String::new();
            loop {
                if scanner.at_comment() {
                    return Err(scanner.problem("A comment cannot be inside an assignment."));
                }
                match scanner.peek() {
                    None => return Err(CssProblem { line: selector_line, message: "The block that starts here is never closed with }.".to_owned() }),
                    Some(':') => {
                        scanner.bump();
                        break;
                    }
                    Some('{') => return Err(scanner.problem("Nested rules are not allowed. A block only holds token assignments.")),
                    Some(';' | '}') => return Err(CssProblem { line, message: format!("\"{}\" has no value.", name.trim()) }),
                    Some(c) => {
                        name.push(c);
                        scanner.bump();
                    }
                }
                if name.len() > 64 {
                    return Err(CssProblem { line, message: "A token name here is too long.".to_owned() });
                }
            }
            let name = name.trim().to_owned();
            let spec = token_spec(&name).ok_or_else(|| CssProblem { line, message: unknown_token(&name) })?;

            let mut value = String::new();
            loop {
                if scanner.at_comment() {
                    return Err(scanner.problem("A comment cannot be inside a value."));
                }
                match scanner.peek() {
                    None => return Err(CssProblem { line: selector_line, message: "The block that starts here is never closed with }.".to_owned() }),
                    Some(';') => {
                        scanner.bump();
                        break;
                    }
                    Some('}') => break,
                    Some('{') => return Err(scanner.problem("Nested rules are not allowed. A block only holds token assignments.")),
                    Some('"' | '\'') => scanner.quoted(&mut value)?,
                    Some(c) => {
                        value.push(c);
                        scanner.bump();
                    }
                }
                // Bytes, counted as it grows: white space is tidied away later, so allow for some.
                if value.len() > MAX_VALUE_CHARS * 4 {
                    return Err(CssProblem { line, message: format!("The value of {name} is longer than {MAX_VALUE_CHARS} characters.") });
                }
            }
            let value = check_value(spec.kind, &value).map_err(|reason| CssProblem { line, message: format!("{name}: {reason}") })?;
            assignments.push((name, value));
        }
        parsed.blocks.push((block, assignments));
    }
    if parsed.blocks.is_empty() {
        return Err(CssProblem { line: 1, message: format!("The file sets nothing. Put the tokens inside {own} {{ … }}.") });
    }
    Ok(parsed)
}

// ---------------------------------------------------------------------------
// A whole theme
// ---------------------------------------------------------------------------

/// A user theme as the app keeps it: checked, with every value tidied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThemeData {
    pub name: String,
    pub description: String,
    /// Light first when both.
    pub modes: Vec<ThemeMode>,
    /// The tokens of each supported mode.
    pub tokens: BTreeMap<ThemeMode, BTreeMap<String, String>>,
}

fn clean_text(text: &str, limit: usize) -> String {
    collapse_space(text).chars().filter(|c| !c.is_control()).take(limit).collect()
}

/// Checks a theme the app is asked to keep and returns it tidied: a name,
/// at least one mode, and for each mode every required token with a value
/// that suits it. Tokens of modes it does not support are dropped.
pub fn check_theme(data: ThemeData) -> Result<ThemeData, String> {
    let name = clean_text(&data.name, usize::MAX);
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(format!("Give the theme a name of up to {MAX_NAME_CHARS} characters."));
    }
    let description = clean_text(&data.description, MAX_DESCRIPTION_CHARS);
    let modes: Vec<ThemeMode> = ThemeMode::ALL.into_iter().filter(|mode| data.modes.contains(mode)).collect();
    if modes.is_empty() {
        return Err("A theme needs a light mode, a dark mode or both.".to_owned());
    }
    let mut tokens = BTreeMap::new();
    for mode in &modes {
        let given = data.tokens.get(mode).cloned().unwrap_or_default();
        let mut checked = BTreeMap::new();
        for (name, value) in given {
            let value = check_assignment(&name, &value).map_err(|reason| format!("{} mode: {reason}", capitalised(mode.as_str())))?;
            checked.insert(name, value);
        }
        let missing: Vec<&str> = TOKENS.iter().filter(|spec| spec.required && !checked.contains_key(spec.name)).map(|spec| spec.name).collect();
        if !missing.is_empty() {
            return Err(format!("{} mode does not set {}.", capitalised(mode.as_str()), list_some(&missing)));
        }
        tokens.insert(*mode, checked);
    }
    Ok(ThemeData { name, description, modes, tokens })
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// "a, b, c and 4 more".
fn list_some(names: &[&str]) -> String {
    const SHOWN: usize = 4;
    if names.len() <= SHOWN {
        return names.join(", ");
    }
    format!("{} and {} more", names[..SHOWN].join(", "), names.len() - SHOWN)
}

/// A valid folder name for a user theme.
pub fn check_id(id: &str) -> Result<(), String> {
    let fine = !id.is_empty()
        && id.chars().count() <= MAX_ID_CHARS
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.starts_with('-')
        && !id.ends_with('-');
    if fine { Ok(()) } else { Err(format!("The folder name \"{id}\" can only use lowercase letters, digits and hyphens, up to {MAX_ID_CHARS} characters.")) }
}

/// A folder name made from a theme's name, different from every name
/// `taken` reports: "Night shift" becomes `night-shift`, then `night-shift-2`.
pub fn id_from_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut base = String::new();
    for c in name.chars().map(|c| c.to_ascii_lowercase()) {
        if c.is_ascii_alphanumeric() {
            base.push(c);
        } else if !base.is_empty() && !base.ends_with('-') {
            base.push('-');
        }
    }
    let mut base: String = base.trim_end_matches('-').chars().take(MAX_ID_CHARS - 4).collect();
    base = base.trim_end_matches('-').to_owned();
    if base.is_empty() {
        base = "theme".to_owned();
    }
    if !taken(&base) {
        return base;
    }
    (2..).map(|n| format!("{base}-{n}")).find(|candidate| !taken(candidate)).unwrap_or(base)
}

/// The `theme.json` of a theme folder.
pub fn manifest_text(data: &ThemeData) -> String {
    let document = serde_json::json!({
        "name": data.name,
        "description": data.description,
        "modes": data.modes.iter().map(|mode| mode.as_str()).collect::<Vec<_>>(),
    });
    let mut text = serde_json::to_string_pretty(&document).unwrap_or_default();
    text.push('\n');
    text
}

/// The `theme.css` of a theme folder: one block per mode.
pub fn css_text(id: &str, data: &ThemeData) -> String {
    let mut out = format!("/* {} — a ClaudeCodeToys theme. Only design tokens can be set here. */\n", data.name.replace("*/", "* /"));
    for mode in &data.modes {
        out.push_str(&format!("\n[data-theme=\"{USER_PREFIX}{id}\"][data-mode=\"{}\"] {{\n", mode.as_str()));
        let tokens = data.tokens.get(mode).cloned().unwrap_or_default();
        // Catalogue order reads better than alphabetical.
        for spec in TOKENS {
            if let Some(value) = tokens.get(spec.name) {
                out.push_str(&format!("  {}: {value};\n", spec.name));
            }
        }
        out.push_str("}\n");
    }
    out
}

/// Reads a theme folder's two files. `None` stands for a missing file.
pub fn read_folder(id: &str, manifest: Option<&str>, css: Option<&str>) -> Result<ThemeData, String> {
    check_id(id)?;
    let manifest = manifest.ok_or("The folder has no theme.json, which names the theme and its modes.")?;
    if manifest.len() > MAX_MANIFEST_BYTES {
        return Err(format!("theme.json is larger than {} KB.", MAX_MANIFEST_BYTES / 1024));
    }
    let value: Json = serde_json::from_str(manifest).map_err(|error| format!("theme.json is not valid JSON: {error}"))?;
    let Json::Object(map) = value else {
        return Err("theme.json must hold a JSON object, written between { and }.".to_owned());
    };
    let name = map.get("name").and_then(Json::as_str).unwrap_or_default();
    let description = map.get("description").and_then(Json::as_str).unwrap_or_default();
    let modes = read_modes(map.get("modes")).map_err(|reason| format!("theme.json: {reason}"))?;

    let css = css.ok_or("The folder has no theme.css, which holds the theme's colours and shapes.")?;
    let parsed = parse_css(css, id).map_err(|problem| problem.to_string())?;
    if let Some(mode) = modes.iter().find(|mode| !parsed.covers(**mode)) {
        return Err(format!("theme.json says the theme has a {} mode, but theme.css has no block for it.", mode.as_str()));
    }
    let tokens = modes.iter().map(|mode| (*mode, parsed.tokens_for(*mode))).collect();
    check_theme(ThemeData { name: name.to_owned(), description: description.to_owned(), modes, tokens })
}

fn read_modes(value: Option<&Json>) -> Result<Vec<ThemeMode>, String> {
    let list = value.and_then(Json::as_array).ok_or("\"modes\" must list \"light\", \"dark\" or both.")?;
    let mut modes = Vec::new();
    for item in list {
        let mode = item.as_str().and_then(ThemeMode::parse).ok_or("\"modes\" can only hold \"light\" and \"dark\".")?;
        if !modes.contains(&mode) {
            modes.push(mode);
        }
    }
    if modes.is_empty() {
        return Err("\"modes\" must list \"light\", \"dark\" or both.".to_owned());
    }
    Ok(modes)
}

// ---------------------------------------------------------------------------
// Sharing: one JSON file
// ---------------------------------------------------------------------------

/// A theme as the text of one file to share.
pub fn export_text(data: &ThemeData) -> String {
    let tokens: serde_json::Map<String, Json> = data
        .modes
        .iter()
        .map(|mode| {
            let values = data.tokens.get(mode).cloned().unwrap_or_default();
            let ordered: serde_json::Map<String, Json> =
                TOKENS.iter().filter_map(|spec| values.get(spec.name).map(|value| (spec.name.to_owned(), Json::String(value.clone())))).collect();
            (mode.as_str().to_owned(), Json::Object(ordered))
        })
        .collect();
    let document = serde_json::json!({
        "kind": EXPORT_KIND,
        "formatVersion": EXPORT_FORMAT,
        "name": data.name,
        "description": data.description,
        "modes": data.modes.iter().map(|mode| mode.as_str()).collect::<Vec<_>>(),
        "tokens": tokens,
    });
    let mut text = serde_json::to_string_pretty(&document).unwrap_or_default();
    text.push('\n');
    text
}

/// Reads a shared theme file. Tokens this version does not know are left
/// out and reported; anything else that is not right refuses the file.
/// Returns the checked theme and notes for the reader.
pub fn import_text(text: &str) -> Result<(ThemeData, Vec<String>), String> {
    if text.len() > MAX_EXPORT_BYTES {
        return Err("That file is too large to be a theme.".to_owned());
    }
    let value: Json = serde_json::from_str(text).map_err(|error| format!("That file is not valid JSON: {error}"))?;
    let Json::Object(map) = value else {
        return Err("A theme file holds a JSON object, written between { and }.".to_owned());
    };
    match map.get("kind").and_then(Json::as_str) {
        Some(EXPORT_KIND) => {}
        Some(kind) if kind.starts_with("claudecodetoys.") => return Err(format!("This is a ClaudeCodeToys file of another kind ({kind}), not a theme.")),
        _ => return Err("This is not a theme file: it does not say \"kind\": \"claudecodetoys.theme\".".to_owned()),
    }
    let mut notes = Vec::new();
    if map.get("formatVersion").and_then(Json::as_u64).unwrap_or(EXPORT_FORMAT) > EXPORT_FORMAT {
        notes.push("This file was written by a newer version of ClaudeCodeToys. What this version understands was read.".to_owned());
    }
    let unknown_fields: Vec<&str> = map.keys().map(String::as_str).filter(|key| !EXPORT_FIELDS.contains(key)).collect();
    if !unknown_fields.is_empty() {
        notes.push(format!("Not understood, and left out: {}.", unknown_fields.join(", ")));
    }
    let modes = read_modes(map.get("modes"))?;
    let Some(Json::Object(by_mode)) = map.get("tokens") else {
        return Err("This theme file has no tokens in it.".to_owned());
    };
    let mut tokens = BTreeMap::new();
    let mut unknown_tokens: Vec<String> = Vec::new();
    for mode in &modes {
        let Some(Json::Object(values)) = by_mode.get(mode.as_str()) else {
            return Err(format!("The theme says it has a {} mode, but the file has no tokens for it.", mode.as_str()));
        };
        let mut kept = BTreeMap::new();
        for (name, value) in values {
            if token_spec(name).is_none() {
                if !unknown_tokens.contains(name) {
                    unknown_tokens.push(name.clone());
                }
                continue;
            }
            let Some(value) = value.as_str() else {
                return Err(format!("{name} must be text."));
            };
            kept.insert(name.clone(), value.to_owned());
        }
        tokens.insert(*mode, kept);
    }
    if !unknown_tokens.is_empty() {
        let names: Vec<&str> = unknown_tokens.iter().map(String::as_str).collect();
        notes.push(format!("Tokens this version does not know were left out: {}.", list_some(&names)));
    }
    let name = map.get("name").and_then(Json::as_str).unwrap_or_default();
    let description = map.get("description").and_then(Json::as_str).unwrap_or_default();
    let name = if collapse_space(name).is_empty() { "Imported theme" } else { name };
    let theme = check_theme(ThemeData { name: name.to_owned(), description: description.to_owned(), modes, tokens })?;
    Ok((theme, notes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    /// The required tokens with plain values, for one mode.
    fn complete(colour: &str) -> BTreeMap<String, String> {
        TOKENS
            .iter()
            .filter(|spec| spec.required)
            .map(|spec| {
                let value = match spec.kind {
                    Colour => colour,
                    Length => "6px",
                    Shadow => "none",
                    FontStack => "system-ui, sans-serif",
                    Number => "600",
                    Time => "120ms",
                    Easing => "ease-out",
                };
                (spec.name.to_owned(), value.to_owned())
            })
            .collect()
    }

    fn css_for(id: &str, blocks: &[(&str, &BTreeMap<String, String>)]) -> String {
        let mut css = String::new();
        for (suffix, tokens) in blocks {
            css.push_str(&format!("[data-theme=\"user:{id}\"]{suffix} {{\n"));
            for (name, value) in *tokens {
                css.push_str(&format!("  {name}: {value};\n"));
            }
            css.push_str("}\n");
        }
        css
    }

    fn manifest(modes: &str) -> String {
        format!(r#"{{ "name": "Harbour", "description": "Sea and rope.", "modes": {modes} }}"#)
    }

    #[test]
    fn values_that_suit_their_token_are_accepted_and_tidied() {
        for (kind, value) in [
            (Colour, "#1f6f68"),
            (Colour, "#FFF"),
            (Colour, "#00000033"),
            (Colour, "oklch(0.48 0.09 185)"),
            (Colour, "oklch(0.24 0.012 260 / 0.32)"),
            (Colour, "rgb(0 0 0 / 0.7)"),
            (Colour, "rgba(10, 20, 30, 0.5)"),
            (Colour, "hsl(210deg 40% 30%)"),
            (Colour, "transparent"),
            (Length, "0"),
            (Length, "0.375rem"),
            (Length, "-0.015em"),
            (Length, "9999px"),
            (Number, "600"),
            (Number, "0.875"),
            (Time, "0ms"),
            (Time, "0.2s"),
            (Easing, "cubic-bezier(0.34, 1.4, 0.64, 1)"),
            (Easing, "ease-in-out"),
            (Shadow, "none"),
            (Shadow, "0 0 0 1px oklch(0.24 0.012 260 / 0.08), 0 4px 12px -2px oklch(0.24 0.012 260 / 0.12)"),
            (Shadow, "inset 2px 2px 0 0 #000"),
            (FontStack, "\"Geist Variable\", system-ui, \"Segoe UI\", sans-serif"),
            (FontStack, "'JetBrains Mono', Consolas, monospace"),
            // As a production build writes the built-in themes, which is what a copy of one reads.
            (Colour, "lab(11.7934% -.476763 -4.41099/.32)"),
            (Colour, "oklch(.48 .09 185)"),
            (Colour, "#ffffff0f"),
            (Length, ".375rem"),
            (Length, "-.015em"),
            (Easing, "cubic-bezier(.23,1,.32,1)"),
            (Shadow, "0 0 0 1px lab(11.79% -.47 -4.41/.08),0 4px 12px -2px #0000001f"),
            (FontStack, "\"Geist Variable\",system-ui,\"Segoe UI\",sans-serif"),
            (FontStack, "Geist Variable,system-ui,Segoe UI,sans-serif"),
        ] {
            assert!(check_value(kind, value).is_ok(), "{kind:?} {value}: {:?}", check_value(kind, value));
        }
        assert_eq!(check_value(Shadow, "\n    0 0 0 1px #000,\n    0 2px 4px  #0003 ").as_deref(), Ok("0 0 0 1px #000, 0 2px 4px #0003"));
    }

    #[test]
    fn values_that_could_load_run_or_break_out_are_refused() {
        for (kind, value, says) in [
            (Colour, "url(https://example.com/x.png)", "cannot load"),
            (Shadow, "0 0 4px url(x)", "cannot load"),
            (FontStack, "image-set(\"a.png\" 1x), sans-serif", "cannot load"),
            (Length, "calc(1px + 2px)", "calc() is not allowed"),
            (Colour, "var(--fg)", "give the value itself"),
            (Colour, "expression(alert(1))", "not allowed"),
            (Colour, "red; } body { background: red", "semicolon"),
            (Colour, "#fff }", "curly bracket"),
            (Colour, "#fff /* } */", "asterisk"),
            (Colour, "\\75 rl(x)", "backslash"),
            (Colour, "#fff !important", "exclamation mark"),
            (Colour, "@import", "@ sign"),
            (Colour, "</style><script>", "angle bracket"),
            (Colour, "#fff\u{0}", "control character"),
            (Colour, "inherit", "not a value a theme can give"),
            (Colour, "\"#fff\"", "Only font names"),
            (Colour, "#12345", "not a colour"),
            (Colour, "oklch(0.5 0.1)", "not a colour"),
            (Colour, "rgb(0 0 0 / 1 / 2)", "not a colour"),
            (Colour, "rgb(calc(1) 0 0)", "not allowed"),
            (Length, "10vh", "not a size"),
            (Length, "12", "not a size"),
            (Number, "12px", "not a plain number"),
            (Time, "-5ms", "not a duration"),
            (Easing, "cubic-bezier(2, 0, 0, 1)", "between 0 and 1"),
            (Shadow, "0 #000", "not a shadow"),
            (FontStack, "\"Fancy\\\"Font\", serif", "backslash"),
            (FontStack, "Geist", "general family"),
            (FontStack, "inherit, sans-serif", "not a font name"),
        ] {
            let error = check_value(kind, value).expect_err(value);
            assert!(error.contains(says), "{kind:?} {value:?}: {error}");
        }
        let overlong = format!("0 0 0 1px {}", "#000000, 0 0 0 1px ".repeat(20));
        assert!(check_value(Shadow, &overlong).expect_err("overlong").contains("longer than"));
        assert!(check_assignment("--made-up", "#fff").expect_err("unknown").contains("not a design token this version"));
        assert!(check_assignment("color", "#fff").expect_err("not a token").contains("start with --"));
    }

    #[test]
    fn a_theme_file_with_its_own_blocks_is_read() {
        let light = complete("#ffffff");
        let dark = complete("#101010");
        let css = format!(
            "/* Harbour: a header comment */\n{}\n/* }} body {{ background: url(x) }} */\n{}",
            css_for("harbour", &[("", &light)]),
            css_for("harbour", &[("[data-mode=\"dark\"]", &dark)])
        );
        let data = read_folder("harbour", Some(&manifest(r#"["light", "dark"]"#)), Some(&css)).expect("valid");
        assert_eq!(data.name, "Harbour");
        assert_eq!(data.modes, vec![ThemeMode::Light, ThemeMode::Dark]);
        assert_eq!(data.tokens[&ThemeMode::Light]["--fg"], "#ffffff");
        assert_eq!(data.tokens[&ThemeMode::Dark]["--fg"], "#101010", "the dark block wins over the block for every mode");
        assert!(data.tokens[&ThemeMode::Light].keys().all(|name| token_spec(name).is_some()), "nothing from the comment got in");

        // Selectors may use other quotes and spacing; one block per mode is the app's own layout.
        let spaced = css_for("harbour", &[("", &light)]).replace("[data-theme=\"user:harbour\"]", "[ data-theme = 'user:harbour' ]");
        assert!(read_folder("harbour", Some(&manifest(r#"["light"]"#)), Some(&spaced)).is_ok());
    }

    #[test]
    fn theme_files_that_try_to_do_more_than_set_tokens_are_refused() {
        let light = complete("#ffffff");
        let base = css_for("harbour", &[("", &light)]);
        let cases: Vec<(String, &str)> = vec![
            (format!("@import url(\"https://example.com/evil.css\");\n{base}"), "@-rules"),
            (format!("{base}\n@font-face {{ font-family: X; src: url(x.woff2); }}"), "@-rules"),
            (base.replace("--fg: #ffffff;", "--fg: url(https://example.com/beacon.png);"), "cannot load"),
            // A stray } closes the block early; what follows is then a selector of its own.
            (
                base.replace("--fg: #ffffff;", "--fg: #fff; } body { background: red; } [data-theme=\"user:harbour\"] {"),
                "\"body\" is not this theme's selector",
            ),
            (format!("{base}}}"), "without a { before it"),
            (format!("}}\n{base}"), "without a { before it"),
            (base.replace("--fg: #ffffff;", "--fg: #fff /* ; } body { color: red } */;"), "comment cannot be inside a value"),
            (base.replace("--fg: #ffffff;", "--fg: #fff; /* never closed"), "never closed with */"),
            (base.replace("[data-theme=\"user:harbour\"]", "body"), "not this theme's selector"),
            (base.replace("[data-theme=\"user:harbour\"]", "[data-theme=\"workshop\"]"), "not this theme's selector"),
            (base.replace("[data-theme=\"user:harbour\"]", "[data-theme=\"user:other\"]"), "not this theme's selector"),
            (base.replace("[data-theme=\"user:harbour\"]", "[data-theme=\"user:harbour\"], body"), "not this theme's selector"),
            (base.replace("[data-theme=\"user:harbour\"]", "[data-theme=\"user:harbour\"] button"), "not this theme's selector"),
            (base.replace("--fg: #ffffff;", "--fg: #fff; button { color: red; }"), "Nested rules"),
            (base.replace("--fg: #ffffff;", "--fg: #fff; & button { color: red; }"), "Nested rules"),
            (base.replace("--fg: #ffffff;", "--fg: #fff; color: red;"), "start with --"),
            (base.replace("--fg: #ffffff;", "--fg: #fff; --made-up: 1px;"), "not a design token this version"),
            (base.replace("--fg: #ffffff;", "--fg: \\000075rl(x);"), "backslash"),
            (base.replace("--fg: #ffffff;", &format!("--fg: {};", "#ffffff ".repeat(60))), "longer than"),
            (base.replace("--font-ui: system-ui, sans-serif;", "--font-ui: \"a;b\", sans-serif;"), "semicolon"),
            (base.replace('}', ""), "never closed with }"),
            ("/* only a comment */".to_owned(), "sets nothing"),
        ];
        for (css, says) in cases {
            let error = read_folder("harbour", Some(&manifest(r#"["light"]"#)), Some(&css)).expect_err(&css);
            assert!(error.contains(says), "expected {says:?} for:\n{css}\ngot: {error}");
            assert!(error.starts_with("theme.css, line ") || says == "sets nothing", "says where: {error}");
        }
    }

    #[test]
    fn a_theme_must_set_every_required_token_in_each_of_its_modes() {
        let mut light = complete("#ffffff");
        light.remove("--fg");
        let error = read_folder("harbour", Some(&manifest(r#"["light"]"#)), Some(&css_for("harbour", &[("", &light)]))).expect_err("missing");
        assert_eq!(error, "Light mode does not set --fg.");

        let full = complete("#ffffff");
        let error = read_folder("harbour", Some(&manifest(r#"["light", "dark"]"#)), Some(&css_for("harbour", &[("[data-mode=\"light\"]", &full)])))
            .expect_err("no dark block");
        assert!(error.contains("no block for it"), "{error}");

        let mut sparse = BTreeMap::new();
        sparse.insert("--fg".to_owned(), "#000".to_owned());
        let error = read_folder("harbour", Some(&manifest(r#"["dark"]"#)), Some(&css_for("harbour", &[("", &sparse)]))).expect_err("sparse");
        assert!(error.starts_with("Dark mode does not set --bg-app, --bg-sidebar, --bg-surface, --bg-raised and "), "{error}");
    }

    #[test]
    fn the_folder_and_its_manifest_are_checked() {
        let css = css_for("harbour", &[("", &complete("#fff"))]);
        for (id, manifest_text, css_text, says) in [
            ("Harbour", Some(manifest(r#"["light"]"#)), Some(css.clone()), "lowercase letters"),
            ("../x", Some(manifest(r#"["light"]"#)), Some(css.clone()), "lowercase letters"),
            ("harbour", None, Some(css.clone()), "no theme.json"),
            ("harbour", Some(manifest(r#"["light"]"#)), None, "no theme.css"),
            ("harbour", Some("{ not json".to_owned()), Some(css.clone()), "not valid JSON"),
            ("harbour", Some("[1]".to_owned()), Some(css.clone()), "JSON object"),
            ("harbour", Some(manifest(r#"["sepia"]"#)), Some(css.clone()), "can only hold"),
            ("harbour", Some(manifest("[]")), Some(css.clone()), "must list"),
            ("harbour", Some(r#"{ "name": "", "modes": ["light"] }"#.to_owned()), Some(css.clone()), "Give the theme a name"),
        ] {
            let error = read_folder(id, manifest_text.as_deref(), css_text.as_deref()).expect_err(id);
            assert!(error.contains(says), "{id}: expected {says:?}, got {error}");
        }
    }

    #[test]
    fn what_the_app_writes_it_reads_back_unchanged() {
        let mut tokens = BTreeMap::new();
        tokens.insert(ThemeMode::Light, complete("oklch(0.98 0.01 90)"));
        tokens.insert(ThemeMode::Dark, complete("#0b0c0d"));
        let data = check_theme(ThemeData {
            name: "Night */ shift".into(),
            description: "  Dim\nand calm ".into(),
            modes: vec![ThemeMode::Dark, ThemeMode::Light],
            tokens,
        })
        .expect("valid");
        assert_eq!(data.modes, vec![ThemeMode::Light, ThemeMode::Dark], "light first");
        assert_eq!(data.description, "Dim and calm");
        let css = css_text("night-shift", &data);
        assert!(css.starts_with("/* Night * / shift"), "a name cannot close the header comment: {css}");
        assert_eq!(read_folder("night-shift", Some(&manifest_text(&data)), Some(&css)), Ok(data.clone()));
        assert_eq!(import_text(&export_text(&data)), Ok((data, Vec::new())));
    }

    #[test]
    fn shared_files_are_read_with_notes_and_refused_with_reasons() {
        let mut tokens = complete("#ffffff");
        tokens.insert("--from-the-future".into(), "1px".into());
        let mut by_mode = serde_json::Map::new();
        by_mode.insert("light".into(), serde_json::to_value(&tokens).expect("json"));
        let file = serde_json::json!({ "kind": EXPORT_KIND, "formatVersion": 7, "name": "Harbour", "modes": ["light"], "tokens": by_mode, "icon": "anchor" });
        let (theme, notes) = import_text(&file.to_string()).expect("import");
        assert_eq!(theme.name, "Harbour");
        assert!(!theme.tokens[&ThemeMode::Light].contains_key("--from-the-future"));
        assert_eq!(notes.len(), 3, "{notes:?}");
        assert!(notes[0].contains("newer version") && notes[1].contains("icon") && notes[2].contains("--from-the-future"), "{notes:?}");

        for (text, says) in [
            ("not json".to_owned(), "not valid JSON"),
            ("[1]".to_owned(), "JSON object"),
            (r#"{ "kind": "claudecodetoys.profile" }"#.to_owned(), "another kind"),
            (r#"{ "name": "x" }"#.to_owned(), "not a theme file"),
            (serde_json::json!({ "kind": EXPORT_KIND, "modes": ["light"] }).to_string(), "no tokens"),
            (serde_json::json!({ "kind": EXPORT_KIND, "modes": ["light", "dark"], "tokens": { "light": tokens } }).to_string(), "no tokens for it"),
            (serde_json::json!({ "kind": EXPORT_KIND, "modes": ["light"], "tokens": { "light": { "--fg": "url(x)" } } }).to_string(), "cannot load"),
            (serde_json::json!({ "kind": EXPORT_KIND, "modes": ["light"], "tokens": { "light": { "--fg": 3 } } }).to_string(), "must be text"),
            (serde_json::json!({ "kind": EXPORT_KIND, "modes": ["light"], "tokens": { "light": { "--fg": "#000" } } }).to_string(), "does not set"),
            (format!("{{\"kind\": \"{EXPORT_KIND}\", \"pad\": \"{}\"}}", "x".repeat(MAX_EXPORT_BYTES)), "too large"),
        ] {
            let error = import_text(&text).expect_err(&text);
            assert!(error.contains(says), "expected {says:?}, got {error}");
        }
    }

    #[test]
    fn folder_names_come_from_theme_names_and_never_collide() {
        assert_eq!(id_from_name("Night shift", |_| false), "night-shift");
        assert_eq!(id_from_name("  Ünïcödé / Theme!! ", |_| false), "n-c-d-theme");
        assert_eq!(id_from_name("***", |_| false), "theme");
        assert_eq!(id_from_name("Harbour", |id| id == "harbour" || id == "harbour-2"), "harbour-3");
        assert!(id_from_name(&"a".repeat(90), |_| false).len() <= MAX_ID_CHARS);
        for id in ["harbour", "night-shift", "a1"] {
            assert!(check_id(id).is_ok(), "{id}");
        }
        for id in ["", "Harbour", "a b", "../up", "-x", "x-", "a.b", &"a".repeat(41)] {
            assert!(check_id(id).is_err(), "{id:?}");
        }
    }

    // -----------------------------------------------------------------------
    // The catalogue and the design system agree
    // -----------------------------------------------------------------------

    fn read_repo(path: &str) -> String {
        let full = format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&full).unwrap_or_else(|error| panic!("{full}: {error}"))
    }

    /// The blocks of a CSS file as (selector, body), comments removed.
    fn blocks(css: &str) -> Vec<(String, String)> {
        let mut without_comments = String::new();
        let mut rest = css;
        while let Some(start) = rest.find("/*") {
            without_comments.push_str(&rest[..start]);
            rest = rest[start..].find("*/").map_or("", |end| &rest[start + end + 2..]);
        }
        without_comments.push_str(rest);
        let mut found = Vec::new();
        let mut text = without_comments.as_str();
        while let (Some(open), Some(close)) = (text.find('{'), text.find('}')) {
            if close < open {
                break;
            }
            found.push((text[..open].trim().to_owned(), text[open + 1..close].to_owned()));
            text = &text[close + 1..];
        }
        found
    }

    fn assignments(body: &str) -> Vec<(String, String)> {
        body.split(';')
            .filter_map(|declaration| declaration.split_once(':'))
            .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
            .filter(|(name, _)| name.starts_with("--"))
            .collect()
    }

    const THEMES: [&str; 4] = ["workshop", "toybox", "terminal", "contrast"];
    /// Design-system tokens a user theme may not set, and why: see `TOKENS`.
    const LEFT_OUT: [&str; 4] = ["--density", "--layout-sidebar-w", "--layout-titlebar-h", "--layout-content-max"];

    #[test]
    fn the_catalogue_agrees_with_the_design_system() {
        let tokens_css = read_repo("apps/desktop/src/design-system/tokens.css");
        // Defaults: assigned in the `:root` block, or given as a var() fallback.
        let root = blocks(&tokens_css).into_iter().find(|(selector, _)| selector.ends_with(":root")).map(|(_, body)| body).unwrap_or_default();
        let mut defaults: Vec<String> = assignments(&root).into_iter().map(|(name, _)| name).collect();
        for (index, _) in tokens_css.match_indices("var(--") {
            let name: String = tokens_css[index + 4..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
            if tokens_css[index + 4 + name.len()..].trim_start().starts_with(',') {
                defaults.push(name);
            }
        }
        // Every token the design system reads from a theme.
        let mut read: Vec<String> = tokens_css
            .match_indices("var(--")
            .map(|(index, _)| tokens_css[index + 4..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect())
            .collect();
        read.extend(defaults.iter().cloned());

        let mut assigned_by_every_theme: Option<Vec<String>> = None;
        for theme in THEMES {
            let css = read_repo(&format!("apps/desktop/src/themes/{theme}/theme.css"));
            let theme_blocks = blocks(&css);
            let base: Vec<String> = theme_blocks.first().map(|(_, body)| assignments(body).into_iter().map(|(name, _)| name).collect()).unwrap_or_default();
            for (selector, body) in theme_blocks.iter().filter(|(selector, _)| !selector.contains(' ')) {
                for (name, value) in assignments(body) {
                    // Every value a built-in theme uses is one a user theme could use.
                    let checked = check_assignment(&name, &value);
                    assert!(checked.is_ok(), "{theme} {selector}: {name}: {value} is refused: {checked:?}");
                }
            }
            assigned_by_every_theme = Some(match assigned_by_every_theme {
                None => base,
                Some(previous) => previous.into_iter().filter(|name| base.contains(name)).collect(),
            });
        }
        let assigned_by_every_theme = assigned_by_every_theme.unwrap_or_default();

        for spec in TOKENS {
            assert!(read.iter().any(|name| name == spec.name), "{} is in the catalogue but the design system never reads it", spec.name);
            let has_default = defaults.iter().any(|name| name == spec.name);
            // The same rule as scripts/check-layers.mjs: required when every theme
            // assigns it and the design system gives it no default.
            assert_eq!(spec.required, !has_default, "{} is marked required={} but has_default={has_default}", spec.name, spec.required);
            if spec.required {
                assert!(assigned_by_every_theme.iter().any(|name| name == spec.name), "{} is required but a built-in theme does not assign it", spec.name);
            }
        }
        for name in &read {
            assert!(
                token_spec(name).is_some() || LEFT_OUT.contains(&name.as_str()),
                "the design system reads {name}, which is neither in the theme catalogue nor left out on purpose"
            );
        }
        let names: Vec<&str> = TOKENS.iter().map(|spec| spec.name).collect();
        let mut unique = names.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "token names are unique");
    }
}
