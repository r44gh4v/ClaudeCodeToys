//! In-memory implementations of the ports.
//!
//! Used by this crate's tests and available to hosts (behind the `testing`
//! feature) that need a backend without touching the real machine.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use async_trait::async_trait;
use cct_contracts::dto::{
    DatabaseProblem, DatabaseStatus, EnvKind, EnvironmentId, EnvironmentInfo, HistoryEntry, HistoryQuery, OsFamily, PathStyle, PrefEntry, Profile, Project,
    RegistryChangeNotice, WindowReport,
};
use cct_domain::pathutil::{is_within, normalize, parent};
use cct_domain::registry::RegistrySnapshot;

use crate::ports::{
    AppFiles, AppWindow, Clock, DirEntry, EnvFs, EnvironmentProbe, EnvironmentProbeResult, FileSaver, FileStat, FoundExecutable, HistoryRecord, HistoryRepo,
    IdGen, OutputChunk, OutputSink, PortError, PortResult, PrefRepo, ProcessOutput, ProcessRunner, ProcessSpec, ProfileRepo, ProjectRepo, ReferenceFetcher,
    RegistryRepo, Store, SystemOpener,
};

/// A Linux-like environment for tests.
pub fn linux_env() -> EnvironmentInfo {
    EnvironmentInfo {
        id: EnvironmentId::host(),
        kind: EnvKind::Host,
        label: "Linux".into(),
        os: OsFamily::Linux,
        path_style: PathStyle::Posix,
        home: "/home/me".into(),
        config_dir: "/home/me/.claude".into(),
        config_dir_overridden: false,
        available: true,
        unavailable_reason: None,
        wsl: None,
    }
}

// ---------------------------------------------------------------------------

/// Files held in memory, keyed by (environment, path).
///
/// Folders behave as on a disk: every folder above a file that was put or
/// written exists until it is removed, and it stays when the last file in
/// it goes.
#[derive(Default)]
pub struct MemoryFs {
    files: Mutex<BTreeMap<(String, String), Vec<u8>>>,
    /// Permission bits of files that do not have the usual ones.
    modes: Mutex<BTreeMap<(String, String), u32>>,
    /// Folders that exist, keyed like files.
    dirs: Mutex<BTreeSet<(String, String)>>,
    /// Paths whose writes fail, to exercise error handling.
    failing_writes: Mutex<Vec<String>>,
    /// Paths whose reads fail, likewise.
    failing_reads: Mutex<Vec<String>>,
    /// Paths whose removal fails, likewise.
    failing_removals: Mutex<Vec<String>>,
    /// Folders on another computer, which is never asked.
    elsewhere: Mutex<Vec<String>>,
    /// Folders that cannot be listed.
    failing_lists: Mutex<Vec<String>>,
    /// Symbolic links: path -> target.
    links: Mutex<HashMap<String, String>>,
    /// How often resolving a path went through a link: in a WSL
    /// distribution, each of these is a process.
    link_resolutions: AtomicU64,
    mode_questions: AtomicU64,
    /// Folders removed because they were empty, in the order they went.
    removed_dirs: Mutex<Vec<String>>,
    /// Entries that are not plain files, such as pipes, keyed like files.
    specials: Mutex<BTreeSet<(String, String)>>,
    /// The write counter value at each file's last write, reported by `stat`
    /// as its modification time. A counter, not the clock, so two writes in
    /// the same instant still differ.
    written_at: Mutex<HashMap<(String, String), u64>>,
    writes: AtomicU64,
    /// Times `stat` reports in place of the write counter, keyed like files.
    dates: Mutex<HashMap<(String, String), SystemTime>>,
    /// Sizes `stat` reports in place of the real one, keyed like files.
    sizes: Mutex<BTreeMap<(String, String), u64>>,
    /// Makes `stat` call every file writable, as the WSL share does.
    share_hides_permissions: AtomicBool,
}

impl MemoryFs {
    pub fn new() -> Self {
        Self::default()
    }

    fn key(env: &EnvironmentInfo, path: &str) -> (String, String) {
        (env.id.to_string(), normalize(env.path_style, path))
    }

    /// Records the folders above `path` as existing.
    fn add_folders(&self, env: &EnvironmentInfo, path: &str) {
        let mut dirs = self.dirs.lock().expect("lock");
        let mut current = parent(env.path_style, path);
        while let Some(dir) = current {
            // A folder that exists already has its own folders recorded.
            if !dirs.insert((env.id.to_string(), dir.clone())) {
                break;
            }
            current = parent(env.path_style, &dir);
        }
    }

    pub fn put(&self, env: &EnvironmentInfo, path: &str, content: &str) {
        self.put_bytes(env, path, content.as_bytes());
    }

    /// Like `put`, for content that need not be text.
    pub fn put_bytes(&self, env: &EnvironmentInfo, path: &str, content: &[u8]) {
        let key = Self::key(env, path);
        let stamp = self.writes.fetch_add(1, Ordering::SeqCst) + 1;
        self.written_at.lock().expect("lock").insert(key.clone(), stamp);
        self.dates.lock().expect("lock").remove(&key);
        self.files.lock().expect("lock").insert(key.clone(), content.to_vec());
        self.add_folders(env, &key.1);
    }

    /// Gives a file a time of its own, until it is next written: sample data
    /// that a page shows as recent.
    pub fn date(&self, env: &EnvironmentInfo, path: &str, when: SystemTime) {
        self.dates.lock().expect("lock").insert(Self::key(env, path), when);
    }

    pub fn text(&self, env: &EnvironmentInfo, path: &str) -> Option<String> {
        self.bytes(env, path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    pub fn bytes(&self, env: &EnvironmentInfo, path: &str) -> Option<Vec<u8>> {
        self.files.lock().expect("lock").get(&Self::key(env, path)).cloned()
    }

    /// Every file below `dir`, as paths relative to it with `/` between
    /// parts, and their content.
    pub fn tree(&self, env: &EnvironmentInfo, dir: &str) -> BTreeMap<String, Vec<u8>> {
        let dir = normalize(env.path_style, dir);
        self.files
            .lock()
            .expect("lock")
            .iter()
            .filter(|((e, path), _)| *e == env.id.to_string() && *path != dir)
            .filter_map(|((_, path), bytes)| cct_domain::pathutil::relative_to(env.path_style, path, &dir).map(|relative| (relative, bytes.clone())))
            .collect()
    }

    /// Gives a file permission bits, as `chmod` would.
    pub fn set_mode(&self, env: &EnvironmentInfo, path: &str, mode: u32) {
        self.modes.lock().expect("lock").insert(Self::key(env, path), mode);
    }

    /// Makes `stat` report this size, to stand for a file too large to hold here.
    pub fn report_size(&self, env: &EnvironmentInfo, path: &str, size: u64) {
        self.sizes.lock().expect("lock").insert(Self::key(env, path), size);
    }

    /// From now on only `mode` tells the permissions, as for a WSL file.
    pub fn hide_permissions_from_stat(&self) {
        self.share_hides_permissions.store(true, Ordering::SeqCst);
    }

    pub fn fail_writes_to(&self, path: &str) {
        self.failing_writes.lock().expect("lock").push(path.to_owned());
    }

    pub fn fail_lists_of(&self, path: &str) {
        self.failing_lists.lock().expect("lock").push(path.to_owned());
    }

    pub fn fail_reads_of(&self, path: &str) {
        self.failing_reads.lock().expect("lock").push(path.to_owned());
    }

    pub fn fail_removals_of(&self, path: &str) {
        self.failing_removals.lock().expect("lock").push(path.to_owned());
    }

    /// Refuses to look at anything below `folder`, as the real file system
    /// does where a path leads to another computer.
    pub fn on_another_computer(&self, folder: &str) {
        self.elsewhere.lock().expect("lock").push(folder.to_owned());
    }

    /// Lets writes and removals succeed again.
    pub fn stop_failing(&self) {
        self.failing_writes.lock().expect("lock").clear();
        self.failing_reads.lock().expect("lock").clear();
        self.failing_removals.lock().expect("lock").clear();
        self.failing_lists.lock().expect("lock").clear();
    }

    pub fn removed_dirs(&self) -> Vec<String> {
        self.removed_dirs.lock().expect("lock").clone()
    }

    /// Puts something that is not a plain file, such as a named pipe, at `path`.
    pub fn put_special(&self, env: &EnvironmentInfo, path: &str) {
        self.put_bytes(env, path, b"");
        self.specials.lock().expect("lock").insert(Self::key(env, path));
    }

    /// Where a path leads, and whether a link was on the way.
    fn target(&self, env: &EnvironmentInfo, path: &str) -> (String, bool) {
        let normal = normalize(env.path_style, path);
        let links = self.links.lock().expect("lock");
        // Resolve a link on the path itself or on any ancestor.
        let mut current = Some(normal.clone());
        while let Some(candidate) = current {
            if let Some(target) = links.get(&candidate) {
                let rest = &normal[candidate.len()..];
                return (normalize(env.path_style, &format!("{target}{rest}")), true);
            }
            current = parent(env.path_style, &candidate);
        }
        (normal, false)
    }

    fn mode_of(&self, env: &EnvironmentInfo, path: &str) -> Option<u32> {
        let key = Self::key(env, path);
        if env.path_style == PathStyle::Windows || !self.files.lock().expect("lock").contains_key(&key) {
            return None;
        }
        Some(self.modes.lock().expect("lock").get(&key).copied().unwrap_or(0o644))
    }

    /// How often a file was put or saved: a save is a process in WSL.
    pub fn writes(&self) -> u64 {
        self.writes.load(Ordering::SeqCst)
    }

    /// How often permissions were asked for: a process each in WSL.
    pub fn mode_questions(&self) -> u64 {
        self.mode_questions.load(Ordering::SeqCst)
    }

    pub fn link_resolutions(&self) -> u64 {
        self.link_resolutions.load(Ordering::SeqCst)
    }

    pub fn link(&self, path: &str, target: &str) {
        self.links.lock().expect("lock").insert(path.to_owned(), target.to_owned());
    }
}

#[async_trait]
impl EnvFs for MemoryFs {
    async fn read(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<Vec<u8>>> {
        if self.failing_reads.lock().expect("lock").iter().any(|p| p == path) {
            return Err(PortError::PermissionDenied(format!("cannot read {path}")));
        }
        Ok(self.bytes(env, path))
    }

    async fn read_ends(&self, env: &EnvironmentInfo, path: &str, head: usize, tail: usize) -> PortResult<(Vec<u8>, Vec<u8>)> {
        let bytes = self.bytes(env, path).ok_or_else(|| PortError::Io(format!("cannot read {path}")))?;
        Ok((bytes[..bytes.len().min(head)].to_vec(), bytes[bytes.len().saturating_sub(tail)..].to_vec()))
    }

    async fn write_atomic(&self, env: &EnvironmentInfo, path: &str, content: &[u8]) -> PortResult<()> {
        if self.failing_writes.lock().expect("lock").iter().any(|p| p == path) {
            return Err(PortError::PermissionDenied(format!("cannot write {path}")));
        }
        self.put_bytes(env, path, content);
        Ok(())
    }

    async fn write_if_unchanged(&self, env: &EnvironmentInfo, path: &str, expected: Option<&[u8]>, content: &[u8], mode: Option<u32>) -> PortResult<()> {
        if self.bytes(env, path).as_deref() != expected {
            return Err(PortError::Changed);
        }
        self.write_atomic(env, path, content).await?;
        if let Some(mode) = mode {
            self.set_mode(env, path, mode);
        }
        Ok(())
    }

    async fn remove_if_unchanged(&self, env: &EnvironmentInfo, path: &str, expected: &[u8]) -> PortResult<()> {
        if self.bytes(env, path).as_deref() != Some(expected) {
            return Err(PortError::Changed);
        }
        self.remove_file(env, path).await
    }

    async fn mode(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<u32>> {
        self.mode_questions.fetch_add(1, Ordering::SeqCst);
        Ok(self.mode_of(env, path))
    }

    async fn modes(&self, env: &EnvironmentInfo, paths: &[String]) -> PortResult<Vec<Option<u32>>> {
        self.mode_questions.fetch_add(1, Ordering::SeqCst);
        Ok(paths.iter().map(|path| self.mode_of(env, path)).collect())
    }

    async fn remove_file(&self, env: &EnvironmentInfo, path: &str) -> PortResult<()> {
        if self.failing_removals.lock().expect("lock").iter().any(|p| p == path) {
            return Err(PortError::PermissionDenied(format!("cannot remove {path}")));
        }
        self.files.lock().expect("lock").remove(&Self::key(env, path));
        self.modes.lock().expect("lock").remove(&Self::key(env, path));
        Ok(())
    }

    async fn remove_dir_all(&self, env: &EnvironmentInfo, path: &str) -> PortResult<()> {
        let dir = normalize(env.path_style, path);
        let inside = |(e, p): &(String, String)| *e == env.id.to_string() && is_within(env.path_style, p, &dir);
        self.files.lock().expect("lock").retain(|key, _| !inside(key));
        self.modes.lock().expect("lock").retain(|key, _| !inside(key));
        self.dirs.lock().expect("lock").retain(|key| !inside(key));
        Ok(())
    }

    async fn remove_dir_if_empty(&self, env: &EnvironmentInfo, path: &str) -> PortResult<bool> {
        let key = Self::key(env, path);
        let files = self.files.lock().expect("lock");
        let mut dirs = self.dirs.lock().expect("lock");
        let below = |(e, p): &(String, String)| *e == key.0 && *p != key.1 && is_within(env.path_style, p, &key.1);
        if files.contains_key(&key) || files.keys().any(below) || dirs.iter().any(below) {
            return Ok(false);
        }
        // A folder that is not there is not an error, and is not removed.
        if !dirs.remove(&key) {
            return Ok(false);
        }
        self.removed_dirs.lock().expect("lock").push(key.1);
        Ok(true)
    }

    async fn list(&self, env: &EnvironmentInfo, dir: &str) -> PortResult<Vec<DirEntry>> {
        let dir = normalize(env.path_style, dir);
        if self.failing_lists.lock().expect("lock").contains(&dir) {
            return Err(PortError::PermissionDenied(format!("cannot read {dir}")));
        }
        let files = self.files.lock().expect("lock");
        let dirs = self.dirs.lock().expect("lock");
        let mut entries: BTreeMap<String, bool> = BTreeMap::new();
        let below = |e: &String, path: &String| *e == env.id.to_string() && *path != dir && is_within(env.path_style, path, &dir);
        for (_, path) in files.keys().filter(|(e, path)| below(e, path)) {
            let rest = path[dir.len()..].trim_start_matches(['/', '\\']);
            match rest.split_once(['/', '\\']) {
                Some((first, _)) => {
                    entries.insert(first.to_owned(), true);
                }
                None => {
                    entries.entry(rest.to_owned()).or_insert(false);
                }
            }
        }
        for (_, path) in dirs.iter().filter(|(e, path)| below(e, path)) {
            let rest = path[dir.len()..].trim_start_matches(['/', '\\']);
            let first = rest.split(['/', '\\']).next().unwrap_or(rest);
            entries.insert(first.to_owned(), true);
        }
        // Links are entries too, also one that leads nowhere.
        for (path, target) in self.links.lock().expect("lock").iter() {
            if parent(env.path_style, path).as_deref() == Some(dir.as_str()) {
                let is_dir = files.keys().any(|(e, file)| *e == env.id.to_string() && file != target && is_within(env.path_style, file, target));
                entries.entry(path[dir.len()..].trim_start_matches(['/', '\\']).to_owned()).or_insert(is_dir);
            }
        }
        Ok(entries.into_iter().map(|(name, is_dir)| DirEntry { name, is_dir }).collect())
    }

    async fn stat(&self, env: &EnvironmentInfo, path: &str) -> PortResult<FileStat> {
        if self.elsewhere.lock().expect("lock").iter().any(|folder| path.starts_with(folder.as_str())) {
            return Err(PortError::Elsewhere(path.to_owned()));
        }
        // Like the real file system, ask about what a link leads to.
        let key = Self::key(env, &self.target(env, path).0);
        let files = self.files.lock().expect("lock");
        if let Some(bytes) = files.get(&key) {
            let is_file = !self.specials.lock().expect("lock").contains(&key);
            let stamp = self.written_at.lock().expect("lock").get(&key).copied().unwrap_or_default();
            let counted = std::time::UNIX_EPOCH + std::time::Duration::from_secs(stamp);
            let modified = Some(self.dates.lock().expect("lock").get(&key).copied().unwrap_or(counted));
            let read_only =
                !self.share_hides_permissions.load(Ordering::SeqCst) && self.modes.lock().expect("lock").get(&key).is_some_and(|mode| mode & 0o222 == 0);
            return Ok(FileStat {
                exists: true,
                is_dir: false,
                is_file,
                size: self.sizes.lock().expect("lock").get(&key).copied().unwrap_or(bytes.len() as u64),
                read_only,
                modified,
                is_link: self.links.lock().expect("lock").contains_key(&normalize(env.path_style, path)),
                link_target: None,
            });
        }
        // A link whose target holds nothing leads nowhere.
        let link = self.links.lock().expect("lock").get(&normalize(env.path_style, path)).cloned();
        let is_dir =
            self.dirs.lock().expect("lock").contains(&key) || files.keys().any(|(e, p)| *e == key.0 && *p != key.1 && is_within(env.path_style, p, &key.1));
        let is_link = link.is_some();
        let link_target = link.filter(|_| !is_dir);
        Ok(FileStat { exists: is_dir, is_dir, is_file: false, size: 0, read_only: false, modified: None, is_link, link_target })
    }

    async fn network_link(&self, env: &EnvironmentInfo, path: &str) -> PortResult<Option<(String, String)>> {
        let links = self.links.lock().expect("lock");
        let mut current = Some(normalize(env.path_style, path));
        while let Some(candidate) = current {
            if let Some(target) = links.get(&candidate).filter(|target| cct_domain::pathutil::is_network(env.path_style, target)) {
                let rest = &normalize(env.path_style, path)[candidate.len()..];
                let full = format!("{target}{rest}");
                return Ok(Some((candidate, full)));
            }
            current = parent(env.path_style, &candidate);
        }
        Ok(None)
    }

    async fn resolve(&self, env: &EnvironmentInfo, path: &str) -> PortResult<String> {
        let (target, linked) = self.target(env, path);
        if linked {
            self.link_resolutions.fetch_add(1, Ordering::SeqCst);
        }
        Ok(target)
    }
}

// ---------------------------------------------------------------------------

struct Abandoned(Arc<AtomicUsize>);

impl Drop for Abandoned {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

type Effect = Box<dyn Fn() + Send + Sync>;

/// A process runner that answers from a script instead of running anything.
#[derive(Default)]
pub struct ScriptedRunner {
    /// (program, args) -> output. Args are matched exactly.
    responses: Mutex<HashMap<(String, Vec<String>), ProcessOutput>>,
    /// Every invocation, in order.
    pub calls: Mutex<Vec<(String, Vec<String>)>>,
    /// The working folder of each invocation, in the same order.
    pub cwds: Mutex<Vec<Option<String>>>,
    /// The environment variables of each invocation, in the same order.
    pub envs: Mutex<Vec<Vec<(String, String)>>>,
    /// Directory of saved help pages (`root.txt`, `mcp-add.txt`, ...) used
    /// to answer `--help` invocations that have no scripted response.
    help_dir: Mutex<Option<std::path::PathBuf>>,
    /// (program, args) -> what is printed before the time limit is reached.
    timeouts: Mutex<HashMap<(String, Vec<String>), String>>,
    /// (program, args) -> what is printed by a run that then never ends.
    hanging: Mutex<HashMap<(String, Vec<String>), String>>,
    /// Captured runs with these arguments never end, whatever the program.
    stalled: Mutex<Vec<Vec<String>>>,
    /// (program, args) -> the error instead of a result.
    failures: Mutex<HashMap<(String, Vec<String>), PortError>>,
    /// (program, args) -> what running it changes, as the real command would.
    effects: Mutex<HashMap<(String, Vec<String>), Effect>>,
    /// How many runs that never end have been abandoned.
    pub abandoned: Arc<AtomicUsize>,
    /// Which commands the system would not start, and why.
    refusal: Mutex<Option<Refusal>>,
}

type Refusal = Arc<dyn Fn(&ProcessSpec) -> Option<String> + Send + Sync>;

impl ScriptedRunner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn respond(&self, program: &str, args: &[&str], stdout: &str) {
        self.responses.lock().expect("lock").insert(
            (program.to_owned(), args.iter().map(|a| (*a).to_owned()).collect()),
            ProcessOutput { exit_code: Some(0), stdout: stdout.to_owned(), stderr: String::new() },
        );
    }

    /// Answers as [`respond`](Self::respond) and also does `effect`, to stand
    /// in for a command that changes files.
    pub fn respond_and(&self, program: &str, args: &[&str], stdout: &str, effect: impl Fn() + Send + Sync + 'static) {
        self.respond(program, args, stdout);
        self.effects.lock().expect("lock").insert((program.to_owned(), args.iter().map(|a| (*a).to_owned()).collect()), Box::new(effect));
    }

    /// Answers with a full result: both streams and the exit code.
    pub fn respond_with(&self, program: &str, args: &[&str], output: ProcessOutput) {
        self.responses.lock().expect("lock").insert((program.to_owned(), args.iter().map(|a| (*a).to_owned()).collect()), output);
    }

    /// Prints `stdout`, then never finishes: the run ends with a timeout.
    pub fn time_out_after(&self, program: &str, args: &[&str], stdout: &str) {
        self.timeouts.lock().expect("lock").insert((program.to_owned(), args.iter().map(|a| (*a).to_owned()).collect()), stdout.to_owned());
    }

    /// Prints `stdout`, then runs until whoever waits for it gives up.
    pub fn hang_after(&self, program: &str, args: &[&str], stdout: &str) {
        self.hanging.lock().expect("lock").insert((program.to_owned(), args.iter().map(|a| (*a).to_owned()).collect()), stdout.to_owned());
    }

    /// Makes every captured run with these arguments wait for ever.
    pub fn hang_on(&self, args: &[&str]) {
        self.stalled.lock().expect("lock").push(args.iter().map(|a| (*a).to_owned()).collect());
    }

    /// Fails as the process adapter does: not started, or out of time.
    pub fn fail(&self, program: &str, args: &[&str], error: PortError) {
        self.failures.lock().expect("lock").insert((program.to_owned(), args.iter().map(|a| (*a).to_owned()).collect()), error);
    }

    /// Undoes [`Self::fail`].
    pub fn recover(&self, program: &str, args: &[&str]) {
        self.failures.lock().expect("lock").remove(&(program.to_owned(), args.iter().map(|a| (*a).to_owned()).collect()));
    }

    /// Answers `<program> <path...> --help` from saved help pages.
    pub fn serve_help_from(&self, dir: impl Into<std::path::PathBuf>) {
        *self.help_dir.lock().expect("lock") = Some(dir.into());
    }

    fn saved_help(&self, args: &[String]) -> Option<String> {
        let (last, path) = args.split_last()?;
        if last != "--help" {
            return None;
        }
        let dir = self.help_dir.lock().expect("lock").clone()?;
        let name = if path.is_empty() { "root".to_owned() } else { path.join("-") };
        std::fs::read_to_string(dir.join(format!("{name}.txt"))).ok()
    }

    pub fn call_count(&self) -> usize {
        self.calls.lock().expect("lock").len()
    }

    /// Cannot start what `why` gives a reason for, as the process adapter
    /// cannot start a command line that is too long.
    pub fn refuse_to_start(&self, why: impl Fn(&ProcessSpec) -> Option<String> + Send + Sync + 'static) {
        *self.refusal.lock().expect("lock") = Some(Arc::new(why));
    }
}

#[async_trait]
impl ProcessRunner for ScriptedRunner {
    async fn check_start(&self, _env: &EnvironmentInfo, spec: &ProcessSpec) -> PortResult<()> {
        let refusal = self.refusal.lock().expect("lock").clone();
        match refusal.and_then(|why| why(spec)) {
            Some(why) => Err(PortError::CannotStart(why)),
            None => Ok(()),
        }
    }

    async fn run(&self, env: &EnvironmentInfo, spec: ProcessSpec) -> PortResult<ProcessOutput> {
        self.check_start(env, &spec).await?;
        self.calls.lock().expect("lock").push((spec.program.clone(), spec.args.clone()));
        self.cwds.lock().expect("lock").push(spec.cwd.clone());
        self.envs.lock().expect("lock").push(spec.env_vars.clone());
        let stalled = self.stalled.lock().expect("lock").contains(&spec.args);
        if stalled {
            std::future::pending::<()>().await;
        }
        if let Some(error) = self.failures.lock().expect("lock").get(&(spec.program.clone(), spec.args.clone())) {
            return Err(error.clone());
        }
        let scripted = self.responses.lock().expect("lock").get(&(spec.program.clone(), spec.args.clone())).cloned();
        if let Some(output) = scripted {
            if let Some(effect) = self.effects.lock().expect("lock").get(&(spec.program.clone(), spec.args.clone())) {
                effect();
            }
            return Ok(output);
        }
        if let Some(stdout) = self.saved_help(&spec.args) {
            return Ok(ProcessOutput { exit_code: Some(0), stdout, stderr: String::new() });
        }
        Ok(ProcessOutput { exit_code: Some(1), stdout: String::new(), stderr: "error: unknown command".to_owned() })
    }

    async fn run_streaming(&self, env: &EnvironmentInfo, spec: ProcessSpec, sink: &dyn OutputSink) -> PortResult<Option<i32>> {
        let stalled = self.timeouts.lock().expect("lock").get(&(spec.program.clone(), spec.args.clone())).cloned();
        if let Some(printed) = stalled {
            self.calls.lock().expect("lock").push((spec.program.clone(), spec.args.clone()));
            self.cwds.lock().expect("lock").push(spec.cwd.clone());
            self.envs.lock().expect("lock").push(spec.env_vars.clone());
            for line in printed.lines() {
                sink.send(OutputChunk::Stdout(line.to_owned()));
            }
            return Err(PortError::Timeout);
        }
        let hanging = self.hanging.lock().expect("lock").get(&(spec.program.clone(), spec.args.clone())).cloned();
        if let Some(printed) = hanging {
            self.calls.lock().expect("lock").push((spec.program.clone(), spec.args.clone()));
            self.cwds.lock().expect("lock").push(spec.cwd.clone());
            self.envs.lock().expect("lock").push(spec.env_vars.clone());
            for line in printed.lines() {
                sink.send(OutputChunk::Stdout(line.to_owned()));
            }
            let _abandoned = Abandoned(self.abandoned.clone());
            std::future::pending::<()>().await;
        }
        let output = self.run(env, spec).await?;
        for line in output.stdout.lines() {
            sink.send(OutputChunk::Stdout(line.to_owned()));
        }
        for line in output.stderr.lines() {
            sink.send(OutputChunk::Stderr(line.to_owned()));
        }
        Ok(output.exit_code)
    }
}

// ---------------------------------------------------------------------------

/// Reports a fixed set of environments and executables.
pub struct FixedProbe {
    pub environments: Vec<EnvironmentInfo>,
    pub executables: Mutex<Vec<FoundExecutable>>,
    pub search_path: Mutex<Option<String>>,
    /// Environments that have no Claude Code.
    pub without: Vec<EnvironmentId>,
}

impl FixedProbe {
    pub fn new(environments: Vec<EnvironmentInfo>, claude_paths: &[&str]) -> Self {
        Self {
            environments,
            executables: Mutex::new(claude_paths.iter().map(|path| FoundExecutable { path: (*path).to_owned(), resolved_path: None, on_path: true }).collect()),
            search_path: Mutex::new(None),
            without: Vec::new(),
        }
    }
}

#[async_trait]
impl EnvironmentProbe for FixedProbe {
    async fn list(&self) -> PortResult<Vec<EnvironmentInfo>> {
        Ok(self.environments.clone())
    }

    async fn probe(&self, env: &EnvironmentInfo) -> PortResult<EnvironmentProbeResult> {
        Ok(EnvironmentProbeResult {
            environment: env.clone(),
            executables: if self.without.contains(&env.id) { Vec::new() } else { self.executables.lock().expect("lock").clone() },
            search_path: self.search_path.lock().expect("lock").clone(),
            searched: vec![cct_domain::pathutil::join(env.path_style, &env.home, &[".local", "bin"])],
        })
    }
}

// ---------------------------------------------------------------------------

/// A clock that advances one second per reading, so ordering is stable.
#[derive(Default)]
pub struct StepClock(AtomicU64);

impl Clock for StepClock {
    fn now(&self) -> String {
        let step = self.0.fetch_add(1, Ordering::SeqCst);
        format!("2026-11-17T10:{:02}:{:02}Z", step / 60 % 60, step % 60)
    }
}

#[derive(Default)]
pub struct SequentialIds(AtomicU64);

impl IdGen for SequentialIds {
    fn new_id(&self) -> String {
        format!("id-{}", self.0.fetch_add(1, Ordering::SeqCst) + 1)
    }
}

#[derive(Default)]
pub struct RecordingOpener {
    pub opened: Mutex<Vec<String>>,
}

#[async_trait]
impl SystemOpener for RecordingOpener {
    async fn open_url(&self, url: &str) -> PortResult<()> {
        self.opened.lock().expect("lock").push(url.to_owned());
        Ok(())
    }

    async fn reveal(&self, host_path: &str) -> PortResult<()> {
        self.opened.lock().expect("lock").push(format!("reveal:{host_path}"));
        Ok(())
    }
}

// ---------------------------------------------------------------------------

/// A window that remembers what it was told.
#[derive(Default)]
pub struct RecordingWindow {
    pub reports: Mutex<Vec<WindowReport>>,
}

impl AppWindow for RecordingWindow {
    fn report(&self, report: WindowReport) {
        self.reports.lock().expect("lock").push(report);
    }
}

/// A save dialog that always chooses `/exports/<name>`, or closes without
/// choosing when `cancel` is set, and remembers what it was given.
#[derive(Default)]
pub struct RecordingSaver {
    pub saved: Mutex<Vec<(String, String)>>,
    /// The names of the saves that asked for an owner-only file.
    pub private: Mutex<Vec<String>>,
    pub cancel: bool,
}

#[async_trait]
impl FileSaver for RecordingSaver {
    async fn save_text(&self, suggested_name: &str, text: &str, private: bool) -> PortResult<Option<String>> {
        if self.cancel {
            return Ok(None);
        }
        if private {
            self.private.lock().expect("lock").push(suggested_name.to_owned());
        }
        self.saved.lock().expect("lock").push((suggested_name.to_owned(), text.to_owned()));
        Ok(Some(format!("/exports/{suggested_name}")))
    }
}

// ---------------------------------------------------------------------------

/// The app's data folder, in memory. Paths are checked exactly as the real
/// folder checks them, so a test that reaches outside fails here too.
#[derive(Default)]
pub struct MemoryAppFiles {
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    /// Makes every write fail, to exercise error handling.
    pub fail_writes: Mutex<bool>,
    /// Folders whose files cannot be read, as a link the real folder refuses to follow.
    pub unreadable: Mutex<Vec<String>>,
}

fn app_path(path: &str) -> PortResult<String> {
    cct_domain::appdata::relative_parts(path).map(|parts| parts.join("/")).map_err(PortError::PermissionDenied)
}

impl MemoryAppFiles {
    pub fn new() -> Self {
        Self::default()
    }

    /// Puts a file in place, as if the user had copied it there.
    pub fn put(&self, path: &str, content: &str) {
        self.files.lock().expect("lock").insert(path.to_owned(), content.as_bytes().to_vec());
    }

    pub fn text(&self, path: &str) -> Option<String> {
        self.files.lock().expect("lock").get(path).map(|bytes| String::from_utf8_lossy(bytes).into_owned())
    }

    /// Every file, for checking what an operation left behind.
    pub fn paths(&self) -> Vec<String> {
        self.files.lock().expect("lock").keys().cloned().collect()
    }
}

#[async_trait]
impl AppFiles for MemoryAppFiles {
    async fn list(&self, dir: &str) -> PortResult<Vec<DirEntry>> {
        let prefix = format!("{}/", app_path(dir)?);
        let mut entries: BTreeMap<String, bool> = BTreeMap::new();
        for path in self.files.lock().expect("lock").keys() {
            if let Some(rest) = path.strip_prefix(&prefix) {
                match rest.split_once('/') {
                    Some((first, _)) => entries.insert(first.to_owned(), true),
                    None => entries.insert(rest.to_owned(), false),
                };
            }
        }
        Ok(entries.into_iter().map(|(name, is_dir)| DirEntry { name, is_dir }).collect())
    }

    async fn read(&self, path: &str) -> PortResult<Option<Vec<u8>>> {
        let path = app_path(path)?;
        if self.unreadable.lock().expect("lock").iter().any(|dir| path.starts_with(&format!("{dir}/"))) {
            return Err(PortError::PermissionDenied(format!("{path}: a link inside the data folder is not followed")));
        }
        Ok(self.files.lock().expect("lock").get(&path).cloned())
    }

    async fn write(&self, path: &str, content: &[u8]) -> PortResult<()> {
        let path = app_path(path)?;
        if *self.fail_writes.lock().expect("lock") {
            return Err(PortError::Io(format!("{path}: the disk is full")));
        }
        self.files.lock().expect("lock").insert(path, content.to_vec());
        Ok(())
    }

    async fn remove(&self, path: &str) -> PortResult<()> {
        self.files.lock().expect("lock").remove(&app_path(path)?);
        Ok(())
    }

    async fn remove_dir_if_empty(&self, dir: &str) -> PortResult<bool> {
        let prefix = format!("{}/", app_path(dir)?);
        // Folders exist here only through the files in them.
        Ok(!self.files.lock().expect("lock").keys().any(|path| path.starts_with(&prefix)))
    }
}

// ---------------------------------------------------------------------------

/// A database that is healthy unless a test says what is wrong with it.
#[derive(Default)]
pub struct FakeStore(pub Mutex<Option<DatabaseProblem>>);

#[async_trait]
impl Store for FakeStore {
    fn status(&self) -> DatabaseStatus {
        DatabaseStatus { problem: *self.0.lock().expect("lock"), path: "/data/claudecodetoys.db".into(), detail: None }
    }

    async fn start_fresh(&self) -> PortResult<()> {
        *self.0.lock().expect("lock") = None;
        Ok(())
    }
}

#[derive(Default)]
pub struct MemoryHistory {
    records: Mutex<Vec<HistoryRecord>>,
    /// Makes `insert` fail, to prove nothing is written without a backup.
    pub fail_inserts: Mutex<bool>,
}

#[async_trait]
impl HistoryRepo for MemoryHistory {
    async fn insert(&self, record: &HistoryRecord) -> PortResult<()> {
        if *self.fail_inserts.lock().expect("lock") {
            return Err(PortError::Storage("disk full".to_owned()));
        }
        self.records.lock().expect("lock").push(record.clone());
        Ok(())
    }

    async fn remove(&self, id: &str) -> PortResult<()> {
        self.records.lock().expect("lock").retain(|record| record.entry.id != id);
        Ok(())
    }

    async fn list(&self, query: &HistoryQuery) -> PortResult<Vec<HistoryEntry>> {
        let records = self.records.lock().expect("lock");
        let wanted = query.search.as_ref().map(|text| text.to_lowercase());
        let holds = |r: &HistoryRecord| {
            wanted.as_ref().is_none_or(|text| r.entry.file.path.to_lowercase().contains(text) || r.entry.summary.to_lowercase().contains(text))
        };
        Ok(records
            .iter()
            .rev()
            .filter(|r| {
                holds(r) || r.entry.batch.as_ref().is_some_and(|batch| records.iter().any(|other| other.entry.batch.as_ref() == Some(batch) && holds(other)))
            })
            .filter(|r| query.feature.as_ref().is_none_or(|feature| r.entry.feature == *feature))
            .filter(|r| query.environment.as_ref().is_none_or(|env| r.entry.file.environment == *env))
            .filter(|r| query.path.as_ref().is_none_or(|path| r.entry.file.path == *path))
            .take(query.limit as usize)
            .map(|r| r.entry.clone())
            .collect())
    }

    async fn get(&self, id: &str) -> PortResult<Option<HistoryRecord>> {
        Ok(self.records.lock().expect("lock").iter().find(|r| r.entry.id == id).cloned())
    }

    async fn batch(&self, batch: &str) -> PortResult<Vec<HistoryRecord>> {
        Ok(self.records.lock().expect("lock").iter().filter(|r| r.entry.batch.as_deref() == Some(batch)).cloned().collect())
    }

    async fn purge_counts(&self, before: Option<&str>) -> PortResult<Vec<(EnvironmentId, u32)>> {
        let records = self.records.lock().expect("lock");
        let kept: Vec<&str> =
            records.iter().filter(|r| before.is_some_and(|before| r.entry.at.as_str() >= before)).filter_map(|r| r.entry.batch.as_deref()).collect();
        let mut counts = std::collections::BTreeMap::new();
        for r in records.iter() {
            let taken = before.is_none_or(|before| r.entry.at.as_str() < before && !r.entry.batch.as_deref().is_some_and(|batch| kept.contains(&batch)));
            if taken {
                *counts.entry(r.entry.file.environment.to_string()).or_insert(0u32) += 1;
            }
        }
        Ok(counts.into_iter().filter_map(|(id, count)| Some((EnvironmentId::parse(&id).ok()?, count))).collect())
    }

    async fn purge(&self, before: Option<&str>, dry_run: bool) -> PortResult<u32> {
        let mut records = self.records.lock().expect("lock");
        let old = |record: &HistoryRecord| before.is_none_or(|cutoff| record.entry.at.as_str() < cutoff);
        // A batch with any step that is not old enough stays whole.
        let kept_batches: Vec<String> = records.iter().filter(|r| !old(r)).filter_map(|r| r.entry.batch.clone()).collect();
        let goes = |record: &HistoryRecord| old(record) && record.entry.batch.as_ref().is_none_or(|batch| !kept_batches.contains(batch));
        let count = records.iter().filter(|r| goes(r)).count();
        if !dry_run {
            records.retain(|r| !goes(r));
        }
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }
}

#[derive(Default)]
pub struct MemoryPrefs(Mutex<BTreeMap<String, serde_json::Value>>);

#[async_trait]
impl PrefRepo for MemoryPrefs {
    async fn all(&self) -> PortResult<Vec<PrefEntry>> {
        Ok(self.0.lock().expect("lock").iter().map(|(key, value)| PrefEntry { key: key.clone(), value: value.clone() }).collect())
    }

    async fn set(&self, entry: &PrefEntry) -> PortResult<()> {
        let mut prefs = self.0.lock().expect("lock");
        if entry.value.is_null() {
            prefs.remove(&entry.key);
        } else {
            prefs.insert(entry.key.clone(), entry.value.clone());
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct MemoryProjects(Mutex<Vec<Project>>);

#[async_trait]
impl ProjectRepo for MemoryProjects {
    async fn list(&self, environment: Option<&EnvironmentId>) -> PortResult<Vec<Project>> {
        Ok(self.0.lock().expect("lock").iter().filter(|p| environment.is_none_or(|env| p.environment == *env)).cloned().collect())
    }

    async fn get(&self, id: &str) -> PortResult<Option<Project>> {
        Ok(self.0.lock().expect("lock").iter().find(|p| p.id == id).cloned())
    }

    async fn upsert(&self, project: &Project) -> PortResult<()> {
        let mut projects = self.0.lock().expect("lock");
        match projects.iter_mut().find(|p| p.id == project.id) {
            Some(existing) => *existing = project.clone(),
            None => projects.push(project.clone()),
        }
        Ok(())
    }

    async fn remove(&self, id: &str) -> PortResult<()> {
        self.0.lock().expect("lock").retain(|p| p.id != id);
        Ok(())
    }
}

#[derive(Default)]
pub struct MemoryProfiles(Mutex<Vec<Profile>>);

#[async_trait]
impl ProfileRepo for MemoryProfiles {
    async fn list(&self) -> PortResult<Vec<Profile>> {
        Ok(self.0.lock().expect("lock").clone())
    }

    async fn get(&self, id: &str) -> PortResult<Option<Profile>> {
        Ok(self.0.lock().expect("lock").iter().find(|p| p.id == id).cloned())
    }

    async fn upsert(&self, profile: &Profile) -> PortResult<()> {
        let mut profiles = self.0.lock().expect("lock");
        match profiles.iter_mut().find(|p| p.id == profile.id) {
            Some(existing) => *existing = profile.clone(),
            None => profiles.push(profile.clone()),
        }
        Ok(())
    }

    async fn remove(&self, id: &str) -> PortResult<()> {
        self.0.lock().expect("lock").retain(|p| p.id != id);
        Ok(())
    }
}

#[derive(Default)]
pub struct MemoryRegistry {
    snapshots: Mutex<HashMap<String, RegistrySnapshot>>,
    changes: Mutex<Vec<RegistryChangeNotice>>,
}

#[async_trait]
impl RegistryRepo for MemoryRegistry {
    async fn latest(&self, environment: &EnvironmentId) -> PortResult<Option<RegistrySnapshot>> {
        Ok(self.snapshots.lock().expect("lock").get(environment.as_str()).cloned())
    }

    async fn save(&self, environment: &EnvironmentId, snapshot: &RegistrySnapshot) -> PortResult<()> {
        self.snapshots.lock().expect("lock").insert(environment.to_string(), snapshot.clone());
        Ok(())
    }

    async fn changes(&self, environment: &EnvironmentId) -> PortResult<Vec<RegistryChangeNotice>> {
        Ok(self.changes.lock().expect("lock").iter().rev().filter(|c| c.environment == *environment).cloned().collect())
    }

    async fn add_change(&self, notice: &RegistryChangeNotice) -> PortResult<()> {
        self.changes.lock().expect("lock").push(notice.clone());
        Ok(())
    }

    async fn acknowledge(&self, id: &str) -> PortResult<()> {
        for change in self.changes.lock().expect("lock").iter_mut().filter(|c| c.id == id) {
            change.acknowledged = true;
        }
        Ok(())
    }
}

/// Answers fetches from what a test put there; anything else fails.
#[derive(Default)]
pub struct FakeFetcher {
    answers: Mutex<HashMap<String, PortResult<Vec<u8>>>>,
    asked: Mutex<Vec<String>>,
}

impl FakeFetcher {
    /// The project's own short pages and the bundled schema, at the
    /// addresses the app asks for. `repo_root` is the repository.
    pub fn sample(repo_root: &str) -> Self {
        let fetcher = Self::default();
        for page in ["settings-reference", "env-vars", "cli-reference", "hooks"] {
            let text = std::fs::read(format!("{repo_root}/tests/fixtures/docs/{page}.md")).map_err(|e| PortError::Io(e.to_string()));
            fetcher.answer(&format!("https://code.claude.com/docs/en/{page}.md"), text);
        }
        fetcher.answer("https://www.schemastore.org/claude-code-settings.json", Ok(crate::knowledge::BUNDLED_SCHEMA.as_bytes().to_vec()));
        fetcher
    }

    pub fn answer(&self, url: &str, answer: PortResult<Vec<u8>>) {
        self.answers.lock().expect("lock").insert(url.to_owned(), answer);
    }

    /// Every address asked for, in order.
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("lock").clone()
    }
}

#[async_trait]
impl ReferenceFetcher for FakeFetcher {
    async fn fetch(&self, url: &str, _max_bytes: usize) -> PortResult<Vec<u8>> {
        self.asked.lock().expect("lock").push(url.to_owned());
        self.answers.lock().expect("lock").get(url).cloned().unwrap_or_else(|| Err(PortError::Io("not reachable".to_owned())))
    }
}
