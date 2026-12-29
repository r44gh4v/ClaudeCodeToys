//! Profiles: named sets of settings that can be applied to a settings file.
//!
//! Applying a profile never replaces a file. It produces targeted edits for
//! exactly the keys the profile names (list entries are added, not
//! swapped), and those edits go through the normal preview and commit, so
//! the user sees the diff and any safety warning first.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use cct_contracts::dto::{
    ChangeRequest, ConfigScope, ExportedFile, FileChange, FileRef, ImportedProfile, Owner, Profile, ProfileCompareArgs, ProfileCompareRow, ProfileFinding,
    ProfileTarget, SaveProfileArgs, Severity,
};
use cct_contracts::error::{ApiError, ApiResult, ErrorCode};
use cct_domain::jsondoc::{JsonEdit, JsonPath, PathSeg, parse_json};
use cct_domain::redaction::{MASK, mask_credentials};
use cct_domain::scope::ClaudePaths;
use cct_domain::security::{Level, assess_settings_change};
use serde_json::{Value as Json, json};

use crate::config::ConfigService;
use crate::environments::EnvironmentService;
use crate::knowledge::Knowledge;
use crate::ports::{Clock, IdGen, ProfileRepo, ProjectRepo};
use crate::projects::registered_root;
use crate::values::SettingValues;

const MAX_PROFILE_BYTES: usize = 64 * 1024;

/// What marks a file as a profile written by this app.
const EXPORT_KIND: &str = "claudecodetoys.profile";
/// Raised when the file's layout changes in a way an older version cannot read.
const EXPORT_FORMAT: u64 = 1;
const EXPORT_FIELDS: [&str; 5] = ["kind", "formatVersion", "name", "description", "settings"];

/// A file name made from a profile's name: lowercase words joined by hyphens.
fn file_stem(name: &str) -> String {
    let mut stem = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            stem.push(c);
        } else if !stem.is_empty() && !stem.ends_with('-') {
            stem.push('-');
        }
    }
    let stem: String = stem.trim_end_matches('-').chars().take(40).collect();
    if stem.is_empty() { "profile".to_owned() } else { stem }
}

pub struct ProfileService {
    environments: Arc<EnvironmentService>,
    config: Arc<ConfigService>,
    repo: Arc<dyn ProfileRepo>,
    projects: Arc<dyn ProjectRepo>,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGen>,
    knowledge: Arc<Knowledge>,
    /// Profiles deleted since the app started, so that a delete can be taken
    /// back exactly, even one the rules would no longer let be saved.
    deleted: Mutex<HashMap<String, Profile>>,
}

fn built_in(id: &str, name: &str, description: &str, settings: Json) -> Profile {
    Profile { id: format!("builtin:{id}"), name: name.to_owned(), description: description.to_owned(), settings, owner: Owner::BuiltIn, updated_at: None }
}

/// Starting points shipped with the app. Each uses only documented keys.
pub fn built_in_profiles() -> Vec<Profile> {
    vec![
        built_in(
            "ask-first",
            "Ask first",
            "Claude asks before every edit and command, cannot read common secret files, and \"Skip all questions\" is unavailable.",
            json!({
                "permissions": {
                    "defaultMode": "default",
                    "deny": ["Read(./.env)", "Read(./.env.*)", "Read(./secrets/**)"],
                    "disableBypassPermissionsMode": "disable"
                }
            }),
        ),
        built_in(
            "plan-first",
            "Plan first",
            "Sessions start in plan mode: Claude reads and proposes a plan, and changes nothing until you approve it.",
            json!({ "permissions": { "defaultMode": "plan" } }),
        ),
        built_in(
            "fewer-prompts",
            "Fewer prompts for edits",
            "File edits are approved automatically and a few read-only git commands run without asking. Other commands still ask.",
            json!({
                "permissions": {
                    "defaultMode": "acceptEdits",
                    "allow": ["Bash(git status)", "Bash(git diff *)", "Bash(git log *)"]
                }
            }),
        ),
        built_in(
            "quiet",
            "Quiet terminal",
            "Hides spinner tips and turn durations and reduces animation.",
            json!({ "spinnerTipsEnabled": false, "showTurnDuration": false, "prefersReducedMotion": true }),
        ),
        built_in(
            "private",
            "Less sharing",
            "Turns off telemetry and error reporting, and keeps transcripts for a week instead of a month.",
            json!({ "cleanupPeriodDays": 7, "env": { "DISABLE_TELEMETRY": "1", "DISABLE_ERROR_REPORTING": "1" } }),
        ),
    ]
}

/// The maps whose entries are one value even when they are lists: a plugin's
/// list of versions is replaced, since adding to it would allow more than a
/// profile meant to.
fn is_one_value(map: &str) -> bool {
    map == "enabledPlugins"
}

/// Turns a settings fragment into targeted edits: objects are walked, list
/// entries are added one by one, everything else is set. An empty object or
/// list names nothing, so it changes nothing: setting it would wipe what the
/// file already has there.
pub fn edits_for(fragment: &Json) -> Vec<JsonEdit> {
    fn walk(value: &Json, path: &mut JsonPath, edits: &mut Vec<JsonEdit>) {
        match value {
            Json::Object(map) => {
                for (key, child) in map {
                    path.push(PathSeg::Key(key.clone()));
                    walk(child, path, edits);
                    path.pop();
                }
            }
            Json::Array(items) if !path.is_empty() && !matches!(&path[..], [PathSeg::Key(first), _] if is_one_value(first)) => {
                for item in items {
                    edits.push(JsonEdit::ArrayAdd { path: path.clone(), value: item.clone() });
                }
            }
            other if !path.is_empty() => edits.push(JsonEdit::Set { path: path.clone(), value: other.clone() }),
            _ => {}
        }
    }
    let mut edits = Vec::new();
    walk(fragment, &mut Vec::new(), &mut edits);
    edits
}

/// Each setting a fragment names, as `edits_for` walks it: objects are
/// entered, everything else is one setting.
fn settings_of(value: &Json) -> Vec<(Vec<String>, &Json)> {
    fn walk<'a>(value: &'a Json, path: &mut Vec<String>, out: &mut Vec<(Vec<String>, &'a Json)>) {
        match value {
            Json::Object(map) => map.iter().for_each(|(key, child)| {
                path.push(key.clone());
                walk(child, path, out);
                path.pop();
            }),
            Json::Array(items) if items.is_empty() => {}
            other if !path.is_empty() => out.push((path.clone(), other)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(value, &mut Vec::new(), &mut out);
    out
}

fn value_at<'a>(value: &'a Json, path: &[String]) -> Option<&'a Json> {
    path.iter().try_fold(value, |value, key| value.get(key))
}

/// Two settings values side by side. What is shown is masked; whether they
/// differ is judged from what is really there. With `applying`, the right side
/// is a settings file: only the profile's settings are listed, and a list
/// differs only when the file lacks one of the profile's entries.
pub(crate) fn compare_settings(left: &Json, right: &Json, applying: bool) -> Vec<ProfileCompareRow> {
    let (masked_left, masked_right) = (mask_credentials(left), mask_credentials(right));
    let mut paths: Vec<Vec<String>> = settings_of(left).into_iter().map(|(path, _)| path).collect();
    if !applying {
        for (path, _) in settings_of(right) {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
        .into_iter()
        .map(|path| {
            let (ours, theirs) = (value_at(left, &path), value_at(right, &path));
            let differs = match (ours, theirs) {
                (Some(Json::Array(ours)), Some(Json::Array(theirs))) if applying && !matches!(&path[..], [first, _] if is_one_value(first)) => {
                    ours.iter().any(|item| !theirs.contains(item))
                }
                _ => ours != theirs,
            };
            ProfileCompareRow {
                setting: path.join("."),
                left: value_at(&masked_left, &path).map(Json::to_string),
                right: value_at(&masked_right, &path).map(Json::to_string),
                differs,
            }
        })
        .collect()
}

/// How many values of `value` hold a credential.
pub(crate) fn credentials_in(value: &Json) -> usize {
    fn count(original: &Json, masked: &Json) -> usize {
        match (original, masked) {
            (Json::String(text), Json::String(masked)) => usize::from(masked == MASK && text != MASK),
            (Json::Array(items), Json::Array(masked)) => items.iter().zip(masked).map(|(item, masked)| count(item, masked)).sum(),
            (Json::Object(map), Json::Object(masked)) => map.iter().filter_map(|(key, child)| Some(count(child, masked.get(key)?))).sum(),
            _ => 0,
        }
    }
    count(value, &mask_credentials(value))
}

/// Removes every credential from a settings value, dropping the keys, and
/// the objects and lists that held nothing else. A hook or status line that
/// would lose part of what it runs goes as a whole.
pub(crate) fn without_secrets(value: &Json) -> Json {
    fn strip(original: &Json, masked: &Json) -> Option<Json> {
        match (original, masked) {
            (Json::String(_), Json::String(text)) if text == MASK => None,
            (Json::Object(map), Json::Object(masked_map)) => {
                let kept: serde_json::Map<String, Json> =
                    map.iter().filter_map(|(key, child)| strip(child, masked_map.get(key)?).map(|kept| (key.clone(), kept))).collect();
                let lost = |key: &str| map.contains_key(key) && map.get(key) != kept.get(key);
                let handler = map.get("type").is_some_and(Json::is_string) && ["command", "args", "prompt", "url", "headers", "input"].into_iter().any(lost);
                // A hook matcher whose hooks are all gone.
                let empty_group = map.get("hooks").is_some_and(Json::is_array) && !kept.contains_key("hooks");
                (!handler && !empty_group && (map.is_empty() || !kept.is_empty())).then_some(Json::Object(kept))
            }
            (Json::Array(items), Json::Array(masked_items)) => {
                let kept: Vec<Json> = items.iter().zip(masked_items).filter_map(|(item, masked_item)| strip(item, masked_item)).collect();
                (items.is_empty() || !kept.is_empty()).then_some(Json::Array(kept))
            }
            _ => Some(original.clone()),
        }
    }
    strip(value, &mask_credentials(value)).unwrap_or_else(|| Json::Object(serde_json::Map::new()))
}

/// The object that holds `value` at `path` and nothing else.
fn only(path: &[String], value: Json) -> Json {
    path.iter().rev().fold(value, |inner, key| Json::Object(serde_json::Map::from_iter([(key.clone(), inner)])))
}

/// What a setting could switch off in a file that has it on. Judging a
/// profile against nothing would not notice that it switches these off.
fn protected(path: &[String]) -> Json {
    let on = match path.join(".").as_str() {
        "sandbox.enabled" | "sandbox.failIfUnavailable" => json!(true),
        "permissions.disableBypassPermissionsMode" => json!("disable"),
        _ => return json!({}),
    };
    only(path, on)
}

/// What to say beside each setting of a profile: a value of the wrong shape or
/// outside its limits, a credential, and what the review of applying it would
/// point out, in the same words.
pub fn check_settings(values: &SettingValues, settings: &Json) -> Vec<ProfileFinding> {
    let mut findings: Vec<ProfileFinding> = values
        .problems(&json!({}), settings)
        .into_iter()
        .map(|(name, problem)| ProfileFinding {
            path: name.split('.').map(str::to_owned).collect(),
            severity: if problem.blocks() { Severity::Danger } else { Severity::Warning },
            code: problem.code().to_owned(),
            message: values.describe(name, &problem),
            blocks: problem.blocks(),
        })
        .collect();

    let masked = mask_credentials(settings);
    for (path, value) in settings_of(settings) {
        let holds_credential = value_at(&masked, &path) != Some(value);
        if holds_credential {
            findings.push(ProfileFinding {
                path: path.clone(),
                severity: Severity::Danger,
                code: "profile.credential".to_owned(),
                message: "This looks like a credential. Profiles are meant to be shared, so take it out and keep it in your own settings.".to_owned(),
                blocks: true,
            });
        }
        for assessment in assess_settings_change(&protected(&path), &only(&path, value.clone()), ConfigScope::User) {
            // Said above already, and more to the point: a profile may not hold it.
            if holds_credential && assessment.code == "env.credential" {
                continue;
            }
            findings.push(ProfileFinding {
                path: path.clone(),
                severity: match assessment.level {
                    Level::Info => Severity::Info,
                    Level::Warning => Severity::Warning,
                    Level::Danger => Severity::Danger,
                },
                code: assessment.code,
                message: assessment.message,
                blocks: false,
            });
        }
    }
    // A rule or a hook written twice is said once.
    let mut said: Vec<ProfileFinding> = Vec::new();
    for finding in findings {
        if !said.contains(&finding) {
            said.push(finding);
        }
    }
    said
}

impl ProfileService {
    pub fn new(
        environments: Arc<EnvironmentService>,
        config: Arc<ConfigService>,
        repo: Arc<dyn ProfileRepo>,
        projects: Arc<dyn ProjectRepo>,
        clock: Arc<dyn Clock>,
        ids: Arc<dyn IdGen>,
        knowledge: Arc<Knowledge>,
    ) -> Self {
        Self { environments, config, repo, projects, clock, ids, knowledge, deleted: Mutex::default() }
    }

    pub fn check(&self, settings: &Json) -> Vec<ProfileFinding> {
        check_settings(&self.knowledge.current().values, settings)
    }

    pub async fn list(&self) -> ApiResult<Vec<Profile>> {
        let mut profiles = built_in_profiles();
        let mut saved = self.repo.list().await?;
        saved.sort_by_key(|a| a.name.to_lowercase());
        profiles.extend(saved);
        Ok(profiles)
    }

    async fn find(&self, id: &str) -> ApiResult<Profile> {
        if let Some(profile) = built_in_profiles().into_iter().find(|profile| profile.id == id) {
            return Ok(profile);
        }
        self.repo.get(id).await?.ok_or_else(|| ApiError::not_found("That profile no longer exists."))
    }

    pub async fn save(&self, args: &SaveProfileArgs) -> ApiResult<Profile> {
        let name = args.name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(ApiError::invalid("Give the profile a name of up to 60 characters."));
        }
        if !args.settings.is_object() {
            return Err(ApiError::invalid("A profile must be a JSON object of settings."));
        }
        if args.settings.to_string().len() > MAX_PROFILE_BYTES {
            return Err(ApiError::invalid("That profile is too large."));
        }
        if credentials_in(&args.settings) > 0 {
            return Err(ApiError::blocked(
                "This profile contains what looks like a credential. Profiles are meant to be shared, so remove it and keep credentials in your own settings.",
            ));
        }
        if let Some(wrong) = self.check(&args.settings).into_iter().find(|finding| finding.blocks) {
            return Err(ApiError::invalid(wrong.message));
        }
        let id = match &args.id {
            Some(id) if id.starts_with("builtin:") => {
                return Err(ApiError::new(ErrorCode::PermissionDenied, "Built-in profiles cannot be changed. Duplicate it first."));
            }
            Some(id) => {
                self.repo.get(id).await?.ok_or_else(|| ApiError::not_found("That profile no longer exists."))?;
                id.clone()
            }
            None => self.ids.new_id(),
        };
        let profile = Profile {
            id,
            name: name.to_owned(),
            description: args.description.trim().chars().take(300).collect(),
            settings: args.settings.clone(),
            owner: Owner::User,
            updated_at: Some(self.clock.now()),
        };
        self.repo.upsert(&profile).await?;
        Ok(profile)
    }

    pub async fn delete(&self, id: &str) -> ApiResult<()> {
        if id.starts_with("builtin:") {
            return Err(ApiError::new(ErrorCode::PermissionDenied, "Built-in profiles cannot be deleted."));
        }
        let gone = self.repo.get(id).await?;
        self.repo.remove(id).await?;
        if let Some(profile) = gone {
            self.deleted.lock().unwrap_or_else(PoisonError::into_inner).insert(profile.id.clone(), profile);
        }
        Ok(())
    }

    pub async fn restore(&self, id: &str) -> ApiResult<Profile> {
        let profile = self.deleted.lock().unwrap_or_else(PoisonError::into_inner).get(id).cloned();
        let profile = profile.ok_or_else(|| ApiError::not_found("That profile can no longer be brought back."))?;
        self.repo.upsert(&profile).await?;
        self.deleted.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
        Ok(profile)
    }

    async fn target_file(&self, target: &ProfileTarget) -> ApiResult<FileRef> {
        if !target.scope.is_writable() {
            return Err(ApiError::unsupported("Managed settings are set by your organisation and cannot be changed here."));
        }
        let env = self.environments.ready(&target.environment).await?;
        let root = match &target.project_root {
            Some(root) => Some(registered_root(&*self.projects, &env, root).await?),
            None => None,
        };
        let path = ClaudePaths::new(&env)
            .settings_file(target.scope, root.as_deref())
            .ok_or_else(|| ApiError::invalid("Choose a project to apply a profile to its settings."))?;
        Ok(FileRef { environment: env.id, path })
    }

    pub async fn compare(&self, args: &ProfileCompareArgs) -> ApiResult<Vec<ProfileCompareRow>> {
        let profile = self.find(&args.id).await?;
        if let Some(other) = &args.other_id {
            return Ok(compare_settings(&profile.settings, &self.find(other).await?.settings, false));
        }
        let target = ProfileTarget { id: args.id.clone(), environment: args.environment.clone(), project_root: args.project_root.clone(), scope: args.scope };
        let state = self.config.read(&self.target_file(&target).await?).await?;
        let current = if state.exists {
            parse_json(&state.text)
                .map_err(|error| ApiError::invalid(format!("That settings file is not valid JSON, so it cannot be compared: {error}")))?
                .value
        } else {
            json!({})
        };
        Ok(compare_settings(&profile.settings, &current, true))
    }

    /// The change that applies a profile. The caller previews and commits it.
    pub async fn plan(&self, target: &ProfileTarget) -> ApiResult<ChangeRequest> {
        let profile = self.find(&target.id).await?;
        let file = self.target_file(target).await?;
        let state = self.config.read(&file).await?;
        Ok(ChangeRequest { file: state.file, base_revision: state.revision, change: FileChange::JsonEdits { edits: edits_for(&profile.settings) } })
    }

    /// A profile as the text of a file to share. Credentials cannot be
    /// saved in a profile, and are left out here again in case one is.
    pub async fn export(&self, id: &str) -> ApiResult<ExportedFile> {
        let profile = self.find(id).await?;
        let left_out = credentials_in(&profile.settings);
        let document = json!({
            "kind": EXPORT_KIND,
            "formatVersion": EXPORT_FORMAT,
            "name": profile.name,
            "description": profile.description,
            "settings": without_secrets(&profile.settings),
        });
        let mut text = serde_json::to_string_pretty(&document).map_err(|error| ApiError::invalid(error.to_string()))?;
        text.push('\n');
        Ok(ExportedFile { name: format!("{}.profile.json", file_stem(&profile.name)), text, left_out: u32::try_from(left_out).unwrap_or(u32::MAX) })
    }

    /// Reads a profile from the text of a file. Nothing is saved: the result
    /// is a draft the user checks, and applying it later is reviewed like
    /// any other change. A plain settings file is accepted too.
    pub fn import(text: &str) -> ApiResult<ImportedProfile> {
        if text.len() > MAX_PROFILE_BYTES * 2 {
            return Err(ApiError::invalid("That file is too large to be a profile."));
        }
        let value = parse_json(text).map_err(|error| ApiError::invalid(format!("That file is not valid JSON: {error}")))?.value;
        let Json::Object(map) = value else {
            return Err(ApiError::invalid("A profile file holds a JSON object, written between { and }."));
        };
        let mut notes = Vec::new();
        let text_of = |key: &str, limit: usize| map.get(key).and_then(Json::as_str).unwrap_or_default().trim().chars().take(limit).collect::<String>();

        let (name, description, settings) = match map.get("kind").and_then(Json::as_str) {
            Some(EXPORT_KIND) => {
                if map.get("formatVersion").and_then(Json::as_u64).unwrap_or(EXPORT_FORMAT) > EXPORT_FORMAT {
                    notes.push(
                        "This file was written by a newer version of ClaudeCodeToys. What this version understands was read; check it before saving."
                            .to_owned(),
                    );
                }
                let unknown: Vec<&str> = map.keys().map(String::as_str).filter(|key| !EXPORT_FIELDS.contains(key)).collect();
                if !unknown.is_empty() {
                    notes.push(format!("Not understood, and left out: {}.", unknown.join(", ")));
                }
                let settings = map
                    .get("settings")
                    .filter(|settings| settings.is_object())
                    .cloned()
                    .ok_or_else(|| ApiError::invalid("This profile file has no settings in it."))?;
                (text_of("name", 60), text_of("description", 300), settings)
            }
            Some(kind) if kind.starts_with("claudecodetoys.") => {
                return Err(ApiError::invalid(format!("This is a ClaudeCodeToys file of another kind ({kind}), not a profile.")));
            }
            _ => {
                notes.push(
                    "This is a plain settings file, so every setting in it became part of the profile. Remove the ones you do not want it to set.".to_owned(),
                );
                (String::new(), String::new(), Json::Object(map.clone()))
            }
        };

        let dropped = credentials_in(&settings);
        let mut settings = without_secrets(&settings);
        if let Some(map) = settings.as_object_mut() {
            map.shift_remove("$schema");
        }
        match dropped {
            0 => {}
            1 => notes.push("One value that looked like a credential was left out.".to_owned()),
            many => notes.push(format!("{many} values that looked like credentials were left out.")),
        }
        Ok(ImportedProfile { profile: Profile { id: String::new(), name, description, settings, owner: Owner::User, updated_at: None }, notes })
    }

    /// The current content of a settings file as a new, unsaved profile.
    pub async fn capture(&self, target: &ProfileTarget) -> ApiResult<Profile> {
        let file = self.target_file(target).await?;
        let state = self.config.read(&file).await?;
        let value = if state.exists {
            parse_json(&state.text)
                .map_err(|error| ApiError::invalid(format!("That settings file is not valid JSON, so it cannot be captured: {error}")))?
                .value
        } else {
            json!({})
        };
        let left_out = if credentials_in(&value) > 0 { " What looked like a credential was left out." } else { "" };
        let mut settings = without_secrets(&value);
        if let Some(map) = settings.as_object_mut() {
            map.shift_remove("$schema");
        }
        let from = match target.scope {
            ConfigScope::User => "your settings, in every project",
            ConfigScope::Project => "the project's settings",
            ConfigScope::Local => "your settings for one project",
            ConfigScope::Managed => "your organisation's settings",
        };
        Ok(Profile {
            id: String::new(),
            name: String::new(),
            description: format!("Copied from {from}.{left_out}"),
            settings,
            owner: Owner::User,
            updated_at: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cct_domain::jsondoc::{apply_edits, key_path};
    use cct_domain::security::assess_settings_change;

    #[test]
    fn fragments_become_targeted_edits() {
        let edits = edits_for(&json!({
            "model": "opus",
            "permissions": { "defaultMode": "plan", "allow": ["Read", "Edit"] },
            "env": { "A": "1" },
            "empty": {},
            "noList": []
        }));
        assert_eq!(
            edits,
            vec![
                JsonEdit::Set { path: key_path(&["model"]), value: json!("opus") },
                JsonEdit::Set { path: key_path(&["permissions", "defaultMode"]), value: json!("plan") },
                JsonEdit::ArrayAdd { path: key_path(&["permissions", "allow"]), value: json!("Read") },
                JsonEdit::ArrayAdd { path: key_path(&["permissions", "allow"]), value: json!("Edit") },
                JsonEdit::Set { path: key_path(&["env", "A"]), value: json!("1") },
            ]
        );
    }

    #[test]
    fn applying_a_profile_keeps_unrelated_settings() {
        let existing = "{\n  \"model\": \"opus\",\n  \"permissions\": {\n    \"allow\": [\"Bash(npm test)\"],\n    \"deny\": [\"Read(./.env)\"]\n  },\n  \"custom\": true\n}\n";
        let profile = built_in_profiles().into_iter().find(|p| p.id == "builtin:fewer-prompts").expect("profile");
        let outcome = apply_edits(existing, &edits_for(&profile.settings)).expect("applies");
        assert_eq!(outcome.value["model"], json!("opus"));
        assert_eq!(outcome.value["custom"], json!(true));
        assert_eq!(outcome.value["permissions"]["deny"], json!(["Read(./.env)"]));
        assert_eq!(outcome.value["permissions"]["allow"], json!(["Bash(npm test)", "Bash(git status)", "Bash(git diff *)", "Bash(git log *)"]));
        assert_eq!(outcome.value["permissions"]["defaultMode"], json!("acceptEdits"));
    }

    #[test]
    fn built_ins_are_valid_and_never_need_a_danger_confirmation() {
        let profiles = built_in_profiles();
        let ids: std::collections::HashSet<&str> = profiles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids.len(), profiles.len());
        for profile in &profiles {
            assert!(profile.settings.is_object(), "{}", profile.id);
            assert_eq!(credentials_in(&profile.settings), 0, "{}", profile.id);
            let outcome = apply_edits("{}", &edits_for(&profile.settings)).expect("applies to an empty file");
            let findings = assess_settings_change(&json!({}), &outcome.value, ConfigScope::User);
            assert!(findings.iter().all(|f| f.level != cct_domain::security::Level::Danger), "{} raises a danger warning: {findings:?}", profile.id);
        }
    }

    #[test]
    fn file_names_come_from_profile_names() {
        assert_eq!(file_stem("Team defaults"), "team-defaults");
        assert_eq!(file_stem("  Fewer prompts / for edits!  "), "fewer-prompts-for-edits");
        assert_eq!(file_stem("../../etc"), "etc");
        assert_eq!(file_stem("Ünïcödé 2"), "ünïcödé-2");
        assert_eq!(file_stem("***"), "profile");
        assert_eq!(file_stem(&"a".repeat(90)).len(), 40);
    }

    #[test]
    fn a_profile_file_is_read_as_a_draft() {
        let file = r#"{ "kind": "claudecodetoys.profile", "formatVersion": 1, "name": " Team defaults ", "description": "Shared", "settings": { "model": "opus", "permissions": { "deny": ["Read(./.env)"] } } }"#;
        let imported = ProfileService::import(file).expect("import");
        assert_eq!((imported.profile.id.as_str(), imported.profile.name.as_str(), imported.profile.description.as_str()), ("", "Team defaults", "Shared"));
        assert_eq!(imported.profile.settings, json!({ "model": "opus", "permissions": { "deny": ["Read(./.env)"] } }));
        assert_eq!(imported.profile.owner, Owner::User);
        assert!(imported.notes.is_empty(), "{:?}", imported.notes);
    }

    #[test]
    fn imports_say_what_was_left_out_and_never_keep_a_credential() {
        // From a newer version, with a field this version does not know and a token inside.
        let newer = r#"{ "kind": "claudecodetoys.profile", "formatVersion": 9, "name": "N", "settings": { "env": { "GITHUB_TOKEN": "ghp_abcdefghijklmnopqrstuvwxyz0123456789", "MODE": "x" } }, "icon": "star" }"#;
        let imported = ProfileService::import(newer).expect("import");
        assert_eq!(imported.profile.settings, json!({ "env": { "MODE": "x" } }));
        assert_eq!(imported.notes.len(), 3, "{:?}", imported.notes);
        assert!(imported.notes[0].contains("newer version"));
        assert!(imported.notes[1].contains("icon"));
        assert!(imported.notes[2].starts_with("One value"));

        // A plain settings file becomes a profile of everything in it, minus the schema line.
        let plain = ProfileService::import(r#"{ "$schema": "https://example.com/s.json", "model": "opus", "kind": "something-else" }"#).expect("import");
        assert_eq!(plain.profile.settings, json!({ "model": "opus", "kind": "something-else" }));
        assert!(plain.notes[0].contains("plain settings file"));
    }

    #[test]
    fn files_that_are_not_profiles_are_refused() {
        for (file, expected) in [
            ("not json", "not valid JSON"),
            ("[1, 2]", "JSON object"),
            (r#"{ "kind": "claudecodetoys.theme", "tokens": {} }"#, "another kind"),
            (r#"{ "kind": "claudecodetoys.profile", "settings": "nope" }"#, "no settings"),
        ] {
            let error = ProfileService::import(file).expect_err(file);
            assert!(error.message.contains(expected), "{file}: {}", error.message);
        }
        assert!(ProfileService::import(&format!("{{\"a\": \"{}\"}}", "x".repeat(MAX_PROFILE_BYTES * 2))).is_err(), "too large");
    }

    #[test]
    fn secrets_are_dropped_when_capturing() {
        let value = json!({
            "model": "opus",
            "env": { "GITHUB_TOKEN": "ghp_abcdefghijklmnopqrstuvwxyz0123456789", "NODE_ENV": "dev" },
            "apiKeyHelper": "/bin/key",
            "list": ["plain", "sk-ant-api03-abcdefghijklmnop"]
        });
        let cleaned = without_secrets(&value);
        assert_eq!(cleaned, json!({"model": "opus", "env": {"NODE_ENV": "dev"}, "apiKeyHelper": "/bin/key", "list": ["plain"]}));

        // A container that held only credentials goes with them.
        let only_secrets = json!({ "env": { "GITHUB_TOKEN": "ghp_abcdefghijklmnopqrstuvwxyz0123456789" }, "a": { "b": ["sk-ant-api03-abcdefghijklmnop"] } });
        assert_eq!(without_secrets(&only_secrets), json!({}));
    }
}
