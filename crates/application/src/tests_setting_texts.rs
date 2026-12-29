//! The plain title and sentence of each setting: every one has them, they
//! keep to their rules, and they reach the list however it was made.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use cct_contracts::ApiHandler;
use cct_contracts::dto::{AppInfo, CapabilityEntry, CapabilityKind, EnvironmentId, OsFamily, RegistryQuery};
use cct_domain::registry::convert::entries_from_schema;
use cct_domain::registry::{REMOVED_NOTE, merge_entries};

use crate::knowledge::{ReferenceData, setting_texts};
use crate::ports::RegistryRepo;
use crate::testing::*;
use crate::{AppApi, Ports};

/// Bundled settings that deliberately have no text, each with the reason. A
/// setting belongs here only while what it does is not clear enough to say.
const WITHOUT_TEXT: &[(&str, &str)] = &[];

/// Names a sentence may spell with a capital inside a title.
const PROPER_NOUNS: &[&str] =
    &["Anthropic", "AWS", "Claude", "Control", "Cowork", "Escape", "Git", "Google", "Chrome", "Mac", "MCP", "Remote", "SOCKS", "SSH", "Vim", "Windows", "WSL"];

/// Every setting the bundled facts know.
fn bundled_settings() -> BTreeSet<String> {
    let knowledge = ReferenceData::bundled();
    merge_entries(vec![knowledge.documented.entries.clone(), entries_from_schema(&knowledge.schema, "2026-01-01T00:00:00Z")])
        .into_iter()
        .filter(|entry| entry.kind == CapabilityKind::Setting)
        .map(|entry| entry.name)
        .collect()
}

#[test]
fn every_bundled_setting_has_a_title_and_a_summary() {
    let settings = bundled_settings();
    let missing: Vec<&str> =
        settings.iter().map(String::as_str).filter(|key| setting_texts().get(key).is_none() && !WITHOUT_TEXT.iter().any(|(listed, _)| listed == key)).collect();
    assert!(missing.is_empty(), "write a title and summary in data/setting-texts.json for: {missing:?}");
    for (key, reason) in WITHOUT_TEXT {
        assert!(settings.contains(*key) && setting_texts().get(key).is_none() && !reason.is_empty(), "{key} does not belong in the list");
    }
    let unknown: Vec<&str> = setting_texts().iter().map(|(key, _)| key).filter(|key| !settings.contains(*key)).collect();
    assert!(unknown.is_empty(), "texts for settings the facts do not know: {unknown:?}");
}

#[test]
fn titles_and_summaries_keep_to_their_rules() {
    // Key names that cannot be mistaken for ordinary words.
    let keys: Vec<String> = bundled_settings().into_iter().filter(|key| key.contains(['.', '_']) || key.chars().any(char::is_uppercase)).collect();
    let mut problems = Vec::new();
    let mut titles: HashMap<String, &str> = HashMap::new();
    for (key, text) in setting_texts().iter() {
        let words: Vec<&str> = text.title.split_whitespace().collect();
        if !(2..=5).contains(&words.len()) {
            problems.push(format!("{key}: the title is not 2 to 5 words"));
        }
        let capital = |word: &&str| word.trim_start_matches(|c: char| !c.is_alphanumeric()).starts_with(char::is_uppercase);
        let named = |word: &str| PROPER_NOUNS.contains(&word.split(['\'', '-', ':']).next().unwrap_or(word));
        // A name in quotation marks, such as a choice as it is shown, keeps its own capital.
        let outside: String = text.title.split('"').step_by(2).collect();
        if !words.first().is_some_and(capital) || outside.split_whitespace().skip(1).any(|word| capital(&word) && !named(word)) {
            problems.push(format!("{key}: the title is not in sentence case"));
        }
        if let Some(other) = titles.insert(text.title.to_lowercase(), key) {
            problems.push(format!("{key} and {other} have the same title"));
        }

        let summary = &text.summary;
        if summary.chars().count() > 100 {
            problems.push(format!("{key}: the summary is longer than 100 characters"));
        }
        // One sentence, or two when the second is the warning.
        if !summary.ends_with('.') || summary.matches(". ").count() > 1 {
            problems.push(format!("{key}: the summary is not a sentence"));
        }
        for (what, said) in [("title", &text.title), ("summary", summary)] {
            let lower = said.to_lowercase();
            let version = said.as_bytes().windows(3).any(|w| w[0].is_ascii_digit() && w[1] == b'.' && w[2].is_ascii_digit());
            if version || lower.contains("version 2") {
                problems.push(format!("{key}: the {what} has a version number"));
            }
            if ["http", "www.", ".com", ".ai", ".org", ".md"].iter().any(|part| lower.contains(part)) {
                problems.push(format!("{key}: the {what} has a link"));
            }
            if lower.contains("whether to") {
                problems.push(format!("{key}: the {what} says \"whether to\""));
            }
            let named: Vec<&str> = said.split(|c: char| !(c.is_alphanumeric() || c == '.' || c == '_')).map(|word| word.trim_end_matches('.')).collect();
            if let Some(found) = keys.iter().find(|key| named.contains(&key.as_str())) {
                problems.push(format!("{key}: the {what} names the key {found}"));
            }
        }
    }
    problems.sort();
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn a_setting_the_facts_call_dead_is_titled_old_and_says_it_does_nothing() {
    let dead: Vec<String> = ReferenceData::bundled()
        .documented
        .entries
        .iter()
        .filter(|entry| entry.kind == CapabilityKind::Setting && entry.deprecated.as_deref() == Some(REMOVED_NOTE))
        .map(|entry| entry.name.clone())
        .collect();
    assert!(dead.iter().any(|key| key == "skipAutoPermissionPrompt"), "{dead:?}");
    for key in &dead {
        let text = setting_texts().get(key).expect("text");
        assert!(text.title.starts_with("Old "), "{key}: {}", text.title);
        assert!(text.summary.starts_with("No longer does anything"), "{key}: {}", text.summary);
    }
}

/// A short sentence easily promises more than a setting does. These have to
/// keep saying what a person does not get, or gives up.
#[test]
fn a_summary_does_not_leave_out_what_a_person_would_be_surprised_by() {
    for (key, said) in [
        ("sandbox.enabled", "still read most of your files"),
        ("sandbox.network.allowLocalBinding", "weakens the sandbox"),
        ("sandbox.network.allowMachLookup", "outside the sandbox"),
        ("sandbox.network.httpProxyPort", "website lists stop applying"),
        ("sandbox.network.socksProxyPort", "website lists stop applying"),
        ("permissions.blockReadsOutsideWorkingDirectories", "shell commands"),
        ("permissions.blockWritesOutsideWorkingDirectories", "commands still can"),
        ("cleanupPeriodDays", "desktop app chats are kept longer"),
        ("desktopSessionCleanupPeriodDays", "never shorter"),
        ("alwaysThinkingEnabled", "already on"),
        ("autoMemoryEnabled", "unless you turn this off"),
        ("enableArtifact", "unless you say no"),
        ("autoInstallIdeExtension", "/ide"),
        ("worktree.baseRef", "local commit"),
        ("advisorModel", "retired"),
    ] {
        let summary = &setting_texts().get(key).expect("text").summary;
        assert!(summary.contains(said), "{key} no longer says \"{said}\": {summary}");
    }
}

/// The long description of a setting names a starting mode the way the pages
/// do, with the value that is written in the file beside it.
#[tokio::test]
async fn a_long_description_names_a_starting_mode_plainly() {
    let view = app(Arc::new(MemoryFs::new()), Arc::new(MemoryRegistry::default())).registry_get(settings_query()).await.expect("list");
    let modes = &named(&view.entries, "permissions.defaultMode").description;
    for (plain, value) in [("Ask first", "default"), ("Accept edits", "acceptEdits"), ("Plan only", "plan"), ("Skip all questions", "bypassPermissions")] {
        assert!(modes.contains(&format!("{plain} (`{value}`)")), "{modes}");
    }
    for entry in &view.entries {
        for value in ["acceptEdits", "bypassPermissions", "dontAsk"] {
            let bare = entry.description.replace(&format!("(`{value}`)"), "");
            assert!(!bare.contains(value), "{} shows {value}: {}", entry.name, entry.description);
        }
    }
}

fn app(fs: Arc<MemoryFs>, registry: Arc<MemoryRegistry>) -> AppApi {
    AppApi::new(
        AppInfo {
            name: "ClaudeCodeToys".into(),
            version: "0.0.0-test".into(),
            contract_version: cct_contracts::CONTRACT_VERSION.into(),
            os: OsFamily::Linux,
            data_dir: "/data".into(),
            log_dir: "/logs".into(),
            debug_build: true,
            install: cct_contracts::dto::InstallInfo::from_channel(cct_contracts::dto::InstallChannel::Dev),
        },
        Ports {
            fs,
            runner: Arc::new(ScriptedRunner::new()),
            probe: Arc::new(FixedProbe::new(vec![linux_env()], &[])),
            clock: Arc::new(StepClock::default()),
            ids: Arc::new(SequentialIds::default()),
            opener: Arc::new(RecordingOpener::default()),
            saver: Arc::new(RecordingSaver::default()),
            window: Arc::new(crate::testing::RecordingWindow::default()),
            app_files: Arc::new(MemoryAppFiles::new()),
            fetcher: Arc::new(FakeFetcher::default()),
            store: Arc::new(FakeStore::default()),
            history: Arc::new(MemoryHistory::default()),
            prefs: Arc::new(MemoryPrefs::default()),
            projects: Arc::new(MemoryProjects::default()),
            registry,
            profiles: Arc::new(MemoryProfiles::default()),
        },
    )
}

fn settings_query() -> RegistryQuery {
    RegistryQuery { environment: EnvironmentId::host(), kinds: vec![CapabilityKind::Setting] }
}

fn named<'a>(entries: &'a [CapabilityEntry], name: &str) -> &'a CapabilityEntry {
    entries.iter().find(|entry| entry.name == name).unwrap_or_else(|| panic!("{name} is not listed"))
}

#[tokio::test]
async fn the_list_gives_a_setting_its_title_and_summary_and_keeps_the_rest() {
    let fs = Arc::new(MemoryFs::new());
    fs.put(&linux_env(), "/home/me/.claude/settings.json", r#"{ "madeUpByMe": true }"#);
    let view = app(fs, Arc::new(MemoryRegistry::default())).registry_get(settings_query()).await.expect("list");

    let model = named(&view.entries, "model");
    let text = setting_texts().get("model").expect("text");
    assert_eq!(model.title.as_deref(), Some(text.title.as_str()));
    assert_eq!(model.summary.as_deref(), Some(text.summary.as_str()));
    let schema = entries_from_schema(&ReferenceData::bundled().schema, "2026-01-01T00:00:00Z");
    assert_eq!(model.description, named(&schema, "model").description, "the long description stays");

    let unknown = named(&view.entries, "madeUpByMe");
    assert!(unknown.title.is_none() && unknown.summary.is_none());
}

#[tokio::test]
async fn a_list_kept_from_before_the_texts_gets_them_when_it_is_read() {
    let registry = Arc::new(MemoryRegistry::default());
    app(Arc::new(MemoryFs::new()), registry.clone()).registry_get(settings_query()).await.expect("first");
    let mut kept = registry.latest(&EnvironmentId::host()).await.expect("repo").expect("saved");
    kept.data_stamp = "an older app".to_owned();
    kept.entries.iter_mut().for_each(|entry| (entry.title, entry.summary) = (None, None));
    registry.save(&EnvironmentId::host(), &kept).await.expect("save");

    // Before anything is discovered again, the kept list is what is shown.
    let view = app(Arc::new(MemoryFs::new()), registry).registry_bundled(settings_query()).await.expect("kept");
    assert!(named(&view.entries, "model").title.is_some() && named(&view.entries, "model").summary.is_some());
}
