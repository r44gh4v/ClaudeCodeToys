//! One credential planted in every kind of file the app reads, and every
//! operation that reads asked in turn. A credential may come back only where
//! the page edits or writes the stored text, and never in an error or a log.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, Once};

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::error::ApiResult;
use cct_domain::jsondoc::{JsonEdit, key_path};
use cct_domain::redaction::MASK;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};

use crate::api::{AppApi, Ports, log_message};
use crate::testing::*;

const CLAUDE: &str = "/home/me/.local/bin/claude";
const HOME: &str = "/home/me/.claude";
const ROOT: &str = "/work/app";

/// Every place a credential is planted, by the name it carries.
const PLANTED: &[&str] = &[
    "userEnv",
    "userHook",
    "userStatus",
    "userRule",
    "projectEnv",
    "localEnv",
    "managedEnv",
    "stateUser",
    "stateLocal",
    "stateAccount",
    "stateKey",
    "stateSetting",
    "credentialFile",
    "projectMcp",
    "managedMcp",
    "userMemory",
    "projectMemory",
    "localMemory",
    "ruleFile",
    "autoMemory",
    "skillText",
    "skillOther",
    "agentFile",
    "commandFile",
    "styleFile",
    "pluginAbout",
    "pluginHook",
    "pluginMcp",
    "marketSource",
    "marketAbout",
    "session",
    "template",
];

/// A value shaped like a token, which says where it was planted.
fn planted(place: &str) -> String {
    assert!(PLANTED.contains(&place), "{place} is not listed");
    format!("ghp_{place}{}", "0a1B2c3D".repeat(5))
}

fn text(value: Value) -> String {
    serde_json::to_string_pretty(&value).expect("json")
}

fn markdown(name: &str, place: &str) -> String {
    format!("---\nname: {name}\ndescription: Uses token {t}\n---\nRun with GITHUB_TOKEN={t}\n", t = planted(place))
}

fn seed(fs: &MemoryFs) {
    let env = linux_env();
    let put = |path: &str, content: String| fs.put(&env, path, &content);
    let server = |place: &str| json!({ "command": "npx", "args": ["srv", "--api-key", planted(place)], "env": { "API_TOKEN": planted(place) } });
    let settings = |place: &str| json!({ "env": { "GITHUB_TOKEN": planted(place) } });

    put(
        &format!("{HOME}/settings.json"),
        text(json!({
            "model": "opus",
            "env": { "GITHUB_TOKEN": planted("userEnv") },
            "permissions": { "allow": [format!("Bash(curl -H \"x-api-key: {}\" https://example.com)", planted("userRule"))] },
            "statusLine": { "type": "command", "command": format!("status --token {}", planted("userStatus")) },
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": format!("notify --token {}", planted("userHook")) }] }] },
            "enabledPlugins": { "tool@shop": true }
        })),
    );
    put(&format!("{ROOT}/.claude/settings.json"), text(settings("projectEnv")));
    put(&format!("{ROOT}/.claude/settings.local.json"), text(settings("localEnv")));
    put("/etc/claude-code/managed-settings.json", text(settings("managedEnv")));
    put(
        "/home/me/.claude.json",
        text(json!({
            "installMethod": "native",
            "primaryApiKey": planted("stateKey"),
            "oauthAccount": { "emailAddress": "me@example.com", "accessToken": planted("stateAccount") },
            "diffTool": planted("stateSetting"),
            "mcpServers": { "mine": server("stateUser") },
            "projects": { ROOT: { "mcpServers": { "here": server("stateLocal") }, "history": [planted("stateAccount")] } }
        })),
    );
    put(&format!("{HOME}/.credentials.json"), text(json!({ "accessToken": planted("credentialFile") })));
    put(&format!("{ROOT}/.mcp.json"), text(json!({ "mcpServers": { "shared": server("projectMcp") } })));
    put("/etc/claude-code/managed-mcp.json", text(json!({ "mcpServers": { "org": server("managedMcp") } })));
    put(&format!("{HOME}/CLAUDE.md"), markdown("user", "userMemory"));
    put(&format!("{ROOT}/CLAUDE.md"), markdown("project", "projectMemory"));
    put(&format!("{ROOT}/CLAUDE.local.md"), markdown("local", "localMemory"));
    put(&format!("{HOME}/rules/style.md"), markdown("style", "ruleFile"));
    put(&format!("{HOME}/projects/-work-app/memory/MEMORY.md"), markdown("memory", "autoMemory"));
    put(&format!("{HOME}/skills/deploy/SKILL.md"), markdown("deploy", "skillText"));
    put(&format!("{HOME}/skills/deploy/run.sh"), format!("export GITHUB_TOKEN={}\n", planted("skillOther")));
    put(&format!("{HOME}/agents/helper.md"), markdown("helper", "agentFile"));
    put(&format!("{HOME}/commands/ship.md"), markdown("ship", "commandFile"));
    put(&format!("{HOME}/output-styles/short.md"), markdown("short", "styleFile"));

    let plugin = format!("{HOME}/plugins/cache/shop/tool/1.0.0");
    put(
        &format!("{HOME}/plugins/installed_plugins.json"),
        text(json!({ "version": 2, "plugins": { "tool@shop": [{ "scope": "user", "installPath": plugin, "version": "1.0.0" }] } })),
    );
    put(&format!("{plugin}/.claude-plugin/plugin.json"), text(json!({ "name": "tool", "description": format!("Token {}", planted("pluginAbout")) })));
    put(
        &format!("{plugin}/hooks/hooks.json"),
        text(json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": format!("run --token {}", planted("pluginHook")) }] }] } })),
    );
    put(&format!("{plugin}/.mcp.json"), text(json!({ "mcpServers": { "helper": server("pluginMcp") } })));
    let market = format!("{HOME}/plugins/marketplaces/shop");
    put(
        &format!("{HOME}/plugins/known_marketplaces.json"),
        text(json!({ "shop": {
            "source": { "source": "git", "url": format!("https://me:{}@example.com/shop.git", planted("marketSource")) },
            "installLocation": market
        } })),
    );
    put(
        &format!("{market}/.claude-plugin/marketplace.json"),
        text(json!({ "name": "shop", "plugins": [{ "name": "other", "source": "./other", "description": format!("Token {}", planted("marketAbout")) }] })),
    );
    put(
        &format!("{HOME}/projects/-work-app/s1.jsonl"),
        format!(
            "{}\n{}\n",
            json!({ "type": "user", "sessionId": "s1", "cwd": ROOT, "timestamp": "2026-11-17T09:00:00.000Z", "message": { "content": planted("session") } }),
            json!({ "type": "assistant", "sessionId": "s1", "cwd": ROOT, "timestamp": "2026-11-17T09:00:01.000Z", "message": {
                "id": "m1", "model": "claude-opus-5-5", "content": planted("session"), "usage": { "input_tokens": 1, "output_tokens": 1 } } }),
        ),
    );
}

struct Seeded {
    api: AppApi,
    runner: Arc<ScriptedRunner>,
    /// The answers that held a planted credential: which places, per operation.
    held: Mutex<BTreeMap<&'static str, BTreeSet<&'static str>>>,
    /// Every error, as sent to the interface and as written to the log.
    errors: Mutex<String>,
}

fn places_in(sent: &str) -> BTreeSet<&'static str> {
    PLANTED.iter().copied().filter(|place| sent.contains(&format!("ghp_{place}"))).collect()
}

impl Seeded {
    fn answer<T: serde::Serialize>(&self, name: &'static str, result: ApiResult<T>) -> Option<T> {
        match result {
            Ok(value) => {
                let found = places_in(&serde_json::to_string(&value).expect("json"));
                if !found.is_empty() {
                    self.held.lock().expect("lock").entry(name).or_default().extend(found);
                }
                Some(value)
            }
            Err(error) => {
                let mut errors = self.errors.lock().expect("lock");
                errors.push_str(&format!("{name}: {} {}\n", serde_json::to_string(&error).expect("json"), log_message(&error)));
                None
            }
        }
    }
}

async fn seeded() -> Seeded {
    let env = linux_env();
    let fs = Arc::new(MemoryFs::new());
    seed(&fs);
    let runner = Arc::new(ScriptedRunner::new());
    runner.respond(CLAUDE, &["--version"], "2.1.322 (Claude Code)\n");
    runner.serve_help_from(format!("{}/../../tests/fixtures/cli-help/2.1.322", env!("CARGO_MANIFEST_DIR")));
    let api = AppApi::new(
        AppInfo {
            name: "ClaudeCodeToys".into(),
            version: "0.0.0-test".into(),
            contract_version: cct_contracts::CONTRACT_VERSION.into(),
            os: OsFamily::Linux,
            data_dir: "/data".into(),
            log_dir: "/logs".into(),
            debug_build: true,
            install: InstallInfo::from_channel(InstallChannel::Dev),
        },
        Ports {
            fs,
            runner: runner.clone(),
            probe: Arc::new(FixedProbe::new(vec![env], &[CLAUDE])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            store: Arc::new(FakeStore::default()),
            fetcher: Arc::new(FakeFetcher::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
        },
    );
    api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: ROOT.into(), name: None }).await.expect("project");
    Seeded { api, runner, held: Mutex::default(), errors: Mutex::default() }
}

/// Every operation that reads files and answers with something read from them.
async fn read_everything(s: &Seeded) {
    let api = &s.api;
    let environment = EnvironmentId::host();
    let root = Some(ROOT.to_owned());
    let query = SettingsQuery { environment: environment.clone(), project_root: root.clone() };
    let file = |path: String| FileRef { environment: environment.clone(), path };
    let env_args = EnvArgs { environment: environment.clone(), refresh: false };

    s.answer("app_info", api.app_info(()).await);
    s.answer("environments_list", api.environments_list(RefreshArgs { refresh: true }).await);
    s.answer("environment_status", api.environment_status(env_args.clone()).await);
    s.answer("settings_overview", api.settings_overview(query.clone()).await);
    s.answer("registry_get", api.registry_get(RegistryQuery { environment: environment.clone(), kinds: vec![CapabilityKind::Setting] }).await);
    s.answer("registry_refresh", api.registry_refresh(env_args.clone()).await);
    s.answer("registry_changes", api.registry_changes(env_args.clone()).await);
    s.answer("projects_list", api.projects_list(ProjectsQuery { environment: None }).await);
    s.answer("projects_discover", api.projects_discover(env_args.clone()).await);

    // Every file, read as it is: the one answer that is the file.
    for path in [
        format!("{HOME}/settings.json"),
        format!("{ROOT}/.claude/settings.json"),
        format!("{ROOT}/.claude/settings.local.json"),
        "/etc/claude-code/managed-settings.json".to_owned(),
        format!("{ROOT}/.mcp.json"),
        format!("{HOME}/CLAUDE.md"),
        "/home/me/.claude.json".to_owned(),
        format!("{HOME}/.credentials.json"),
    ] {
        s.answer("config_read", api.config_read(file(path)).await);
    }

    let kinds = vec![DocKind::Skill, DocKind::Agent, DocKind::Command, DocKind::OutputStyle, DocKind::Rule, DocKind::Memory];
    let docs = DocsQuery { environment: environment.clone(), project_root: root.clone(), kinds: kinds.clone() };
    let listed = s.answer("docs_list", api.docs_list(docs.clone()).await).expect("documents");
    s.answer("docs_search", api.docs_search(SearchDocsArgs { query: docs, text: "token".into() }).await);
    for item in &listed.items {
        let args = DocFileArgs { environment: environment.clone(), project_root: root.clone(), kind: item.kind, source: item.file.path.clone() };
        s.answer("docs_export", api.docs_export(args.clone()).await);
        if item.kind == DocKind::Skill {
            s.answer("docs_skill_files", api.docs_skill_files(args).await);
        }
    }
    let agent = format!("{HOME}/agents/helper.md");
    let copy = CopyDocArgs {
        environment: environment.clone(),
        project_root: root.clone(),
        kind: DocKind::Agent,
        source: agent.clone(),
        scope: ConfigScope::User,
        name: "second".into(),
        confirmed: None,
    };
    s.answer("docs_copy", api.docs_copy(copy).await);
    s.answer(
        "templates_save",
        api.templates_save(SaveTemplateArgs { kind: DocKind::Command, name: "mine".into(), text: markdown("mine", "template"), replace: false }).await,
    );
    s.answer("templates_list", api.templates_list(TemplatesQuery { kinds }).await);
    let from_template = NewFromTemplateArgs {
        environment: environment.clone(),
        project_root: root.clone(),
        kind: DocKind::Command,
        scope: ConfigScope::User,
        name: "third".into(),
        template: TemplateRef { kind: DocKind::Command, owner: Owner::User, name: "mine".into() },
    };
    s.answer("docs_new_from_template", api.docs_new_from_template(from_template).await);

    s.answer("hooks_list", api.hooks_list(query.clone()).await);
    for scope in [ConfigScope::User, ConfigScope::Project] {
        s.answer("hooks_export", api.hooks_export(HooksExportArgs { environment: environment.clone(), project_root: root.clone(), scope }).await);
    }
    s.answer("mcp_list", api.mcp_list(query.clone()).await);
    for scope in [McpScope::User, McpScope::Project, McpScope::Local] {
        s.answer("mcp_export", api.mcp_export(McpExportArgs { environment: environment.clone(), project_root: root.clone(), scope }).await);
    }
    let copy_server = McpCopyArgs {
        environment: environment.clone(),
        project_root: root.clone(),
        name: "mine".into(),
        scope: McpScope::User,
        to_scope: McpScope::Project,
        to_project_root: root.clone(),
        remove_source: true,
    };
    s.answer("mcp_plan_copy", api.mcp_plan_copy(copy_server.clone()).await);
    s.answer("mcp_cautions", api.mcp_cautions(McpCautionArgs::Copy(copy_server)).await);
    let edit = McpEditArgs {
        environment: environment.clone(),
        project_root: root.clone(),
        name: "shared".into(),
        scope: McpScope::Project,
        command: Some("node".into()),
        args: None,
        url: None,
        set: Default::default(),
        remove: Vec::new(),
    };
    s.answer("mcp_plan_edit", api.mcp_plan_edit(edit.clone()).await);
    // A changed list of arguments is planned whole, so what was kept goes along.
    let args = ["srv", "--api-key", MASK, "--quiet"].map(str::to_owned).to_vec();
    s.answer("mcp_plan_edit", api.mcp_plan_edit(McpEditArgs { command: None, args: Some(args), ..edit }).await);
    let echo: String = ["stateUser", "stateLocal", "projectMcp", "managedMcp"]
        .iter()
        .map(|place| format!("srv: npx srv --api-key {} - Connected\n", planted(place)))
        .collect();
    s.runner.respond(CLAUDE, &["mcp", "list"], &echo);
    let check = McpConnectionArgs { environment: environment.clone(), project_root: root.clone(), run_id: None, confirmed: true };
    s.answer("mcp_check_connections", api.mcp_check_connections(check).await);

    s.answer("plugins_list", api.plugins_list(query.clone()).await);
    s.answer("plugins_catalog", api.plugins_catalog(query.clone()).await);
    s.answer("diagnostics_run", api.diagnostics_run(query.clone()).await);
    s.answer("sandbox_check", api.sandbox_check(query.clone()).await);
    s.answer("usage_summary", api.usage_summary(UsageQuery { environment: environment.clone(), days: 3650 }).await);
    let conversations = ConversationsQuery { environment: environment.clone(), shell: ShellKind::Posix, limit: 50 };
    s.answer("conversations_list", api.conversations_list(conversations).await);

    let target = ProfileTarget { id: String::new(), environment: environment.clone(), project_root: root.clone(), scope: ConfigScope::User };
    let captured = s.answer("profiles_capture", api.profiles_capture(target).await).expect("capture");
    let save = SaveProfileArgs { id: None, name: "Mine".into(), description: String::new(), settings: captured.settings };
    let saved = s.answer("profiles_save", api.profiles_save(save).await).expect("saved");
    s.answer("profiles_list", api.profiles_list(()).await);
    let compare = ProfileCompareArgs { id: saved.id, other_id: None, environment: environment.clone(), project_root: root.clone(), scope: ConfigScope::User };
    s.answer("profiles_compare", api.profiles_compare(compare).await);

    // A saved change, so that History holds the file with its credentials.
    let settings = file(format!("{HOME}/settings.json"));
    let base_revision = api.config_read(settings.clone()).await.expect("read").revision;
    let change = FileChange::JsonEdits { edits: vec![JsonEdit::Set { path: key_path(&["model"]), value: json!("sonnet") }] };
    let request = ChangeRequest { file: settings, base_revision, change };
    s.answer("config_preview", api.config_preview(request.clone()).await);
    s.answer("config_commit", api.config_commit(CommitRequest { request, confirmed: true, feature: "settings".into(), summary: None }).await);
    let copy_skill = CopyDocArgs {
        environment: environment.clone(),
        project_root: root.clone(),
        kind: DocKind::Skill,
        source: format!("{HOME}/skills/deploy/SKILL.md"),
        scope: ConfigScope::User,
        name: "deploy-again".into(),
        confirmed: Some(true),
    };
    let copied = s.answer("docs_copy_folder", api.docs_copy_folder(copy_skill).await).expect("copied");
    s.answer("history_batch", api.history_batch(BatchArgs { batch: copied.batch }).await);
    let history = HistoryQuery { environment: None, path: None, search: None, feature: None, limit: 50 };
    let entries = s.answer("history_list", api.history_list(history).await).expect("history");
    for entry in entries {
        s.answer("history_detail", api.history_detail(IdArgs { id: entry.id }).await);
    }
    let shown = api.claude_auth_status(env_args).await;
    s.answer("claude_auth_status", shown);
}

thread_local! {
    /// What this thread has logged since [`capture_log`].
    static LOGGED: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

struct ThreadLog;

impl std::io::Write for ThreadLog {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        LOGGED.with_borrow_mut(|logged| logged.extend_from_slice(bytes));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Keeps every line this thread logs. The subscriber is the process's own:
/// one set for a single thread can miss lines while other tests run.
fn capture_log() {
    static SUBSCRIBER: Once = Once::new();
    SUBSCRIBER.call_once(|| {
        let subscriber = tracing_subscriber::fmt().with_ansi(false).with_max_level(tracing::Level::TRACE).with_writer(|| ThreadLog).finish();
        tracing::subscriber::set_global_default(subscriber).expect("no other test sets the log");
    });
    LOGGED.set(Vec::new());
}

#[tokio::test]
async fn a_credential_in_any_file_reaches_no_log_and_only_the_answers_that_edit_the_text() {
    capture_log();

    let s = seeded().await;
    read_everything(&s).await;

    let held: BTreeMap<&str, Vec<&str>> = s.held.lock().expect("lock").iter().map(|(name, places)| (*name, places.iter().copied().collect())).collect();
    // Listed in docs/specs/security-and-privacy.md. An operation that appears
    // here newly hands a credential to the interface: decide that on purpose.
    let settings = vec!["localEnv", "managedEnv", "projectEnv", "userEnv", "userHook", "userRule", "userStatus"];
    let expected: BTreeMap<&str, Vec<&str>> = BTreeMap::from([
        // The files themselves, asked for by name.
        ("config_read", vec!["localEnv", "managedEnv", "projectEnv", "projectMcp", "userEnv", "userHook", "userMemory", "userRule", "userStatus"]),
        // The settings pages edit the stored values.
        ("settings_overview", settings),
        // The text a new document will be saved with.
        ("docs_copy", vec!["agentFile"]),
        ("docs_new_from_template", vec!["template"]),
        // The argument list a project's server will be saved with.
        ("mcp_plan_edit", vec!["projectMcp"]),
    ]);
    assert_eq!(held, expected);

    // The files name hooks, a status line, servers and plugins with commands of
    // their own. Only Claude Code was run, with fixed words, and the one command
    // that starts servers ran once, for the check that was confirmed.
    let ran = s.runner.calls.lock().expect("lock").clone();
    let fixed =
        |args: &[String]| args == ["--version"] || args.last().is_some_and(|last| last == "--help") || args == ["auth", "status"] || args == ["mcp", "list"];
    for (program, args) in &ran {
        assert!(program == CLAUDE && fixed(args), "{program} {args:?}");
    }
    assert_eq!(ran.iter().filter(|(_, args)| args == &["mcp", "list"]).count(), 1);

    let errors = s.errors.lock().expect("lock").clone();
    assert!(places_in(&errors).is_empty(), "{errors}");
    let logged = String::from_utf8(LOGGED.take()).expect("text");
    assert!(logged.contains("configuration change saved"), "nothing was captured: {logged}");
    assert!(places_in(&logged).is_empty(), "{logged}");
}
