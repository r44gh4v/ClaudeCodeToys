//! Past conversations, listed so that one can be picked up again.
//!
//! Each row comes from the transcript's name, size and time, plus the folder
//! and model found in a bounded part of its start and end. Nothing else is
//! taken from the file, and no message text is kept, shown or logged.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use cct_contracts::dto::{ConversationInfo, ConversationList, ConversationsQuery, EnvironmentInfo, ShellKind};
use cct_contracts::error::ApiResult;
use cct_domain::conversations::{ConversationFacts, conversation_facts, is_session_id};
use cct_domain::pathutil::{PathStyle, is_absolute, join};
use cct_domain::scope::ClaudePaths;
use futures::stream::{self, StreamExt};

use crate::cli::command_line;
use crate::environments::EnvironmentService;
use crate::ports::EnvFs;

/// The most read from the start and from the end of one transcript.
const HEAD_BYTES: usize = 64 * 1024;
const TAIL_BYTES: usize = 128 * 1024;
const MAX_LISTED: u32 = 2_000;
const READ_CONCURRENCY: usize = 4;

struct Transcript {
    id: String,
    path: String,
    size: u64,
    modified: Option<SystemTime>,
}

/// The line that goes to the folder and continues the conversation there.
fn resume_command(id: &str, folder: &str, shell: ShellKind, style: PathStyle) -> Option<String> {
    if !is_session_id(id) || !is_absolute(style, folder) {
        return None;
    }
    let change: &[&str] = match shell {
        ShellKind::Posix => &["cd", folder],
        ShellKind::PowerShell => &["Set-Location", "-LiteralPath", folder],
        ShellKind::Cmd => &["cd", "/d", folder],
    };
    let change = command_line(&change.iter().map(|part| (*part).to_owned()).collect::<Vec<_>>(), shell).ok()?;
    Some(match shell {
        // Without the check a missing folder would resume somewhere else.
        ShellKind::PowerShell => format!("{change}; if ($?) {{ claude --resume {id} }}"),
        ShellKind::Posix | ShellKind::Cmd => format!("{change} && claude --resume {id}"),
    })
}

pub struct ConversationService {
    environments: Arc<EnvironmentService>,
    fs: Arc<dyn EnvFs>,
}

impl ConversationService {
    pub fn new(environments: Arc<EnvironmentService>, fs: Arc<dyn EnvFs>) -> Self {
        Self { environments, fs }
    }

    /// Every `<projects>/<folder>/<session>.jsonl`. Subagent transcripts sit
    /// one level deeper and cannot be resumed.
    async fn transcripts(&self, env: &EnvironmentInfo) -> Vec<Transcript> {
        let style = env.path_style;
        let root = ClaudePaths::new(env).transcripts_dir();
        let mut found = Vec::new();
        for project in self.fs.list(env, &root).await.unwrap_or_default().into_iter().filter(|entry| entry.is_dir) {
            let dir = join(style, &root, &[&project.name]);
            for entry in self.fs.list(env, &dir).await.unwrap_or_default() {
                let Some(id) = entry.name.strip_suffix(".jsonl").filter(|_| !entry.is_dir) else { continue };
                let path = join(style, &dir, &[&entry.name]);
                if let Ok(stat) = self.fs.stat(env, &path).await
                    && stat.is_file
                {
                    found.push(Transcript { id: id.to_owned(), path, size: stat.size, modified: stat.modified });
                }
            }
        }
        found
    }

    async fn facts(&self, env: &EnvironmentInfo, path: &str) -> ConversationFacts {
        match self.fs.read_ends(env, path, HEAD_BYTES, TAIL_BYTES).await {
            Ok((head, tail)) => conversation_facts(&String::from_utf8_lossy(&head), &String::from_utf8_lossy(&tail)),
            Err(_) => ConversationFacts::default(),
        }
    }

    /// The most recently used conversations first. Only the ones returned are
    /// opened.
    pub async fn list(&self, query: &ConversationsQuery) -> ApiResult<ConversationList> {
        let env = self.environments.ready(&query.environment).await?;
        let mut found = self.transcripts(&env).await;
        found.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.id.cmp(&b.id)));
        let total = u32::try_from(found.len()).unwrap_or(u32::MAX);
        found.truncate(query.limit.clamp(1, MAX_LISTED) as usize);

        let items = stream::iter(found)
            .map(|transcript| {
                let env = &env;
                async move {
                    let facts = self.facts(env, &transcript.path).await;
                    let resume = facts.cwd.as_deref().and_then(|folder| resume_command(&transcript.id, folder, query.shell, env.path_style));
                    ConversationInfo {
                        id: transcript.id,
                        project: facts.cwd,
                        last_used_ms: transcript.modified.and_then(|time| time.duration_since(UNIX_EPOCH).ok()).map(|since| since.as_millis() as f64),
                        model: facts.model,
                        size_bytes: transcript.size as f64,
                        resume,
                    }
                }
            })
            .buffered(READ_CONCURRENCY)
            .collect()
            .await;
        Ok(ConversationList { items, total })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_goes_to_the_folder_first() {
        let id = "0b8f2c1e-1111";
        assert_eq!(
            resume_command(id, "/work/my app", ShellKind::Posix, PathStyle::Posix).as_deref(),
            Some("cd '/work/my app' && claude --resume 0b8f2c1e-1111")
        );
        let windows = resume_command(id, r"C:\work\my app", ShellKind::PowerShell, PathStyle::Windows).expect("command");
        assert_eq!(windows, r"Set-Location -LiteralPath 'C:\work\my app'; if ($?) { claude --resume 0b8f2c1e-1111 }");
        // A transcript can say anything: no command for what cannot be passed on safely.
        assert_eq!(resume_command("a;b", "/work", ShellKind::Posix, PathStyle::Posix), None);
        assert_eq!(resume_command(id, "relative", ShellKind::Posix, PathStyle::Posix), None);
    }
}
