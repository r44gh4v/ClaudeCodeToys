//! Change history: restoring one change or a change of several files, and
//! deleting what the user no longer wants kept.

use std::sync::Arc;

use cct_contracts::dto::{
    BatchRestoreResult, ChangePreview, ChangeRequest, CommitRequest, CommitResult, FileChange, FileRef, FileState, HistoryBatch, HistoryBatchStep,
    HistoryDetail, HistoryEntry, HistoryKind, HistoryQuery, PurgeCount, PurgeHistoryArgs, PurgeResult, RestoreArgs, RestoreBatchArgs,
};
use cct_contracts::error::{ApiError, ApiResult, ErrorCode};
use cct_domain::frontmatter;
use cct_domain::history::{RETENTION_PREF, check_days, days_before, retention_days};
use cct_domain::redaction::secret_strings;

use crate::config::{ConfigService, history_diff, revision_of};
use crate::ports::{Clock, HistoryRecord, HistoryRepo, PrefRepo};

/// The most entries one request can list. The page asks for more a step at a time.
const MAX_LISTED: u32 = 100_000;

pub struct HistoryService {
    config: Arc<ConfigService>,
    repo: Arc<dyn HistoryRepo>,
    clock: Arc<dyn Clock>,
}

/// One file of a batch: how the batch found it, how it left it, and how it
/// is now.
struct BatchFile {
    file: FileRef,
    /// Content before the batch's first step on this file.
    initial: Option<String>,
    /// Content after its last step.
    last: Option<String>,
    /// The file as it is now, or why it cannot be read.
    current: ApiResult<FileState>,
}

impl BatchFile {
    fn now(&self) -> Option<Option<&str>> {
        self.current.as_ref().ok().map(|state| state.exists.then_some(state.text.as_str()))
    }

    /// Already as it was before the batch: undoing has nothing to do here.
    fn settled(&self) -> bool {
        self.now() == Some(self.initial.as_deref())
    }

    fn changed_since(&self) -> bool {
        self.now() != Some(self.last.as_deref())
    }

    /// The batch made this file and it still holds what the batch left in
    /// it, so removing it only returns to how things were before. That needs
    /// no confirmation, even for a settings file that protects something.
    fn only_added(&self) -> bool {
        self.initial.is_none() && !self.changed_since()
    }
}

struct BatchPlan {
    records: Vec<HistoryRecord>,
    files: Vec<BatchFile>,
    state: String,
}

impl BatchPlan {
    fn file(&self, file: &FileRef) -> Option<&BatchFile> {
        self.files.iter().find(|candidate| candidate.file == *file)
    }

    /// What the files of the batch hold now. Undoing a rename or a move puts
    /// this content back where it was, which lets nothing new happen.
    fn on_disk(&self) -> Vec<String> {
        self.files.iter().filter_map(|file| file.current.as_ref().ok()).filter(|state| state.exists).map(|state| state.text.clone()).collect()
    }
}

fn holds_secrets(text: &str) -> bool {
    frontmatter::holds_credentials(text) || cct_domain::jsondoc::parse_json(text).is_ok_and(|parsed| !secret_strings(&parsed.value).is_empty())
}

/// A restore preview that says why there can be none.
fn cannot_restore(file: &FileRef, error: ApiError) -> ChangePreview {
    ChangePreview {
        file: file.clone(),
        diff: history_diff(&file.path, None, None),
        warnings: Vec::new(),
        problems: vec![error.message],
        requires_confirmation: false,
        loosens_protection: false,
        unchanged: false,
        creates_file: false,
        reformatted: false,
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

impl HistoryService {
    pub fn new(config: Arc<ConfigService>, repo: Arc<dyn HistoryRepo>, clock: Arc<dyn Clock>) -> Self {
        Self { config, repo, clock }
    }

    pub async fn list(&self, query: &HistoryQuery) -> ApiResult<Vec<HistoryEntry>> {
        let mut query = query.clone();
        query.limit = query.limit.clamp(1, MAX_LISTED);
        query.search = query.search.as_deref().map(str::trim).filter(|text| !text.is_empty()).map(|text| text.chars().take(200).collect());
        let mut entries = self.repo.list(&query).await?;
        // The limit counts entries, but one change can have hundreds of steps.
        // The oldest change in the list is completed, so the page never shows
        // part of a change with a wrong number of steps.
        if query.path.is_none()
            && let Some(batch) = entries.last().and_then(|entry| entry.batch.clone())
        {
            let mut older: Vec<HistoryEntry> = self
                .repo
                .batch(&batch)
                .await?
                .into_iter()
                .map(|record| record.entry)
                .filter(|entry| query.environment.as_ref().is_none_or(|environment| entry.file.environment == *environment))
                .filter(|entry| !entries.iter().any(|known| known.id == entry.id))
                .collect();
            // Steps come in the order they were recorded; the list is newest first.
            older.reverse();
            entries.extend(older);
        }
        Ok(entries)
    }

    async fn record(&self, id: &str) -> ApiResult<HistoryRecord> {
        self.repo.get(id).await?.ok_or_else(|| ApiError::not_found("That history entry no longer exists."))
    }

    /// The change that undoes a recorded change: put back what was there.
    fn undo_change(record: &HistoryRecord) -> FileChange {
        match &record.before {
            Some(text) => FileChange::ReplaceText { text: text.clone() },
            None => FileChange::Delete,
        }
    }

    pub async fn detail(&self, id: &str) -> ApiResult<HistoryDetail> {
        let record = self.record(id).await?;
        // The entry is shown even when the file can no longer be read, so the
        // stored version can still be saved somewhere else.
        let (restore_preview, current_revision) = match self.config.read(&record.entry.file).await {
            Ok(current) => {
                let request = ChangeRequest { file: record.entry.file.clone(), base_revision: current.revision.clone(), change: Self::undo_change(&record) };
                let preview = self.config.preview_restore(&request, &[]).await.unwrap_or_else(|error| cannot_restore(&record.entry.file, error));
                (preview, current.revision)
            }
            Err(error) => (cannot_restore(&record.entry.file, error), None),
        };
        let changed_since = current_revision != record.after.as_deref().map(|text| revision_of(text.as_bytes()));
        Ok(HistoryDetail {
            diff: history_diff(&record.entry.file.path, record.before.as_deref(), record.after.as_deref()),
            restore_preview,
            current_revision,
            changed_since,
            entry: record.entry,
        })
    }

    /// The version from before a recorded change, exactly as it was, for the
    /// user to save somewhere of their choosing: a way back that does not
    /// depend on the file it came from. One holding what looks like a
    /// credential is only handed out once the user has confirmed that.
    pub async fn earlier_version(&self, id: &str, confirmed: bool) -> ApiResult<(String, String)> {
        let record = self.record(id).await?;
        let Some(text) = record.before else {
            return Err(ApiError::not_found("This change created the file, so there is no earlier version of it."));
        };
        if !confirmed && holds_secrets(&text) {
            return Err(ApiError::new(
                ErrorCode::ConfirmationRequired,
                "This version holds what looks like a password or token. The saved copy will contain it as it is, so keep it somewhere private.",
            ));
        }
        let name = file_name(&record.entry.file.path).trim_start_matches('.');
        Ok((format!("earlier-{name}"), text))
    }

    /// The normal restore: the file goes back to how it was before the
    /// recorded change, through the write path, recorded as a change itself.
    async fn restore_record(
        &self,
        record: &HistoryRecord,
        base_revision: Option<String>,
        confirmed: bool,
        batch: Option<&str>,
        on_disk: &[String],
    ) -> ApiResult<CommitResult> {
        let commit = CommitRequest {
            request: ChangeRequest { file: record.entry.file.clone(), base_revision, change: Self::undo_change(record) },
            confirmed,
            feature: "history".to_owned(),
            summary: Some(format!("Undid: {}", record.entry.summary)),
        };
        self.config.commit_in(&commit, Some(HistoryKind::Restored), batch, record.mode, on_disk).await
    }

    /// Puts the file back to how it was before the recorded change. The
    /// restore is itself a recorded change, so it can be undone too.
    pub async fn restore(&self, args: &RestoreArgs) -> ApiResult<CommitResult> {
        let record = self.record(&args.id).await?;
        self.restore_record(&record, args.base_revision.clone(), args.confirmed, None, &[]).await
    }

    async fn plan_batch(&self, batch: &str) -> ApiResult<BatchPlan> {
        let records = self.repo.batch(batch).await?;
        if records.is_empty() {
            return Err(ApiError::not_found("That change is no longer in the history."));
        }
        let mut files: Vec<BatchFile> = Vec::new();
        for record in &records {
            match files.iter_mut().find(|file| file.file == record.entry.file) {
                Some(file) => file.last.clone_from(&record.after),
                None => files.push(BatchFile {
                    file: record.entry.file.clone(),
                    initial: record.before.clone(),
                    last: record.after.clone(),
                    current: Err(ApiError::internal("not read yet")),
                }),
            }
        }
        let mut fingerprint = String::new();
        for file in &mut files {
            file.current = self.config.read(&file.file).await;
            let revision = match &file.current {
                Ok(state) => state.revision.clone().unwrap_or_else(|| "absent".to_owned()),
                Err(error) => format!("unreadable:{:?}", error.code),
            };
            fingerprint.push_str(&format!("{}\u{1}{}\u{1}{revision}\n", file.file.environment, file.file.path));
        }
        Ok(BatchPlan { records, files, state: revision_of(fingerprint.as_bytes()) })
    }

    /// What stops the batch from being undone, and whether undoing it needs
    /// confirmation, judged file by file on the net change: each file goes
    /// back to how it was before the batch.
    async fn check_batch(&self, plan: &BatchPlan) -> (Vec<String>, bool) {
        let mut problems = Vec::new();
        let mut requires_confirmation = false;
        let on_disk = plan.on_disk();
        for file in plan.files.iter().filter(|file| !file.settled()) {
            let name = file_name(&file.file.path);
            let current = match &file.current {
                Ok(state) => state,
                Err(error) => {
                    problems.push(format!("\"{name}\" cannot be read any more: {}", error.message));
                    continue;
                }
            };
            let change = match &file.initial {
                Some(text) => FileChange::ReplaceText { text: text.clone() },
                None => FileChange::Delete,
            };
            let request = ChangeRequest { file: file.file.clone(), base_revision: current.revision.clone(), change };
            match self.config.preview_restore(&request, &on_disk).await {
                Ok(preview) => {
                    requires_confirmation |= preview.requires_confirmation && !file.only_added();
                    problems.extend(preview.problems.into_iter().map(|problem| format!("\"{name}\": {problem}")));
                }
                Err(error) => problems.push(format!("\"{name}\": {}", error.message)),
            }
        }
        (problems, requires_confirmation)
    }

    /// Every step of a change that touched several files, and what undoing
    /// all of them would do now.
    pub async fn batch(&self, batch: &str) -> ApiResult<HistoryBatch> {
        let plan = self.plan_batch(batch).await?;
        let (problems, requires_confirmation) = self.check_batch(&plan).await;
        let steps = plan
            .records
            .iter()
            .map(|record| HistoryBatchStep { entry: record.entry.clone(), changed_since: plan.file(&record.entry.file).is_some_and(BatchFile::changed_since) })
            .collect();
        Ok(HistoryBatch {
            batch: batch.to_owned(),
            steps,
            undone: plan.files.iter().all(BatchFile::settled),
            requires_confirmation,
            problems,
            state: plan.state,
        })
    }

    /// Undoes every step of a batch, newest first, each through the normal
    /// restore. The restores are recorded as one batch of their own, so the
    /// undo can be undone too. Files already back as they were are left
    /// alone. If a step fails, the ones before it stay undone and the error
    /// says how far it got: every step is in History, so nothing is lost.
    pub async fn restore_batch(&self, args: &RestoreBatchArgs) -> ApiResult<BatchRestoreResult> {
        let plan = self.plan_batch(&args.batch).await?;
        if args.state.as_ref().is_some_and(|expected| *expected != plan.state) {
            return Err(ApiError::new(ErrorCode::Conflict, "Some of these files changed since you looked. Look at the change again before undoing it."));
        }
        let (problems, requires_confirmation) = self.check_batch(&plan).await;
        if !problems.is_empty() {
            return Err(ApiError::invalid("This change cannot be undone as a whole.").with_detail(problems.join("\n")));
        }
        if requires_confirmation && !args.confirmed {
            return Err(ApiError::new(ErrorCode::ConfirmationRequired, "Undoing this change needs your confirmation."));
        }

        let pending: Vec<&HistoryRecord> =
            plan.records.iter().rev().filter(|record| plan.file(&record.entry.file).is_some_and(|file| !file.settled())).collect();
        // Judged now, before the first restore changes what the files hold.
        let only_added: Vec<FileRef> = plan.files.iter().filter(|file| file.only_added()).map(|file| file.file.clone()).collect();
        let on_disk = plan.on_disk();
        let undo = self.config.new_batch();
        let mut restored = 0u32;
        let mut failure = None;
        for record in &pending {
            let outcome = match self.config.read(&record.entry.file).await {
                Ok(current) => {
                    let confirmed = args.confirmed || only_added.contains(&record.entry.file);
                    self.restore_record(record, current.revision, confirmed, Some(&undo), &on_disk).await
                }
                Err(error) => Err(error),
            };
            match outcome {
                Ok(result) => restored += u32::from(result.history_id.is_some()),
                Err(error) => {
                    failure = Some((record.entry.file.path.clone(), error));
                    break;
                }
            }
        }
        // A skill whose files all went is left without empty folders.
        let files: Vec<FileRef> = plan.files.iter().map(|file| file.file.clone()).collect();
        self.config.tidy_skill_folders(&files).await;

        if let Some((path, error)) = failure {
            if restored == 0 {
                return Err(error);
            }
            return Err(ApiError::new(
                error.code,
                format!(
                    "Undid {restored} of {} steps, then stopped at \"{}\": {} Nothing was lost: every step, including the ones undone, is in History.",
                    pending.len(),
                    file_name(&path),
                    error.message
                ),
            ));
        }
        Ok(BatchRestoreResult { restored, batch: (restored > 0).then_some(undo) })
    }

    /// Deletes recorded changes older than a number of days, or all of them.
    /// The files themselves are not touched; the deleted changes can no
    /// longer be undone.
    pub async fn purge(&self, args: &PurgeHistoryArgs) -> ApiResult<PurgeResult> {
        let before = match args.older_than_days {
            None => None,
            Some(days) => {
                let days = check_days(days).map_err(ApiError::invalid)?;
                Some(days_before(&self.clock.now(), days).ok_or_else(|| ApiError::internal("The current time could not be read."))?)
            }
        };
        // Counted before anything is deleted.
        let environments = self.repo.purge_counts(before.as_deref()).await?;
        let environments = environments.into_iter().map(|(environment, removed)| PurgeCount { environment, removed }).collect();
        let removed = self.repo.purge(before.as_deref(), args.dry_run).await?;
        if !args.dry_run {
            tracing::info!(removed, older_than_days = ?args.older_than_days, "history deleted");
        }
        Ok(PurgeResult { removed, environments })
    }

    /// Applies the retention the user chose, if any: changes older than it
    /// are deleted. Run once when the app starts. Returns how many went.
    pub async fn apply_retention(&self, prefs: &dyn PrefRepo) -> ApiResult<u32> {
        let stored = prefs.all().await?.into_iter().find(|pref| pref.key == RETENTION_PREF).map(|pref| pref.value);
        let days = match stored.as_ref().map(retention_days) {
            None | Some(Ok(None)) => return Ok(0),
            Some(Ok(Some(days))) => days,
            Some(Err(reason)) => {
                tracing::warn!(%reason, "the history retention preference cannot be used, so every change is kept");
                return Ok(0);
            }
        };
        Ok(self.purge(&PurgeHistoryArgs { older_than_days: Some(days), dry_run: false }).await?.removed)
    }
}
