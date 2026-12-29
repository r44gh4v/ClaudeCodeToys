//! A second sample computer for `--fake --windows`: drive letters,
//! backslashes, organisation files under `Program Files`, and two WSL
//! distributions, one of them stopped. Browser tests run the same interface
//! against it, so that nothing only works with Linux paths.

use std::path::Path;
use std::sync::Arc;

use cct_application::AppApi;
use cct_application::ports::Clock;
use cct_application::testing::{FixedProbe, MemoryFs, ScriptedRunner, linux_env};
use cct_contracts::ApiHandler;
use cct_contracts::dto::{AddProjectArgs, AppInfo, EnvKind, EnvironmentId, EnvironmentInfo, OsFamily, WslDistro, WslState};
use cct_domain::pathutil::PathStyle;
use cct_domain::usage::days_before;

use crate::fake::{app_files, assemble};

const CLAUDE: &str = r"C:\home\me\.local\bin\claude.exe";

const USER_SETTINGS: &str = r#"{
  "model": "opus",
  "cleanupPeriodDays": 30,
  "permissions": { "allow": ["Bash(npm run *)", "Bash(git status)"], "deny": ["Read(./.env)"] },
  "sandbox": { "enabled": true }
}
"#;

const PROJECT_SETTINGS: &str = r#"{
  "model": "sonnet",
  "permissions": { "allow": ["Bash(git status)"], "ask": ["Bash(git push *)"] }
}
"#;

const MANAGED: &str = r#"{
  "cleanupPeriodDays": 14,
  "hooks": { "SessionStart": [{ "hooks": [{ "type": "command", "command": "policy-banner.cmd" }] }] }
}
"#;

/// A second organisation file, with a hook at the same place in the same
/// event as the first.
const MANAGED_TEAM: &str = r#"{
  "hooks": { "SessionStart": [{ "hooks": [{ "type": "command", "command": "team-notes.cmd" }] }] }
}
"#;

fn windows_env() -> EnvironmentInfo {
    EnvironmentInfo {
        label: "Windows".to_owned(),
        os: OsFamily::Windows,
        path_style: PathStyle::Windows,
        home: r"C:\home\me".to_owned(),
        config_dir: r"C:\home\me\.claude".to_owned(),
        ..linux_env()
    }
}

fn distro(name: &str, is_default: bool, state: WslState) -> EnvironmentInfo {
    EnvironmentInfo {
        id: EnvironmentId::wsl(name),
        kind: EnvKind::Wsl,
        label: format!("{name} (WSL)"),
        home: "/home/dev".to_owned(),
        config_dir: "/home/dev/.claude".to_owned(),
        wsl: Some(WslDistro { name: name.to_owned(), version: 2, is_default, state }),
        ..linux_env()
    }
}

pub async fn build(info: AppInfo, repo_root: &Path) -> AppApi {
    let host = windows_env();
    let ubuntu = distro("Ubuntu", true, WslState::Running);
    let debian = distro("Debian", false, WslState::Stopped);
    let fs = Arc::new(MemoryFs::new());

    fs.put(&host, r"C:\home\me\.claude\settings.json", USER_SETTINGS);
    fs.put(&host, r"C:\home\me\.claude\CLAUDE.md", "# My rules\r\n\r\n- Prefer small commits.\r\n");
    fs.put(
        &host,
        r"C:\home\me\.claude\skills\review-pr\SKILL.md",
        "---\r\nname: review-pr\r\ndescription: Review a pull request\r\n---\r\n\r\nRead the diff.\r\n",
    );
    // Claude Code writes its own record with forward slashes.
    fs.put(&host, r"C:\home\me\.claude.json", r#"{"installMethod":"native","projects":{"C:/work/app":{},"C:/work/website":{}}}"#);
    fs.put(&host, r"C:\work\app\.claude\settings.json", PROJECT_SETTINGS);
    fs.put(&host, r"C:\work\app\CLAUDE.md", "# App\r\n");
    fs.put(&host, r"C:\work\website\package.json", "{}");
    fs.put(&host, r"C:\Program Files\ClaudeCode\managed-settings.json", MANAGED);
    fs.put(&host, r"C:\Program Files\ClaudeCode\managed-settings.d\10-team.json", MANAGED_TEAM);
    // Dated back from today, so the Usage page's periods always have it.
    let today: String = cct_infrastructure::system::SystemClock.now().chars().take(10).collect();
    let date = days_before(&today, 2);
    fs.put(
        &host,
        r"C:\home\me\.claude\projects\C--work-app\sample.jsonl",
        &format!(
            r#"{{"type":"assistant","sessionId":"sample","timestamp":"{date}T10:00:00.000Z","cwd":"C:\\work\\app","message":{{"id":"msg_1","model":"claude-sonnet-5-5","usage":{{"input_tokens":100,"output_tokens":200}}}}}}"#
        ),
    );

    fs.put(&ubuntu, "/home/dev/.claude/settings.json", "{\n  \"model\": \"haiku\"\n}\n");
    fs.put(&debian, "/home/dev/.claude/settings.json", "{}\n");
    fs.put(&ubuntu, "/home/dev/api/CLAUDE.md", "# The sample API\n");

    let runner = Arc::new(ScriptedRunner::new());
    runner.respond(CLAUDE, &["--version"], "2.1.322 (Claude Code)\n");
    runner.serve_help_from(repo_root.join("tests").join("fixtures").join("cli-help").join("2.1.322"));
    runner.respond(CLAUDE, &["--help"], crate::fake::SAMPLE_HELP);

    // One distribution is left without Claude Code, to show how to install it.
    let mut probe = FixedProbe::new(vec![host, ubuntu, debian], &[CLAUDE]);
    probe.without = vec![EnvironmentId::wsl("Debian")];
    let api = assemble(info, fs, runner, probe, app_files(), repo_root);
    let _ = api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: r"C:\work\app".to_owned(), name: Some("App".to_owned()) }).await;
    api
}
