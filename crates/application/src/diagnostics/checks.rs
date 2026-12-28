//! The checks that look beyond one service's own list of problems.

use cct_contracts::dto::{CapabilityKind, ConfigScope, DocKind, DocsQuery, McpApproval, Owner, RegistryQuery, SettingsOverview, SettingsQuery, Severity};
use cct_contracts::error::{ApiError, ApiResult};
use cct_domain::pathutil::{join, parent};
use cct_domain::redaction::secret_paths;
use serde_json::{Value as Json, json};

use super::programs::{Lookup, first_program, look_up, shell_brings};
use super::{DiagnosticsService, Report, open_label, route_to, scope_name};
use crate::documents::{BROKEN_LINK, NOT_OPENED};

pub(super) const PROGRAMS: &str = "Programs named by hooks, the status line and MCP servers can be found";

fn route(scope: ConfigScope, key: &str) -> Option<String> {
    route_to("settings", &[("scope", scope_name(scope)), ("key", key)])
}

/// The three numbers of a version, or `None` when it is not one.
fn version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.trim().trim_start_matches('v').split(['.', '-', '+']);
    Some([parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?])
}

/// Whether the installed version is older than `least`. An installed version
/// that is not known gives no answer.
pub(super) fn older_than(installed: &Option<String>, least: &str) -> Option<bool> {
    Some(installed.as_deref().and_then(version)? < version(least)?)
}

/// The version that dropped something, when the installed one is at least
/// that. An installed version that is not known proves nothing.
pub(super) fn gone_by<'a>(removed_in: Option<&'a str>, installed: &Option<String>) -> Option<&'a str> {
    let current = installed.as_deref().and_then(version)?;
    removed_in.filter(|at| version(at).is_some_and(|at| current >= at))
}

impl DiagnosticsService {
    /// Every value of every settings file, by the same rules a save is held to.
    pub(super) fn value_checks(&self, overview: &SettingsOverview, report: &mut Report) {
        let data = self.knowledge.current();
        for layer in &overview.layers {
            let found = data.values.check_change(&json!({}), &layer.value);
            let problems = found.problems.into_iter().map(|message| (Severity::Warning, "settings.bad-value", message));
            let warnings = found.warnings.into_iter().map(|warning| (Severity::Info, "settings.unlisted-value", warning.message));
            for (severity, id, message) in problems.chain(warnings) {
                // Zero retention has a finding of its own.
                if message.contains("cleanupPeriodDays") && layer.value.get("cleanupPeriodDays").and_then(Json::as_u64) == Some(0) {
                    continue;
                }
                let file =
                    format!("In the {} settings file ({}). Claude Code may ignore the value or the whole file.", scope_name(layer.scope), layer.file.path);
                report.add(id, severity, "Settings", message, file, route_to("settings", &[("scope", scope_name(layer.scope))]), Some("Open settings"));
            }
        }
    }

    /// Versions an organisation requires, against the one installed.
    pub(super) fn version_checks(&self, installed: &Option<String>, merged: &Json, report: &mut Report) {
        // Without a version nothing was compared. A missing or silent
        // installation has a finding of its own.
        let Some(current) = installed.as_deref().and_then(version) else { return };
        report.check("The installed version is one your settings allow");
        let limit = |key: &str| merged.get(key).and_then(Json::as_str).and_then(|text| version(text).map(|number| (text.to_owned(), number)));
        let outside = limit("requiredMinimumVersion")
            .filter(|(_, least)| current < *least)
            .map(|(text, _)| (format!("older than the {text} your settings require"), "requiredMinimumVersion"))
            .or_else(|| {
                limit("requiredMaximumVersion")
                    .filter(|(_, most)| current > *most)
                    .map(|(text, _)| (format!("newer than the {text} your settings allow"), "requiredMaximumVersion"))
            });
        if let Some((why, key)) = outside {
            report.add(
                "install.version-not-allowed",
                Severity::Warning,
                "Installation",
                format!("Claude Code {} is {why}", installed.as_deref().unwrap_or_default()),
                "Claude Code refuses to start outside the allowed versions. Install an allowed version, or ask whoever manages this computer.",
                route_to("settings", &[("scope", "effective"), ("key", key)]),
                Some("Show the setting"),
            );
        }
    }

    /// Variables set in the `env` setting of a file.
    pub(super) async fn variable_checks(
        &self,
        query: &SettingsQuery,
        overview: &SettingsOverview,
        installed: &Option<String>,
        report: &mut Report,
    ) -> ApiResult<()> {
        let registry = self.registry.get(&RegistryQuery { environment: query.environment.clone(), kinds: vec![CapabilityKind::EnvVar] }).await?;
        for layer in &overview.layers {
            let Some(variables) = layer.value.get("env").and_then(Json::as_object) else { continue };
            for name in variables.keys() {
                let Some(entry) = registry.entries.iter().find(|entry| entry.name == *name) else { continue };
                let gone = gone_by(entry.removed_in.as_deref(), installed).map(|at| format!("It was removed in Claude Code {at}."));
                if let Some(why) = gone.or_else(|| entry.deprecated.clone()) {
                    report.add(
                        "env.outdated",
                        Severity::Warning,
                        "Settings",
                        format!("The variable {name} is outdated"),
                        format!("It is set in the {} settings file. {why}", scope_name(layer.scope)),
                        route(layer.scope, "env"),
                        Some("Show the variables"),
                    );
                }
            }
            // The project file is the one that is shared with others.
            let shared = layer.scope == ConfigScope::Project;
            let secret = secret_paths(&json!({ "env": variables }));
            if shared && !secret.is_empty() {
                report.add(
                    "env.shared-credential",
                    Severity::Warning,
                    "Settings",
                    "A password or key is stored in the shared project settings",
                    format!(
                        "{} holds a credential. That file is usually committed with the project, so others can read it. Move it to the local settings file, which stays on this computer.",
                        secret.join(", ")
                    ),
                    route(layer.scope, "env"),
                    Some("Show the variables"),
                );
            }
        }
        Ok(())
    }

    pub(super) fn read_only_files(&self, overview: &SettingsOverview, report: &mut Report) {
        for layer in overview.layers.iter().filter(|layer| layer.exists && !layer.writable && layer.scope != ConfigScope::Managed) {
            report.add(
                "settings.read-only",
                Severity::Info,
                "Settings",
                format!("The {} settings file cannot be changed", scope_name(layer.scope)),
                layer.read_only_reason.clone().unwrap_or_else(|| "The file is read-only, so changes cannot be saved.".to_owned()),
                route_to("settings", &[("scope", scope_name(layer.scope))]),
                Some("Open settings"),
            );
        }
    }

    /// Programs named by hooks, the status line and local MCP servers.
    pub(super) async fn program_checks(&self, query: &SettingsQuery, report: &mut Report) {
        report.check(PROGRAMS);
        let outcome = async {
            let env = self.environments.ready(&query.environment).await?;
            let path = self.environments.search_path(&env.id).await;
            let overview = self.settings.overview(query).await?;
            let hooks = self.hooks.list(query).await?;
            let servers = self.mcp.overview(query).await?.servers;
            // (what names it, the program, the page)
            let mut wanted: Vec<(String, String, &str)> = Vec::new();
            for hook in hooks.hooks.iter().filter(|hook| hook.active && hook.kind.as_deref() == Some("command")) {
                if let Some(program) = hook.shown.as_deref().and_then(first_program).filter(|program| !shell_brings(&env, program)) {
                    wanted.push((format!("A {} hook", hook.event), program, "hooks"));
                }
            }
            if let Some(program) =
                overview.effective.merged.get("statusLine").and_then(|line| line.get("command")).and_then(Json::as_str).and_then(first_program)
                && !shell_brings(&env, &program)
            {
                wanted.push(("The status line".to_owned(), program, "statusline"));
            }
            for server in &servers {
                let on = !matches!(server.approval, McpApproval::Rejected) && server.shadowed_by.is_none();
                // A variable in the command, or a PATH of its own, changes where to look.
                if on
                    && server.transport == "stdio"
                    && !server.env_keys.iter().any(|key| key.eq_ignore_ascii_case("path"))
                    && let Some(command) = server.command.as_deref().filter(|command| !command.contains('$'))
                {
                    wanted.push((format!("The MCP server \"{}\"", server.name), command.to_owned(), "mcp"));
                }
            }
            let mut unsure = false;
            for (what, program, page) in wanted {
                let outcome = look_up(&*self.fs, &env, path.as_deref(), &program).await;
                unsure |= outcome == Lookup::Unsure;
                if outcome == Lookup::Missing {
                    report.add(
                        "programs.missing",
                        Severity::Warning,
                        "Missing programs",
                        format!("{what} needs \"{program}\", which was not found"),
                        format!("It is not in any folder of your PATH in {}. Install it, or change the command.", env.label),
                        Some(page.to_owned()),
                        Some(open_label(page)),
                    );
                }
            }
            let git = look_up(&*self.fs, &env, path.as_deref(), "git").await;
            // Git is only a recommendation, so not knowing is no warning.
            if matches!(git, Lookup::Found | Lookup::Missing) {
                report.check("Git is installed");
            }
            if git == Lookup::Missing {
                report.add(
                    "programs.git-missing",
                    Severity::Info,
                    "Missing programs",
                    "Git was not found",
                    "Claude Code works without it, but uses it to follow the changes in a project. Installing Git is recommended.",
                    None,
                    None,
                );
            }
            if unsure {
                let why = if path.is_none() { "The PATH could not be read." } else { "Some folders of your PATH could not be opened." };
                report.could_not_run("Missing programs", &[PROGRAMS], &ApiError::unsupported(why));
            }
            ApiResult::Ok(())
        }
        .await;
        if let Err(error) = outcome {
            report.could_not_run("Missing programs", &[PROGRAMS], &error);
        }
    }

    /// Files a skill links to, and skills an agent asks for.
    pub(super) async fn skill_references(&self, query: &SettingsQuery, report: &mut Report) {
        const NAME: &str = "Skills and agents point to things that exist";
        report.check(NAME);
        let kinds = vec![DocKind::Skill, DocKind::Agent];
        let asked = DocsQuery { environment: query.environment.clone(), project_root: query.project_root.clone(), kinds };
        let outcome = async {
            let env = self.environments.ready(&query.environment).await?;
            let docs = self.documents.overview(&asked).await?;
            let skills: Vec<&str> = docs
                .items
                .iter()
                .filter(|item| item.kind == DocKind::Skill && item.note.as_deref() != Some(BROKEN_LINK))
                .map(|item| item.name.as_str())
                .collect();
            for item in docs.items.iter().filter(|item| item.owner != Owner::Plugin) {
                if item.kind == DocKind::Agent {
                    for wanted in listed(item.frontmatter.get("skills")) {
                        // A name with a colon belongs to a plugin, which may be off for now.
                        if !wanted.contains(':') && !skills.contains(&wanted.as_str()) {
                            report.add(
                                "skills.unknown-reference",
                                Severity::Warning,
                                "Skills and agents",
                                format!("The agent \"{}\" asks for the skill \"{wanted}\", which was not found", item.name),
                                "The agent starts without it. Add the skill or remove it from the agent.",
                                route_to("agents", &[("file", &item.file.path)]),
                                Some(open_label("agents")),
                            );
                        }
                    }
                    continue;
                }
                if item.note.as_deref() == Some(NOT_OPENED) {
                    continue;
                }
                let Some(folder) = parent(env.path_style, &item.file.path) else { continue };
                let Some(text) = self.documents.text_of(&env, &item.file.path).await else { continue };
                for link in relative_links(&text) {
                    let parts: Vec<&str> = link.split('/').filter(|part| !part.is_empty() && *part != ".").collect();
                    let target = join(env.path_style, &folder, &parts);
                    if self.fs.stat(&env, &target).await.is_ok_and(|stat| !stat.exists) {
                        report.add(
                            "skills.broken-link",
                            Severity::Warning,
                            "Skills and agents",
                            format!("The skill \"{}\" points to a file that does not exist", item.name),
                            format!("It links to {link}, which is not in the skill's folder. Claude cannot read what the skill refers to."),
                            route_to("skills", &[("file", &item.file.path)]),
                            Some(open_label("skills")),
                        );
                    }
                }
            }
            ApiResult::Ok(())
        }
        .await;
        if let Err(error) = outcome {
            report.could_not_run("Skills and agents", &[NAME], &error);
        }
    }

    /// Hook entries Claude Code cannot use.
    pub(super) async fn broken_hooks(&self, query: &SettingsQuery, report: &mut Report) {
        const NAME: &str = "Hook entries are complete";
        report.check(NAME);
        let listed = async { ApiResult::Ok((self.hooks.list(query).await?, self.settings.overview(query).await?)) };
        match listed.await {
            Ok((overview, settings)) => {
                // A settings file that does not parse has a finding of its own.
                // A plugin's file has none, so it stays.
                let unparsed: Vec<&str> = settings.layers.iter().filter(|layer| layer.parse_problem.is_some()).map(|layer| layer.file.path.as_str()).collect();
                let told = |problem: &str| unparsed.iter().any(|path| problem.starts_with(&format!("{path} is not valid JSON")));
                for problem in overview.problems.iter().filter(|problem| !told(problem)) {
                    report.add(
                        "hooks.malformed",
                        Severity::Warning,
                        "Hooks",
                        "Some hooks cannot be used",
                        problem.clone(),
                        Some("hooks".to_owned()),
                        Some("Open hooks"),
                    );
                }
            }
            Err(error) => report.could_not_run("Hooks", &[NAME], &error),
        }
    }

    pub(super) fn database_check(&self, report: &mut Report) {
        report.check("The app's own database works");
        if self.store.status().problem.is_some() {
            report.add(
                "app.database",
                Severity::Danger,
                "This app",
                "The app's database cannot be used",
                "Changes are blocked until this is solved. The notice at the top of the window says what to do.",
                None,
                None,
            );
        }
    }
}

/// A frontmatter value that is a list, or one comma-separated text.
fn listed(value: Option<&Json>) -> Vec<String> {
    match value {
        Some(Json::Array(items)) => items.iter().filter_map(Json::as_str).map(str::to_owned).collect(),
        Some(Json::String(text)) => text.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

/// Targets of Markdown links to files beside the document, outside code.
fn relative_links(text: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        // Every other piece between backticks is inline code.
        for piece in line.split('`').step_by(2) {
            for after in piece.split("](").skip(1) {
                let Some((target, _)) = after.split_once(')') else { continue };
                let target = target.split(['#', ' ']).next().unwrap_or_default();
                let file_like = target.rsplit('/').next().is_some_and(|name| name.contains('.'));
                let elsewhere = target.contains("..") || target.starts_with(['/', '~', '<']) || target.contains([':', '$', '{', '\\', '%']);
                if file_like && !elsewhere && !links.iter().any(|link| link == target) {
                    links.push(target.to_owned());
                }
            }
        }
    }
    links
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_in_code_and_elsewhere_are_not_followed() {
        let text = "See [a](reference.md#x) and [b](./scripts/run.sh).\n`[c](no.md)`\n```\n[d](no.md)\n```\n[e](https://x.dev/y.md) [f](../up.md) [g](#part) [h](name)";
        assert_eq!(relative_links(text), vec!["reference.md", "./scripts/run.sh"]);
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(version("2.1.9") < version("2.1.10"));
        assert_eq!(version("2.2.0-beta.1"), Some([2, 2, 0]));
        assert_eq!(version("latest"), None);
    }
}
