//! Diagnostics: one pass over everything the other services know, turned
//! into findings a person can act on.
//!
//! Every check is deterministic and reads only local state. Nothing is
//! started, connected to or changed. Each finding says what is wrong, why
//! it matters and where to fix it.

use std::sync::Arc;

use cct_contracts::dto::{
    CapabilityKind, ConfigScope, DiagnosticsReport, DocKind, DocsQuery, Finding, McpApproval, OsFamily, Owner, ProblemLevel, RegistryQuery, RuleList,
    SettingsQuery, Severity, SupportStatus,
};
use cct_contracts::error::ApiResult;
use cct_domain::permissions::{analyse_rule, broad_allow_words, needs_version, version_note};
use serde_json::Value as Json;

use crate::documents::DocumentService;
use crate::documents::sharing::IN_SUBFOLDER;
use crate::environments::EnvironmentService;
use crate::hooks::HookService;
use crate::knowledge::{Knowledge, setting_texts};
use crate::mcp::McpService;
use crate::plugins::PluginService;
use crate::ports::Clock;
use crate::ports::{EnvFs, Store};
use crate::recovered::RecoveredServers;
use crate::registry::RegistryService;
use crate::settings::SettingsService;

/// Instruction files above this size are flagged: they are loaded into
/// every session and use up context.
const LARGE_INSTRUCTIONS_TOKENS: u32 = 8_000;

pub struct DiagnosticsService {
    environments: Arc<EnvironmentService>,
    settings: Arc<SettingsService>,
    registry: Arc<RegistryService>,
    documents: Arc<DocumentService>,
    mcp: Arc<McpService>,
    plugins: Arc<PluginService>,
    hooks: Arc<HookService>,
    knowledge: Arc<Knowledge>,
    fs: Arc<dyn EnvFs>,
    store: Arc<dyn Store>,
    clock: Arc<dyn Clock>,
    recovered: Arc<RecoveredServers>,
}

struct Report {
    findings: Vec<Finding>,
    checks: Vec<String>,
}

impl Report {
    fn check(&mut self, name: &str) {
        self.checks.push(name.to_owned());
    }

    /// Takes back checks that did not run, and says so: a check that could
    /// not run has not passed.
    fn could_not_run(&mut self, area: &str, names: &[&str], error: &cct_contracts::error::ApiError) {
        self.checks.retain(|check| !names.contains(&check.as_str()));
        let page = match area {
            "Skills and agents" => Some("skills"),
            "Hooks" => Some("hooks"),
            "MCP servers" => Some("mcp"),
            "Plugins" => Some("plugins"),
            "Permissions" => Some("permissions"),
            "Missing programs" => Some("environments"),
            _ => None,
        };
        // The one that happens on an ordinary computer is said in its own words.
        let (title, detail) = if area == "Missing programs" {
            ("Programs could not be looked for".to_owned(), error.message.clone())
        } else {
            (format!("Some checks for {} could not run", inside_a_sentence(area)), format!("Not run: “{}”. {}", names.join("”, “"), error.message))
        };
        self.add("diagnostics.check-failed", Severity::Warning, area, title, detail, page.map(str::to_owned), page.map(open_label));
    }

    /// Every finding passes through here, so this is where secrets are
    /// masked: a permission rule or a path can contain a token, and the
    /// report is made to be copied into bug reports.
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        id: &str,
        severity: Severity,
        area: &str,
        title: impl Into<String>,
        detail: impl Into<String>,
        route: Option<String>,
        action: Option<&str>,
    ) {
        self.findings.push(Finding {
            id: id.to_owned(),
            severity,
            area: area.to_owned(),
            title: cct_domain::redaction::redact_text(&title.into()),
            detail: cct_domain::redaction::redact_text(&detail.into()),
            route,
            action_label: action.map(str::to_owned),
        });
    }
}

async fn status_version(environments: &EnvironmentService, id: &cct_contracts::dto::EnvironmentId) -> Option<String> {
    environments.status(id, false).await.ok().and_then(|status| status.active_version)
}

/// A page's address with what to open on it, such as `agents?file=…`. Names of
/// files and settings can hold characters an address gives a meaning to, so
/// every value is encoded; the interface reads them with `URLSearchParams`.
fn route_to(page: &str, query: &[(&str, &str)]) -> Option<String> {
    let encoded = |value: &str| -> String {
        value
            .bytes()
            .map(|byte| match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => char::from(byte).to_string(),
                _ => format!("%{byte:02X}"),
            })
            .collect()
    };
    let pairs: Vec<String> = query.iter().map(|(key, value)| format!("{key}={}", encoded(value))).collect();
    Some(format!("{page}?{}", pairs.join("&")))
}

/// What the button of a finding says when it only leads to a page.
fn open_label(page: &str) -> &'static str {
    match page {
        "agents" => "Open agents",
        "environments" => "Open environments",
        "hooks" => "Open hooks",
        "instructions" => "Open instructions",
        "mcp" => "Open MCP servers",
        "permissions" => "Open permissions",
        "plugins" => "Open plugins",
        "skills" => "Open skills",
        "statusline" => "Open status line",
        _ => "Open settings",
    }
}

/// An area's name in the middle of a sentence: "Missing programs" becomes
/// "missing programs", and "MCP servers" stays as it is.
fn inside_a_sentence(area: &str) -> String {
    let mut letters = area.chars();
    match letters.next() {
        Some(first) if !letters.clone().next().is_some_and(char::is_uppercase) => first.to_lowercase().chain(letters).collect(),
        _ => area.to_owned(),
    }
}

fn scope_name(scope: ConfigScope) -> &'static str {
    match scope {
        ConfigScope::User => "user",
        ConfigScope::Project => "project",
        ConfigScope::Local => "local",
        ConfigScope::Managed => "managed",
    }
}

/// What a rule of this list does, for the title of a finding about one.
fn does(list: RuleList) -> &'static str {
    match list {
        RuleList::Allow => "allows",
        RuleList::Ask => "asks first",
        RuleList::Deny => "blocks",
    }
}

/// A settings file in plain words, as the interface names the levels.
fn settings_file(scope: ConfigScope) -> &'static str {
    match scope {
        ConfigScope::User => "your settings file",
        ConfigScope::Project => "this project's settings file",
        ConfigScope::Local => "your settings file for this project",
        ConfigScope::Managed => "your organisation's settings file",
    }
}

/// The same at the start of a title.
fn settings_file_title(scope: ConfigScope) -> String {
    let words = settings_file(scope);
    words[..1].to_uppercase() + &words[1..]
}

/// Where a setting that is ignored has no effect.
fn without_effect(scope: ConfigScope) -> &'static str {
    match scope {
        ConfigScope::User => "in your settings",
        ConfigScope::Project => "for this project",
        ConfigScope::Local => "in your settings for this project",
        ConfigScope::Managed => "in your organisation's settings",
    }
}

fn strings(value: Option<&Json>) -> Vec<&str> {
    value.and_then(Json::as_array).map(|items| items.iter().filter_map(Json::as_str).collect()).unwrap_or_default()
}

impl DiagnosticsService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        environments: Arc<EnvironmentService>,
        settings: Arc<SettingsService>,
        registry: Arc<RegistryService>,
        documents: Arc<DocumentService>,
        mcp: Arc<McpService>,
        plugins: Arc<PluginService>,
        hooks: Arc<HookService>,
        knowledge: Arc<Knowledge>,
        fs: Arc<dyn EnvFs>,
        store: Arc<dyn Store>,
        clock: Arc<dyn Clock>,
        recovered: Arc<RecoveredServers>,
    ) -> Self {
        Self { environments, settings, registry, documents, mcp, plugins, hooks, knowledge, fs, store, clock, recovered }
    }

    pub async fn run(&self, query: &SettingsQuery) -> ApiResult<DiagnosticsReport> {
        let mut report = Report { findings: Vec::new(), checks: Vec::new() };
        self.installation(query, &mut report).await?;
        self.settings_checks(query, &mut report).await?;
        self.sandbox_checks(query, &mut report).await;
        self.document_checks(query, &mut report).await;
        self.plugin_checks(query, &mut report).await;
        self.program_checks(query, &mut report).await;
        // After the programs, which it may have to take back.
        self.mcp_checks(query, &mut report).await;
        self.unfinished_changes(&mut report).await;
        self.skill_references(query, &mut report).await;
        self.broken_hooks(query, &mut report).await;
        self.database_check(&mut report);

        report.findings.sort_by(|a, b| b.severity.cmp(&a.severity).then_with(|| a.area.cmp(&b.area)));
        Ok(DiagnosticsReport { ran_at: self.clock.now(), findings: report.findings, checks: report.checks })
    }

    async fn installation(&self, query: &SettingsQuery, report: &mut Report) -> ApiResult<()> {
        report.check("Claude Code is installed and runs");
        let status = self.environments.status(&query.environment, false).await?;
        let env = &status.environment;
        let route = Some("environments".to_owned());
        let working: Vec<_> = status.installations.iter().filter(|i| i.version.is_some()).collect();

        if status.installations.is_empty() {
            report.add(
                "install.missing",
                Severity::Warning,
                "Installation",
                format!("Claude Code is not installed in {}", env.label),
                "You can still view and edit settings.",
                route.clone(),
                Some("Show how to install"),
            );
        }
        for broken in status.installations.iter().filter(|i| i.version.is_none()) {
            report.add(
                "install.unreadable",
                Severity::Warning,
                "Installation",
                "An installation did not report its version",
                format!("{} did not answer when asked for its version.", broken.path),
                route.clone(),
                Some("Show installations"),
            );
        }
        report.check("Only one installation is in use");
        let versions: std::collections::BTreeSet<&str> = working.iter().filter_map(|i| i.version.as_deref()).collect();
        if working.len() > 1 {
            report.add(
                "install.multiple",
                if versions.len() > 1 { Severity::Warning } else { Severity::Info },
                "Installation",
                format!("{} installations of Claude Code were found", working.len()),
                if versions.len() > 1 {
                    "They are different versions, and your terminal runs only one of them."
                } else {
                    "They are the same version, and your terminal runs only one of them."
                },
                route.clone(),
                Some("Show installations"),
            );
        }
        report.check("The claude command is on your PATH");
        if let Some(active) = working.iter().find(|i| i.active)
            && !active.on_path
        {
            report.add(
                "install.not-on-path",
                Severity::Warning,
                "Installation",
                "Claude Code is installed but not on your PATH",
                format!("Typing claude does not find {}. Add its folder to your PATH.", active.path),
                route.clone(),
                Some("Show installations"),
            );
        }
        if let Some(distro) = &env.wsl {
            report.check("The WSL distribution uses WSL 2");
            if distro.version == 1 {
                report.add(
                    "wsl.version-1",
                    Severity::Warning,
                    "Installation",
                    format!("{} runs on WSL 1", distro.name),
                    format!("The sandbox needs WSL 2. In PowerShell: {}", sandbox::convert_to_wsl_2(&distro.name)),
                    route,
                    None,
                );
            }
        }
        Ok(())
    }

    async fn settings_checks(&self, query: &SettingsQuery, report: &mut Report) -> ApiResult<()> {
        let overview = self.settings.overview(query).await?;
        let env = self.environments.ready(&query.environment).await?;
        let settings_route = |scope: ConfigScope, raw: bool| {
            let mut query = vec![("scope", scope_name(scope))];
            query.extend(raw.then_some(("view", "raw")));
            route_to("settings", &query)
        };

        report.check("Settings files are valid JSON");
        for layer in &overview.layers {
            if let Some(problem) = &layer.parse_problem {
                report.add(
                    "settings.invalid-json",
                    Severity::Danger,
                    "Settings",
                    format!("{} has a mistake on line {}", settings_file_title(layer.scope), problem.line),
                    format!("{}: {}. Claude Code ignores the file until it is fixed.", layer.file.path, problem.message.trim_end_matches('.')),
                    settings_route(layer.scope, true),
                    Some("Edit as text"),
                );
            } else if layer.lenient {
                report.add(
                    "settings.not-strict-json",
                    Severity::Warning,
                    "Settings",
                    format!("{} has comments or trailing commas", settings_file_title(layer.scope)),
                    "Claude Code reads strict JSON only and may reject the file.",
                    settings_route(layer.scope, true),
                    Some("Open the file"),
                );
            }
        }

        report.check("No setting is placed where Claude Code ignores it");
        for resolution in &overview.effective.resolutions {
            for ignored in &resolution.ignored {
                // The plain title where there is one; the key stands in the line below.
                let named = setting_texts().get(&resolution.key).map_or_else(|| format!("`{}`", resolution.key), |text| format!("“{}”", text.title));
                report.add(
                    "settings.ignored-here",
                    Severity::Warning,
                    "Settings",
                    format!("{named} has no effect {}", without_effect(ignored.scope)),
                    ignored.reason.clone(),
                    route_to("settings", &[("scope", scope_name(ignored.scope)), ("key", &resolution.key)]),
                    Some("Show the setting"),
                );
            }
        }

        report.check("No deprecated, removed or unrecognised settings are in use");
        let registry = self.registry.get(&RegistryQuery { environment: query.environment.clone(), kinds: vec![CapabilityKind::Setting] }).await?;
        let installed = status_version(&self.environments, &query.environment).await;
        for entry in &registry.entries {
            let in_use = overview.effective.resolutions.iter().any(|resolution| resolution.key == entry.name);
            if !in_use {
                continue;
            }
            let route = route_to("settings", &[("scope", "effective"), ("key", &entry.name)]);
            if let Some(version) = checks::gone_by(entry.removed_in.as_deref(), &installed) {
                report.add(
                    "settings.removed",
                    Severity::Warning,
                    "Settings",
                    format!("\"{}\" does nothing from Claude Code {version} on", entry.name),
                    entry.summary.clone().unwrap_or_else(|| "It no longer does anything.".to_owned()),
                    route,
                    Some("Show the setting"),
                );
            } else if let Some(notice) = &entry.deprecated {
                report.add(
                    "settings.deprecated",
                    Severity::Warning,
                    "Settings",
                    format!("\"{}\" is deprecated", entry.name),
                    notice.clone(),
                    route,
                    Some("Show the setting"),
                );
            }
        }
        // Keys in the files that no source describes. Checked against the
        // files directly, so a key added a moment ago is noticed.
        let described = |key: &str| {
            registry
                .entries
                .iter()
                .any(|entry| entry.status != SupportStatus::Undocumented && (entry.name == key || entry.name.starts_with(&format!("{key}."))))
        };
        let mut reported: Vec<&str> = Vec::new();
        for layer in &overview.layers {
            for key in layer.value.as_object().into_iter().flat_map(|map| map.keys()) {
                if key == "$schema" || described(key) || reported.contains(&key.as_str()) {
                    continue;
                }
                reported.push(key);
                report.add(
                    "settings.unrecognised",
                    Severity::Info,
                    "Settings",
                    format!("\"{key}\" is not a setting Claude Code documents"),
                    "A typing mistake, or newer than this app. It is kept.",
                    route_to("settings", &[("scope", scope_name(layer.scope)), ("key", key)]),
                    Some("Show the setting"),
                );
            }
        }

        let merged = &overview.effective.merged;
        report.check("Settings have values Claude Code accepts");
        self.value_checks(&overview, report);
        self.version_checks(&installed, merged, report);
        report.check("Environment variables in settings are still supported and safely kept");
        self.variable_checks(query, &overview, &installed, report).await?;
        report.check("Settings files can be changed");
        self.read_only_files(&overview, report);
        if merged.get("cleanupPeriodDays").and_then(Json::as_u64) == Some(0) {
            report.add(
                "settings.cleanup-zero",
                Severity::Danger,
                "Settings",
                "The transcript retention period is 0 days",
                "The smallest value `cleanupPeriodDays` allows is 1.",
                route_to("settings", &[("scope", "effective"), ("key", "cleanupPeriodDays")]),
                Some("Show the setting"),
            );
        }
        let sandbox_on = merged.get("sandbox").and_then(|s| s.get("enabled")).and_then(Json::as_bool) == Some(true);
        if sandbox_on && env.os == OsFamily::Windows {
            report.add(
                "sandbox.unsupported-on-windows",
                Severity::Warning,
                "Permissions",
                "The sandbox is turned on, but it does not work on Windows",
                "Commands are not isolated. The sandbox needs macOS, Linux or WSL 2.",
                Some("permissions".to_owned()),
                Some("Open permissions"),
            );
        }

        report.check("Permission rules are valid and not broader than intended");
        let permissions = merged.get("permissions");
        let mode = permissions.and_then(|p| p.get("defaultMode")).and_then(Json::as_str);
        if mode == Some("bypassPermissions") {
            report.add(
                "permissions.bypass-mode",
                Severity::Danger,
                "Permissions",
                "Sessions start with all permission checks off",
                "Claude runs and edits anything unasked. Only safe inside a sandbox with no internet access.",
                Some("permissions".to_owned()),
                Some("Open permissions"),
            );
        }
        if merged.get("skipDangerousModePermissionPrompt").and_then(Json::as_bool) == Some(true) {
            report.add(
                "permissions.skip-bypass-prompt",
                Severity::Warning,
                "Permissions",
                "The warning before \"Skip all questions\" is turned off",
                "Claude Code starts that way without showing its confirmation dialog.",
                route_to("settings", &[("scope", "effective"), ("key", "skipDangerousModePermissionPrompt")]),
                Some("Show the setting"),
            );
        }
        for list in [RuleList::Allow, RuleList::Ask, RuleList::Deny] {
            for rule in strings(permissions.and_then(|p| p.get(list.key()))) {
                let mut analysis = analyse_rule(rule, list);
                let route = Some("permissions".to_owned());
                // A form newer than some versions: the installed one decides.
                let mut too_old = None;
                if let Some(least) = needs_version(&analysis) {
                    match checks::older_than(&installed, least) {
                        Some(true) => too_old = Some(least),
                        Some(false) => analysis.notes.retain(|note| *note != version_note(least)),
                        None => {}
                    }
                }
                if let Some(least) = too_old {
                    report.add(
                        "permissions.invalid-rule",
                        Severity::Warning,
                        "Permissions",
                        format!("A rule that {} needs a newer Claude Code", does(list)),
                        format!("`{rule}` · Claude Code {} skips it. Update to {least} or later.", installed.as_deref().unwrap_or_default()),
                        route,
                        Some("Open permissions"),
                    );
                } else if !analysis.valid {
                    report.add(
                        "permissions.invalid-rule",
                        Severity::Warning,
                        "Permissions",
                        format!("A rule that {} does nothing", does(list)),
                        format!("`{rule}` · Claude Code skips it. {}", analysis.notes.join(" ")),
                        route,
                        Some("Open permissions"),
                    );
                } else if list == RuleList::Allow && analysis.risky_to_allow {
                    let (may, harm) = broad_allow_words(&analysis);
                    report.add("permissions.broad-allow", Severity::Warning, "Permissions", may, format!("`{rule}` · {harm}"), route, Some("Open permissions"));
                } else if !analysis.notes.is_empty() {
                    report.add(
                        "permissions.rule-pitfall",
                        Severity::Info,
                        "Permissions",
                        format!("A rule that {} may not do what you expect", does(list)),
                        format!("`{rule}` · {}", analysis.notes.join(" ")),
                        route,
                        Some("Open permissions"),
                    );
                }
            }
        }

        report.check("Hooks name events Claude Code knows");
        let events = self.registry.get(&RegistryQuery { environment: query.environment.clone(), kinds: vec![CapabilityKind::HookEvent] }).await?;
        for event in merged.get("hooks").and_then(Json::as_object).into_iter().flat_map(|map| map.keys()) {
            if !events.entries.iter().any(|entry| entry.name == *event) {
                report.add(
                    "hooks.unknown-event",
                    Severity::Warning,
                    "Hooks",
                    format!("\"{event}\" is not a hook event Claude Code documents"),
                    "Claude Code skips hooks for events it does not know. Check the spelling: event names are case-sensitive.",
                    Some("hooks".to_owned()),
                    Some("Open hooks"),
                );
            }
        }

        report.check("Hooks and the status line do not run commands that can destroy data");
        for (event, command, reason) in cct_domain::security::destructive_hooks(merged.get("hooks")) {
            report.add(
                "hooks.destructive-command",
                Severity::Warning,
                "Hooks",
                format!("A {event} hook runs a command that can destroy data"),
                format!("`{command}` runs automatically, without asking, and {reason}. Make sure that is what you want."),
                Some("hooks".to_owned()),
                Some("Open hooks"),
            );
        }
        // The custom status line is a command too, run again and again during a session.
        if let Some(command) = merged.get("statusLine").and_then(|line| line.get("command")).and_then(Json::as_str)
            && let Some(reason) = cct_domain::security::destructive_reason(command)
        {
            report.add(
                "statusline.destructive-command",
                Severity::Warning,
                "Status line",
                "The status line runs a command that can destroy data",
                format!("`{command}` runs again and again while a session is open, without asking, and {reason}. Make sure that is what you want."),
                Some("statusline".to_owned()),
                Some("Open status line"),
            );
        }
        Ok(())
    }

    async fn document_checks(&self, query: &SettingsQuery, report: &mut Report) {
        report.check("Skills, agents and commands load correctly");
        report.check("Files imported by CLAUDE.md exist");
        report.check("Instruction files are a reasonable size");
        let kinds = vec![DocKind::Skill, DocKind::Command, DocKind::Agent, DocKind::OutputStyle, DocKind::Rule, DocKind::Memory];
        let docs = match self.documents.overview(&DocsQuery { environment: query.environment.clone(), project_root: query.project_root.clone(), kinds }).await {
            Ok(docs) => docs,
            Err(error) => {
                let names = ["Skills, agents and commands load correctly", "Files imported by CLAUDE.md exist", "Instruction files are a reasonable size"];
                report.could_not_run("Skills and agents", &names, &error);
                return;
            }
        };
        // A plugin's files are read-only, so nothing here could be done about them.
        for item in docs.items.iter().filter(|item| item.owner != Owner::Plugin) {
            let (page, label) = match item.kind {
                DocKind::Skill | DocKind::Command | DocKind::OutputStyle => ("skills", "skill or command"),
                DocKind::Agent => ("agents", "agent"),
                DocKind::Rule | DocKind::Memory => ("instructions", "instruction file"),
            };
            let route = route_to(page, &[("file", &item.file.path)]);
            for problem in item.problems.iter().filter(|p| p.level == ProblemLevel::Error) {
                report.add(
                    "documents.invalid",
                    Severity::Warning,
                    "Skills and agents",
                    format!("The {label} \"{}\" has a problem", item.name),
                    problem.message.clone(),
                    route.clone(),
                    Some(open_label(page)),
                );
            }
            for import in item.imports.iter().filter(|import| !import.exists && !import.elsewhere) {
                report.add(
                    "instructions.missing-import",
                    Severity::Warning,
                    "Instructions",
                    format!("{} imports a file that does not exist", item.name),
                    format!("Line {} names @{}. Claude Code skips it.", import.line, import.raw),
                    route.clone(),
                    Some(open_label(page)),
                );
            }
            let every_session = !item.note.as_deref().is_some_and(|note| note.ends_with(IN_SUBFOLDER));
            if item.kind == DocKind::Memory && every_session && item.approx_tokens > LARGE_INSTRUCTIONS_TOKENS {
                report.add(
                    "instructions.large",
                    Severity::Info,
                    "Instructions",
                    format!("{} is large (about {} tokens)", item.name, item.approx_tokens),
                    "Every session loads it. Move detail into rules. The size is an estimate.",
                    route.clone(),
                    Some(open_label(page)),
                );
            }
        }
    }

    async fn mcp_checks(&self, query: &SettingsQuery, report: &mut Report) {
        report.check("MCP servers are configured correctly");
        let mcp = match self.mcp.overview(query).await {
            Ok(mcp) => mcp,
            Err(error) => {
                report.could_not_run("MCP servers", &["MCP servers are configured correctly"], &error);
                return;
            }
        };
        let unread: Vec<&str> = mcp.notes.iter().filter(|note| note.contains(crate::mcp::UNREAD)).map(String::as_str).collect();
        if !unread.is_empty() {
            // The servers in that file were not looked at, nor their programs.
            let problem = cct_contracts::error::ApiError::unsupported(unread.join(" "));
            report.could_not_run("MCP servers", &["MCP servers are configured correctly", checks::PROGRAMS], &problem);
        }
        let route = Some("mcp".to_owned());
        for note in mcp.notes.iter().filter(|note| note.starts_with("The project's .mcp.json is not valid JSON")) {
            report.add(
                "mcp.invalid-json",
                Severity::Danger,
                "MCP servers",
                "The project's .mcp.json cannot be read",
                note.clone(),
                route.clone(),
                Some("Open MCP servers"),
            );
        }
        for server in &mcp.servers {
            for problem in &server.problems {
                report.add(
                    "mcp.server-problem",
                    Severity::Warning,
                    "MCP servers",
                    format!("The MCP server \"{}\" has a problem", server.name),
                    problem.clone(),
                    route.clone(),
                    Some("Open MCP servers"),
                );
            }
            if server.approval == McpApproval::Pending && server.shadowed_by.is_none() {
                report.add(
                    "mcp.pending-approval",
                    Severity::Info,
                    "MCP servers",
                    format!("The project server \"{}\" is waiting for your approval", server.name),
                    "Claude Code asks you the next time you start it here.",
                    route.clone(),
                    Some("Open MCP servers"),
                );
            }
        }
    }

    /// Servers a change took out of Claude Code's records without being able
    /// to say that they are back.
    async fn unfinished_changes(&self, report: &mut Report) {
        const CHECK: &str = "Changes to MCP servers were finished";
        report.check(CHECK);
        let left = match self.recovered.left().await {
            Ok(left) => left,
            Err(error) => return report.could_not_run("MCP servers", &[CHECK], &error.into()),
        };
        for server in left {
            let (named, place) = (server.name.is_some(), server.project_root.map(|root| format!(" in the project {root}")));
            let level = place.unwrap_or_else(|| if named { " in all your projects".to_owned() } else { String::new() });
            let which = server.name.map_or_else(|| "an MCP server".to_owned(), |name| format!("the MCP server \"{name}\""));
            report.add(
                "mcp.unfinished-change",
                Severity::Warning,
                "MCP servers",
                format!("A change to {which} did not finish"),
                format!(
                    "The app keeps a server's entry while it changes it, and this one is still there. If the server is no longer listed{level}, add it again from {}. Then delete that file: it can hold the server's values.",
                    server.file
                ),
                Some("mcp".to_owned()),
                Some("Open MCP servers"),
            );
        }
    }

    async fn plugin_checks(&self, query: &SettingsQuery, report: &mut Report) {
        report.check("Enabled plugins are installed");
        let plugins = match self.plugins.overview(query).await {
            Ok(plugins) => plugins,
            Err(error) => {
                report.could_not_run("Plugins", &["Enabled plugins are installed"], &error);
                return;
            }
        };
        // A list that could not be read says nothing about what is missing.
        if let Some(note) = plugins.notes.iter().find(|note| note.contains("could not be read")) {
            let problem = cct_contracts::error::ApiError::unsupported(note.clone());
            report.could_not_run("Plugins", &["Enabled plugins are installed"], &problem);
            return;
        }
        let route = Some("plugins".to_owned());
        for id in plugins.missing.iter().map(|missing| &missing.id) {
            report.add(
                "plugins.enabled-not-installed",
                Severity::Warning,
                "Plugins",
                format!("The plugin \"{id}\" is turned on but not installed"),
                "It does nothing. Install it, or turn it off in settings.",
                route.clone(),
                Some("Open plugins"),
            );
        }
        for plugin in plugins.plugins.iter().filter(|plugin| !plugin.present && !plugin.elsewhere) {
            report.add(
                "plugins.files-missing",
                Severity::Warning,
                "Plugins",
                format!("The files of the plugin \"{}\" are missing", plugin.id),
                format!("The folder {} is gone. Install the plugin again.", plugin.install_path),
                route.clone(),
                Some("Open plugins"),
            );
        }
    }
}

mod checks;
mod programs;
pub(crate) mod sandbox;

#[cfg(test)]
mod redaction_tests {
    use super::*;

    #[test]
    fn findings_never_carry_a_token() {
        let mut report = Report { checks: Vec::new(), findings: Vec::new() };
        let token = "ghp_sampleSampleSampleSampleSampleSample00";
        report.add(
            "permissions.broad",
            Severity::Warning,
            "Permissions",
            format!("The allow rule `Bash(curl -H 'Authorization: Bearer {token}' *)` is very broad"),
            format!("GITHUB_TOKEN={token} is set in the rule"),
            None,
            None,
        );
        let finding = &report.findings[0];
        assert!(!finding.title.contains(token), "{}", finding.title);
        assert!(!finding.detail.contains(token), "{}", finding.detail);
        assert!(finding.title.contains("is very broad"));
    }
}
