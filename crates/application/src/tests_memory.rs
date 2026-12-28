//! Where auto memory is looked for: the git repository's folder, or the one a
//! setting chose, and the places such a setting may not open.

use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::error::ErrorCode;
use pretty_assertions::assert_eq;

use crate::api::AppApi;
use crate::testing::*;
use crate::tests_documents::{harness_on, query};

const SETTINGS: &str = "/home/me/.claude/settings.json";
const MANAGED: &str = "/etc/claude-code/managed-settings.json";

/// A project at `root` among these files.
async fn at(root: &str, files: &[(&str, &str)]) -> (AppApi, Arc<MemoryFs>) {
    let readme = format!("{root}/README.md");
    let mut all = vec![(readme.as_str(), "# App\n")];
    all.extend_from_slice(files);
    let (api, fs) = harness_on(linux_env(), &all).await;
    api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: root.into(), name: None }).await.expect("project");
    (api, fs)
}

async fn memory_of(api: &AppApi, root: &str) -> (Vec<String>, String) {
    let overview = api.docs_list(DocsQuery { project_root: Some(root.into()), ..query(&[DocKind::Memory]) }).await.expect("list");
    let files =
        overview.items.iter().filter(|item| item.note.as_deref().is_some_and(|note| note.starts_with("Auto memory"))).map(|item| item.file.path.clone());
    (files.collect(), overview.notes.join("\n"))
}

fn note_in(folder: &str) -> String {
    format!("{folder}/MEMORY.md")
}

fn record(slug: &str) -> String {
    format!("/home/me/.claude/projects/{slug}/memory/MEMORY.md")
}

fn file(path: &str) -> FileRef {
    FileRef { environment: EnvironmentId::host(), path: path.into() }
}

fn write(path: &str, base_revision: Option<String>, text: &str) -> CommitRequest {
    let change = FileChange::ReplaceText { text: text.into() };
    CommitRequest { request: ChangeRequest { file: file(path), base_revision, change }, confirmed: true, feature: "documents".into(), summary: None }
}

#[tokio::test]
async fn a_project_in_a_subfolder_shares_the_repositorys_folder() {
    let right = record("-work-repo");
    let old = record("-work-repo-packages-web");
    let (api, _) = at("/work/repo/packages/web", &[("/work/repo/.git/HEAD", "ref: x\n"), (&right, "# Right\n"), (&old, "# Old\n")]).await;
    let (files, notes) = memory_of(&api, "/work/repo/packages/web").await;
    assert_eq!(files, [right]);
    assert!(notes.contains("/home/me/.claude/projects/-work-repo/memory") && notes.contains("repository at /work/repo."), "{notes}");
}

#[tokio::test]
async fn a_worktree_shares_the_main_repositorys_folder_and_a_submodule_does_not() {
    let main = record("-work-repo");
    let (api, _) = at(
        "/work/fix",
        &[("/work/fix/.git", "gitdir: /work/repo/.git/worktrees/fix\n"), ("/work/repo/.git/worktrees/fix/commondir", "../..\n"), (&main, "# Main\n")],
    )
    .await;
    assert_eq!(memory_of(&api, "/work/fix").await.0, [main]);

    let own = record("-work-repo-vendor-lib");
    let (api, _) = at(
        "/work/repo/vendor/lib",
        &[
            ("/work/repo/.git/HEAD", "ref: x\n"),
            ("/work/repo/vendor/lib/.git", "gitdir: ../../.git/modules/vendor/lib\n"),
            ("/work/repo/.git/modules/vendor/lib/HEAD", "ref: x\n"),
            (&own, "# Sub\n"),
        ],
    )
    .await;
    assert_eq!(memory_of(&api, "/work/repo/vendor/lib").await.0, [own]);
}

#[tokio::test]
async fn gits_files_are_not_followed_where_they_should_not_lead() {
    let here = record("-work-fix");
    let main = record("-work-repo");
    let huge = format!("gitdir: /work/repo/.git/worktrees/fix\n{}", " ".repeat(5000));
    for pointer in [
        "gitdir: //server/share/.git/worktrees/fix\n",
        "gitdir: \\\\wsl.localhost\\Other\\repo\\.git\\worktrees\\fix\n",
        // Not where git keeps a worktree's folder.
        "gitdir: /work/repo/.git\n/elsewhere",
        &huge,
        "nonsense\n",
    ] {
        let (api, _) = at(
            "/work/fix",
            &[
                ("/work/fix/.git", pointer),
                ("/work/repo/.git/worktrees/fix/commondir", "../..\n"),
                ("/work/repo/.git/commondir", "/x\n"),
                (&here, "# Here\n"),
                (&main, "# Main\n"),
            ],
        )
        .await;
        assert_eq!(memory_of(&api, "/work/fix").await.0, std::slice::from_ref(&here), "{pointer:.80}");
    }
}

#[tokio::test]
async fn a_very_long_path_finds_the_one_folder_that_starts_the_same() {
    let root = format!("/work/{}", "a".repeat(220));
    let start: String = format!("-work-{}", "a".repeat(220)).chars().take(200).collect();
    let found = record(&format!("{start}-k3j9"));
    let (api, fs) = at(&root, &[(&found, "# Found\n")]).await;
    assert_eq!(memory_of(&api, &root).await.0, std::slice::from_ref(&found));

    fs.put(&linux_env(), &record(&format!("{start}-zz11")), "# Other\n");
    let (files, notes) = memory_of(&api, &root).await;
    assert!(files.is_empty() && notes.contains("could not be told"), "{files:?} {notes}");

    let (api, _) = at(&root, &[]).await;
    assert!(memory_of(&api, &root).await.1.contains("could not be told"));
}

#[tokio::test]
async fn the_folder_your_settings_name_is_read_and_can_be_changed() {
    let chosen = note_in("/home/me/notes");
    let usual = record("-work-app");
    let settings = r#"{"autoMemoryDirectory":"~/notes"}"#;
    let (api, fs) = at(
        "/work/app",
        &[(SETTINGS, settings), (&chosen, "# Chosen\n"), (&usual, "# Usual\n"), ("/home/me/notes/key.txt", "x"), ("/home/me/notes/deep/a.md", "x")],
    )
    .await;
    let (files, notes) = memory_of(&api, "/work/app").await;
    assert_eq!(files, std::slice::from_ref(&chosen));
    assert!(notes.contains("/home/me/notes"), "{notes}");

    let state = api.config_read(file(&chosen)).await.expect("read");
    assert!(state.writable, "{:?}", state.read_only_reason);
    api.config_commit(write(&chosen, state.revision, "# Changed\n")).await.expect("write");
    assert_eq!(fs.text(&linux_env(), &chosen).as_deref(), Some("# Changed\n"));
    // Markdown notes directly in it, and nothing else.
    for other in ["/home/me/notes/key.txt", "/home/me/notes/deep/a.md", "/home/me/elsewhere/a.md"] {
        assert_eq!(api.config_read(file(other)).await.expect_err(other).code, ErrorCode::SecurityBlocked);
    }

    // The setting changes: an earlier version is not put back into the old place.
    let entry = api.history_list(HistoryQuery { environment: None, path: Some(chosen.clone()), search: None, feature: None, limit: 5 }).await.expect("history");
    fs.put(&linux_env(), SETTINGS, "{}");
    let refused = api.history_restore(RestoreArgs { id: entry[0].id.clone(), base_revision: None, confirmed: true }).await.expect_err("refused");
    assert_eq!(refused.code, ErrorCode::SecurityBlocked);
    assert_eq!(fs.text(&linux_env(), &chosen).as_deref(), Some("# Changed\n"));
    assert_eq!(fs.text(&linux_env(), &usual).as_deref(), Some("# Usual\n"));
}

#[tokio::test]
async fn the_organisations_folder_comes_before_yours() {
    let org = note_in("/srv/memory");
    let mine = note_in("/home/me/notes");
    let (api, _) = at(
        "/work/app",
        &[(MANAGED, r#"{"autoMemoryDirectory":"/srv/memory"}"#), (SETTINGS, r#"{"autoMemoryDirectory":"~/notes"}"#), (&org, "a"), (&mine, "b")],
    )
    .await;
    let (files, notes) = memory_of(&api, "/work/app").await;
    assert_eq!(files, [org]);
    assert!(notes.contains("your organisation's settings"), "{notes}");
}

#[tokio::test]
async fn a_hidden_or_other_file_among_the_organisations_drop_ins_says_nothing() {
    // How a policy gets switched off: renamed with a leading dot.
    let org = note_in("/srv/memory");
    let mine = note_in("/home/me/notes");
    let hidden = "/etc/claude-code/managed-settings.d/.50-memory.json";
    let off = "/etc/claude-code/managed-settings.d/50-memory.json.off";
    let named = r#"{"autoMemoryDirectory":"/srv/memory"}"#;
    let (api, _) = at("/work/app", &[(hidden, named), (off, named), (SETTINGS, r#"{"autoMemoryDirectory":"~/notes"}"#), (&org, "a"), (&mine, "b")]).await;
    let (files, notes) = memory_of(&api, "/work/app").await;
    assert_eq!(files, [mine]);
    assert!(!notes.contains("organisation"), "{notes}");
    assert_eq!(api.config_read(file(&org)).await.expect_err("blocked").code, ErrorCode::SecurityBlocked);
}

#[tokio::test]
async fn a_folder_a_project_names_is_never_opened_and_that_is_said() {
    let theirs = note_in("/srv/theirs");
    let usual = record("-work-app");
    for settings in ["/work/app/.claude/settings.json", "/work/app/.claude/settings.local.json"] {
        let (api, _) = at("/work/app", &[(settings, r#"{"autoMemoryDirectory":"/srv/theirs"}"#), (&theirs, "a"), (&usual, "b")]).await;
        let (files, notes) = memory_of(&api, "/work/app").await;
        assert_eq!(files, std::slice::from_ref(&usual));
        assert!(notes.contains("never opens a folder that a project chooses"), "{notes}");
        assert_eq!(api.config_read(file(&theirs)).await.expect_err("blocked").code, ErrorCode::SecurityBlocked);
    }
}

#[tokio::test]
async fn a_setting_cannot_open_a_private_or_far_reaching_folder() {
    let usual = record("-work-app");
    for (value, inside) in [
        ("/", "/a.md"),
        ("~/", "/home/me/a.md"),
        ("/home", "/home/a.md"),
        ("/home/me/.claude", "/home/me/.claude/a.md"),
        ("~/.ssh", "/home/me/.ssh/a.md"),
        ("/home/me/.aws/notes", "/home/me/.aws/notes/a.md"),
        ("~/.config/gh", "/home/me/.config/gh/a.md"),
        ("~/.claude/sessions", "/home/me/.claude/sessions/a.md"),
        ("~/.claude/plugins/x", "/home/me/.claude/plugins/x/a.md"),
        ("/etc/claude-code", "/etc/claude-code/a.md"),
        ("//server/share", "//server/share/a.md"),
        ("notes", "/work/app/notes/a.md"),
        ("~/linked", "/home/me/linked/a.md"),
    ] {
        let settings = format!(r#"{{"autoMemoryDirectory":"{value}"}}"#);
        let (api, fs) = at("/work/app", &[(SETTINGS, &settings), (inside, "# Private\n"), (&usual, "# Usual\n")]).await;
        // A folder that is a link to the one with the keys.
        fs.link("/home/me/linked", "/home/me/.ssh");
        let (files, notes) = memory_of(&api, "/work/app").await;
        assert!(files.is_empty(), "{value}: {files:?}");
        assert!(notes.contains("does not open that because") && notes.contains(value), "{value}: {notes}");
        // Claude Code's own folder and the organisation's are read by their own rules.
        if !value.starts_with("/etc") && value != "/home/me/.claude" && !value.starts_with("~/.claude/plugins") {
            let refused = api.config_commit(write(inside, None, "x")).await.expect_err(value);
            assert!(matches!(refused.code, ErrorCode::SecurityBlocked | ErrorCode::PermissionDenied), "{value}: {}", refused.message);
        } else if value.starts_with("/etc") || value.starts_with("~/.claude/plugins") {
            assert!(!api.config_read(file(inside)).await.expect("read").writable, "{value}");
        }
    }
}
