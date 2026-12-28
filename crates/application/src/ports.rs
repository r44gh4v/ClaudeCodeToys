//! Ports: everything the application needs from the outside world.
//!
//! Use cases depend only on these traits. Infrastructure implements them for
//! the real machine; tests implement them in memory.

use std::time::Duration;

use async_trait::async_trait;
use cct_contracts::dto::{
    DatabaseStatus, DiscoveredProject, EnvironmentId, EnvironmentInfo, HistoryEntry, HistoryQuery, PrefEntry, Profile, Project, RegistryChangeNotice,
    WindowReport,
};
use cct_contracts::error::{ApiError, ErrorCode};
use cct_domain::registry::RegistrySnapshot;

/// Failure of an outside-world operation.
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum PortError {
    #[error("access denied: {0}")]
    PermissionDenied(String),
    #[error("{0}")]
    EnvUnavailable(String),
    #[error("the operation timed out")]
    Timeout,
    #[error("the operation was cancelled")]
    Cancelled,
    #[error("the file changed on disk")]
    Changed,
    /// A program that cannot be started as asked, with the reason to show.
    #[error("{0}")]
    CannotStart(String),
    /// A path a file names leads to another computer, so it was not touched.
    #[error("{0} is on another computer, so it was not opened")]
    Elsewhere(String),
    /// A Linux name that Windows, which reads WSL files, would take for
    /// another file.
    #[error("{0} has a name Windows cannot take as it is, so it was not opened")]
    Misnamed(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Io(String),
    #[error("{0}")]
    Storage(String),
}

/// What the user is told when a file is not what the change was made for.
pub(crate) const CHANGED_ON_DISK: &str =
    "This file changed on disk since it was loaded, probably by Claude Code or another editor. Reload it and apply your change again.";

impl From<PortError> for ApiError {
    fn from(error: PortError) -> Self {
        match error {
            PortError::PermissionDenied(detail) => {
                ApiError::new(ErrorCode::PermissionDenied, "The operating system refused access to this file.").with_detail(detail)
            }
            PortError::EnvUnavailable(message) => ApiError::new(ErrorCode::EnvUnavailable, message),
            PortError::Timeout => ApiError::new(ErrorCode::Timeout, "The operation took too long and was stopped."),
            PortError::Cancelled => ApiError::new(ErrorCode::Cancelled, "The operation was cancelled."),
            PortError::Changed => ApiError::new(ErrorCode::Conflict, CHANGED_ON_DISK),
            PortError::CannotStart(message) => ApiError::unsupported(message),
            PortError::Misnamed(path) => ApiError::blocked(format!(
                "\"{path}\" is not opened: its name holds a character that Windows, which reads files in WSL, would take to mean another file."
            )),
            PortError::Elsewhere(path) => ApiError::blocked(format!(
                "\"{path}\" is on another computer. ClaudeCodeToys does not open it, because merely looking would sign you in there."
            )),
            PortError::NotFound(message) => ApiError::new(ErrorCode::NotFound, message),
            PortError::Io(detail) => ApiError::new(ErrorCode::Internal, "A file operation failed.").with_detail(detail),
            PortError::Storage(detail) => ApiError::new(ErrorCode::Internal, "The application database reported an error.").with_detail(detail),
        }
    }
}

pub type PortResult<T> = Result<T, PortError>;

// ---------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileStat {
    pub exists: bool,
    pub is_dir: bool,
    /// A plain file, as opposed to a pipe, a device or a socket. Reading
    /// those can wait forever.
    pub is_file: bool,
    pub size: u64,
    /// A file set to read-only: nobody may write to it.
    pub read_only: bool,
    /// When the content last changed, as the file system reports it. `None`
    /// when the file is missing or the file system keeps no such time.
    /// Callers that cache what they read compare it with `size`, since a
    /// file can change without changing length.
    pub modified: Option<std::time::SystemTime>,
    /// The path itself is a link. What it leads to is described by the
    /// other fields.
    pub is_link: bool,
    /// Set when the path is a link that leads nowhere: where it points.
    /// `exists` is then false, yet the name is taken.
    pub link_target: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
}

/// Files inside an environment, addressed by the path as seen there.
#[async_trait]
pub trait EnvFs: Send + Sync {
    /// File content, or `None` when the file does not exist.
    async fn read(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<Vec<u8>>>;
    /// At most the first `head` and the last `tail` bytes of a file, without
    /// loading the rest. A file no longer than either is given whole for it.
    async fn read_ends(&self, env: &EnvironmentInfo, path: &str, head: usize, tail: usize) -> PortResult<(Vec<u8>, Vec<u8>)>;
    /// Replaces the file atomically, creating parent directories. A crash
    /// mid-write must leave either the old or the new content, never a mix.
    async fn write_atomic(&self, env: &EnvironmentInfo, path: &str, content: &[u8]) -> PortResult<()>;
    /// As [`write_atomic`](Self::write_atomic), only while the file still
    /// holds `expected` (`None`: still does not exist), compared just before
    /// it is replaced; otherwise [`PortError::Changed`]. `mode` gives the
    /// permission bits the file is to have, such as a script that has to stay
    /// runnable; they are ignored where the file system has none.
    async fn write_if_unchanged(&self, env: &EnvironmentInfo, path: &str, expected: Option<&[u8]>, content: &[u8], mode: Option<u32>) -> PortResult<()>;
    /// Removes a file only while it still holds `expected`, otherwise
    /// [`PortError::Changed`].
    async fn remove_if_unchanged(&self, env: &EnvironmentInfo, path: &str, expected: &[u8]) -> PortResult<()>;
    /// The permission bits of a file (`0o755` and the like), or `None` when
    /// the file is missing or the system has none to carry, as on Windows.
    async fn mode(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<u32>>;
    /// [`mode`](Self::mode) of several files that are there, in the same
    /// order. An adapter for which each question is costly asks once.
    async fn modes(&self, env: &EnvironmentInfo, paths: &[String]) -> PortResult<Vec<Option<u32>>> {
        let mut modes = Vec::with_capacity(paths.len());
        for path in paths {
            modes.push(self.mode(env, path).await?);
        }
        Ok(modes)
    }
    /// Removes a file. Removing a missing file succeeds.
    async fn remove_file(&self, env: &EnvironmentInfo, path: &str) -> PortResult<()>;
    /// Removes a directory and its contents. Missing is not an error.
    async fn remove_dir_all(&self, env: &EnvironmentInfo, path: &str) -> PortResult<()>;
    /// Removes a directory only when it holds nothing, and says whether it
    /// did. A missing directory or one with anything in it is left alone
    /// and is not an error.
    async fn remove_dir_if_empty(&self, env: &EnvironmentInfo, path: &str) -> PortResult<bool>;
    /// Entries of a directory; empty when it does not exist.
    async fn list(&self, env: &EnvironmentInfo, dir: &str) -> PortResult<Vec<DirEntry>>;
    async fn stat(&self, env: &EnvironmentInfo, path: &str) -> PortResult<FileStat>;
    /// The path with symbolic links resolved, for safety checks. For a path
    /// that does not exist yet, the nearest existing ancestor is resolved and
    /// the rest appended.
    async fn resolve(&self, env: &EnvironmentInfo, path: &str) -> PortResult<String>;
    /// The first link on the way to `path` that leads to another computer, as
    /// (the link, where it points). Found by reading links only: nothing on
    /// the other side is touched.
    async fn network_link(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<(String, String)>> {
        let _ = (env, path);
        Ok(None)
    }
}

// ---------------------------------------------------------------------------
// Processes
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessSpec {
    /// Executable path or name inside the environment.
    pub program: String,
    /// Arguments as a vector. They are never joined into a shell string.
    pub args: Vec<String>,
    pub cwd: Option<String>,
    /// Extra environment variables for the child.
    pub env_vars: Vec<(String, String)>,
    pub timeout: Duration,
}

impl ProcessSpec {
    pub fn new(program: impl Into<String>, args: &[&str]) -> Self {
        Self {
            program: program.into(),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            cwd: None,
            env_vars: Vec::new(),
            timeout: Duration::from_secs(30),
        }
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessOutput {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl ProcessOutput {
    pub fn success(&self) -> bool {
        self.exit_code == Some(0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutputChunk {
    Stdout(String),
    Stderr(String),
}

/// Receives output lines from a streaming process.
pub trait OutputSink: Send + Sync {
    fn send(&self, chunk: OutputChunk);
}

#[async_trait]
pub trait ProcessRunner: Send + Sync {
    /// Whether `spec` could be started as it is, or [`PortError::CannotStart`]:
    /// a folder the program cannot run in, a command line too long for the
    /// system. Starts nothing, so that a change made of several commands is
    /// refused before its first one.
    async fn check_start(&self, env: &EnvironmentInfo, spec: &ProcessSpec) -> PortResult<()>;
    /// Runs to completion and captures output (size-capped).
    async fn run(&self, env: &EnvironmentInfo, spec: ProcessSpec) -> PortResult<ProcessOutput>;
    /// Runs and forwards output line by line. Returns the exit code.
    async fn run_streaming(&self, env: &EnvironmentInfo, spec: ProcessSpec, sink: &dyn OutputSink) -> PortResult<Option<i32>>;
}

// ---------------------------------------------------------------------------
// Environment discovery
// ---------------------------------------------------------------------------

/// A `claude` executable found in an environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundExecutable {
    pub path: String,
    pub resolved_path: Option<String>,
    pub on_path: bool,
}

/// Result of probing one environment in depth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvironmentProbeResult {
    /// The environment with home and config directory filled in.
    pub environment: EnvironmentInfo,
    /// Candidates in PATH order first, then well-known locations.
    pub executables: Vec<FoundExecutable>,
    /// The PATH of the user's own shell, where it differs from the app's
    /// (macOS, Linux and WSL). Claude Code is run with it.
    pub search_path: Option<String>,
    /// Usual install folders looked in besides those on PATH.
    pub searched: Vec<String>,
}

#[async_trait]
pub trait EnvironmentProbe: Send + Sync {
    /// Lists the host and WSL distributions without starting any of them.
    /// Environments that have not been probed in depth have an empty `home`.
    async fn list(&self) -> PortResult<Vec<EnvironmentInfo>>;
    /// Finds the home directory, config directory and `claude` executables.
    /// For a stopped WSL distribution this starts it.
    async fn probe(&self, env: &EnvironmentInfo) -> PortResult<EnvironmentProbeResult>;
}

// ---------------------------------------------------------------------------
// Small system services
// ---------------------------------------------------------------------------

pub trait Clock: Send + Sync {
    /// Current time as RFC 3339 in UTC.
    fn now(&self) -> String;
}

pub trait IdGen: Send + Sync {
    fn new_id(&self) -> String;
}

#[async_trait]
pub trait SystemOpener: Send + Sync {
    async fn open_url(&self, url: &str) -> PortResult<()>;
    /// Shows a path in the file manager. The path is a host path.
    async fn reveal(&self, host_path: &str) -> PortResult<()>;
}

/// Writes a file the user asked to keep, where the user says.
///
/// This is the one way the app writes outside the files it manages. The
/// implementation asks for the place itself, in the operating system's own
/// dialog, so no caller can choose the path.
#[async_trait]
pub trait FileSaver: Send + Sync {
    /// Asks where to save, offering `suggested_name`, and writes `text`
    /// there. `None` when the user closes the dialog without choosing. A
    /// `private` file is readable by its owner only, where the system has
    /// such permissions.
    async fn save_text(&self, suggested_name: &str, text: &str, private: bool) -> PortResult<Option<String>>;
}

/// The window the interface is shown in.
pub trait AppWindow: Send + Sync {
    fn report(&self, report: WindowReport);
}

/// Fetches one public page, for the reference information.
#[async_trait]
pub trait ReferenceFetcher: Send + Sync {
    /// The body of an https address that answered 200. Redirects are not
    /// followed, and a body over `max_bytes` is an error.
    async fn fetch(&self, url: &str, max_bytes: usize) -> PortResult<Vec<u8>>;
}

// ---------------------------------------------------------------------------
// Application-owned storage
// ---------------------------------------------------------------------------

/// Files the app keeps for itself in its data folder, next to its database:
/// document templates (`templates/<kind>/<name>.md`) and downloaded reference
/// information (`reference/`).
///
/// Paths are relative to the data folder, plain names joined by `/`
/// (`cct_domain::appdata::relative_parts`). An implementation refuses any
/// other path with `PermissionDenied`, and never follows a link out of the
/// folder. This is the only way the app writes there besides its database.
#[async_trait]
pub trait AppFiles: Send + Sync {
    /// Entries of a folder; empty when it does not exist.
    async fn list(&self, dir: &str) -> PortResult<Vec<DirEntry>>;
    /// File content, or `None` when the file does not exist.
    async fn read(&self, path: &str) -> PortResult<Option<Vec<u8>>>;
    /// Replaces the file atomically, creating its folders.
    async fn write(&self, path: &str, content: &[u8]) -> PortResult<()>;
    /// Removes a file. Removing a missing file succeeds.
    async fn remove(&self, path: &str) -> PortResult<()>;
    /// Removes a folder only when it holds nothing, and says whether it did.
    async fn remove_dir_if_empty(&self, dir: &str) -> PortResult<bool>;
}

/// A recorded change, with the content needed to undo it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryRecord {
    pub entry: HistoryEntry,
    /// File content before the change; `None` when the file did not exist.
    pub before: Option<String>,
    /// File content after the change; `None` when the file was deleted.
    pub after: Option<String>,
    /// The permission bits that go with the file, so that bringing it back
    /// keeps a script runnable: those it had when this change deleted it, or
    /// those it was given when this change created it.
    pub mode: Option<u32>,
}

#[async_trait]
pub trait HistoryRepo: Send + Sync {
    async fn insert(&self, record: &HistoryRecord) -> PortResult<()>;
    /// Takes back an entry whose change was then not made.
    async fn remove(&self, id: &str) -> PortResult<()>;
    async fn list(&self, query: &HistoryQuery) -> PortResult<Vec<HistoryEntry>>;
    async fn get(&self, id: &str) -> PortResult<Option<HistoryRecord>>;
    /// Every step of a batch, in the order they were recorded.
    async fn batch(&self, batch: &str) -> PortResult<Vec<HistoryRecord>>;
    /// Deletes the entries recorded before `before` (an RFC 3339 time in the
    /// clock's format, compared as text), or every entry when it is `None`.
    /// A batch goes only as a whole: while any of its steps is newer, all of
    /// them stay. With `dry_run` nothing is deleted. Returns how many entries
    /// were deleted, or would be.
    async fn purge(&self, before: Option<&str>, dry_run: bool) -> PortResult<u32>;
    /// How many of the entries [`purge`](Self::purge) would take belong to
    /// each environment, in the order of their ids.
    async fn purge_counts(&self, before: Option<&str>) -> PortResult<Vec<(EnvironmentId, u32)>>;
}

/// The health of the database behind the repositories.
#[async_trait]
pub trait Store: Send + Sync {
    fn status(&self) -> DatabaseStatus;
    /// Keeps the unusable database under another name and opens an empty one.
    async fn start_fresh(&self) -> PortResult<()>;
    /// Finishes writing and lets the file go, as the app quits.
    async fn close(&self) {}
}

#[async_trait]
pub trait PrefRepo: Send + Sync {
    async fn all(&self) -> PortResult<Vec<PrefEntry>>;
    /// Stores a value; JSON `null` removes the key.
    async fn set(&self, entry: &PrefEntry) -> PortResult<()>;
}

#[async_trait]
pub trait ProjectRepo: Send + Sync {
    async fn list(&self, environment: Option<&EnvironmentId>) -> PortResult<Vec<Project>>;
    async fn get(&self, id: &str) -> PortResult<Option<Project>>;
    async fn upsert(&self, project: &Project) -> PortResult<()>;
    async fn remove(&self, id: &str) -> PortResult<()>;
}

#[async_trait]
pub trait RegistryRepo: Send + Sync {
    async fn latest(&self, environment: &EnvironmentId) -> PortResult<Option<RegistrySnapshot>>;
    async fn save(&self, environment: &EnvironmentId, snapshot: &RegistrySnapshot) -> PortResult<()>;
    async fn changes(&self, environment: &EnvironmentId) -> PortResult<Vec<RegistryChangeNotice>>;
    async fn add_change(&self, notice: &RegistryChangeNotice) -> PortResult<()>;
    async fn acknowledge(&self, id: &str) -> PortResult<()>;
}

/// Saved profiles. Built-in profiles are not stored.
#[async_trait]
pub trait ProfileRepo: Send + Sync {
    async fn list(&self) -> PortResult<Vec<Profile>>;
    async fn get(&self, id: &str) -> PortResult<Option<Profile>>;
    async fn upsert(&self, profile: &Profile) -> PortResult<()>;
    async fn remove(&self, id: &str) -> PortResult<()>;
}

/// Convenience for services that report discovered projects.
pub type DiscoveredProjects = Vec<DiscoveredProject>;

/// What only the installed desktop app can do about itself.
#[async_trait]
pub trait AppHost: Send + Sync {
    /// The places "Remove app data" deletes, or why it cannot be done here.
    fn removal_list(&self) -> Result<Vec<String>, String>;
    /// Quits the app and removes those places once it has gone.
    async fn remove_app_data(&self) -> PortResult<()>;
    /// The licence texts of the third-party code in this build, when it
    /// carries them.
    fn third_party_notices(&self) -> Option<String>;
}

/// The host of anything that is not the installed app: the development
/// bridge and the tests.
pub struct NoHost;

#[async_trait]
impl AppHost for NoHost {
    fn removal_list(&self) -> Result<Vec<String>, String> {
        Err("Only the installed desktop app can remove its data.".into())
    }
    async fn remove_app_data(&self) -> PortResult<()> {
        Ok(())
    }
    fn third_party_notices(&self) -> Option<String> {
        None
    }
}
