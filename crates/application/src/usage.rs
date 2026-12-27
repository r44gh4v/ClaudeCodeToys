//! Usage from local session transcripts.
//!
//! Transcripts are read for their usage records only; message content is
//! never kept. Each file's digest is cached by path, size and modification
//! time, so a second request reads only what changed. Size alone is not
//! enough: a transcript can be rewritten in place at the same length.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;

use cct_contracts::dto::{EnvironmentInfo, UsageQuery, UsageSummary};
use cct_contracts::error::ApiResult;
use cct_domain::jsondoc::parse_json;
use cct_domain::pathutil::{file_name, join};
use cct_domain::scope::{ClaudePaths, ConfigScope};
use cct_domain::usage::{TranscriptDigest, days_before, digest_transcript, summarise};
use futures::stream::{self, StreamExt};
use tokio::sync::Mutex;

use crate::environments::EnvironmentService;
use crate::ports::{Clock, EnvFs};

/// Transcripts larger than this are skipped rather than loaded into memory.
const MAX_TRANSCRIPT_BYTES: u64 = 256 * 1024 * 1024;
const READ_CONCURRENCY: usize = 4;
const DEFAULT_RETENTION_DAYS: u64 = 30;

/// What identifies one version of a file without reading it: size and
/// modification time. A file system that keeps no time gives `None`, and
/// then only a change of size is noticed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Version {
    size: u64,
    modified: Option<SystemTime>,
}

/// (environment, path) -> (version when read, digest).
type DigestCache = HashMap<(String, String), (Version, Arc<TranscriptDigest>)>;

pub struct UsageService {
    environments: Arc<EnvironmentService>,
    fs: Arc<dyn EnvFs>,
    clock: Arc<dyn Clock>,
    cache: Mutex<DigestCache>,
}

impl UsageService {
    pub fn new(environments: Arc<EnvironmentService>, fs: Arc<dyn EnvFs>, clock: Arc<dyn Clock>) -> Self {
        Self { environments, fs, clock, cache: Mutex::new(HashMap::new()) }
    }

    /// Every transcript file: `<projects>/<slug>/<session>.jsonl` and the
    /// subagent transcripts under `<session>/subagents/`.
    async fn transcript_files(&self, env: &EnvironmentInfo) -> Vec<(String, Version)> {
        let style = env.path_style;
        let root = ClaudePaths::new(env).transcripts_dir();
        let mut files = Vec::new();
        for project in self.fs.list(env, &root).await.unwrap_or_default().into_iter().filter(|entry| entry.is_dir) {
            let project_dir = join(style, &root, &[&project.name]);
            for entry in self.fs.list(env, &project_dir).await.unwrap_or_default() {
                let path = join(style, &project_dir, &[&entry.name]);
                if entry.is_dir {
                    let subagents = join(style, &path, &["subagents"]);
                    for sub in self.fs.list(env, &subagents).await.unwrap_or_default() {
                        if !sub.is_dir && sub.name.ends_with(".jsonl") {
                            files.push(join(style, &subagents, &[&sub.name]));
                        }
                    }
                } else if entry.name.ends_with(".jsonl") {
                    files.push(path);
                }
            }
        }
        let mut sized = Vec::with_capacity(files.len());
        for path in files {
            if let Ok(stat) = self.fs.stat(env, &path).await
                && stat.exists
            {
                sized.push((path, Version { size: stat.size, modified: stat.modified }));
            }
        }
        sized
    }

    async fn digest(&self, env: &EnvironmentInfo, path: &str, version: Version) -> Option<Arc<TranscriptDigest>> {
        let key = (env.id.to_string(), path.to_owned());
        if let Some((cached, digest)) = self.cache.lock().await.get(&key)
            && *cached == version
        {
            return Some(digest.clone());
        }
        if version.size > MAX_TRANSCRIPT_BYTES {
            return None;
        }
        let bytes = self.fs.read(env, path).await.ok()??;
        let session = file_name(env.path_style, path).trim_end_matches(".jsonl").to_owned();
        let digest = Arc::new(digest_transcript(&String::from_utf8_lossy(&bytes), &session));
        self.cache.lock().await.insert(key, (version, digest.clone()));
        Some(digest)
    }

    async fn retention_days(&self, env: &EnvironmentInfo) -> u64 {
        let Some(path) = ClaudePaths::new(env).settings_file(ConfigScope::User, None) else {
            return DEFAULT_RETENTION_DAYS;
        };
        let configured = match self.fs.read(env, &path).await {
            Ok(Some(bytes)) => {
                parse_json(&String::from_utf8_lossy(&bytes)).ok().and_then(|parsed| parsed.value.get("cleanupPeriodDays").and_then(serde_json::Value::as_u64))
            }
            _ => None,
        };
        configured.unwrap_or(DEFAULT_RETENTION_DAYS)
    }

    pub async fn summary(&self, query: &UsageQuery) -> ApiResult<UsageSummary> {
        let env = self.environments.ready(&query.environment).await?;
        let days = query.days.clamp(1, 366);
        let today: String = self.clock.now().chars().take(10).collect();
        let from = days_before(&today, days - 1);

        let files = self.transcript_files(&env).await;
        let total_files = files.len() as u32;
        let digests: Vec<Option<Arc<TranscriptDigest>>> = stream::iter(files)
            .map(|(path, version)| {
                let env = &env;
                async move { self.digest(env, &path, version).await }
            })
            .buffer_unordered(READ_CONCURRENCY)
            .collect()
            .await;
        let read: Vec<TranscriptDigest> = digests.iter().flatten().map(|digest| (**digest).clone()).collect();

        let mut summary = summarise(&read, &from, &today);
        summary.files_read = read.len() as u32;
        summary.files_skipped = total_files - summary.files_read;

        let retention = self.retention_days(&env).await;
        summary.notes.push(format!("Claude Code deletes transcripts after {retention} days, so usage older than that is not available here."));
        summary.notes.push("Token counts are what the API reported for each response. Days are in UTC.".to_owned());
        if summary.recorded_cost_usd.is_some() {
            summary.notes.push(
                "Cost is the estimate Claude Code recorded for each session at list price. It is not a bill, and on a subscription plan it is not a charge."
                    .to_owned(),
            );
            if summary.cost_incomplete {
                summary.notes.push("Some sessions used a model Claude Code had no price for, so the cost estimate is incomplete.".to_owned());
            }
            if summary.sessions_with_cost < summary.sessions {
                summary.notes.push(format!(
                    "{} of {} sessions have a recorded cost estimate. The others are not included in the cost figure.",
                    summary.sessions_with_cost, summary.sessions
                ));
            }
        }
        if summary.files_skipped > 0 {
            summary.notes.push(format!("{} transcript files could not be read and are not counted.", summary.files_skipped));
        }
        Ok(summary)
    }
}
