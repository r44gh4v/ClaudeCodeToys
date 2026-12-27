//! Plugins: install levels, and the catalogue read from downloaded
//! marketplaces.

use cct_contracts::ApiHandler;
use cct_contracts::dto::{AddProjectArgs, ConfigScope, EnvironmentId, SettingsQuery};
use cct_contracts::error::ErrorCode;
use cct_contracts::stream::{ClaudeManageArgs, StreamEvent, StreamRequest};

use crate::feature_tests::{Harness, harness};

const PLUGINS: &str = "/home/me/.claude/plugins";

fn view(project: Option<&str>) -> SettingsQuery {
    SettingsQuery { environment: EnvironmentId::host(), project_root: project.map(str::to_owned) }
}

async fn add_project(h: &Harness, path: &str) {
    h.api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: path.to_owned(), name: None }).await.expect("project");
}

fn put(h: &Harness, path: &str, content: &str) {
    h.fs.put(&h.env, path, content);
}

#[tokio::test]
async fn every_install_record_is_listed_with_its_level_and_project() {
    let h = harness().await;
    put(&h, "/work/app/CLAUDE.md", "x");
    add_project(&h, "/work/app").await;
    put(
        &h,
        &format!("{PLUGINS}/installed_plugins.json"),
        r#"{"plugins":{
            "a@m":[{"scope":"user","installPath":"/p/a/1","version":"1"},
                   {"scope":"project","projectPath":"/work/app","installPath":"/p/a/2","version":"2"},
                   {"scope":"local","projectPath":"/work/other","installPath":"/p/a/3","version":"3","auto":true}],
            "b@m":[{"scope":"local","projectPath":"/work/other","installPath":"/p/b/1"}]}}"#,
    );
    put(&h, "/work/app/.claude/settings.json", r#"{"enabledPlugins":{"b@m":true}}"#);

    let overview = h.api.plugins_list(view(Some("/work/app"))).await.expect("plugins");
    let a = &overview.plugins[0];
    let installs: Vec<_> = a.installs.iter().map(|i| (i.scope, i.project_root.as_deref(), i.applies, i.automatic)).collect();
    assert_eq!(
        installs,
        [(ConfigScope::Project, Some("/work/app"), true, false), (ConfigScope::User, None, true, false), (ConfigScope::Local, None, false, true)]
    );
    assert_eq!(a.version.as_deref(), Some("2"), "the copy that counts in this project");
    assert_eq!(a.installs[2].project_path.as_deref(), Some("/work/other"));
    // Installed for another folder only, so it does nothing in this one.
    assert_eq!(overview.missing.len(), 1);
    assert_eq!((overview.missing[0].id.as_str(), overview.missing[0].scope), ("b@m", ConfigScope::Project));
}

#[tokio::test]
async fn the_catalogue_lists_downloaded_marketplaces_and_stays_inside_them() {
    let h = harness().await;
    let market = format!("{PLUGINS}/marketplaces/m");
    put(
        &h,
        &format!("{PLUGINS}/known_marketplaces.json"),
        &format!(r#"{{"m":{{"source":{{"source":"github","repo":"o/m"}},"installLocation":"{market}"}},"broken":{{}},"../x":{{}}}}"#),
    );
    put(
        &h,
        &format!("{market}/.claude-plugin/marketplace.json"),
        r#"{"name":"m","plugins":[
            {"name":"tools","source":"./plugins/tools","category":"testing"},
            {"name":"remote","source":{"source":"url","url":"https://example.com/x.git"},"description":"Elsewhere","dependencies":["tools"]},
            {"name":"sneaky","source":"./plugins/sneaky"},
            {"name":"-s"}]}"#,
    );
    let tools = format!("{market}/plugins/tools");
    put(&h, &format!("{tools}/.claude-plugin/plugin.json"), r#"{"name":"tools","description":"Tools","version":"2.0.0","dependencies":["base"]}"#);
    put(&h, &format!("{tools}/skills/one/SKILL.md"), "x");
    put(&h, &format!("{tools}/agents/helper.md"), "x");
    put(&h, &format!("{tools}/commands/go.md"), "x");
    put(&h, &format!("{tools}/hooks/hooks.json"), "{}");
    // A link out of the marketplace is not followed.
    put(&h, "/home/me/private/skills/secret/SKILL.md", "x");
    h.fs.link(&format!("{market}/plugins/sneaky"), "/home/me/private");

    let catalog = h.api.plugins_catalog(view(None)).await.expect("catalogue");
    let ids: Vec<&str> = catalog.plugins.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["remote@m", "sneaky@m", "tools@m"]);
    let tools = &catalog.plugins[2];
    assert!(tools.downloaded && tools.has_hooks && !tools.has_mcp_servers);
    assert_eq!((tools.description.as_deref(), tools.version.as_deref()), (Some("Tools"), Some("2.0.0")));
    assert_eq!((&tools.skills[..], &tools.agents[..], &tools.commands[..]), (&["one".to_owned()][..], &["helper".to_owned()][..], &["go".to_owned()][..]));
    assert_eq!(tools.dependencies, ["base"]);
    assert!(!catalog.plugins[0].downloaded && catalog.plugins[0].dependencies == ["tools"]);
    assert!(!catalog.plugins[1].downloaded && catalog.plugins[1].skills.is_empty());
    assert!(catalog.notes.iter().any(|note| note.contains("broken")), "{:?}", catalog.notes);
    assert!(catalog.notes.iter().any(|note| note.starts_with("1 entries of \"m\"")), "{:?}", catalog.notes);
}

#[tokio::test]
async fn a_plugin_command_needs_its_folder_and_never_the_organisations_level() {
    let h = harness().await;
    for (args, expected) in [
        (&["plugin", "install", "a@m", "-s", "project"][..], ErrorCode::InvalidInput),
        (&["plugin", "uninstall", "a@m", "--scope=local"], ErrorCode::InvalidInput),
        (&["plugin", "update", "a@m", "-s", "managed"], ErrorCode::SecurityBlocked),
        (&["plugins", "uninstall", "a@m", "-smanaged"], ErrorCode::SecurityBlocked),
    ] {
        let events = std::sync::Mutex::new(Vec::new());
        let request = ClaudeManageArgs { environment: EnvironmentId::host(), args: args.iter().map(|a| (*a).to_owned()).collect(), cwd: None, run_id: None };
        h.api.run_stream(StreamRequest::ClaudeManage(request), &|event| events.lock().expect("lock").push(event)).await;
        let events = events.into_inner().expect("lock");
        assert!(matches!(&events[..], [StreamEvent::Failed { error }] if error.code == expected), "{args:?}: {events:?}");
    }
}

#[tokio::test]
async fn a_project_reached_through_a_link_owns_the_copies_recorded_at_its_target() {
    let h = harness().await;
    put(&h, "/data/app/CLAUDE.md", "x");
    put(&h, "/home/me/code/app/CLAUDE.md", "x");
    h.fs.link("/home/me/code/app", "/data/app");
    add_project(&h, "/home/me/code/app").await;
    put(&h, &format!("{PLUGINS}/installed_plugins.json"), r#"{"plugins":{"a@m":[{"scope":"project","projectPath":"/data/app","installPath":"/p/a"}]}}"#);
    put(&h, "/home/me/code/app/.claude/settings.json", r#"{"enabledPlugins":{"a@m":true}}"#);

    let overview = h.api.plugins_list(view(Some("/home/me/code/app"))).await.expect("plugins");
    let copy = &overview.plugins[0].installs[0];
    assert!(copy.applies);
    assert_eq!(copy.project_root.as_deref(), Some("/home/me/code/app"), "the path the command is allowed to run in");
    assert!(overview.missing.is_empty(), "{:?}", overview.missing);
}

/// Puts one marketplace, with its list of plugins, where Claude Code keeps it.
fn marketplace(h: &Harness, listing: &str) -> String {
    let market = format!("{PLUGINS}/marketplaces/m");
    put(h, &format!("{PLUGINS}/known_marketplaces.json"), &format!(r#"{{"m":{{"installLocation":"{market}"}}}}"#));
    put(h, &format!("{market}/.claude-plugin/marketplace.json"), listing);
    market
}

#[tokio::test]
async fn the_catalogue_follows_the_component_paths_a_plugin_declares() {
    let h = harness().await;
    let market = marketplace(
        &h,
        r#"{"plugins":[
            {"name":"own","source":"./own","commands":["./extra/ship.md"],"agents":"./custom/absent.md"},
            {"name":"far","source":{"source":"github","repo":"o/r"},"commands":["./custom/deploy.md","./more/"],"skills":["./skills/draft"]}]}"#,
    );
    let own = format!("{market}/own");
    put(
        &h,
        &format!("{own}/.claude-plugin/plugin.json"),
        r#"{"commands":["./custom/deploy.md","./custom/more/"],"agents":["./custom/reviewer.md"],"skills":["./extra-skills/"]}"#,
    );
    for file in ["commands/ignored.md", "agents/ignored.md", "custom/deploy.md", "custom/more/undo.md", "custom/reviewer.md", "extra/ship.md"] {
        put(&h, &format!("{own}/{file}"), "x");
    }
    put(&h, &format!("{own}/skills/one/SKILL.md"), "x");
    put(&h, &format!("{own}/extra-skills/two/SKILL.md"), "x");

    let catalog = h.api.plugins_catalog(view(None)).await.expect("catalogue");
    let [far, own] = &catalog.plugins[..] else { panic!("{:?}", catalog.plugins) };
    assert_eq!(own.commands, ["deploy", "ship", "undo"]);
    assert_eq!(own.agents, ["reviewer"]);
    assert_eq!(own.skills, ["one", "two"]);
    assert_eq!((&far.commands[..], &far.skills[..]), (&["deploy".to_owned()][..], &["draft".to_owned()][..]));
}

#[tokio::test]
async fn text_from_a_downloaded_plugin_is_capped_and_cleaned() {
    let h = harness().await;
    let market = marketplace(&h, r#"{"plugins":[{"name":"a","source":"./a"}]}"#);
    let long = "x".repeat(100_000);
    put(&h, &format!("{market}/a/.claude-plugin/plugin.json"), &format!(r#"{{"description":"\u001b{long}","version":"1\n2"}}"#));

    let catalog = h.api.plugins_catalog(view(None)).await.expect("catalogue");
    let description = catalog.plugins[0].description.as_deref().expect("description");
    assert!(description.len() <= 600 && !description.chars().any(char::is_control), "{}", description.len());
    assert_eq!(catalog.plugins[0].version.as_deref(), Some("1 2"));
}

#[tokio::test]
async fn a_damaged_list_of_marketplaces_is_reported() {
    let h = harness().await;
    put(&h, &format!("{PLUGINS}/known_marketplaces.json"), r#"{"m":{"#);
    let catalog = h.api.plugins_catalog(view(None)).await.expect("catalogue");
    assert!(catalog.plugins.is_empty());
    assert!(catalog.notes.iter().any(|note| note.contains("list of marketplaces could not be read")), "{:?}", catalog.notes);
}
