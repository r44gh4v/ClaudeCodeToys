//! Sample data for `--fake` mode: a complete backend that touches nothing
//! on the real machine. UI tests run against it on every platform. The
//! computer it pretends to be runs Linux; `windows` holds a Windows one.

use std::path::Path;
use std::sync::Arc;

use cct_application::ports::{Clock as _, EnvironmentProbe, EnvironmentProbeResult, PortResult};
use cct_application::testing::{
    FakeFetcher, FakeStore, FixedProbe, MemoryAppFiles, MemoryFs, MemoryHistory, MemoryPrefs, MemoryProfiles, MemoryProjects, MemoryRegistry, RecordingOpener,
    RecordingSaver, ScriptedRunner, SequentialIds, linux_env,
};
use cct_application::{AppApi, Ports};
use cct_contracts::ApiHandler;
use cct_contracts::dto::{AddProjectArgs, AppInfo, EnvKind, EnvironmentId, EnvironmentInfo, WslDistro, WslState};
use cct_domain::usage::days_before;

const CLAUDE: &str = "/home/me/.local/bin/claude";

const USER_SETTINGS: &str = r#"{
  "$schema": "https://json.schemastore.org/claude-code-settings.json",
  "model": "opus",
  "effortLevel": "high",
  "cleanupPeriodDays": 30,
  "permissions": {
    "allow": [
      "Bash(npm run *)",
      "Bash(git status)",
      "Read(~/.zshrc)"
    ],
    "deny": [
      "Read(./.env)",
      "Read(./secrets/**)"
    ],
    "defaultMode": "acceptEdits"
  },
  "env": {
    "GITHUB_TOKEN": "ghp_sampleSampleSampleSampleSampleSample00",
    "NODE_ENV": "development"
  },
  "hooks": {
    "PostToolUse": [
      {
        "matcher": "Edit|Write",
        "hooks": [{ "type": "command", "command": "prettier --write \"$CLAUDE_FILE_PATHS\"", "timeout": 30 }]
      }
    ]
  },
  "enabledPlugins": {
    "formatter@claude-plugins-official": true
  },
  "someFutureSetting": { "keep": ["me", "exactly"] }
}
"#;

const PROJECT_SETTINGS: &str = r#"{
  "model": "sonnet",
  "permissions": {
    "allow": ["Bash(pnpm test *)"],
    "ask": ["Bash(git push *)"],
    "defaultMode": "bypassPermissions"
  },
  "enableAllProjectMcpServers": false
}
"#;

const MCP_JSON: &str = r#"{
  "mcpServers": {
    "github": { "type": "http", "url": "https://api.githubcopilot.com/mcp/", "headers": { "Authorization": "Bearer ${GITHUB_TOKEN}" } },
    "filesystem": { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "."], "env": {} }
  }
}
"#;

/// What `claude mcp list` answers in the sample, written for the project.
const MCP_LIST: &str = "Looking over your servers\u{2026}

notion: https://mcp.notion.com/mcp (HTTP) - \u{26a0} Needs authentication
issues: npx -y issues-mcp - \u{2714} Connected
search: https://search.example.com/mcp (HTTP) - \u{2718} Failed to connect \u{2014} the sample server is switched off
github: https://api.githubcopilot.com/mcp/ (HTTP) - \u{23f8} Pending approval
filesystem: npx -y @modelcontextprotocol/server-filesystem . - \u{23f8} Pending approval
";

const SKILL: &str = "---\nname: review-pr\ndescription: Review a pull request for correctness and style\nallowed-tools: Bash(gh pr *), Read\n---\n\n# Review a pull request\n\n1. Fetch the diff with `gh pr diff`.\n2. Report findings by severity.\n";

const AGENT: &str = "---\nname: test-writer\ndescription: Writes focused unit tests for changed code\ntools: Read, Edit, Bash\nmodel: sonnet\n---\n\nYou write small, readable unit tests. Prefer table-driven cases.\n";

/// A skill that keeps files beside its main file, so renaming and copying
/// a whole skill folder can be tried. The template has Windows line endings
/// on purpose: they must survive a move byte for byte.
const RELEASE_NOTES: &str = "---\nname: release-notes\ndescription: Draft release notes from the commits since the last tag\n---\n\n# Release notes\n\n1. Run `scripts/collect.sh` to list the commits.\n2. Fill in `template.md`, one line per change.\n";
const RELEASE_NOTES_TEMPLATE: &str = "## What changed\r\n\r\n- \r\n\r\n## Thanks\r\n";
const RELEASE_NOTES_SCRIPT: &str = "#!/bin/sh\ngit log --oneline \"$(git describe --tags --abbrev=0)\"..HEAD\n";
const FIX_ISSUE_TEMPLATE: &str = "---\nname: fix-issue\ndescription: Fix a reported bug, with a test that shows it is fixed\n---\n\n# Fix an issue\n\n1. Reproduce the problem and write a test that fails because of it.\n2. Make the smallest change that makes the test pass.\n3. Run the whole test suite before you finish.\n";

/// The app's data folder as a user might have it: one theme copied in by
/// hand that works, one that is refused, and a template of their own.
pub(crate) fn app_files(repo_root: &Path) -> Arc<MemoryAppFiles> {
    let files = Arc::new(MemoryAppFiles::new());
    // Harbour is Workshop with its green accent turned blue, comments and all,
    // to show that a hand-written file is read as long as it only sets tokens.
    let workshop =
        std::fs::read_to_string(repo_root.join("apps").join("desktop").join("src").join("themes").join("workshop").join("theme.css")).unwrap_or_default();
    let harbour = workshop.replace("[data-theme=\"workshop\"]", "[data-theme=\"user:harbour\"]").replace(" 185)", " 245)").replace(" 185 /", " 245 /");
    files.put("themes/harbour/theme.json", r#"{ "name": "Harbour", "description": "Warm paper with a harbour-blue accent.", "modes": ["light", "dark"] }"#);
    files.put("themes/harbour/theme.css", &harbour);
    files.put("themes/neon/theme.json", r#"{ "name": "Neon", "description": "Glowing colours from a web font service.", "modes": ["dark"] }"#);
    files.put("themes/neon/theme.css", "@import url(\"https://fonts.example.com/neon.css\");\n\n[data-theme=\"user:neon\"] {\n  --brand: #ff00ff;\n}\n");
    files.put("templates/skill/fix-issue.md", FIX_ISSUE_TEMPLATE);
    files
}

const MARKETPLACE: &str = r#"{
  "name": "claude-plugins-official",
  "plugins": [
    { "name": "formatter", "description": "Formats files after Claude edits them", "version": "1.4.0", "category": "code quality", "source": "./plugins/formatter" },
    { "name": "release-helper", "description": "Drafts release notes from your commits", "version": "0.3.0", "source": "./plugins/release-helper", "dependencies": ["formatter"] },
    { "name": "cloud-deploy", "description": "Deploys a preview of your site", "source": { "source": "github", "repo": "example/cloud-deploy" } }
  ]
}"#;

fn wsl_env() -> EnvironmentInfo {
    EnvironmentInfo {
        id: EnvironmentId::wsl("Ubuntu"),
        kind: EnvKind::Wsl,
        label: "Ubuntu (WSL)".to_owned(),
        home: "/home/dev".to_owned(),
        config_dir: "/home/dev/.claude".to_owned(),
        wsl: Some(WslDistro { name: "Ubuntu".to_owned(), version: 2, is_default: true, state: WslState::Running }),
        ..linux_env()
    }
}

/// The sample computer's probe. Only its WSL distribution says what the PATH
/// of its shell is, so the pages can show a check that needs it.
struct SampleProbe(FixedProbe);

#[async_trait::async_trait]
impl EnvironmentProbe for SampleProbe {
    async fn list(&self) -> PortResult<Vec<EnvironmentInfo>> {
        self.0.list().await
    }

    async fn probe(&self, env: &EnvironmentInfo) -> PortResult<EnvironmentProbeResult> {
        let mut found = self.0.probe(env).await?;
        if env.kind == EnvKind::Wsl {
            found.search_path = Some("/usr/bin".to_owned());
        }
        Ok(found)
    }
}

/// Stands in for the desktop host: it names places and removes nothing.
struct SampleHost;

#[async_trait::async_trait]
impl cct_application::ports::AppHost for SampleHost {
    fn removal_list(&self) -> Result<Vec<String>, String> {
        Ok(vec!["/home/me/.local/share/io.github.r44gh4v.claudecodetoys".to_owned()])
    }
    async fn remove_app_data(&self) -> cct_application::ports::PortResult<()> {
        Ok(())
    }
    fn third_party_notices(&self) -> Option<String> {
        None
    }
}

pub async fn build(info: AppInfo, repo_root: &Path) -> AppApi {
    let host = linux_env();
    let wsl = wsl_env();
    let fs = Arc::new(MemoryFs::new());

    fs.put(&host, "/home/me/.claude/settings.json", USER_SETTINGS);
    fs.put(&host, "/home/me/.claude/CLAUDE.md", "# My rules\n\n- Prefer small commits.\n- Ask before adding dependencies.\n");
    fs.put(&host, "/home/me/.claude/skills/review-pr/SKILL.md", SKILL);
    fs.put(&host, "/home/me/.claude/skills/release-notes/SKILL.md", RELEASE_NOTES);
    fs.put(&host, "/home/me/.claude/skills/release-notes/template.md", RELEASE_NOTES_TEMPLATE);
    fs.put(&host, "/home/me/.claude/skills/release-notes/scripts/collect.sh", RELEASE_NOTES_SCRIPT);
    fs.put(&host, "/home/me/.claude/agents/test-writer.md", AGENT);
    fs.put(&host, "/home/me/.claude/commands/standup.md", "---\ndescription: Summarise yesterday's commits\n---\n\nSummarise my commits since yesterday.\n");
    fs.put(
        &host,
        "/home/me/.claude/output-styles/terse.md",
        "---\nname: Terse\ndescription: Short answers, no preamble\n---\n\nAnswer in as few words as possible.\n",
    );
    fs.put(
        &host,
        "/home/me/.claude.json",
        r#"{"installMethod":"native","autoConnectIde":true,"projects":{"/work/app":{},"/work/website":{},"/work/old-prototype":{}},"mcpServers":{"notion":{"type":"http","url":"https://mcp.notion.com/mcp"},"issues":{"command":"npx","args":["-y","issues-mcp"],"env":{"API_KEY":"made-up-key"}},"search":{"type":"http","url":"https://search.example.com/mcp"}}}"#,
    );
    fs.put(&host, "/work/app/.claude/settings.json", PROJECT_SETTINGS);
    fs.put(&host, "/work/app/.claude/settings.local.json", "{\n  \"permissions\": { \"allow\": [\"Bash(docker compose *)\"] }\n}\n");
    fs.put(&host, "/work/app/.claude/rules/testing.md", "---\npaths: [\"**/*.test.ts\"]\n---\n\nUse Vitest. No snapshots.\n");
    fs.put(&host, "/work/app/.mcp.json", MCP_JSON);
    fs.put(&host, "/work/app/CLAUDE.md", "# App\n\nRun `pnpm test` before committing.\n\n@docs/architecture.md\n");
    fs.put(&host, "/work/website/package.json", "{}");
    // Written by hand, with a comment Claude Code would not accept: an earlier
    // version like this can still be put back from History.
    fs.put(&host, "/work/website/.claude/settings.json", "{\n  // Keep transcripts longer.\n  \"cleanupPeriodDays\": 60\n}\n");
    // Set to read-only on disk, so the pages can say why they offer no changes.
    let locked = "/work/website/.claude/settings.local.json";
    fs.put(&host, locked, "{}\n");
    fs.set_mode(&host, locked, 0o400);
    fs.put(&host, "/etc/claude-code/managed-settings.json", "{\n  \"cleanupPeriodDays\": 14\n}\n");

    fs.put(&wsl, "/home/dev/.claude/settings.json", "{\n  \"model\": \"haiku\",\n  \"sandbox\": { \"enabled\": true }\n}\n");
    fs.put(&wsl, "/home/dev/.claude.json", r#"{"installMethod":"native","projects":{"/home/dev/api":{}}}"#);
    fs.put(&wsl, "/home/dev/api/CLAUDE.md", "# API\n");
    // Git is there; the two programs the sandbox needs are not.
    fs.put(&wsl, "/usr/bin/git", "");

    // A plugin, a marketplace and two weeks of usage, so every page has
    // something to show.
    let plugin_dir = "/home/me/.claude/plugins/cache/claude-plugins-official/formatter/1.4.0";
    fs.put(
        &host,
        "/home/me/.claude/plugins/installed_plugins.json",
        &format!(
            r#"{{"version":2,"plugins":{{"formatter@claude-plugins-official":[{{"scope":"user","installPath":"{plugin_dir}","version":"1.4.0","lastUpdated":"2026-11-10T09:00:00Z"}}]}}}}"#
        ),
    );
    fs.put(
        &host,
        "/home/me/.claude/plugins/known_marketplaces.json",
        r#"{"claude-plugins-official":{"source":{"source":"github","repo":"anthropics/claude-plugins-official"},"lastUpdated":"2026-11-15T08:00:00Z"}}"#,
    );
    fs.put(&host, &format!("{plugin_dir}/.claude-plugin/plugin.json"), r#"{"name":"formatter","description":"Formats files after Claude edits them"}"#);
    fs.put(&host, &format!("{plugin_dir}/skills/format/SKILL.md"), "---\ndescription: Format files\n---\n");
    fs.put(&host, &format!("{plugin_dir}/hooks/hooks.json"), "{}");
    let market = "/home/me/.claude/plugins/marketplaces/claude-plugins-official";
    fs.put(&host, &format!("{market}/.claude-plugin/marketplace.json"), MARKETPLACE);
    fs.put(&host, &format!("{market}/plugins/release-helper/skills/draft-notes/SKILL.md"), "---\ndescription: Draft release notes\n---\n");

    // Dated back from today, so the Usage page's periods always have something in them.
    let today: String = cct_infrastructure::system::SystemClock.now().chars().take(10).collect();
    let models = ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"];
    for session in 0..6u64 {
        // Words that no list of conversations may show.
        let mut lines = vec![r#"{"type":"user","message":{"role":"user","content":"Please keep these words private"}}"#.to_owned()];
        for turn in 0..40u64 {
            let date = days_before(&today, 14 - ((session * 2 + turn / 9) % 15) as u32);
            let model = models[((session + turn) % 3) as usize];
            let cwd = if session % 3 == 0 { "/work/website" } else { "/work/app" };
            lines.push(format!(
                r#"{{"type":"assistant","sessionId":"sample-{session}","timestamp":"{date}T1{}:00:00.000Z","cwd":"{cwd}","message":{{"id":"msg_{session}_{turn}","model":"{model}","usage":{{"input_tokens":{},"output_tokens":{},"cache_read_input_tokens":{},"cache_creation_input_tokens":{}}}}}}}"#,
                turn % 8,
                40 + (turn * 37 + session * 11) % 400,
                300 + (turn * 91) % 2500,
                18_000 + (turn * 733) % 40_000,
                (turn * 257) % 3_000,
            ));
        }
        lines.push(format!(r#"{{"type":"cost-state","sessionId":"sample-{session}","totalCostUSD":{}}}"#, 0.4 + session as f64 * 0.37));
        fs.put(&host, &format!("/home/me/.claude/projects/-work-app/sample-{session}.jsonl"), &lines.join("\n"));
    }

    let runner = Arc::new(ScriptedRunner::new());
    runner.respond(CLAUDE, &["--version"], "2.1.322 (Claude Code)\n");
    runner.serve_help_from(repo_root.join("tests").join("fixtures").join("cli-help").join("2.1.322"));
    // The connection check, in the shape Claude Code prints it: one outcome of each kind.
    runner.respond(CLAUDE, &["mcp", "list"], MCP_LIST);
    // Both run only when the user asks for them.
    runner.respond(CLAUDE, &["auth", "status"], r#"{"loggedIn":true,"authMethod":"claude.ai","email":"sample@example.com"}"#);
    runner.respond(CLAUDE, &["update"], "Claude Code is up to date.\n");
    runner.respond(CLAUDE, &["mcp", "logout", "notion"], "Signed out of the sample server.\n");
    // One that is added at once, to try what the page does after a command that worked.
    runner.respond(CLAUDE, &["plugin", "marketplace", "add", "example/tools"], "Added the sample marketplace.\n");
    // A source that never answers, to try cancelling a command.
    runner.hang_after(CLAUDE, &["plugin", "marketplace", "add", "example/never-answers"], "Fetching the marketplace\n");
    // Installing and removing one catalogue plugin changes Claude Code's
    // record of what is installed, as the real command does.
    let records = "/home/me/.claude/plugins/installed_plugins.json";
    let without = fs.text(&host, records).unwrap_or_default();
    let with = without.replacen(
        r#""plugins":{"#,
        r#""plugins":{"release-helper@claude-plugins-official":[{"scope":"project","projectPath":"/work/app","installPath":"/home/me/.claude/plugins/marketplaces/claude-plugins-official/plugins/release-helper"}],"#,
        1,
    );
    for (action, content, said) in [("install", with, "Installed release-helper\n"), ("uninstall", without, "Uninstalled release-helper\n")] {
        let (fs, host) = (fs.clone(), host.clone());
        runner.respond_and(CLAUDE, &["plugin", action, "release-helper@claude-plugins-official", "-s", "project"], said, move || {
            fs.put(&host, records, &content);
        });
    }

    let api = assemble(info, fs, runner, SampleProbe(FixedProbe::new(vec![host, wsl], &[CLAUDE])), app_files(repo_root), repo_root);
    let _ = api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: "/work/app".to_owned(), name: Some("App".to_owned()) }).await;
    api
}

/// The backend around sample files and scripted programs.
pub(crate) fn assemble(
    info: AppInfo,
    fs: Arc<MemoryFs>,
    runner: Arc<ScriptedRunner>,
    probe: impl EnvironmentProbe + 'static,
    files: Arc<MemoryAppFiles>,
    repo_root: &Path,
) -> AppApi {
    let api = AppApi::new(
        info,
        Ports {
            fs,
            runner,
            probe: Arc::new(probe),
            // Real time, so "5 minutes ago" reads correctly in the UI.
            clock: Arc::new(cct_infrastructure::system::SystemClock),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(cct_application::testing::RecordingWindow::default()),
            app_files: files,
            store: Arc::new(FakeStore::default()),
            fetcher: Arc::new(FakeFetcher::sample(&repo_root.to_string_lossy())),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    let api = api.with_host(Arc::new(SampleHost));
    api.reference.accept_short_pages();
    api
}
