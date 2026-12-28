//! Changes of several files against in-memory ports: a skill renamed or
//! copied with everything in its folder, such a change undone as a whole,
//! and deleting history by age or entirely.

use std::collections::BTreeMap;
use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::error::ErrorCode;
use pretty_assertions::assert_eq;
use serde_json::json;

use crate::api::{AppApi, Ports};
use crate::ports::{EnvFs, HistoryRecord, HistoryRepo};
use crate::testing::*;

const CLAUDE: &str = "/home/me/.local/bin/claude";
const ROOT: &str = "/work/app";
const SKILLS: &str = "/home/me/.claude/skills";

struct Harness {
    api: AppApi,
    fs: Arc<MemoryFs>,
    history: Arc<MemoryHistory>,
    env: EnvironmentInfo,
}

async fn harness() -> Harness {
    let env = linux_env();
    let fs = Arc::new(MemoryFs::new());
    let history = Arc::new(MemoryHistory::default());
    let runner = Arc::new(ScriptedRunner::new());
    runner.respond(CLAUDE, &["--version"], "2.1.322 (Claude Code)\n");
    fs.put(&env, "/work/app/README.md", "# App\n");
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
            fs: fs.clone(),
            runner,
            probe: Arc::new(FixedProbe::new(vec![env.clone()], &[CLAUDE])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(crate::testing::RecordingWindow::default()),
            store: Arc::new(FakeStore::default()),
            history: history.clone(),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry: Arc::new(MemoryRegistry::default()),
            profiles: Arc::new(MemoryProfiles::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            fetcher: Arc::new(FakeFetcher::default()),
        },
    );
    api.projects_add(AddProjectArgs { environment: EnvironmentId::host(), path: ROOT.into(), name: None }).await.expect("project");
    Harness { api, fs, history, env }
}

fn main_file(name: &str) -> String {
    format!("---\nname: {name}\ndescription: Reviews code\n---\n\nRead reference.md first, then run scripts/run.sh.\n")
}

/// A skill with files beside its main file, in folders below it too, and
/// content whose exact bytes matter: Windows line endings, a byte order
/// mark, a hidden file.
fn sample_skill() -> BTreeMap<String, Vec<u8>> {
    [
        ("SKILL.md", main_file("review")),
        (".gitignore", "*.log\n".to_owned()),
        ("reference.md", "# Reference\r\n\r\nWindows line endings stay as they are.\r\n".to_owned()),
        ("scripts/run.sh", "#!/bin/sh\necho \"reviewing\"\n".to_owned()),
        ("scripts/lib/util.py", "\u{feff}print('a byte order mark is kept')\n".to_owned()),
        ("templates/report.json", "{\n  \"title\": \"Review\"\n}\n".to_owned()),
    ]
    .into_iter()
    .map(|(path, text)| (path.to_owned(), text.into_bytes()))
    .collect()
}

fn put_tree(h: &Harness, folder: &str, tree: &BTreeMap<String, Vec<u8>>) {
    for (relative, bytes) in tree {
        h.fs.put_bytes(&h.env, &format!("{folder}/{relative}"), bytes);
    }
}

fn skill(name: &str) -> String {
    format!("{SKILLS}/{name}")
}

fn renamed(tree: &BTreeMap<String, Vec<u8>>, name: &str) -> BTreeMap<String, Vec<u8>> {
    let mut tree = tree.clone();
    tree.insert("SKILL.md".into(), main_file(name).into_bytes());
    tree
}

fn rename_args(folder: &str, name: &str) -> RenameDocArgs {
    RenameDocArgs {
        environment: EnvironmentId::host(),
        project_root: Some(ROOT.into()),
        kind: DocKind::Skill,
        source: format!("{folder}/SKILL.md"),
        name: name.into(),
    }
}

fn copy_args(folder: &str, scope: ConfigScope, name: &str) -> CopyDocArgs {
    CopyDocArgs {
        environment: EnvironmentId::host(),
        project_root: Some(ROOT.into()),
        kind: DocKind::Skill,
        source: format!("{folder}/SKILL.md"),
        scope,
        name: name.into(),
        confirmed: None,
    }
}

async fn entries(h: &Harness) -> Vec<HistoryEntry> {
    h.api.history_list(HistoryQuery { environment: None, path: None, search: None, feature: None, limit: 500 }).await.expect("history")
}

async fn batch(h: &Harness, id: &str) -> HistoryBatch {
    h.api.history_batch(BatchArgs { batch: id.into() }).await.expect("batch")
}

async fn undo_all(h: &Harness, id: &str) -> cct_contracts::ApiResult<BatchRestoreResult> {
    let state = batch(h, id).await.state;
    h.api.history_restore_batch(RestoreBatchArgs { batch: id.into(), state: Some(state), confirmed: false }).await
}

// ---------------------------------------------------------------------------
// Rename and duplicate
// ---------------------------------------------------------------------------

#[tokio::test]
async fn renaming_a_skill_moves_every_file_and_undo_all_puts_each_back_byte_for_byte() {
    let h = harness().await;
    let original = sample_skill();
    put_tree(&h, &skill("review"), &original);

    let done = h.api.docs_rename(rename_args(&skill("review"), "audit")).await.expect("rename");
    assert_eq!(done.file.path, format!("{}/SKILL.md", skill("audit")));
    assert_eq!(h.fs.tree(&h.env, &skill("audit")), renamed(&original, "audit"), "every file moved, only the name line changed");
    assert!(h.fs.tree(&h.env, &skill("review")).is_empty());
    assert_eq!(
        h.fs.removed_dirs(),
        ["review/scripts/lib", "review/templates", "review/scripts", "review"].map(skill).to_vec(),
        "the emptied folders go, deepest first, and nothing above the skill's own"
    );

    // One batch: a step for each file written, the main file last, then one
    // for each file removed, the main file first.
    let steps = batch(&h, &done.batch).await;
    assert_eq!(done.history_ids.len(), 12);
    assert_eq!(steps.steps.iter().map(|step| step.entry.id.clone()).collect::<Vec<_>>(), done.history_ids);
    let title = "Renamed the skill \"review\" to \"audit\"";
    let summaries: Vec<String> = steps.steps.iter().map(|step| step.entry.summary.clone()).collect();
    assert_eq!(summaries[0], format!("{title}: added .gitignore"));
    assert_eq!(summaries[5], format!("{title}: added SKILL.md"));
    assert_eq!(summaries[6], format!("{title}: removed SKILL.md from the old folder"));
    assert_eq!(summaries[11], format!("{title}: removed templates/report.json from the old folder"));
    assert!(steps.steps.iter().all(|step| step.entry.batch.as_deref() == Some(done.batch.as_str()) && !step.changed_since));
    assert!(!steps.undone && steps.problems.is_empty() && !steps.requires_confirmation);

    // Undo all: every step, newest first, recorded as a batch of its own.
    let undone = undo_all(&h, &done.batch).await.expect("undo all");
    assert_eq!(undone.restored, 12);
    assert_eq!(h.fs.tree(&h.env, &skill("review")), original, "every file is back, byte for byte");
    assert!(h.fs.tree(&h.env, &skill("audit")).is_empty());
    assert!(h.fs.removed_dirs().ends_with(&["audit/scripts/lib", "audit/templates", "audit/scripts", "audit"].map(skill)));
    assert!(batch(&h, &done.batch).await.undone, "nothing is left to undo");

    let undo = batch(&h, &undone.batch.expect("the undo is recorded")).await;
    assert_eq!(undo.steps.len(), 12);
    assert!(undo.steps.iter().all(|step| step.entry.kind == HistoryKind::Restored && step.entry.summary.starts_with(&format!("Undid: {title}: "))));
    assert_eq!(undo.steps[0].entry.summary, format!("Undid: {title}: removed templates/report.json from the old folder"));
    assert!(!undo.undone, "the undo can be undone in turn");
}

/// Removing a settings file that denies something needs confirmation on its
/// own. Moving it with its folder, and taking the move back, do not.
#[tokio::test]
async fn a_skill_holding_protecting_settings_is_renamed_and_put_back_without_being_stopped() {
    let h = harness().await;
    let mut tree = sample_skill();
    for name in ["settings.json", "settings.local.json", "managed-settings.json"] {
        tree.insert(format!("examples/{name}"), b"{\n  \"permissions\": { \"deny\": [\"Read(./.env)\"] }\n}\n".to_vec());
    }
    put_tree(&h, &skill("review"), &tree);

    let result = h.api.docs_rename(rename_args(&skill("review"), "audit")).await.expect("rename");
    assert_eq!(h.fs.tree(&h.env, &skill("audit")), renamed(&tree, "audit"));
    assert_eq!(h.fs.tree(&h.env, &skill("review")), BTreeMap::new());

    assert!(!batch(&h, &result.batch).await.requires_confirmation);
    let undone = undo_all(&h, &result.batch).await.expect("undo all");
    assert_eq!(h.fs.tree(&h.env, &skill("review")), tree);
    assert_eq!(h.fs.tree(&h.env, &skill("audit")), BTreeMap::new());

    // Undoing the undo moves them again.
    undo_all(&h, &undone.batch.expect("undo is a batch")).await.expect("redo");
    assert_eq!(h.fs.tree(&h.env, &skill("audit")), renamed(&tree, "audit"));

    let copy = h.api.docs_copy_folder(copy_args(&skill("audit"), ConfigScope::User, "again")).await.expect("copy");
    undo_all(&h, &copy.batch).await.expect("undo the copy");
    assert_eq!(h.fs.tree(&h.env, &skill("again")), BTreeMap::new());
    assert_eq!(h.fs.tree(&h.env, &skill("audit")), renamed(&tree, "audit"));
}

#[tokio::test]
async fn a_stopped_rename_takes_back_protecting_settings_it_had_written() {
    let h = harness().await;
    let mut tree = sample_skill();
    tree.insert("examples/settings.json".into(), b"{ \"permissions\": { \"deny\": [\"Read(./.env)\"] } }\n".to_vec());
    put_tree(&h, &skill("review"), &tree);
    h.fs.fail_writes_to(&format!("{}/scripts/run.sh", skill("audit")));

    h.api.docs_rename(rename_args(&skill("review"), "audit")).await.map(|_| ()).expect_err("stopped");
    assert_eq!(h.fs.tree(&h.env, &skill("audit")), BTreeMap::new());
    assert_eq!(h.fs.tree(&h.env, &skill("review")), tree);
}

/// Once such a file has been edited it is no longer only what the change
/// added, so removing it asks as usual.
#[tokio::test]
async fn undoing_a_copy_whose_settings_were_tightened_since_asks_first() {
    let h = harness().await;
    let mut tree = sample_skill();
    tree.insert("examples/settings.json".into(), b"{ \"permissions\": { \"deny\": [\"Read(./.env)\"] } }\n".to_vec());
    put_tree(&h, &skill("review"), &tree);
    let copy = h.api.docs_copy_folder(copy_args(&skill("review"), ConfigScope::User, "audit")).await.expect("copy");
    h.fs.put(&h.env, &format!("{}/examples/settings.json", skill("audit")), "{ \"permissions\": { \"deny\": [\"Read(./secrets)\"] } }\n");

    assert!(batch(&h, &copy.batch).await.requires_confirmation);
    let refused = undo_all(&h, &copy.batch).await.expect_err("asks first");
    assert_eq!(refused.code, ErrorCode::ConfirmationRequired);
}

#[tokio::test]
async fn duplicating_a_skill_with_other_files_writes_them_all_at_once_as_one_change() {
    let h = harness().await;
    let original = sample_skill();
    put_tree(&h, &skill("review"), &original);

    let planned = h.api.docs_copy(copy_args(&skill("review"), ConfigScope::Project, "audit")).await.expect("plan");
    assert_eq!(planned.other_files, 4, "two files and two folders beside the main file");
    assert!(entries(&h).await.is_empty(), "planning writes nothing");

    let copied = h.api.docs_copy_folder(copy_args(&skill("review"), ConfigScope::Project, "audit")).await.expect("copy");
    let copy = "/work/app/.claude/skills/audit";
    assert_eq!(copied.file.path, format!("{copy}/SKILL.md"));
    assert_eq!(copied.files, 6);
    assert_eq!(h.fs.tree(&h.env, copy), renamed(&original, "audit"));
    assert_eq!(h.fs.tree(&h.env, &skill("review")), original, "the original is not touched");

    let steps = batch(&h, &copied.batch).await;
    assert_eq!(steps.steps.len(), 6);
    assert!(steps.steps.iter().all(|step| step.entry.kind == HistoryKind::Created));
    assert_eq!(steps.steps[5].entry.summary, "Copied the skill \"review\" as \"audit\": added SKILL.md");

    // The copy is now a skill like any other, and a name in use is refused.
    let again = h.api.docs_copy_folder(copy_args(&skill("review"), ConfigScope::Project, "audit")).await;
    assert_eq!(again.map(|_| ()).map_err(|error| error.message), Err("\"audit\" already exists there. Choose another name.".to_owned()));

    undo_all(&h, &copied.batch).await.expect("undo all");
    assert!(h.fs.tree(&h.env, copy).is_empty());
    assert!(h.fs.removed_dirs().ends_with(&[format!("{copy}/scripts/lib"), format!("{copy}/templates"), format!("{copy}/scripts"), copy.to_owned()]));
    assert_eq!(h.fs.tree(&h.env, &skill("review")), original);
}

#[tokio::test]
async fn an_organisation_skill_is_copied_with_its_files_into_the_users_own_folder() {
    let h = harness().await;
    let managed = "/etc/claude-code/.claude/skills/policy";
    let mut original = sample_skill();
    original.insert("SKILL.md".into(), "---\nname: policy\ndescription: Org skill\n---\n".into());
    put_tree(&h, managed, &original);

    assert_eq!(
        h.api.docs_rename(rename_args(managed, "mine")).await.map_err(|error| error.code).map(|_| ()),
        Err(ErrorCode::PermissionDenied),
        "it cannot be renamed where it is"
    );
    let copied = h.api.docs_copy_folder(copy_args(managed, ConfigScope::User, "mine")).await.expect("copy");
    assert_eq!(copied.file.path, format!("{}/SKILL.md", skill("mine")));
    let mut expected = original.clone();
    expected.insert("SKILL.md".into(), "---\nname: mine\ndescription: Org skill\n---\n".into());
    assert_eq!(h.fs.tree(&h.env, &skill("mine")), expected);
    assert_eq!(h.fs.tree(&h.env, managed), original);
}

#[tokio::test]
async fn a_folder_holding_what_cannot_be_moved_safely_is_refused_before_anything_is_written() {
    let h = harness().await;
    let folder = skill("review");
    let mut tree = sample_skill();
    tree.insert("logo.png".into(), vec![0x89, b'P', b'N', b'G', 0xff, 0xfe, 0x00]);
    tree.insert("data/big.txt".into(), vec![b'a'; 4 * 1024 * 1024 + 1]);
    tree.insert("keys/server.pem".into(), b"not really a key".to_vec());
    tree.insert("config.json".into(), b"{\n  // a comment\n  \"a\": 1\n}\n".to_vec());
    tree.insert("notes.md".into(), b"a link, as listed".to_vec());
    put_tree(&h, &folder, &tree);
    h.fs.link(&format!("{folder}/notes.md"), "/home/me/elsewhere/notes.md");

    let refused = h.api.docs_rename(rename_args(&folder, "audit")).await.map(|_| ()).expect_err("refused");
    assert_eq!(refused.code, ErrorCode::Unsupported);
    assert_eq!(
        refused.message,
        "This skill's folder cannot be renamed here because of these files: \"config.json\" (does not pass the checks made before saving), \"data/big.txt\" (larger than 4 MB), \"keys/server.pem\" (a kind of file the app never opens), \"logo.png\" (not a text file) and \"notes.md\" (a link to another place). Nothing was changed. Take them out of the folder, or rename the folder in your file manager instead."
    );
    let copy = h.api.docs_copy_folder(copy_args(&folder, ConfigScope::User, "audit")).await.map(|_| ()).expect_err("refused");
    assert!(copy.message.starts_with("This skill's folder cannot be copied here because of these files:"), "{}", copy.message);

    assert_eq!(h.fs.tree(&h.env, &folder), tree, "nothing changed");
    assert!(h.fs.tree(&h.env, &skill("audit")).is_empty());
    assert!(entries(&h).await.is_empty(), "and nothing was recorded");
}

#[tokio::test]
async fn a_pipe_in_a_skill_folder_is_refused_instead_of_being_waited_for() {
    let h = harness().await;
    let folder = skill("review");
    let mut tree = sample_skill();
    put_tree(&h, &folder, &tree);
    h.fs.put_special(&h.env, &format!("{folder}/scripts/pipe"));
    tree.insert("scripts/pipe".into(), Vec::new());

    let refused = h.api.docs_rename(rename_args(&folder, "audit")).await.map(|_| ()).expect_err("refused");
    assert_eq!(refused.code, ErrorCode::Unsupported);
    assert!(refused.message.contains("\"scripts/pipe\" (not a plain file, such as a pipe or a device)"), "{}", refused.message);
    assert_eq!(h.fs.tree(&h.env, &folder), tree, "nothing changed");
    assert!(entries(&h).await.is_empty(), "and nothing was recorded");
}

#[tokio::test]
async fn a_folder_beyond_the_limits_is_refused_with_the_limit_named() {
    let h = harness().await;
    let many = skill("many");
    h.fs.put(&h.env, &format!("{many}/SKILL.md"), &main_file("many"));
    for n in 0..200 {
        h.fs.put(&h.env, &format!("{many}/parts/{n:03}.md"), "part");
    }
    let deep = skill("deep");
    h.fs.put(&h.env, &format!("{deep}/SKILL.md"), &main_file("deep"));
    h.fs.put(&h.env, &format!("{deep}/1/2/3/4/5/6/7/8/9/too-deep.md"), "deep");
    let heavy = skill("heavy");
    h.fs.put(&h.env, &format!("{heavy}/SKILL.md"), &main_file("heavy"));
    for n in 0..3 {
        h.fs.put_bytes(&h.env, &format!("{heavy}/part-{n}.txt"), &vec![b'a'; 3 * 1024 * 1024]);
    }

    for (folder, limit) in [(many, "holds more than 200 files"), (deep, "has folders more than 8 levels deep"), (heavy, "holds more than 8 MB of files")] {
        let refused = h.api.docs_rename(rename_args(&folder, "renamed")).await.map(|_| ()).expect_err("refused");
        assert_eq!(refused.code, ErrorCode::Unsupported);
        assert!(refused.message.starts_with(&format!("This skill's folder {limit}, more than the app can rename in one go.")), "{}", refused.message);
    }
    assert!(entries(&h).await.is_empty());
    assert!(h.fs.tree(&h.env, &skill("renamed")).is_empty());
}

#[tokio::test]
async fn a_skill_folder_that_is_a_link_can_be_copied_but_not_renamed() {
    let h = harness().await;
    let shared = "/home/me/.claude/shared/review";
    let original = sample_skill();
    put_tree(&h, shared, &original);
    put_tree(&h, &skill("review"), &original);
    h.fs.link(&skill("review"), shared);

    let refused = h.api.docs_rename(rename_args(&skill("review"), "audit")).await.map(|_| ()).expect_err("refused");
    assert_eq!(refused.code, ErrorCode::Unsupported);
    assert!(refused.message.contains("is a link to a folder somewhere else"), "{}", refused.message);
    assert_eq!(h.fs.tree(&h.env, shared), original);

    h.api.docs_copy_folder(copy_args(&skill("review"), ConfigScope::User, "audit")).await.expect("a copy reads through the link");
    assert_eq!(h.fs.tree(&h.env, &skill("audit")), renamed(&original, "audit"));
}

#[tokio::test]
async fn files_the_system_keeps_for_itself_are_left_where_they_are() {
    let h = harness().await;
    let original = sample_skill();
    put_tree(&h, &skill("review"), &original);
    h.fs.put_bytes(&h.env, &format!("{}/.DS_Store", skill("review")), &[0x00, 0x00, 0x00, 0x01, b'B', b'u', b'd', b'1', 0xff]);
    h.fs.put_bytes(&h.env, &format!("{}/Thumbs.db", skill("audit")), &[0xd0, 0xcf, 0x11, 0xe0]);

    let planned = h.api.docs_copy(copy_args(&skill("review"), ConfigScope::User, "copy")).await.expect("plan");
    assert_eq!(planned.other_files, 4, "not counted");
    h.api.docs_rename(rename_args(&skill("review"), "audit")).await.expect("a folder with only system files counts as free");

    let mut expected = renamed(&original, "audit");
    expected.insert("Thumbs.db".into(), vec![0xd0, 0xcf, 0x11, 0xe0]);
    assert_eq!(h.fs.tree(&h.env, &skill("audit")), expected);
    assert_eq!(h.fs.tree(&h.env, &skill("review")).into_keys().collect::<Vec<_>>(), vec![".DS_Store".to_owned()], "not moved, and its folder stays");
    assert!(!h.fs.removed_dirs().contains(&skill("review")));
}

#[tokio::test]
async fn a_write_that_fails_half_way_is_taken_back_and_nothing_is_lost() {
    let h = harness().await;
    let original = sample_skill();
    put_tree(&h, &skill("review"), &original);
    h.fs.fail_writes_to(&format!("{}/scripts/run.sh", skill("audit")));

    let failed = h.api.docs_rename(rename_args(&skill("review"), "audit")).await.map(|_| ()).expect_err("stopped");
    assert_eq!(failed.code, ErrorCode::PermissionDenied);
    assert_eq!(
        failed.message,
        "Nothing was renamed: \"scripts/run.sh\" could not be written. The operating system refused access to this file. The files already written were taken back, so everything is as it was."
    );
    assert_eq!(h.fs.tree(&h.env, &skill("review")), original);
    assert!(h.fs.tree(&h.env, &skill("audit")).is_empty());
    assert!(h.fs.removed_dirs().ends_with(&["audit/scripts/lib", "audit/scripts", "audit"].map(skill)), "{:?}", h.fs.removed_dirs());

    // History tells the story as one change that left everything as it was.
    // The step that failed changed nothing, so it is not one of them.
    let recorded = entries(&h).await;
    let id = recorded[0].batch.clone().expect("a batch");
    let steps = batch(&h, &id).await;
    let summaries: Vec<&str> = steps.steps.iter().map(|step| step.entry.summary.as_str()).collect();
    assert_eq!(
        summaries,
        vec![
            "Renamed the skill \"review\" to \"audit\": added .gitignore",
            "Renamed the skill \"review\" to \"audit\": added reference.md",
            "Renamed the skill \"review\" to \"audit\": added scripts/lib/util.py",
            "Renamed the skill \"review\" to \"audit\": removed scripts/lib/util.py again, because the rename stopped",
            "Renamed the skill \"review\" to \"audit\": removed reference.md again, because the rename stopped",
            "Renamed the skill \"review\" to \"audit\": removed .gitignore again, because the rename stopped",
        ]
    );
    assert!(steps.undone, "there is nothing to undo");

    // A copy that stops on its very first file says only that.
    h.fs.fail_writes_to(&format!("{}/.gitignore", skill("other")));
    let first = h.api.docs_copy_folder(copy_args(&skill("review"), ConfigScope::User, "other")).await.map(|_| ()).expect_err("stopped");
    assert_eq!(first.message, "Nothing was copied: \".gitignore\" could not be written. The operating system refused access to this file.");
}

#[tokio::test]
async fn when_written_files_cannot_be_taken_back_both_copies_stay_and_the_message_says_so() {
    let h = harness().await;
    let original = sample_skill();
    put_tree(&h, &skill("review"), &original);
    h.fs.fail_writes_to(&format!("{}/scripts/run.sh", skill("audit")));
    h.fs.fail_removals_of(&format!("{}/reference.md", skill("audit")));

    let failed = h.api.docs_rename(rename_args(&skill("review"), "audit")).await.map(|_| ()).expect_err("stopped");
    assert_eq!(
        failed.message,
        "The rename stopped: \"scripts/run.sh\" could not be written. The operating system refused access to this file. The original is unchanged, but 1 of the files written to \"audit\" could not be taken back, so that folder holds part of a copy. Nothing was lost."
    );
    assert_eq!(h.fs.tree(&h.env, &skill("review")), original);
    assert_eq!(h.fs.tree(&h.env, &skill("audit")).into_keys().collect::<Vec<_>>(), vec!["reference.md".to_owned()]);
}

#[tokio::test]
async fn when_an_old_file_cannot_be_removed_both_folders_stay_and_undo_all_restores_the_start() {
    let h = harness().await;
    let original = sample_skill();
    put_tree(&h, &skill("review"), &original);
    h.fs.fail_removals_of(&format!("{}/reference.md", skill("review")));

    let failed = h.api.docs_rename(rename_args(&skill("review"), "audit")).await.map(|_| ()).expect_err("stopped");
    assert_eq!(
        failed.message,
        "\"audit\" holds every file now, but \"reference.md\" could not be removed from \"review\", so both folders exist. The operating system refused access to this file. Nothing was lost, and Undo all in History puts everything back as it was."
    );
    assert_eq!(h.fs.tree(&h.env, &skill("audit")), renamed(&original, "audit"), "the new folder is complete");
    let left: Vec<String> = h.fs.tree(&h.env, &skill("review")).into_keys().collect();
    assert_eq!(left, ["reference.md", "scripts/lib/util.py", "scripts/run.sh", "templates/report.json"].map(String::from).to_vec(), "the main file went first");

    h.fs.stop_failing();
    let id = entries(&h).await[0].batch.clone().expect("a batch");
    undo_all(&h, &id).await.expect("undo all");
    assert_eq!(h.fs.tree(&h.env, &skill("review")), original);
    assert!(h.fs.tree(&h.env, &skill("audit")).is_empty());
}

#[tokio::test]
async fn renaming_one_file_records_its_two_steps_as_a_batch() {
    let h = harness().await;
    let agent = "---\nname: tester\ndescription: Writes tests\n---\nYou write tests.\n";
    h.fs.put(&h.env, "/home/me/.claude/agents/tester.md", agent);

    let done = h
        .api
        .docs_rename(RenameDocArgs {
            environment: EnvironmentId::host(),
            project_root: Some(ROOT.into()),
            kind: DocKind::Agent,
            source: "/home/me/.claude/agents/tester.md".into(),
            name: "checker".into(),
        })
        .await
        .expect("rename");
    let recorded = entries(&h).await;
    assert_eq!(recorded.len(), 2);
    assert!(recorded.iter().all(|entry| entry.batch.as_deref() == Some(done.batch.as_str())));

    undo_all(&h, &done.batch).await.expect("undo all");
    assert_eq!(h.fs.text(&h.env, "/home/me/.claude/agents/tester.md").as_deref(), Some(agent));
    assert_eq!(h.fs.text(&h.env, "/home/me/.claude/agents/checker.md"), None);

    // A change of one file is still recorded on its own, and so is its undo.
    let file = FileRef { environment: EnvironmentId::host(), path: "/home/me/.claude/agents/tester.md".into() };
    let revision = h.api.config_read(file.clone()).await.expect("read").revision;
    let saved = h
        .api
        .config_commit(CommitRequest {
            request: ChangeRequest { file, base_revision: revision, change: FileChange::ReplaceText { text: format!("{agent}More.\n") } },
            confirmed: false,
            feature: "documents".into(),
            summary: None,
        })
        .await
        .expect("edit");
    let id = saved.history_id.expect("recorded");
    h.api.history_restore(RestoreArgs { id: id.clone(), base_revision: None, confirmed: false }).await.map(|_| ()).expect_err("stale revision");
    let detail = h.api.history_detail(IdArgs { id: id.clone() }).await.expect("detail");
    h.api.history_restore(RestoreArgs { id, base_revision: detail.current_revision, confirmed: false }).await.expect("restore");
    let latest = entries(&h).await;
    assert_eq!((latest[0].kind, latest[0].batch.clone()), (HistoryKind::Restored, None));
    assert_eq!((latest[1].kind, latest[1].batch.clone()), (HistoryKind::Modified, None));
}

// ---------------------------------------------------------------------------
// Undo all
// ---------------------------------------------------------------------------

#[tokio::test]
async fn undo_all_shows_what_changed_since_and_refuses_to_act_on_a_stale_view() {
    let h = harness().await;
    put_tree(&h, &skill("review"), &sample_skill());
    let done = h.api.docs_rename(rename_args(&skill("review"), "audit")).await.expect("rename");
    let seen = batch(&h, &done.batch).await;

    // Someone edits one of the moved files afterwards.
    let edited = format!("{}/reference.md", skill("audit"));
    let revision = h.api.config_read(FileRef { environment: EnvironmentId::host(), path: edited.clone() }).await.expect("read").revision;
    h.api
        .config_commit(CommitRequest {
            request: ChangeRequest {
                file: FileRef { environment: EnvironmentId::host(), path: edited.clone() },
                base_revision: revision,
                change: FileChange::ReplaceText { text: "# Edited afterwards\n".into() },
            },
            confirmed: false,
            feature: "documents".into(),
            summary: None,
        })
        .await
        .expect("edit");

    let stale = h.api.history_restore_batch(RestoreBatchArgs { batch: done.batch.clone(), state: Some(seen.state.clone()), confirmed: false }).await;
    assert_eq!(stale.map(|_| ()).map_err(|error| error.code), Err(ErrorCode::Conflict), "the view the user saw is out of date");
    // The file had Windows line endings, and saving text keeps them.
    assert_eq!(h.fs.text(&h.env, &edited).as_deref(), Some("# Edited afterwards\r\n"), "and nothing was undone");

    let fresh = batch(&h, &done.batch).await;
    let flagged: Vec<&str> = fresh.steps.iter().filter(|step| step.changed_since).map(|step| step.entry.file.path.as_str()).collect();
    assert_eq!(flagged, vec![edited.as_str()]);
    undo_all(&h, &done.batch).await.expect("undo all, knowing");
    assert_eq!(h.fs.tree(&h.env, &skill("review")), sample_skill());
    // The edit is not lost: the undo recorded it as the content it replaced.
    let removal = entries(&h).await.into_iter().find(|entry| entry.file.path == edited && entry.kind == HistoryKind::Restored).expect("recorded");
    let record = h.history.get(&removal.id).await.expect("get").expect("record");
    assert_eq!(record.before.as_deref(), Some("# Edited afterwards\r\n"));
}

#[tokio::test]
async fn an_undo_that_stops_half_way_says_how_far_it_got_and_can_be_finished() {
    let h = harness().await;
    let original = sample_skill();
    put_tree(&h, &skill("review"), &original);
    let done = h.api.docs_rename(rename_args(&skill("review"), "audit")).await.expect("rename");

    h.fs.fail_writes_to(&format!("{}/reference.md", skill("review")));
    let stopped = undo_all(&h, &done.batch).await.map(|_| ()).expect_err("stopped");
    assert_eq!(stopped.code, ErrorCode::PermissionDenied);
    assert_eq!(
        stopped.message,
        "Undid 3 of 12 steps, then stopped at \"reference.md\": The operating system refused access to this file. Nothing was lost: every step, including the ones undone, is in History."
    );

    h.fs.stop_failing();
    let finished = undo_all(&h, &done.batch).await.expect("undo the rest");
    assert_eq!(finished.restored, 9, "the files already back are left alone");
    assert_eq!(h.fs.tree(&h.env, &skill("review")), original);
    assert!(h.fs.tree(&h.env, &skill("audit")).is_empty());
}

#[tokio::test]
async fn a_batch_that_is_not_there_is_reported_as_gone() {
    let h = harness().await;
    let missing = h.api.history_batch(BatchArgs { batch: "nope".into() }).await;
    assert_eq!(missing.map(|_| ()).map_err(|error| error.code), Err(ErrorCode::NotFound));
    let restore = h.api.history_restore_batch(RestoreBatchArgs { batch: "nope".into(), state: None, confirmed: false }).await;
    assert_eq!(restore.map(|_| ()).map_err(|error| error.code), Err(ErrorCode::NotFound));
}

// ---------------------------------------------------------------------------
// Deleting history
// ---------------------------------------------------------------------------

fn recorded(id: &str, at: &str, batch: Option<&str>) -> HistoryRecord {
    HistoryRecord {
        entry: HistoryEntry {
            id: id.into(),
            at: at.into(),
            file: FileRef { environment: EnvironmentId::host(), path: "/home/me/.claude/settings.json".into() },
            kind: HistoryKind::Modified,
            feature: "settings".into(),
            summary: "Set model".into(),
            lines_added: 1,
            lines_removed: 1,
            batch: batch.map(str::to_owned),
        },
        before: Some("{}".into()),
        after: Some("{\"model\":\"opus\"}".into()),
        mode: None,
    }
}

/// Changes with the times they would have had. The test clock reads
/// 2026-11-17.
async fn record_some_history(h: &Harness) {
    for (id, at, batch) in [
        ("september", "2026-09-01T10:00:00Z", None),
        ("october-1", "2026-10-01T10:00:00Z", Some("october")),
        ("october-2", "2026-10-01T10:00:01Z", Some("october")),
        ("yesterday", "2026-11-16T10:00:00Z", None),
    ] {
        h.history.insert(&recorded(id, at, batch)).await.expect("insert");
    }
}

fn ids(entries: &[HistoryEntry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.id.as_str()).collect()
}

#[tokio::test]
async fn history_is_deleted_by_age_or_entirely_after_being_counted() {
    let h = harness().await;
    record_some_history(&h).await;
    let purge = |older_than_days, dry_run| h.api.history_purge(PurgeHistoryArgs { older_than_days, dry_run });

    assert_eq!(purge(Some(30), true).await.expect("count").removed, 3);
    assert_eq!(entries(&h).await.len(), 4, "counting deletes nothing");
    assert_eq!(purge(Some(30), false).await.expect("purge").removed, 3);
    assert_eq!(ids(&entries(&h).await), vec!["yesterday"]);

    for days in [0, 3651] {
        let refused = purge(Some(days), false).await.map(|_| ()).map_err(|error| error.code);
        assert_eq!(refused, Err(ErrorCode::InvalidInput), "{days} days");
    }
    assert_eq!(purge(None, true).await.expect("count").removed, 1);
    assert_eq!(purge(None, false).await.expect("purge all").removed, 1);
    assert!(entries(&h).await.is_empty());
    // The files themselves are not touched.
    assert_eq!(h.fs.text(&h.env, "/work/app/README.md").as_deref(), Some("# App\n"));
}

#[tokio::test]
async fn a_change_with_a_step_newer_than_the_cut_is_kept_whole() {
    let h = harness().await;
    for (id, at, batch) in [
        ("old-step", "2026-09-01T10:00:00Z", Some("straddles")),
        ("new-step", "2026-11-16T10:00:00Z", Some("straddles")),
        ("old-alone", "2026-09-01T10:00:00Z", None),
    ] {
        h.history.insert(&recorded(id, at, batch)).await.expect("insert");
    }
    let removed = h.api.history_purge(PurgeHistoryArgs { older_than_days: Some(30), dry_run: false }).await.expect("purge").removed;
    assert_eq!(removed, 1, "only the step that is not part of a newer change");
    let left = entries(&h).await;
    let mut left = ids(&left);
    left.sort_unstable();
    assert_eq!(left, vec!["new-step", "old-step"]);
}

#[tokio::test]
async fn the_list_never_cuts_a_change_in_the_middle() {
    let h = harness().await;
    for (id, at, batch) in [
        ("alone", "2026-10-01T10:00:00Z", None),
        ("big-1", "2026-11-01T10:00:00Z", Some("big")),
        ("big-2", "2026-11-01T10:00:01Z", Some("big")),
        ("big-3", "2026-11-01T10:00:02Z", Some("big")),
        ("big-4", "2026-11-01T10:00:03Z", Some("big")),
    ] {
        h.history.insert(&recorded(id, at, batch)).await.expect("insert");
    }
    let list = |limit| h.api.history_list(HistoryQuery { environment: None, path: None, search: None, feature: None, limit });
    // A limit of two would end inside the change; the rest of it is added.
    assert_eq!(ids(&list(2).await.expect("list")), vec!["big-4", "big-3", "big-2", "big-1"]);
    // A limit that ends between changes is left as it is.
    assert_eq!(ids(&list(4).await.expect("list")), vec!["big-4", "big-3", "big-2", "big-1"]);
    assert_eq!(ids(&list(5).await.expect("list")), vec!["big-4", "big-3", "big-2", "big-1", "alone"]);
}

#[tokio::test]
async fn a_chosen_retention_applies_when_the_app_starts_and_by_default_everything_is_kept() {
    let h = harness().await;
    record_some_history(&h).await;

    h.api.start_up().await;
    assert_eq!(entries(&h).await.len(), 4, "no retention chosen: everything is kept");

    h.api.prefs_set(PrefEntry { key: "history".into(), value: json!({ "keepDays": "a month" }) }).await.expect("stored");
    h.api.start_up().await;
    assert_eq!(entries(&h).await.len(), 4, "a value that cannot be used keeps everything");

    h.api.prefs_set(PrefEntry { key: "history".into(), value: json!({ "keepDays": 30 }) }).await.expect("stored");
    h.api.start_up().await;
    assert_eq!(ids(&entries(&h).await), vec!["yesterday"]);
}

// ---------------------------------------------------------------------------
// Permissions and empty folders
// ---------------------------------------------------------------------------

/// The permission bits of each named file of a folder.
async fn modes(h: &Harness, folder: &str) -> Vec<Option<u32>> {
    let mut modes = Vec::new();
    for relative in ["scripts/run.sh", "scripts/lib/util.py", "reference.md"] {
        modes.push(h.fs.mode(&h.env, &format!("{folder}/{relative}")).await.expect("mode"));
    }
    modes
}

#[tokio::test]
async fn a_script_stays_runnable_through_rename_copy_and_undo() {
    let h = harness().await;
    put_tree(&h, &skill("review"), &sample_skill());
    h.fs.set_mode(&h.env, &format!("{}/scripts/run.sh", skill("review")), 0o755);
    h.fs.set_mode(&h.env, &format!("{}/scripts/lib/util.py", skill("review")), 0o600);
    let expected = vec![Some(0o755), Some(0o600), Some(0o644)];

    let copy = h.api.docs_copy_folder(copy_args(&skill("review"), ConfigScope::User, "second")).await.expect("copy");
    assert_eq!(modes(&h, &skill("second")).await, expected);
    undo_all(&h, &copy.batch).await.expect("undo the copy");

    let moved = h.api.docs_rename(rename_args(&skill("review"), "audit")).await.expect("rename");
    assert_eq!(modes(&h, &skill("audit")).await, expected);
    let undone = undo_all(&h, &moved.batch).await.expect("undo the rename");
    assert_eq!(modes(&h, &skill("review")).await, expected);
    // Undoing the undo moves them again, permissions and all.
    undo_all(&h, &undone.batch.expect("a batch of its own")).await.expect("redo");
    assert_eq!(modes(&h, &skill("audit")).await, expected);
}

#[tokio::test]
async fn a_renamed_or_deleted_document_keeps_its_permissions() {
    let h = harness().await;
    let agent = "/home/me/.claude/agents/review.md";
    h.fs.put(&h.env, agent, "---\nname: review\ndescription: Reviews code\n---\n\nReview it.\n");
    h.fs.set_mode(&h.env, agent, 0o600);

    let moved = h
        .api
        .docs_rename(RenameDocArgs {
            environment: EnvironmentId::host(),
            project_root: Some(ROOT.into()),
            kind: DocKind::Agent,
            source: agent.into(),
            name: "audit".into(),
        })
        .await
        .expect("rename");
    assert_eq!(h.fs.mode(&h.env, &moved.file.path).await.expect("mode"), Some(0o600));

    // Restoring one deletion, not a whole change, keeps them too.
    let removal = moved.history_ids.last().expect("the removal").clone();
    h.api.history_restore(RestoreArgs { id: removal, base_revision: None, confirmed: false }).await.expect("restore");
    assert_eq!(h.fs.mode(&h.env, agent).await.expect("mode"), Some(0o600));
}

#[tokio::test]
async fn empty_folders_stay_behind_and_do_not_block_the_old_name() {
    let h = harness().await;
    let tree = sample_skill();
    put_tree(&h, &skill("review"), &tree);
    let empty = format!("{}/assets/icons", skill("review"));
    h.fs.put(&h.env, &format!("{empty}/gone"), "");
    h.fs.remove_file(&h.env, &format!("{empty}/gone")).await.expect("remove");

    h.api.docs_rename(rename_args(&skill("review"), "audit")).await.expect("rename");
    assert_eq!(h.fs.tree(&h.env, &skill("audit")), renamed(&tree, "audit"));
    assert!(h.fs.stat(&h.env, &empty).await.expect("stat").is_dir, "an empty folder is left where it was");

    // The old folder holds no file, so the name is free to go back to.
    h.api.docs_rename(rename_args(&skill("audit"), "review")).await.expect("rename back");
    assert_eq!(h.fs.tree(&h.env, &skill("review")), tree);

    // A folder with a file anywhere in it is still taken.
    h.fs.put(&h.env, &format!("{}/assets/note.txt", skill("taken")), "mine");
    let refused = h.api.docs_rename(rename_args(&skill("review"), "taken")).await.expect_err("taken");
    assert!(refused.message.contains("already exists"), "{}", refused.message);
}

// ---------------------------------------------------------------------------
// Skills, commands and agents that loosen protection
// ---------------------------------------------------------------------------

/// A skill that may use any command without asking.
fn loose_skill(name: &str) -> String {
    format!("---\nname: {name}\ndescription: Reviews code\nallowed-tools: Bash\n---\n\nReview it.\n")
}

async fn write(h: &Harness, path: &str, text: &str, confirmed: bool) -> Result<CommitResult, ErrorCode> {
    let file = FileRef { environment: EnvironmentId::host(), path: path.into() };
    let base_revision = h.api.config_read(file.clone()).await.expect("read").revision;
    let request = ChangeRequest { file, base_revision, change: FileChange::ReplaceText { text: text.into() } };
    let commit = CommitRequest { request, confirmed, feature: "documents".into(), summary: None };
    h.api.config_commit(commit).await.map_err(|error| error.code)
}

#[tokio::test]
async fn a_skill_command_or_agent_that_loosens_protection_is_saved_only_when_confirmed() {
    let h = harness().await;
    for path in [format!("{}/SKILL.md", skill("loose")), "/work/app/.claude/commands/loose.md".into(), "/home/me/.claude/agents/loose.md".into()] {
        let text = loose_skill("loose");
        assert_eq!(write(&h, &path, &text, false).await.map(|_| ()), Err(ErrorCode::ConfirmationRequired), "{path}");
        write(&h, &path, &text, true).await.expect("confirmed");
        // What the file on disk already allows is not asked about again.
        write(&h, &path, &format!("{text}Then stop.\n"), false).await.expect("an edit that adds nothing");
    }
    // The same text in a file Claude Code does not load by itself asks nothing.
    write(&h, "/work/app/CLAUDE.md", &loose_skill("loose"), false).await.expect("an ordinary file");
}

#[tokio::test]
async fn a_loose_skill_is_renamed_copied_at_its_level_and_put_back_without_a_question() {
    let h = harness().await;
    let mut tree = sample_skill();
    tree.insert("SKILL.md".into(), loose_skill("review").into_bytes());
    put_tree(&h, &skill("review"), &tree);

    h.api.docs_copy_folder(copy_args(&skill("review"), ConfigScope::User, "second")).await.expect("copy");
    let done = h.api.docs_rename(rename_args(&skill("review"), "audit")).await.expect("rename");
    assert!(!batch(&h, &done.batch).await.requires_confirmation);
    undo_all(&h, &done.batch).await.expect("undo all");
    assert_eq!(h.fs.tree(&h.env, &skill("review")), tree);
}

#[tokio::test]
async fn copying_a_loose_skill_to_another_level_asks_before_anything_is_written() {
    let h = harness().await;
    let mut tree = sample_skill();
    tree.insert("SKILL.md".into(), loose_skill("review").into_bytes());
    put_tree(&h, &skill("review"), &tree);
    let target = "/work/app/.claude/skills/shared";

    let mut args = copy_args(&skill("review"), ConfigScope::Project, "shared");
    let refused = h.api.docs_copy_folder(args.clone()).await.expect_err("asks first");
    assert_eq!(refused.code, ErrorCode::ConfirmationRequired);
    assert!(refused.detail.as_deref().is_some_and(|detail| detail.contains("`Bash`")), "{refused:?}");
    assert!(h.fs.tree(&h.env, target).is_empty());
    assert!(entries(&h).await.is_empty());

    args.confirmed = Some(true);
    h.api.docs_copy_folder(args).await.expect("confirmed copy");
    assert_eq!(h.fs.tree(&h.env, target).len(), tree.len());
}

#[tokio::test]
async fn what_two_files_of_a_copied_skill_let_happen_alike_is_said_once() {
    let h = harness().await;
    let mut tree = sample_skill();
    tree.insert("SKILL.md".into(), loose_skill("review").into_bytes());
    tree.insert("examples/SKILL.md".into(), loose_skill("review").into_bytes());
    put_tree(&h, &skill("review"), &tree);

    let refused = h.api.docs_copy_folder(copy_args(&skill("review"), ConfigScope::Project, "shared")).await.expect_err("asks first");
    let detail = refused.detail.expect("what is asked");
    assert_eq!(detail.matches("`Bash`").count(), 1, "{detail}");
}

#[tokio::test]
async fn bringing_back_a_deleted_loose_skill_is_asked_about() {
    let h = harness().await;
    let path = format!("{}/SKILL.md", skill("loose"));
    h.fs.put(&h.env, &path, &loose_skill("loose"));
    let file = FileRef { environment: EnvironmentId::host(), path };
    let base_revision = h.api.config_read(file.clone()).await.expect("read").revision;
    let request = ChangeRequest { file, base_revision, change: FileChange::Delete };
    let commit = CommitRequest { request, confirmed: false, feature: "documents".into(), summary: None };
    let deleted = h.api.config_commit(commit).await.expect("delete").history_id.expect("recorded");

    let detail = h.api.history_detail(IdArgs { id: deleted.clone() }).await.expect("detail");
    assert!(detail.restore_preview.requires_confirmation, "{:?}", detail.restore_preview.warnings);
    let restore = RestoreArgs { id: deleted, base_revision: None, confirmed: false };
    assert_eq!(h.api.history_restore(restore).await.map(|_| ()).map_err(|error| error.code), Err(ErrorCode::ConfirmationRequired));
}
