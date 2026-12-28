//! Times the backend against a large, made-up Claude Code setup.
//!
//! ```text
//! cargo run --release -p cct-devbridge --example perf -- [transcript-megabytes]
//! ```
//!
//! Everything is written beside the built example, in a folder that is removed
//! again. Nothing of the real setup is read: the one environment the backend
//! sees has its home in that folder, and no `claude` is run. See
//! `docs/testing/performance.md`.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use cct_application::AppApi;
use cct_application::ports::{Clock, HistoryRecord};
use cct_application::testing::{FixedProbe, linux_env};
use cct_contracts::dto::{AppInfo, EnvironmentId, FileRef, HistoryEntry, HistoryKind, InstallChannel, InstallInfo, Project};
use cct_contracts::{CONTRACT_VERSION, Request, dispatch};
use cct_domain::usage::days_before;
use serde_json::{Value, json};

const HISTORY: usize = 10_000;
const PROJECTS: usize = 200;
const SKILLS: usize = 150;
const COMMANDS: usize = 150;
const SERVERS: usize = 60;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
    std::fs::write(path, text).expect("write");
}

/// Prose of about `bytes` bytes.
fn filler(bytes: usize) -> String {
    "the quick brown fox reads a file and writes it back ".repeat(bytes / 52 + 1)
}

/// One transcript of about `bytes` bytes: a tool result, then the reply that
/// carries the token counts, as Claude Code writes them in turn. The sessions
/// are spread over the 12 months before `today`.
fn transcript(path: &Path, session: usize, bytes: usize, cwd: &str, today: &str) {
    let output = filler(2_000);
    let reply = filler(700);
    let mut text = String::with_capacity(bytes + 4096);
    let mut turn = 0;
    while text.len() < bytes {
        let ago = 1 + (session % 12) * 30 + (session + turn / 50) % 28;
        let at = format!("{}T10:00:00Z", days_before(today, ago as u32));
        let _ =
            writeln!(text, r#"{{"type":"user","sessionId":"s{session}","cwd":"{cwd}","timestamp":"{at}","message":{{"role":"user","content":"{output}"}}}}"#);
        let _ = writeln!(
            text,
            r#"{{"type":"assistant","sessionId":"s{session}","cwd":"{cwd}","timestamp":"{at}","message":{{"id":"m{session}-{turn}","model":"model-a","content":[{{"type":"text","text":"{reply}"}}],"usage":{{"input_tokens":10,"output_tokens":20,"cache_read_input_tokens":30,"cache_creation_input_tokens":40}}}}}}"#
        );
        turn += 1;
    }
    write(path, &text);
}

fn generate(home: &Path, megabytes: usize, today: &str) {
    let config = home.join(".claude");
    let project = |n: usize| home.join("work").join(format!("project-{n}"));

    // 2,000 transcripts per 2 GB, one in a hundred of them 50 times the usual.
    let files = megabytes.max(100);
    let usual = megabytes * 1_000_000 / (files + files / 100 * 49);
    for n in 0..files {
        let size = if n % 100 == 0 { usual * 50 } else { usual };
        let cwd = project(n % PROJECTS).to_string_lossy().replace('\\', "/");
        transcript(&config.join("projects").join(format!("slug-{}", n % PROJECTS)).join(format!("s{n}.jsonl")), n, size, &cwd, today);
    }

    for n in 0..PROJECTS {
        write(&project(n).join("CLAUDE.md"), "# Project\n");
        write(&project(n).join(".claude").join("settings.json"), "{}\n");
    }
    for n in 0..SKILLS {
        write(
            &config.join("skills").join(format!("skill-{n}")).join("SKILL.md"),
            &format!("---\nname: skill-{n}\ndescription: Skill number {n}\n---\n{}\n", filler(4_000)),
        );
    }
    for n in 0..COMMANDS {
        write(&config.join("commands").join(format!("command-{n}.md")), &format!("---\ndescription: Command number {n}\n---\n{}\n", filler(2_000)));
    }
    write(&config.join("CLAUDE.md"), &format!("# Mine\n{}\n", (filler(100) + "\n").repeat(20_000)));

    let variables: serde_json::Map<String, Value> = (0..400).map(|n| (format!("VARIABLE_{n}"), json!(format!("value {n}")))).collect();
    write(&config.join("settings.json"), &serde_json::to_string_pretty(&json!({ "env": variables })).expect("json"));

    let servers: serde_json::Map<String, Value> =
        (0..SERVERS).map(|n| (format!("server-{n}"), json!({ "command": "npx", "args": ["-y", "pkg"], "env": { "KEY": "v" } }))).collect();
    let history: Vec<Value> = (0..40).map(|_| json!({ "display": filler(500) })).collect();
    let projects: serde_json::Map<String, Value> =
        (0..PROJECTS).map(|n| (project(n).to_string_lossy().into_owned(), json!({ "history": history, "allowedTools": [] }))).collect();
    write(&home.join(".claude.json"), &json!({ "mcpServers": servers, "projects": projects }).to_string());
}

/// Peak resident memory in megabytes since the last call. Linux only.
fn peak_megabytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let peak = status.lines().find_map(|line| line.strip_prefix("VmHWM:"))?.split_whitespace().next()?.parse::<u64>().ok()? / 1024;
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    Some(peak)
}

async fn call(api: &AppApi, cmd: &str, args: Value) -> Value {
    let request: Request = serde_json::from_value(json!({ "cmd": cmd, "args": args })).expect(cmd);
    dispatch(api, request).await.unwrap_or_else(|error| panic!("{cmd}: {}", error.message))
}

/// The first and the best of three further runs, the answer's size and the peak memory.
async fn measure(api: &AppApi, label: &str, cmd: &str, args: Value) {
    peak_megabytes();
    let started = Instant::now();
    let answer = call(api, cmd, args.clone()).await;
    let first = started.elapsed();
    let mut again = first;
    for _ in 0..3 {
        let started = Instant::now();
        call(api, cmd, args.clone()).await;
        again = again.min(started.elapsed());
    }
    let size = answer.to_string().len() / 1024;
    let peak = peak_megabytes().map_or_else(|| "-".to_owned(), |mb| mb.to_string());
    println!("| {label} | {} | {} | {size} | {peak} |", first.as_millis(), again.as_millis());
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let megabytes: usize = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(200);
    let root = std::env::current_exe()?.with_file_name("perf-data");
    let _ = std::fs::remove_dir_all(&root);
    let home = root.join("home");
    let data = root.join("data");
    let (mut ports, _) = cct_infrastructure::build_ports(&data).await?;
    let today: String = ports.clock.now().chars().take(10).collect();
    let started = Instant::now();
    generate(&home, megabytes, &today);
    println!("Made {megabytes} MB of transcripts and the rest in {} s\n", started.elapsed().as_secs());

    let mut env = linux_env();
    env.home = home.to_string_lossy().into_owned();
    env.config_dir = home.join(".claude").to_string_lossy().into_owned();
    ports.probe = Arc::new(FixedProbe::new(vec![env], &[]));

    let id = EnvironmentId::host();
    for n in 0..PROJECTS {
        let path = home.join("work").join(format!("project-{n}")).to_string_lossy().into_owned();
        let project = Project {
            id: format!("p{n}"),
            environment: id.clone(),
            path,
            name: format!("project-{n}"),
            favorite: false,
            last_opened_at: None,
            exists: true,
            has_claude_dir: true,
            has_claude_md: true,
            has_mcp_json: false,
        };
        ports.projects.upsert(&project).await?;
    }
    let version = serde_json::to_string_pretty(&json!({ "env": { "A": filler(3_000) } }))?;
    for n in 0..HISTORY {
        let entry = HistoryEntry {
            id: format!("h{n:06}"),
            // The oldest first, the newest dated yesterday.
            at: format!("{}T10:00:00Z", days_before(&today, (364 - n * 364 / HISTORY) as u32)),
            file: FileRef { environment: id.clone(), path: format!("{}/.claude/settings.json", home.display()) },
            kind: HistoryKind::Modified,
            feature: "settings".to_owned(),
            summary: format!("Changed setting number {n}"),
            lines_added: 1,
            lines_removed: 1,
            batch: (n % 20 < 2).then(|| format!("b{}", n / 20)),
        };
        ports.history.insert(&HistoryRecord { entry, before: Some(version.clone()), after: Some(version.clone()), mode: None }).await?;
    }

    let info = AppInfo {
        name: "ClaudeCodeToys".to_owned(),
        version: "perf".to_owned(),
        contract_version: CONTRACT_VERSION.to_owned(),
        os: cct_contracts::dto::OsFamily::Linux,
        data_dir: data.to_string_lossy().into_owned(),
        log_dir: data.to_string_lossy().into_owned(),
        debug_build: false,
        install: InstallInfo::from_channel(InstallChannel::Dev),
    };
    let started = Instant::now();
    let api = AppApi::new(info, ports);
    api.start_up().await;
    println!("Starting the backend: {} ms\n", started.elapsed().as_millis());

    let env = json!({ "environment": "host" });
    let scoped = json!({ "environment": "host", "projectRoot": null });
    let history = |limit: u32, search: Option<&str>| json!({ "environment": "host", "path": null, "search": search, "limit": limit });
    let docs = |kinds: &[&str]| json!({ "environment": "host", "projectRoot": null, "kinds": kinds });
    println!("| Command | First ms | Again ms | Answer KB | Peak MB |\n|---|---:|---:|---:|---:|");
    // The Overview, in the order a fresh window asks.
    measure(&api, "environment_status", "environment_status", json!({ "environment": "host", "refresh": false })).await;
    measure(&api, "projects_list (200)", "projects_list", env.clone()).await;
    measure(&api, "settings_overview", "settings_overview", scoped.clone()).await;
    measure(&api, "registry_get, all", "registry_get", json!({ "environment": "host", "kinds": [] })).await;
    measure(&api, "diagnostics_run", "diagnostics_run", scoped.clone()).await;
    measure(&api, "mcp_list (60)", "mcp_list", scoped.clone()).await;
    measure(&api, "docs_list skills and agents", "docs_list", docs(&["skill", "agent"])).await;
    measure(&api, "history_list, 6", "history_list", history(6, None)).await;
    // The long lists.
    measure(&api, "history_list, 300", "history_list", history(300, None)).await;
    measure(&api, "history_list, all 10,000", "history_list", history(10_000, None)).await;
    measure(&api, "history_list, search", "history_list", history(300, Some("number 99"))).await;
    measure(&api, "docs_list skills and commands (300)", "docs_list", docs(&["skill", "command"])).await;
    measure(&api, "docs_search", "docs_search", json!({ "query": docs(&["skill", "command"]), "text": "number 14" })).await;
    measure(&api, "docs_list instructions (2 MB)", "docs_list", docs(&["memory"])).await;
    measure(&api, "config_read CLAUDE.md (2 MB)", "config_read", json!({ "environment": "host", "path": format!("{}/.claude/CLAUDE.md", home.display()) }))
        .await;
    measure(&api, "projects_discover (200)", "projects_discover", json!({ "environment": "host", "refresh": false })).await;
    measure(&api, "conversations_list, 50", "conversations_list", json!({ "environment": "host", "shell": "posix", "limit": 50 })).await;
    measure(&api, "conversations_list, 2,000", "conversations_list", json!({ "environment": "host", "shell": "posix", "limit": 2000 })).await;
    measure(&api, "usage_summary, 365 days", "usage_summary", json!({ "environment": "host", "days": 365 })).await;

    api.shut_down().await;
    std::fs::remove_dir_all(&root)?;
    Ok(())
}
