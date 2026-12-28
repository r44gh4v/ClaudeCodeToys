//! Which of two files with one name Claude Code uses, as the lists say it and
//! as creating, copying and renaming warn about it.

use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use pretty_assertions::assert_eq;

use crate::testing::*;
use crate::tests_documents::{harness, query};

const USER: &str = "/home/me/.claude";
const PROJECT: &str = "/work/app/.claude";

fn text(name: &str) -> String {
    format!("---\nname: {name}\ndescription: Does it.\n---\nBody\n")
}

/// The listed files that are passed over, each with the file used instead.
fn passed_over(overview: &DocsOverview) -> Vec<(&str, &str)> {
    let mut found: Vec<_> = overview.items.iter().filter_map(|item| Some((item.file.path.as_str(), item.shadowed_by.as_ref()?.path.as_str()))).collect();
    found.sort_unstable();
    found
}

async fn listed(files: &[(&str, &str)], kinds: &[DocKind]) -> DocsOverview {
    let (api, _fs): (_, Arc<MemoryFs>) = harness(files).await;
    api.docs_list(query(kinds)).await.expect("list")
}

#[tokio::test]
async fn your_own_skill_is_used_before_a_projects_and_a_skill_before_a_command() {
    let mine = format!("{USER}/skills/deploy/SKILL.md");
    let theirs = format!("{PROJECT}/skills/deploy/SKILL.md");
    let command = format!("{USER}/commands/deploy.md");
    let other = format!("{PROJECT}/commands/release.md");
    let files = [(mine.as_str(), "---\ndescription: a\n---\n"), (&theirs, "---\ndescription: b\n---\n"), (&command, "Go.\n"), (&other, "Go.\n")];
    let overview = listed(&files, &[DocKind::Skill, DocKind::Command]).await;
    assert_eq!(passed_over(&overview), [(command.as_str(), mine.as_str()), (theirs.as_str(), mine.as_str())]);
    let winner = overview.items.iter().find_map(|item| (item.file.path == theirs).then(|| item.shadowed_by.clone()).flatten()).expect("marked");
    assert_eq!((winner.kind, winner.scope), (DocKind::Skill, ConfigScope::User));
    assert!(winner.why.contains("Your own skill"), "{}", winner.why);

    // Asking for commands alone still compares them with the skills.
    let commands = listed(&files, &[DocKind::Command]).await;
    assert_eq!(passed_over(&commands), [(command.as_str(), mine.as_str())]);
    assert!(commands.items.iter().all(|item| item.kind == DocKind::Command));
}

#[tokio::test]
async fn a_command_in_a_folder_is_compared_by_the_name_it_is_typed_as() {
    let mine = format!("{USER}/commands/web/build.md");
    let theirs = format!("{PROJECT}/commands/web/build.md");
    let flat = format!("{PROJECT}/commands/build.md");
    let overview = listed(&[(&mine, "a\n"), (&theirs, "b\n"), (&flat, "c\n")], &[DocKind::Command]).await;
    assert_eq!(passed_over(&overview), [(theirs.as_str(), mine.as_str())]);
}

#[tokio::test]
async fn an_organisations_skill_comes_first() {
    let org = "/etc/claude-code/.claude/skills/deploy/SKILL.md";
    let mine = format!("{USER}/skills/deploy/SKILL.md");
    let overview = listed(&[(org, "---\ndescription: a\n---\n"), (&mine, "---\ndescription: b\n---\n")], &[DocKind::Skill]).await;
    assert_eq!(passed_over(&overview), [(mine.as_str(), org)]);
}

#[tokio::test]
async fn agents_go_by_the_name_in_the_file_and_a_projects_comes_first() {
    let mine = format!("{USER}/agents/first.md");
    let theirs = format!("{PROJECT}/agents/second.md");
    let overview = listed(&[(&mine, &text("reviewer")), (&theirs, &text("reviewer"))], &[DocKind::Agent]).await;
    assert_eq!(passed_over(&overview), [(mine.as_str(), theirs.as_str())]);
}

#[tokio::test]
async fn a_plugins_agent_comes_last_and_its_skills_never_collide() {
    let dir = "/home/me/.claude/plugins/cache/m/tools/1";
    let installed = format!(r#"{{"plugins":{{"tools@m":[{{"scope":"user","installPath":"{dir}"}}]}}}}"#);
    let on = r#"{"enabledPlugins":{"tools@m":true}}"#;
    let plugin_agent = format!("{dir}/agents/checker.md");
    let plugin_skill = format!("{dir}/skills/format/SKILL.md");
    let mine = format!("{USER}/agents/checker.md");
    let my_skill = format!("{USER}/skills/format/SKILL.md");
    let records = format!("{USER}/plugins/installed_plugins.json");
    let settings = format!("{USER}/settings.json");
    let agent_text = text("checker");
    let files = [
        (records.as_str(), installed.as_str()),
        (&settings, on),
        (&plugin_agent, &agent_text),
        (&plugin_skill, "---\ndescription: a\n---\n"),
        (&mine, &agent_text),
        (&my_skill, "---\ndescription: b\n---\n"),
    ];
    let overview = listed(&files, &[DocKind::Agent, DocKind::Skill]).await;
    assert_eq!(passed_over(&overview), [(plugin_agent.as_str(), mine.as_str())]);
    let why = overview.items.iter().find_map(|item| item.shadowed_by.as_ref()).expect("marked").why.clone();
    assert!(why.contains("tools:checker"), "its full name still reaches it: {why}");
}

#[tokio::test]
async fn nothing_is_claimed_where_it_is_not_certain() {
    let mine = format!("{USER}/skills/deploy/SKILL.md");
    let theirs = format!("{PROJECT}/skills/deploy/SKILL.md");
    let broken = "---\ndescription: [\n---\n";
    let good = "---\ndescription: a\n---\n";
    // A first file with a broken header may or may not take the name.
    assert_eq!(passed_over(&listed(&[(&mine, broken), (&theirs, good)], &[DocKind::Skill]).await), []);
    // A skill with a name of its own may still be reached by it.
    assert_eq!(passed_over(&listed(&[(&mine, good), (&theirs, &text("ship-it"))], &[DocKind::Skill]).await), []);

    // An agent without a description is not loaded, so it takes no name.
    let my_agent = format!("{USER}/agents/a.md");
    let their_agent = format!("{PROJECT}/agents/a.md");
    let unfinished = "---\nname: a\n---\n";
    assert_eq!(passed_over(&listed(&[(&my_agent, &text("a")), (&their_agent, unfinished)], &[DocKind::Agent]).await), []);

    // Output styles and rules have no such order here.
    let files = [
        (format!("{USER}/output-styles/terse.md"), text("terse")),
        (format!("{PROJECT}/output-styles/terse.md"), text("terse")),
        (format!("{USER}/rules/style.md"), "a\n".into()),
        (format!("{PROJECT}/rules/style.md"), "b\n".into()),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    assert_eq!(passed_over(&listed(&files, &[DocKind::OutputStyle, DocKind::Rule]).await), []);
}

fn name_args(kind: DocKind, scope: ConfigScope, name: &str, source: Option<&str>, renaming: bool) -> DocNameArgs {
    DocNameArgs {
        environment: EnvironmentId::host(),
        project_root: Some("/work/app".into()),
        kind,
        scope,
        name: name.into(),
        source: source.map(str::to_owned),
        renaming,
    }
}

#[tokio::test]
async fn a_new_or_changed_name_says_what_it_would_run_into() {
    let my_skill = format!("{USER}/skills/deploy/SKILL.md");
    let their_skill = format!("{PROJECT}/skills/ship-docs/SKILL.md");
    let my_command = format!("{USER}/commands/tidy.md");
    let grouped = format!("{PROJECT}/commands/web/old.md");
    let my_grouped = format!("{USER}/commands/web/build.md");
    let good = "---\ndescription: a\n---\n";
    let (api, _) = harness(&[(&my_skill, good), (&their_skill, good), (&my_command, "a\n"), (&grouped, "b\n"), (&my_grouped, "c\n")]).await;
    let check = |args| async { api.docs_check_name(args).await.expect("check") };

    let hidden = check(name_args(DocKind::Skill, ConfigScope::Project, "deploy", None, false)).await;
    assert_eq!(hidden.len(), 1, "{hidden:?}");
    assert!(hidden[0].starts_with("Claude Code would not use it."), "{hidden:?}");

    let hides = check(name_args(DocKind::Skill, ConfigScope::User, "ship-docs", None, false)).await;
    assert_eq!(hides, ["Claude Code would use it in place of this project's skill \"ship-docs\"."]);
    let over_command = check(name_args(DocKind::Skill, ConfigScope::Project, "tidy", None, false)).await;
    assert_eq!(over_command, ["Claude Code would use it in place of your own command \"tidy\"."]);

    // A command renamed in its folder keeps the folder in its name.
    let renamed = check(name_args(DocKind::Command, ConfigScope::Project, "build", Some(&grouped), true)).await;
    assert_eq!(renamed.len(), 1, "{renamed:?}");

    // Renaming the file that is in the way frees the name.
    let renamed = check(name_args(DocKind::Skill, ConfigScope::Project, "tidy", Some(&their_skill), true)).await;
    assert_eq!(renamed.len(), 1, "{renamed:?}");
    for quiet in [
        name_args(DocKind::Skill, ConfigScope::User, "brand-new", None, false),
        name_args(DocKind::Skill, ConfigScope::User, "Not A Name", None, false),
        name_args(DocKind::Rule, ConfigScope::User, "deploy", None, false),
    ] {
        assert_eq!(check(quiet).await, Vec::<String>::new());
    }
}
