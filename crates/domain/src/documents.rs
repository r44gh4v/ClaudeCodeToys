//! The Markdown documents Claude Code reads: skills, commands, agents,
//! output styles, rules and instruction files.
//!
//! This module knows each kind's documented frontmatter fields and checks a
//! document against them. The field lists come from Anthropic's skills,
//! sub-agents, output-styles and memory pages; Claude Code ignores fields
//! it does not know, so an unknown field is a note, never an error.

use serde::{Deserialize, Serialize};

use crate::Json;
use crate::frontmatter::{self, FieldEdit, Frontmatter, FrontmatterError};
use crate::pathutil::{PathStyle, file_name, parent};
use crate::redaction::MASK;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum DocKind {
    Skill,
    Command,
    Agent,
    OutputStyle,
    Rule,
    /// CLAUDE.md and other instruction files. No frontmatter.
    Memory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ProblemLevel {
    Note,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DocProblem {
    pub level: ProblemLevel,
    pub message: String,
}

fn problem(level: ProblemLevel, message: impl Into<String>) -> DocProblem {
    DocProblem { level, message: message.into() }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum FieldShape {
    Text,
    /// Longer free text.
    Paragraph,
    Boolean,
    Number,
    /// One of a fixed set of words.
    Choice,
    /// A list of strings, or a comma-separated string.
    List,
    /// Nested YAML, edited as text.
    Structured,
}

/// A documented frontmatter field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FieldSpec {
    pub key: String,
    pub label: String,
    pub help: String,
    pub shape: FieldShape,
    pub choices: Vec<String>,
    pub required: bool,
    /// Shown without expanding "more fields".
    pub primary: bool,
}

struct Raw(&'static str, &'static str, &'static str, FieldShape, &'static [&'static str], bool, bool);

const MODELS: &[&str] = &["inherit", "fable", "opus", "sonnet", "haiku"];
const EFFORT: &[&str] = &["low", "medium", "high", "xhigh", "max"];
const PERMISSION_MODES: &[&str] = &["default", "acceptEdits", "plan", "auto", "dontAsk", "bypassPermissions"];

use FieldShape::{Boolean, Choice, List, Number, Paragraph, Structured, Text};

const SKILL_FIELDS: &[Raw] = &[
    Raw("name", "Name", "How the skill is invoked: /name. Defaults to the folder name.", Text, &[], false, true),
    Raw(
        "description",
        "Description",
        "What the skill does and when to use it. Claude reads this to decide when to load the skill.",
        Paragraph,
        &[],
        false,
        true,
    ),
    Raw("when_to_use", "When to use", "Extra guidance on when Claude should pick this skill.", Paragraph, &[], false, false),
    Raw("argument-hint", "Argument hint", "Shown after the name in autocomplete, for example [issue-number].", Text, &[], false, false),
    Raw("arguments", "Arguments", "Named arguments the skill accepts.", List, &[], false, false),
    Raw("allowed-tools", "Allowed tools", "Tools Claude may use without asking while this skill is active.", List, &[], false, true),
    Raw("disallowed-tools", "Disallowed tools", "Tools Claude may not use while this skill is active.", List, &[], false, false),
    Raw("model", "Model", "Model to use while the skill runs. A full model ID also works.", Text, MODELS, false, true),
    Raw("effort", "Effort", "Effort level while the skill runs.", Choice, EFFORT, false, false),
    Raw("disable-model-invocation", "Only when I ask", "When on, Claude never starts this skill by itself; you run it with /name.", Boolean, &[], false, true),
    Raw("user-invocable", "Show in the / menu", "When off, the skill is hidden from the slash menu and only Claude can use it.", Boolean, &[], false, false),
    Raw("context", "Context", "Set to fork to run the skill in a separate subagent context.", Choice, &["fork"], false, false),
    Raw("agent", "Agent", "Which subagent runs the skill when context is fork.", Text, &[], false, false),
    Raw("background", "Run in background", "Run the skill without blocking the conversation.", Boolean, &[], false, false),
    Raw("paths", "Paths", "Glob patterns: the skill is offered only when matching files are involved.", List, &[], false, false),
    Raw("shell", "Shell", "Shell used for inline commands in the skill.", Choice, &["bash", "powershell"], false, false),
    Raw("hooks", "Hooks", "Hooks that run while the skill is active.", Structured, &[], false, false),
    Raw("metadata", "Metadata", "Free-form information about the skill.", Structured, &[], false, false),
    Raw("license", "License", "License of the skill, for sharing.", Text, &[], false, false),
    Raw("compatibility", "Compatibility", "Environment requirements, for sharing.", Text, &[], false, false),
];

const AGENT_FIELDS: &[Raw] = &[
    Raw("name", "Name", "Unique identifier using lowercase letters and hyphens.", Text, &[], true, true),
    Raw("description", "Description", "When Claude should delegate to this agent. Be specific: Claude decides from this text.", Paragraph, &[], true, true),
    Raw("tools", "Tools", "Tools the agent may use. Leave empty to inherit every tool.", List, &[], false, true),
    Raw("disallowedTools", "Disallowed tools", "Tools removed from the inherited or listed set.", List, &[], false, false),
    Raw("model", "Model", "Model for this agent. Choose inherit to use the main conversation's model.", Text, MODELS, false, true),
    Raw("permissionMode", "Permission mode", "How the agent handles permission prompts.", Choice, PERMISSION_MODES, false, false),
    Raw("maxTurns", "Maximum turns", "Stop the agent after this many turns.", Number, &[], false, false),
    Raw("effort", "Effort", "Effort level for this agent.", Choice, EFFORT, false, false),
    Raw("skills", "Skills", "Skills loaded into the agent at start.", List, &[], false, false),
    Raw("memory", "Memory", "Give the agent its own persistent memory folder.", Choice, &["user", "project", "local"], false, false),
    Raw("background", "Run in background", "Always run this agent as a background task.", Boolean, &[], false, false),
    Raw("isolation", "Isolation", "Set to worktree to run the agent in its own git worktree.", Choice, &["worktree"], false, false),
    Raw(
        "color",
        "Color",
        "Background colour shown for the agent.",
        Choice,
        &["red", "blue", "green", "yellow", "purple", "orange", "pink", "cyan"],
        false,
        false,
    ),
    Raw("omitClaudeMd", "Skip CLAUDE.md", "Do not load CLAUDE.md instructions into this agent.", Boolean, &[], false, false),
    Raw("initialPrompt", "Initial prompt", "Sent as the first message when the agent runs the whole session.", Paragraph, &[], false, false),
    Raw("autoCompactWindow", "Auto-compact window", "Tokens before the agent's context is compacted (100000 to 1000000).", Number, &[], false, false),
    Raw("mcpServers", "MCP servers", "MCP servers available to this agent.", Structured, &[], false, false),
    Raw("hooks", "Hooks", "Hooks that run while this agent is active.", Structured, &[], false, false),
    Raw("experimental", "Experimental", "Experimental options such as cacheTtl.", Structured, &[], false, false),
];

const OUTPUT_STYLE_FIELDS: &[Raw] = &[
    Raw("name", "Name", "Name shown in the output style picker. Defaults to the file name.", Text, &[], false, true),
    Raw("description", "Description", "Shown next to the name in the picker.", Paragraph, &[], false, true),
    Raw(
        "keep-coding-instructions",
        "Keep coding instructions",
        "Keep Claude Code's built-in software engineering instructions alongside this style.",
        Boolean,
        &[],
        false,
        true,
    ),
    Raw("force-for-plugin", "Force for plugin", "Plugin styles only: apply automatically when the plugin is enabled.", Boolean, &[], false, false),
];

const RULE_FIELDS: &[Raw] = &[Raw(
    "paths",
    "Paths",
    "Glob patterns. With paths, the rule loads only when Claude works on matching files. Without, it always loads.",
    List,
    &[],
    false,
    true,
)];

/// Documented frontmatter fields for a kind, in display order.
pub fn field_specs(kind: DocKind) -> Vec<FieldSpec> {
    let raw: Vec<&Raw> = match kind {
        DocKind::Skill => SKILL_FIELDS.iter().collect(),
        // Commands accept the skill fields except name and paths.
        DocKind::Command => SKILL_FIELDS.iter().filter(|field| !matches!(field.0, "name" | "paths")).collect(),
        DocKind::Agent => AGENT_FIELDS.iter().collect(),
        DocKind::OutputStyle => OUTPUT_STYLE_FIELDS.iter().collect(),
        DocKind::Rule => RULE_FIELDS.iter().collect(),
        DocKind::Memory => Vec::new(),
    };
    raw.into_iter()
        .map(|Raw(key, label, help, shape, choices, required, primary)| FieldSpec {
            key: (*key).to_owned(),
            label: (*label).to_owned(),
            help: (*help).to_owned(),
            shape: *shape,
            choices: choices.iter().map(|c| (*c).to_owned()).collect(),
            required: *required,
            primary: *primary,
        })
        .collect()
}

/// Whether a kind uses frontmatter at all.
pub fn uses_frontmatter(kind: DocKind) -> bool {
    kind != DocKind::Memory
}

/// Checks a document against what Claude Code expects of its kind.
pub fn validate(kind: DocKind, frontmatter: &Frontmatter) -> Vec<DocProblem> {
    let mut problems = Vec::new();
    let masked = |value: &Json| value.to_string().contains(MASK);
    if frontmatter.body.contains(MASK) || frontmatter.fields.values().any(masked) {
        problems.push(problem(
            ProblemLevel::Warning,
            format!("{MASK} stands where a password or key was left out of an export. Put your own value there, or a reference such as ${{MY_TOKEN}}."),
        ));
    }
    if !uses_frontmatter(kind) {
        return problems;
    }
    if let Some(error) = &frontmatter.error {
        problems.push(problem(ProblemLevel::Error, format!("{error} Claude Code loads the file without any of its settings.")));
        return problems;
    }
    let specs = field_specs(kind);
    let fields = &frontmatter.fields;

    if !frontmatter.present && specs.iter().any(|spec| spec.required) {
        problems.push(problem(ProblemLevel::Error, "The file has no frontmatter. Start it with a --- block that sets the required fields."));
        return problems;
    }
    for spec in specs.iter().filter(|spec| spec.required) {
        let missing = match fields.get(&spec.key) {
            None | Some(Json::Null) => true,
            Some(Json::String(text)) => text.trim().is_empty(),
            Some(_) => false,
        };
        if missing {
            problems.push(problem(ProblemLevel::Error, format!("`{}` is required.", spec.key)));
        }
    }
    if matches!(kind, DocKind::Skill | DocKind::Command) && !fields.get("description").is_some_and(|d| d.as_str().is_some_and(|t| !t.trim().is_empty())) {
        problems.push(problem(
            ProblemLevel::Warning,
            "There is no description. Claude uses the description to decide when to use this, so without one it is rarely picked.",
        ));
    }

    for (key, value) in fields {
        let Some(spec) = specs.iter().find(|spec| spec.key == *key) else {
            problems.push(problem(
                ProblemLevel::Note,
                format!("`{key}` is not a documented field for this kind of file. Claude Code ignores fields it does not know."),
            ));
            continue;
        };
        let mismatch = match spec.shape {
            FieldShape::Boolean => {
                !(value.is_boolean()
                    || value.as_str().is_some_and(|t| matches!(t.to_ascii_lowercase().as_str(), "yes" | "no" | "on" | "off" | "1" | "0" | "true" | "false")))
            }
            FieldShape::Number => !value.is_number(),
            FieldShape::Choice => value.as_str().is_none_or(|text| !spec.choices.iter().any(|choice| choice == text)),
            FieldShape::List => !(value.is_array() || value.is_string()),
            FieldShape::Text | FieldShape::Paragraph => !(value.is_string() || value.is_number()),
            FieldShape::Structured => false,
        };
        if mismatch {
            let expected = match spec.shape {
                FieldShape::Boolean => "true or false".to_owned(),
                FieldShape::Number => "a number".to_owned(),
                FieldShape::Choice => format!("one of: {}", spec.choices.join(", ")),
                FieldShape::List => "a list or a comma-separated text".to_owned(),
                _ => "text".to_owned(),
            };
            problems.push(problem(ProblemLevel::Warning, format!("`{key}` should be {expected}.")));
        }
    }

    if kind == DocKind::Agent {
        if let Some(name) = fields.get("name").and_then(Json::as_str)
            && (name.contains(':') || name.len() > 256)
        {
            problems.push(problem(ProblemLevel::Error, "The agent name cannot contain a colon and must be at most 256 characters."));
        }
        if frontmatter.body.trim().is_empty() {
            problems.push(problem(ProblemLevel::Warning, "The agent has no instructions. The text under the frontmatter becomes its system prompt."));
        }
    }
    if let Some(description) = fields.get("description").and_then(Json::as_str) {
        let extra = fields.get("when_to_use").and_then(Json::as_str).map_or(0, str::len);
        if matches!(kind, DocKind::Skill | DocKind::Command) && description.len() + extra > 1536 {
            problems.push(problem(
                ProblemLevel::Warning,
                "The description and when-to-use text are longer than 1,536 characters, so the listing Claude sees is cut off.",
            ));
        }
    }
    problems.sort_by_key(|problem| std::cmp::Reverse(problem.level));
    problems
}

/// A valid file or folder name for a new document.
pub fn check_name(name: &str) -> Result<(), String> {
    let valid = !name.is_empty()
        && name.len() <= 64
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && !name.starts_with('-');
    if valid { Ok(()) } else { Err("Use lowercase letters, digits, hyphens and underscores, up to 64 characters.".to_owned()) }
}

/// What one document of this kind is called in a sentence.
pub fn noun(kind: DocKind) -> &'static str {
    match kind {
        DocKind::Skill => "skill",
        DocKind::Command => "command",
        DocKind::Agent => "agent",
        DocKind::OutputStyle => "output style",
        DocKind::Rule => "rule",
        DocKind::Memory => "instruction file",
    }
}

/// The folder of the skill that `path` is the main file of: a `SKILL.md`
/// one level below a `skills` folder. `None` for anything else, so that
/// tidying up after a delete can never reach another kind of folder.
pub fn skill_folder(style: PathStyle, path: &str) -> Option<String> {
    if file_name(style, path) != "SKILL.md" {
        return None;
    }
    let folder = parent(style, path)?;
    let container = parent(style, &folder)?;
    (file_name(style, &container) == "skills").then_some(folder)
}

/// The text of a document under another name. A document that states its
/// name in its frontmatter has that line changed; nothing else is touched,
/// and a document without the field is returned as it is.
pub fn with_name(text: &str, name: &str) -> Result<String, FrontmatterError> {
    if !frontmatter::parse(text).fields.contains_key("name") {
        return Ok(text.to_owned());
    }
    frontmatter::apply_edits(text, &[FieldEdit { key: "name".to_owned(), value: Json::String(name.to_owned()) }])
}

/// Starting content for a new document.
pub fn template(kind: DocKind, name: &str) -> String {
    match kind {
        DocKind::Skill => format!(
            "---\nname: {name}\ndescription: Describe what this skill does and when Claude should use it.\n---\n\n# {name}\n\nWrite the instructions Claude should follow when this skill is used.\n"
        ),
        DocKind::Command => "---\ndescription: Describe what this command does.\n---\n\nWrite the prompt that runs when you type this command. Use $ARGUMENTS for anything typed after it.\n".to_owned(),
        DocKind::Agent => format!(
            "---\nname: {name}\ndescription: Describe when Claude should delegate to this agent.\nmodel: inherit\n---\n\nYou are a focused assistant. Describe the agent's role, how it should work and what it should return.\n"
        ),
        DocKind::OutputStyle => format!("---\nname: {name}\ndescription: Describe this style in a few words.\n---\n\nDescribe how Claude should respond: tone, length and format.\n"),
        DocKind::Rule => "Write the rule here. Add a frontmatter block with `paths:` to load it only for matching files.\n".to_owned(),
        DocKind::Memory => "# Instructions\n\n- Add the conventions, commands and preferences Claude should follow.\n".to_owned(),
    }
}

/// A file referenced with `@path` from an instruction file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportRef {
    /// The path as written, without the `@`.
    pub raw: String,
    /// 1-based line of the reference.
    pub line: u32,
}

/// Finds `@path` imports in an instruction file. References inside code
/// spans and fenced code blocks are skipped, as Claude Code does.
pub fn find_imports(markdown: &str) -> Vec<ImportRef> {
    let mut imports: Vec<ImportRef> = Vec::new();
    let mut in_fence = false;
    for (index, line) in markdown.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let mut in_code = false;
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            match chars[i] {
                '`' => in_code = !in_code,
                '@' if !in_code && (i == 0 || chars[i - 1].is_whitespace() || matches!(chars[i - 1], '(' | '[')) => {
                    let mut end = i + 1;
                    while end < chars.len() {
                        // `\ ` is an escaped space inside a path.
                        if chars[end] == '\\' && chars.get(end + 1) == Some(&' ') {
                            end += 2;
                        } else if chars[end].is_whitespace() || matches!(chars[end], ')' | ']' | ',' | ';' | '`') {
                            break;
                        } else {
                            end += 1;
                        }
                    }
                    let raw: String = chars[i + 1..end].iter().collect::<String>().replace("\\ ", " ");
                    let raw = raw.trim_end_matches(['.', ':', '!', '?']).to_owned();
                    // A path has a separator, a home prefix or a file extension;
                    // this keeps @mentions and decorators out.
                    let extension = raw
                        .rsplit_once('.')
                        .is_some_and(|(stem, ext)| !stem.is_empty() && (1..=6).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()));
                    let looks_like_path = raw.contains('/') || raw.starts_with('~') || extension;
                    if looks_like_path && !raw.contains("://") && !imports.iter().any(|existing| existing.raw == raw) {
                        imports.push(ImportRef { raw, line: index as u32 + 1 });
                    }
                    i = end;
                    continue;
                }
                _ => {}
            }
            i += 1;
        }
    }
    imports
}

/// A rough size in tokens, for comparing files. About four characters per
/// token for English text; an estimate, not a measurement.
pub fn approx_tokens(text: &str) -> u32 {
    (text.chars().count() as u32).div_ceil(4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontmatter::parse;

    fn levels(problems: &[DocProblem]) -> Vec<ProblemLevel> {
        problems.iter().map(|p| p.level).collect()
    }

    #[test]
    fn a_credential_left_out_of_an_export_is_pointed_out() {
        for text in
            [format!("---\ndescription: Deploy\n---\nSend `Authorization: Bearer {MASK}`\n"), format!("---\ndescription: Deploy with {MASK}\n---\nGo\n")]
        {
            assert_eq!(levels(&validate(DocKind::Command, &parse(&text))), vec![ProblemLevel::Warning], "{text}");
        }
        assert_eq!(levels(&validate(DocKind::Memory, &parse(&format!("Use {MASK}\n")))), vec![ProblemLevel::Warning]);
        assert!(validate(DocKind::Command, &parse("---\ndescription: Deploy\n---\nUse ${MY_TOKEN}\n")).is_empty());
    }

    #[test]
    fn only_the_main_file_of_a_skill_names_a_skill_folder() {
        let posix = PathStyle::Posix;
        assert_eq!(skill_folder(posix, "/home/me/.claude/skills/deploy/SKILL.md").as_deref(), Some("/home/me/.claude/skills/deploy"));
        assert_eq!(skill_folder(PathStyle::Windows, r"C:\Users\me\.claude\skills\deploy\SKILL.md").as_deref(), Some(r"C:\Users\me\.claude\skills\deploy"));
        for other in [
            "/home/me/.claude/skills/deploy/notes.md",
            "/home/me/.claude/skills/SKILL.md",
            "/home/me/.claude/skills/synced/deploy/SKILL.md",
            "/home/me/.claude/agents/deploy/SKILL.md",
            "/home/me/.claude/commands/deploy.md",
        ] {
            assert_eq!(skill_folder(posix, other), None, "{other}");
        }
    }

    #[test]
    fn a_new_name_changes_the_name_line_and_nothing_else() {
        let text = "---
# keep me
name: review
description: Reviews code
future-field: [1, 2]
---

# review

Body
";
        assert_eq!(
            with_name(text, "audit").as_deref(),
            Ok("---
# keep me
name: audit
description: Reviews code
future-field: [1, 2]
---

# review

Body
")
        );
        let unnamed = "---
description: Summarise commits
---

Prompt
";
        assert_eq!(with_name(unnamed, "audit").as_deref(), Ok(unnamed));
        assert_eq!(
            with_name(
                "No frontmatter at all.
",
                "audit"
            )
            .as_deref(),
            Ok("No frontmatter at all.
")
        );
    }

    #[test]
    fn a_good_skill_has_no_problems() {
        let text = "---\nname: review\ndescription: Reviews code\nallowed-tools: Read, Bash(git *)\ndisable-model-invocation: true\n---\nBody\n";
        assert!(validate(DocKind::Skill, &parse(text)).is_empty());
    }

    #[test]
    fn skills_without_description_and_unknown_fields() {
        let problems = validate(DocKind::Skill, &parse("---\nname: x\nmade-up: 1\neffort: extreme\nbackground: maybe\n---\n"));
        assert_eq!(levels(&problems), vec![ProblemLevel::Warning, ProblemLevel::Warning, ProblemLevel::Warning, ProblemLevel::Note]);
        assert!(problems.iter().any(|p| p.message.contains("`made-up` is not a documented field")));
        assert!(problems.iter().any(|p| p.message.contains("`effort` should be one of")));
    }

    #[test]
    fn agents_need_name_and_description() {
        let missing = validate(DocKind::Agent, &parse("---\nmodel: sonnet\n---\nPrompt\n"));
        assert_eq!(missing.iter().filter(|p| p.level == ProblemLevel::Error).count(), 2);
        let none = validate(DocKind::Agent, &parse("Just a prompt\n"));
        assert_eq!(levels(&none), vec![ProblemLevel::Error]);
        let good = validate(DocKind::Agent, &parse("---\nname: tester\ndescription: Writes tests\ntools: Read, Edit\nmaxTurns: 20\n---\nYou write tests.\n"));
        assert!(good.is_empty(), "{good:?}");
        let bad_name = validate(DocKind::Agent, &parse("---\nname: a:b\ndescription: d\n---\nx\n"));
        assert!(bad_name.iter().any(|p| p.message.contains("colon")));
    }

    #[test]
    fn broken_yaml_is_one_clear_error() {
        let problems = validate(DocKind::Skill, &parse("---\nname: [oops\n---\n"));
        assert_eq!(levels(&problems), vec![ProblemLevel::Error]);
        assert!(problems[0].message.contains("without any of its settings"));
    }

    #[test]
    fn commands_and_rules_have_their_own_fields() {
        assert!(field_specs(DocKind::Command).iter().all(|spec| spec.key != "name" && spec.key != "paths"));
        assert_eq!(field_specs(DocKind::Rule).len(), 1);
        assert!(field_specs(DocKind::Memory).is_empty());
        assert!(validate(DocKind::Rule, &parse("No frontmatter at all\n")).is_empty());
        assert!(validate(DocKind::Memory, &parse("---\nwhatever: 1\n---\n")).is_empty());
    }

    #[test]
    fn templates_are_valid_for_their_kind() {
        for kind in [DocKind::Skill, DocKind::Command, DocKind::Agent, DocKind::OutputStyle, DocKind::Rule] {
            let problems = validate(kind, &parse(&template(kind, "my-doc")));
            assert!(problems.is_empty(), "{kind:?}: {problems:?}");
        }
    }

    #[test]
    fn names_are_checked() {
        assert!(check_name("review-pr_2").is_ok());
        for bad in ["", "Has Space", "UPPER", "../escape", "a/b", "-lead", "dot.name"] {
            assert!(check_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn finds_imports_and_skips_code() {
        let text = "# Project\n\nSee @docs/architecture.md and @~/notes/personal.md.\nAlso (@README.md), `@not/an-import.md`, email me@example.com, ping @alice.\n```\n@inside/fence.md\n```\n@path/with\\ space.md @docs/architecture.md\n@https://example.com/x.md\n";
        let imports = find_imports(text);
        let raws: Vec<&str> = imports.iter().map(|i| i.raw.as_str()).collect();
        assert_eq!(raws, vec!["docs/architecture.md", "~/notes/personal.md", "README.md", "path/with space.md"]);
        assert_eq!(imports[0].line, 3);
    }

    #[test]
    fn token_estimate_is_proportional() {
        assert_eq!(approx_tokens(""), 0);
        assert_eq!(approx_tokens("abcd"), 1);
        assert_eq!(approx_tokens("abcde"), 2);
    }
}
