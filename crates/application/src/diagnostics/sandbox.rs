//! Whether a sandbox that is turned on can run at all. On Linux and WSL it is
//! built from helper programs, and without them Claude Code runs commands with
//! no sandbox unless a setting makes that an error. The programs are looked
//! for, never run.

use cct_contracts::dto::{ConfigScope, Finding, OsFamily, SettingsOverview, SettingsQuery, Severity};
use cct_contracts::error::{ApiError, ApiResult};
use cct_domain::Json;

use super::programs::{Lookup, look_up};
use super::{DiagnosticsService, Report};

const NAME: &str = "The programs the sandbox needs are installed";

/// Each program, the name it is installed under, and the managed setting that
/// can name another place for it.
const NEEDED: [(&str, &str, &str); 2] = [("bubblewrap", "bwrap", "bwrapPath"), ("socat", "socat", "socatPath")];

/// The PowerShell command that moves a distribution to WSL 2.
pub(crate) fn convert_to_wsl_2(distro: &str) -> String {
    let plain = distro.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'));
    let name = if plain { distro.to_owned() } else { format!("'{}'", distro.replace('\'', "''")) };
    format!("wsl --set-version {name} 2")
}

fn sandbox_value<'a>(settings: &'a Json, key: &str) -> Option<&'a Json> {
    settings.get("sandbox").and_then(|sandbox| sandbox.get(key))
}

/// The path the organisation's settings give for a program. Claude Code takes
/// it from there only, and only when it is a full path.
fn managed_path<'a>(overview: &'a SettingsOverview, key: &str) -> Option<&'a str> {
    let managed = overview.layers.iter().rev().filter(|layer| layer.scope == ConfigScope::Managed);
    managed.filter_map(|layer| sandbox_value(&layer.value, key)).find_map(Json::as_str).filter(|path| path.starts_with('/'))
}

impl DiagnosticsService {
    /// What stands between a sandbox that is on and one that works, for the
    /// Permissions page. A check that could not be made is a finding too.
    pub async fn sandbox(&self, query: &SettingsQuery) -> ApiResult<Vec<Finding>> {
        let mut report = Report { findings: Vec::new(), checks: Vec::new() };
        self.sandbox_checks(query, &mut report).await;
        Ok(report.findings)
    }

    pub(super) async fn sandbox_checks(&self, query: &SettingsQuery, report: &mut Report) {
        if let Err(error) = self.look_for_sandbox_programs(query, report).await {
            report.could_not_run("Permissions", &[NAME], &error);
        }
    }

    async fn look_for_sandbox_programs(&self, query: &SettingsQuery, report: &mut Report) -> ApiResult<()> {
        // Looking the environment over also reads the PATH of its shell.
        let env = self.environments.status(&query.environment, false).await?.environment;
        // macOS brings what the sandbox needs, and Windows has no sandbox.
        if env.os != OsFamily::Linux && env.wsl.is_none() {
            return Ok(());
        }
        let overview = self.settings.overview(query).await?;
        let merged = &overview.effective.merged;
        if sandbox_value(merged, "enabled").and_then(Json::as_bool) != Some(true) {
            return Ok(());
        }
        report.check(NAME);
        let consequence = if sandbox_value(merged, "failIfUnavailable").and_then(Json::as_bool) == Some(true) {
            "Your settings make that an error, so Claude Code will not start until this is put right."
        } else {
            "Until this is put right, commands run without the sandbox although it shows as on."
        };
        let mut cannot_run = |id: &str, detail: String| {
            report.add(
                id,
                Severity::Warning,
                "Permissions",
                "The sandbox is turned on, but cannot run",
                detail,
                Some("permissions".to_owned()),
                Some("Open permissions"),
            );
        };
        if let Some(distro) = env.wsl.as_ref().filter(|distro| distro.version == 1) {
            cannot_run(
                "sandbox.needs-wsl-2",
                format!(
                    "{} runs on WSL 1, and the sandbox needs WSL 2. {consequence} Convert it in PowerShell with: {}",
                    distro.name,
                    convert_to_wsl_2(&distro.name)
                ),
            );
            return Ok(());
        }
        let path = self.environments.search_path(&env.id).await;
        let mut missing = Vec::new();
        let mut unsure = false;
        for (program, file, setting) in NEEDED {
            let wanted = managed_path(&overview, setting).unwrap_or(file);
            match look_up(&*self.fs, &env, path.as_deref(), wanted).await {
                Lookup::Missing if wanted == file => missing.push(program.to_owned()),
                Lookup::Missing => missing.push(format!("{program} (at {wanted})")),
                Lookup::Unsure => unsure = true,
                Lookup::Found | Lookup::Skipped => {}
            }
        }
        if !missing.is_empty() {
            cannot_run(
                "sandbox.programs-missing",
                format!(
                    "Not found in {}: {}. {consequence} Install with your distribution's package manager, on Debian or Ubuntu: sudo apt-get install bubblewrap socat. Then restart Claude Code.",
                    env.label,
                    missing.join(" and ")
                ),
            );
        }
        if unsure {
            let why = if path.is_none() { "The PATH could not be read." } else { "Some folders of your PATH could not be opened." };
            report.could_not_run("Permissions", &[NAME], &ApiError::unsupported(why));
        }
        Ok(())
    }
}
