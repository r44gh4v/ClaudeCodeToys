//! Servers kept in the app's data folder while a change takes them out of
//! Claude Code's own records.
//!
//! Claude Code cannot change a server in place: it is removed and added
//! again. The entry is written here before the removal and deleted once the
//! server is back, so that a crash or a power cut between the two loses
//! nothing. A file that is still here belongs to a change that did not end.

use std::sync::Arc;

use cct_contracts::dto::{AppInfo, OsFamily};
use serde_json::Value as Json;

use crate::ports::{AppFiles, PortResult};

const FOLDER: &str = "recovered";

pub struct RecoveredServers {
    files: Arc<dyn AppFiles>,
    data_dir: String,
    separator: char,
}

/// A server whose change did not end.
pub struct LeftServer {
    /// Unknown when the file cannot be read.
    pub name: Option<String>,
    /// The full path, as shown to the user.
    pub file: String,
}

impl RecoveredServers {
    pub fn new(files: Arc<dyn AppFiles>, info: &AppInfo) -> Self {
        let separator = if info.os == OsFamily::Windows { '\\' } else { '/' };
        Self { files, data_dir: info.data_dir.clone(), separator }
    }

    /// Writes the entry, values and all, and returns the file's name.
    pub async fn keep(&self, id: &str, name: &str, project_root: Option<&str>, entry: &Json) -> PortResult<String> {
        // Without the server's name, which can be too long for a file name and
        // is inside the file anyway.
        let file = format!("server-{id}.json");
        let document = serde_json::json!({ "projectFolder": project_root, "mcpServers": { name: entry } });
        self.files.write(&format!("{FOLDER}/{file}"), format!("{document:#}").as_bytes()).await?;
        Ok(file)
    }

    /// Deletes a file whose server is back, or was never gone.
    pub async fn done(&self, file: &str) -> PortResult<()> {
        self.files.remove(&format!("{FOLDER}/{file}")).await
    }

    pub fn shown(&self, file: &str) -> String {
        format!("{}{sep}{FOLDER}{sep}{file}", self.data_dir, sep = self.separator)
    }

    pub async fn left(&self) -> PortResult<Vec<LeftServer>> {
        let mut left = Vec::new();
        for entry in self.files.list(FOLDER).await? {
            if entry.is_dir || !entry.name.starts_with("server-") || !entry.name.ends_with(".json") {
                continue;
            }
            let bytes = self.files.read(&format!("{FOLDER}/{}", entry.name)).await.ok().flatten().unwrap_or_default();
            let name = serde_json::from_slice::<Json>(&bytes).ok().and_then(|document| document["mcpServers"].as_object()?.keys().next().cloned());
            left.push(LeftServer { name, file: self.shown(&entry.name) });
        }
        Ok(left)
    }
}
