//! SQLite storage for application-owned data.
//!
//! All SQL lives in this module. The rest of the application sees only the
//! repository traits, so the database can be replaced without touching it.

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};

use async_trait::async_trait;
use cct_application::ports::{HistoryRecord, HistoryRepo, PortError, PortResult, PrefRepo, ProfileRepo, ProjectRepo, RegistryRepo, Store};
use cct_contracts::dto::{
    DatabaseProblem, DatabaseStatus, EnvironmentId, FileRef, HistoryEntry, HistoryKind, HistoryQuery, PrefEntry, Profile, Project, RegistryChangeNotice,
};
use cct_domain::preferences;
use cct_domain::registry::{RegistryDiff, RegistrySnapshot};
use sqlx::migrate::MigrateError;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteRow};
use sqlx::{Row, SqlitePool};

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

fn storage(error: impl std::fmt::Display) -> PortError {
    PortError::Storage(error.to_string())
}

#[derive(Clone)]
pub struct Database {
    /// Shared and replaceable: starting fresh swaps the pool under every repository.
    state: Arc<RwLock<State>>,
}

struct State {
    pool: SqlitePool,
    /// The file the app uses, also while it cannot be opened.
    path: Option<PathBuf>,
    problem: Option<(DatabaseProblem, String)>,
}

/// How the database was opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenOutcome {
    Ready,
    /// The file could not be opened or migrated. The application runs with
    /// an empty in-memory database, and the file is left as it is.
    Degraded {
        problem: DatabaseProblem,
        reason: String,
    },
}

/// History holds file content, credentials included, so only its owner may
/// read the database. SQLite gives new side files the same permissions; ones
/// left by an unclean exit keep theirs, so they are tightened too. A mount
/// that refuses `chmod` does not stop the database from opening.
fn keep_private(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(path)?;
        for suffix in ["", "-wal", "-shm"] {
            let mut file = path.as_os_str().to_owned();
            file.push(suffix);
            if let Err(error) = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(file = %file.display(), %error, "the database could not be closed to other users");
            }
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// The copies of the database the app may leave beside it.
const COPIES: [&str; 3] = [".pre-migration", ".unreadable", ".set-aside"];

/// The ones that are there for their history, and go when all of it is
/// deleted. A database set aside is a whole one, with the profiles and
/// projects in it, so only the user removes it.
const PURGED_COPIES: [&str; 2] = [".pre-migration", ".unreadable"];

/// `claudecodetoys.db` with `suffix` after it.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// A name beside the database that nothing has yet, so that no kept copy is
/// ever written over. A log left under a name takes that name too.
fn unused(path: &Path, suffix: &str) -> PathBuf {
    let mut candidate = beside(path, suffix);
    let mut number = 1;
    while ["", "-wal", "-shm"].iter().any(|side| beside(&candidate, side).exists()) {
        number += 1;
        candidate = beside(path, &format!("{suffix}.{number}"));
    }
    candidate
}

/// Renames every file that is there, or none of them. Gives back what moved,
/// so that undoing it never touches anything else.
fn move_together(files: &[(PathBuf, PathBuf)]) -> std::io::Result<Vec<&(PathBuf, PathBuf)>> {
    let mut moved = Vec::new();
    for file in files {
        let (from, to) = file;
        if !from.exists() {
            continue;
        }
        if let Err(error) = std::fs::rename(from, to) {
            move_back(&moved)?;
            return Err(error);
        }
        moved.push(file);
    }
    Ok(moved)
}

fn move_back(moved: &[&(PathBuf, PathBuf)]) -> std::io::Result<()> {
    moved.iter().try_for_each(|(from, to)| std::fs::rename(to, from))
}

/// Every copy of these kinds beside the database, with what SQLite keeps next to them.
fn copies(path: &Path, kinds: &[&str]) -> std::io::Result<Vec<PathBuf>> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|name| name.to_str())) else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name().to_str().and_then(|file| file.strip_prefix(name)).is_some_and(|rest| kinds.iter().any(|copy| rest.starts_with(copy))) {
            found.push(entry.path());
        }
    }
    Ok(found)
}

fn problem_of(error: &str) -> DatabaseProblem {
    if error.contains("not a database") || error.contains("malformed") { DatabaseProblem::Damaged } else { DatabaseProblem::Unavailable }
}

/// Why bringing the database up to date failed. What the computer refuses
/// (space, permission, another program) passes; what the file holds does not,
/// and only starting fresh gets past it.
fn migration_problem(error: &MigrateError) -> DatabaseProblem {
    const PASSING: [&str; 7] = ["readonly", "read-only", "disk is full", "disk I/O", "is locked", "unable to open", "out of memory"];
    let text = error.to_string();
    match error {
        MigrateError::VersionMissing(_) => DatabaseProblem::Newer,
        _ if problem_of(&text) == DatabaseProblem::Damaged => DatabaseProblem::Damaged,
        MigrateError::VersionMismatch(_) | MigrateError::Dirty(_) => DatabaseProblem::Upgrade,
        MigrateError::Execute(_) | MigrateError::ExecuteMigration(..) if !PASSING.iter().any(|passing| text.contains(passing)) => DatabaseProblem::Upgrade,
        _ => DatabaseProblem::Unavailable,
    }
}

/// Opens (creating if needed) the database file and applies migrations.
/// The file is copied before any migration runs, so a failed migration
/// cannot lose data.
async fn open_pool(path: &Path) -> Result<(SqlitePool, bool), (DatabaseProblem, String)> {
    let failed = |error: &dyn std::fmt::Display| {
        let text = error.to_string();
        (problem_of(&text), text)
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| failed(&error))?;
    }
    keep_private(path).map_err(|error| failed(&error))?;
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        // History can hold credentials that were in the files, so whatever is
        // deleted, one entry taken back after a failed save included, is
        // overwritten instead of left in freed pages.
        .pragma("secure_delete", "ON")
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(5));
    let pool = SqlitePoolOptions::new().max_connections(4).connect_with(options).await.map_err(|error| failed(&error))?;

    let upgrade = needs_upgrade(&pool).await;
    let outcome = async {
        if upgrade {
            // Flush the write-ahead log so the copy is complete on its own.
            let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)").execute(&pool).await;
            keep_copy(path).map_err(|error| failed(&error))?;
        }
        MIGRATOR.run(&pool).await.map_err(|error| (migration_problem(&error), error.to_string()))
    }
    .await;
    match outcome {
        Ok(()) => Ok((pool, upgrade)),
        Err(error) => {
            pool.close().await;
            Err(error)
        }
    }
}

/// Copies the file before an upgrade, unless an identical copy is there from
/// an attempt that failed.
fn keep_copy(path: &Path) -> std::io::Result<()> {
    let now = std::fs::read(path)?;
    let kept = copies(path, &COPIES)?.into_iter().any(|copy| std::fs::read(copy).is_ok_and(|bytes| bytes == now));
    if !kept {
        std::fs::copy(path, unused(path, ".pre-migration"))?;
    }
    Ok(())
}

/// The copy made before an upgrade is kept until the app has started once
/// more without one: by then the upgrade is known to work.
fn drop_upgrade_copies(path: &Path) {
    for copy in copies(path, &[".pre-migration"]).unwrap_or_default() {
        if let Err(error) = std::fs::remove_file(&copy) {
            tracing::warn!(file = %copy.display(), %error, "the copy from before the upgrade could not be removed");
        }
    }
}

async fn memory_pool() -> PortResult<SqlitePool> {
    let options = SqliteConnectOptions::from_str("sqlite::memory:").map_err(storage)?.foreign_keys(true);
    // One connection: each in-memory connection is its own database.
    let pool = SqlitePoolOptions::new().max_connections(1).connect_with(options).await.map_err(storage)?;
    MIGRATOR.run(&pool).await.map_err(storage)?;
    Ok(pool)
}

/// True when the file already holds data from an earlier version and has
/// migrations still to apply. A brand-new file needs no backup.
async fn needs_upgrade(pool: &SqlitePool) -> bool {
    let applied: Vec<i64> = sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success = 1").fetch_all(pool).await.unwrap_or_default();
    !applied.is_empty() && MIGRATOR.iter().any(|migration| !applied.contains(&migration.version))
}

impl Database {
    fn with(pool: SqlitePool, path: Option<PathBuf>, problem: Option<(DatabaseProblem, String)>) -> Self {
        Self { state: Arc::new(RwLock::new(State { pool, path, problem })) }
    }

    fn read(&self) -> RwLockReadGuard<'_, State> {
        self.state.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn pool(&self) -> SqlitePool {
        self.read().pool.clone()
    }

    pub async fn open(path: &Path) -> PortResult<Self> {
        let (pool, _) = open_pool(path).await.map_err(|(_, reason)| PortError::Storage(reason))?;
        Ok(Self::with(pool, Some(path.to_owned()), None))
    }

    /// An empty database held in memory.
    pub async fn in_memory() -> PortResult<Self> {
        Ok(Self::with(memory_pool().await?, None, None))
    }

    /// Opens the file, falling back to memory so the application still
    /// starts, and can say what is wrong, when the database cannot be used.
    pub async fn open_or_degrade(path: &Path) -> PortResult<(Self, OpenOutcome)> {
        match open_pool(path).await {
            Ok((pool, upgraded)) => {
                if !upgraded {
                    drop_upgrade_copies(path);
                }
                Ok((Self::with(pool, Some(path.to_owned()), None), OpenOutcome::Ready))
            }
            Err((problem, reason)) => {
                tracing::error!(%reason, ?problem, "application database unavailable; continuing in memory");
                let database = Self::with(memory_pool().await?, Some(path.to_owned()), Some((problem, reason.clone())));
                Ok((database, OpenOutcome::Degraded { problem, reason }))
            }
        }
    }

    pub async fn close(&self) {
        self.pool().close().await;
    }
}

#[async_trait]
impl Store for Database {
    fn status(&self) -> DatabaseStatus {
        let state = self.read();
        DatabaseStatus {
            problem: state.problem.as_ref().map(|(problem, _)| *problem),
            path: state.path.as_ref().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default(),
            detail: state.problem.as_ref().map(|(_, reason)| reason.clone()),
        }
    }

    async fn start_fresh(&self) -> PortResult<()> {
        let path = match (&self.read().path, &self.read().problem) {
            (Some(path), Some((DatabaseProblem::Damaged | DatabaseProblem::Newer | DatabaseProblem::Upgrade, _))) => path.clone(),
            _ => return Err(PortError::Storage("there is no database to set aside".into())),
        };
        let kept = unused(&path, ".set-aside");
        // The write-ahead log belongs to the file and moves with it.
        let files = ["", "-wal", "-shm"].map(|suffix| (beside(&path, suffix), beside(&kept, suffix)));
        // The log belongs with its database: neither is left without the other.
        let moved = move_together(&files).map_err(storage)?;
        match open_pool(&path).await {
            Ok((pool, _)) => {
                let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
                state.pool = pool;
                state.problem = None;
                Ok(())
            }
            Err((_, reason)) => {
                // Whatever is there now was made by the attempt to start again.
                for (made, _) in &files {
                    let _ = std::fs::remove_file(made);
                }
                move_back(&moved).map_err(storage)?;
                Err(PortError::Storage(reason))
            }
        }
    }

    async fn close(&self) {
        Database::close(self).await;
    }
}

fn kind_text(kind: HistoryKind) -> &'static str {
    match kind {
        HistoryKind::Created => "created",
        HistoryKind::Modified => "modified",
        HistoryKind::Deleted => "deleted",
        HistoryKind::Restored => "restored",
    }
}

fn kind_from(text: &str) -> HistoryKind {
    match text {
        "created" => HistoryKind::Created,
        "deleted" => HistoryKind::Deleted,
        "restored" => HistoryKind::Restored,
        _ => HistoryKind::Modified,
    }
}

fn environment_from(text: &str) -> PortResult<EnvironmentId> {
    EnvironmentId::parse(text).map_err(storage)
}

fn history_entry(row: &SqliteRow) -> PortResult<HistoryEntry> {
    Ok(HistoryEntry {
        id: row.try_get("id").map_err(storage)?,
        at: row.try_get("at").map_err(storage)?,
        file: FileRef { environment: environment_from(row.try_get("environment").map_err(storage)?)?, path: row.try_get("path").map_err(storage)? },
        kind: kind_from(row.try_get("kind").map_err(storage)?),
        feature: row.try_get("feature").map_err(storage)?,
        summary: row.try_get("summary").map_err(storage)?,
        lines_added: row.try_get::<i64, _>("lines_added").map_err(storage)? as u32,
        lines_removed: row.try_get::<i64, _>("lines_removed").map_err(storage)? as u32,
        batch: row.try_get("batch").map_err(storage)?,
    })
}

fn history_record(row: &SqliteRow) -> PortResult<HistoryRecord> {
    Ok(HistoryRecord {
        entry: history_entry(row)?,
        before: row.try_get("before_text").map_err(storage)?,
        after: row.try_get("after_text").map_err(storage)?,
        mode: row.try_get::<Option<i64>, _>("mode").map_err(storage)?.and_then(|mode| u32::try_from(mode).ok()),
    })
}

const HISTORY_COLUMNS: &str = "id, at, environment, path, kind, feature, summary, lines_added, lines_removed, batch";

/// The entries a purge takes: older than `?1`, and not part of a batch that
/// still has a newer step. With no time (`?1` NULL), every entry.
const PURGE_WHERE: &str =
    "(?1 IS NULL OR (at < ?1 AND (batch IS NULL OR batch NOT IN (SELECT batch FROM change_history WHERE batch IS NOT NULL AND at >= ?1))))";

/// A change whose file path or summary holds the text searched for.
const MATCHES: &str = r"(path LIKE ?4 ESCAPE '\' OR summary LIKE ?4 ESCAPE '\')";

/// `text` as a `LIKE` pattern that finds it anywhere, taken letter for letter.
fn like_pattern(text: &str) -> String {
    format!("%{}%", text.replace('\\', r"\\").replace('%', r"\%").replace('_', r"\_"))
}

#[async_trait]
impl HistoryRepo for Database {
    async fn insert(&self, record: &HistoryRecord) -> PortResult<()> {
        let entry = &record.entry;
        sqlx::query(
            "INSERT INTO change_history (id, at, environment, path, kind, feature, summary, lines_added, lines_removed, before_text, after_text, batch, mode)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&entry.id)
        .bind(&entry.at)
        .bind(entry.file.environment.as_str())
        .bind(&entry.file.path)
        .bind(kind_text(entry.kind))
        .bind(&entry.feature)
        .bind(&entry.summary)
        .bind(i64::from(entry.lines_added))
        .bind(i64::from(entry.lines_removed))
        .bind(&record.before)
        .bind(&record.after)
        .bind(&entry.batch)
        .bind(record.mode.map(i64::from))
        .execute(&self.pool())
        .await
        .map_err(storage)?;
        Ok(())
    }

    async fn remove(&self, id: &str) -> PortResult<()> {
        sqlx::query("DELETE FROM change_history WHERE id = ?").bind(id).execute(&self.pool()).await.map_err(storage)?;
        Ok(())
    }

    async fn list(&self, query: &HistoryQuery) -> PortResult<Vec<HistoryEntry>> {
        let sql = format!(
            "SELECT {HISTORY_COLUMNS} FROM change_history
             WHERE (?1 IS NULL OR environment = ?1) AND (?2 IS NULL OR path = ?2)
               AND (?4 IS NULL OR {MATCHES} OR batch IN (SELECT batch FROM change_history WHERE batch IS NOT NULL AND {MATCHES}))
               AND (?5 IS NULL OR feature = ?5)
             ORDER BY at DESC, rowid DESC LIMIT ?3"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(query.environment.as_ref().map(EnvironmentId::as_str))
            .bind(query.path.as_deref())
            .bind(i64::from(query.limit))
            .bind(query.search.as_deref().map(like_pattern))
            .bind(query.feature.as_deref())
            .fetch_all(&self.pool())
            .await
            .map_err(storage)?;
        rows.iter().map(history_entry).collect()
    }

    async fn get(&self, id: &str) -> PortResult<Option<HistoryRecord>> {
        let sql = format!("SELECT {HISTORY_COLUMNS}, before_text, after_text, mode FROM change_history WHERE id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(id).fetch_optional(&self.pool()).await.map_err(storage)?;
        row.as_ref().map(history_record).transpose()
    }

    async fn batch(&self, batch: &str) -> PortResult<Vec<HistoryRecord>> {
        // The row order is the order the steps were recorded in, even when
        // several share a second.
        let sql = format!("SELECT {HISTORY_COLUMNS}, before_text, after_text, mode FROM change_history WHERE batch = ? ORDER BY rowid");
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(batch).fetch_all(&self.pool()).await.map_err(storage)?;
        rows.iter().map(history_record).collect()
    }

    async fn purge_counts(&self, before: Option<&str>) -> PortResult<Vec<(EnvironmentId, u32)>> {
        let sql = format!("SELECT environment, COUNT(*) AS steps FROM change_history WHERE {PURGE_WHERE} GROUP BY environment ORDER BY environment");
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(before).fetch_all(&self.pool()).await.map_err(storage)?;
        rows.iter()
            .map(|row| {
                let environment: String = row.try_get("environment").map_err(storage)?;
                let steps: i64 = row.try_get("steps").map_err(storage)?;
                let environment = EnvironmentId::parse(&environment).map_err(|error| PortError::Storage(error.to_string()))?;
                Ok((environment, u32::try_from(steps).unwrap_or(u32::MAX)))
            })
            .collect()
    }

    async fn purge(&self, before: Option<&str>, dry_run: bool) -> PortResult<u32> {
        if dry_run {
            let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM change_history WHERE {PURGE_WHERE}")))
                .bind(before)
                .fetch_one(&self.pool())
                .await
                .map_err(storage)?;
            return Ok(u32::try_from(count).unwrap_or(u32::MAX));
        }
        // Every connection overwrites what it frees; the checkpoint below then
        // moves that out of the write-ahead log.
        let mut connection = self.pool().acquire().await.map_err(storage)?;
        let deleted = sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM change_history WHERE {PURGE_WHERE}"))).bind(before).execute(&mut *connection).await;
        let removed = deleted.map_err(storage)?.rows_affected();
        // The copies kept beside the database hold history too. While the database cannot be
        // used they may be the only good ones, so they stay.
        let path = {
            let state = self.read();
            state.path.clone().filter(|_| before.is_none() && state.problem.is_none())
        };
        if let Some(path) = path {
            for copy in copies(&path, &PURGED_COPIES).map_err(storage)? {
                std::fs::remove_file(&copy).map_err(storage)?;
            }
        }
        // Deleting everything also rewrites the file, which clears what an
        // earlier version of the app left in freed pages.
        if before.is_none()
            && let Err(error) = sqlx::query("VACUUM").execute(&mut *connection).await
        {
            tracing::warn!(%error, "the database could not be rewritten after deleting history");
        }
        if (removed > 0 || before.is_none())
            && let Err(error) = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)").execute(&mut *connection).await
        {
            tracing::warn!(%error, "the database log could not be cleared after deleting history");
        }
        Ok(u32::try_from(removed).unwrap_or(u32::MAX))
    }
}

/// The preferences whose unreadable values the interface reports.
const ARRANGED: [&str; 4] = [preferences::SHORTCUTS, preferences::SIDEBAR, preferences::DASHBOARD, preferences::PROJECT_ORDER];

#[async_trait]
impl PrefRepo for Database {
    async fn all(&self) -> PortResult<Vec<PrefEntry>> {
        let rows = sqlx::query("SELECT key, value FROM preferences ORDER BY key").fetch_all(&self.pool()).await.map_err(storage)?;
        Ok(rows
            .iter()
            .filter_map(|row| {
                let key: String = row.try_get("key").ok()?;
                let text: String = row.try_get("value").ok()?;
                let value = match serde_json::from_str(&text) {
                    Ok(value) => value,
                    // Text that is not JSON in a key the user arranges is handed on as a
                    // string. No such key holds a string, so the interface reports it as
                    // unreadable. Dropping the row would pass it off as never set.
                    Err(_) if ARRANGED.contains(&key.as_str()) => serde_json::Value::String(text),
                    Err(_) => return None,
                };
                Some(PrefEntry { key, value })
            })
            .collect())
    }

    async fn set(&self, entry: &PrefEntry) -> PortResult<()> {
        if entry.value.is_null() {
            sqlx::query("DELETE FROM preferences WHERE key = ?").bind(&entry.key).execute(&self.pool()).await.map_err(storage)?;
        } else {
            sqlx::query("INSERT INTO preferences (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value")
                .bind(&entry.key)
                .bind(entry.value.to_string())
                .execute(&self.pool())
                .await
                .map_err(storage)?;
        }
        Ok(())
    }
}

fn project(row: &SqliteRow) -> PortResult<Project> {
    let flag = |name: &str| -> PortResult<bool> { Ok(row.try_get::<i64, _>(name).map_err(storage)? != 0) };
    Ok(Project {
        id: row.try_get("id").map_err(storage)?,
        environment: environment_from(row.try_get("environment").map_err(storage)?)?,
        path: row.try_get("path").map_err(storage)?,
        name: row.try_get("name").map_err(storage)?,
        favorite: flag("favorite")?,
        last_opened_at: row.try_get("last_opened_at").map_err(storage)?,
        exists: flag("dir_exists")?,
        has_claude_dir: flag("has_claude_dir")?,
        has_claude_md: flag("has_claude_md")?,
        has_mcp_json: flag("has_mcp_json")?,
    })
}

#[async_trait]
impl ProjectRepo for Database {
    async fn list(&self, environment: Option<&EnvironmentId>) -> PortResult<Vec<Project>> {
        let rows = sqlx::query("SELECT * FROM projects WHERE (?1 IS NULL OR environment = ?1) ORDER BY name COLLATE NOCASE")
            .bind(environment.map(EnvironmentId::as_str))
            .fetch_all(&self.pool())
            .await
            .map_err(storage)?;
        rows.iter().map(project).collect()
    }

    async fn get(&self, id: &str) -> PortResult<Option<Project>> {
        let row = sqlx::query("SELECT * FROM projects WHERE id = ?").bind(id).fetch_optional(&self.pool()).await.map_err(storage)?;
        row.as_ref().map(project).transpose()
    }

    async fn upsert(&self, project: &Project) -> PortResult<()> {
        sqlx::query(
            "INSERT INTO projects (id, environment, path, name, favorite, last_opened_at, dir_exists, has_claude_dir, has_claude_md, has_mcp_json)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET
                 name = excluded.name, favorite = excluded.favorite, last_opened_at = excluded.last_opened_at,
                 dir_exists = excluded.dir_exists, has_claude_dir = excluded.has_claude_dir,
                 has_claude_md = excluded.has_claude_md, has_mcp_json = excluded.has_mcp_json",
        )
        .bind(&project.id)
        .bind(project.environment.as_str())
        .bind(&project.path)
        .bind(&project.name)
        .bind(i64::from(project.favorite))
        .bind(&project.last_opened_at)
        .bind(i64::from(project.exists))
        .bind(i64::from(project.has_claude_dir))
        .bind(i64::from(project.has_claude_md))
        .bind(i64::from(project.has_mcp_json))
        .execute(&self.pool())
        .await
        .map_err(storage)?;
        Ok(())
    }

    async fn remove(&self, id: &str) -> PortResult<()> {
        sqlx::query("DELETE FROM projects WHERE id = ?").bind(id).execute(&self.pool()).await.map_err(storage)?;
        Ok(())
    }
}

fn profile(row: &SqliteRow) -> Option<Profile> {
    let settings: String = row.try_get("settings").ok()?;
    Some(Profile {
        id: row.try_get("id").ok()?,
        name: row.try_get("name").ok()?,
        description: row.try_get("description").ok()?,
        settings: serde_json::from_str(&settings).ok()?,
        owner: cct_contracts::dto::Owner::User,
        updated_at: row.try_get("updated_at").ok()?,
    })
}

#[async_trait]
impl ProfileRepo for Database {
    async fn list(&self) -> PortResult<Vec<Profile>> {
        let rows = sqlx::query("SELECT * FROM profiles ORDER BY name COLLATE NOCASE").fetch_all(&self.pool()).await.map_err(storage)?;
        Ok(rows.iter().filter_map(profile).collect())
    }

    async fn get(&self, id: &str) -> PortResult<Option<Profile>> {
        let row = sqlx::query("SELECT * FROM profiles WHERE id = ?").bind(id).fetch_optional(&self.pool()).await.map_err(storage)?;
        Ok(row.as_ref().and_then(profile))
    }

    async fn upsert(&self, profile: &Profile) -> PortResult<()> {
        sqlx::query(
            "INSERT INTO profiles (id, name, description, settings, updated_at) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET name = excluded.name, description = excluded.description,
                 settings = excluded.settings, updated_at = excluded.updated_at",
        )
        .bind(&profile.id)
        .bind(&profile.name)
        .bind(&profile.description)
        .bind(profile.settings.to_string())
        .bind(&profile.updated_at)
        .execute(&self.pool())
        .await
        .map_err(storage)?;
        Ok(())
    }

    async fn remove(&self, id: &str) -> PortResult<()> {
        sqlx::query("DELETE FROM profiles WHERE id = ?").bind(id).execute(&self.pool()).await.map_err(storage)?;
        Ok(())
    }
}

#[async_trait]
impl RegistryRepo for Database {
    async fn latest(&self, environment: &EnvironmentId) -> PortResult<Option<RegistrySnapshot>> {
        let payload: Option<String> = sqlx::query_scalar("SELECT payload FROM registry_snapshots WHERE environment = ?")
            .bind(environment.as_str())
            .fetch_optional(&self.pool())
            .await
            .map_err(storage)?;
        // A snapshot written by an incompatible version is treated as absent:
        // discovery simply runs again.
        Ok(payload.and_then(|text| serde_json::from_str(&text).ok()))
    }

    async fn save(&self, environment: &EnvironmentId, snapshot: &RegistrySnapshot) -> PortResult<()> {
        let payload = serde_json::to_string(snapshot).map_err(storage)?;
        sqlx::query(
            "INSERT INTO registry_snapshots (environment, cli_version, created_at, payload) VALUES (?, ?, ?, ?)
             ON CONFLICT (environment) DO UPDATE SET cli_version = excluded.cli_version, created_at = excluded.created_at, payload = excluded.payload",
        )
        .bind(environment.as_str())
        .bind(&snapshot.cli_version)
        .bind(&snapshot.created_at)
        .bind(payload)
        .execute(&self.pool())
        .await
        .map_err(storage)?;
        Ok(())
    }

    async fn changes(&self, environment: &EnvironmentId) -> PortResult<Vec<RegistryChangeNotice>> {
        let rows = sqlx::query(
            "SELECT id, created_at, payload, acknowledged FROM registry_changes WHERE environment = ? ORDER BY created_at DESC, rowid DESC LIMIT 50",
        )
        .bind(environment.as_str())
        .fetch_all(&self.pool())
        .await
        .map_err(storage)?;
        Ok(rows
            .iter()
            .filter_map(|row| {
                let payload: String = row.try_get("payload").ok()?;
                let diff: RegistryDiff = serde_json::from_str(&payload).ok()?;
                Some(RegistryChangeNotice {
                    id: row.try_get("id").ok()?,
                    environment: environment.clone(),
                    created_at: row.try_get("created_at").ok()?,
                    diff,
                    acknowledged: row.try_get::<i64, _>("acknowledged").ok()? != 0,
                })
            })
            .collect())
    }

    async fn add_change(&self, notice: &RegistryChangeNotice) -> PortResult<()> {
        let payload = serde_json::to_string(&notice.diff).map_err(storage)?;
        sqlx::query("INSERT INTO registry_changes (id, environment, created_at, payload, acknowledged) VALUES (?, ?, ?, ?, ?)")
            .bind(&notice.id)
            .bind(notice.environment.as_str())
            .bind(&notice.created_at)
            .bind(payload)
            .bind(i64::from(notice.acknowledged))
            .execute(&self.pool())
            .await
            .map_err(storage)?;
        Ok(())
    }

    async fn acknowledge(&self, id: &str) -> PortResult<()> {
        sqlx::query("UPDATE registry_changes SET acknowledged = 1 WHERE id = ?").bind(id).execute(&self.pool()).await.map_err(storage)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cct_domain::registry::{CapabilityEntry, CapabilityKind, ChangeKind, RegistryChange};
    use serde_json::json;

    fn entry(id: &str, at: &str, path: &str) -> HistoryRecord {
        HistoryRecord {
            entry: HistoryEntry {
                id: id.into(),
                at: at.into(),
                file: FileRef { environment: EnvironmentId::host(), path: path.into() },
                kind: HistoryKind::Modified,
                feature: "settings".into(),
                summary: "Set model".into(),
                lines_added: 1,
                lines_removed: 1,
                batch: None,
            },
            before: Some("{}".into()),
            after: None,
            mode: None,
        }
    }

    fn step(id: &str, at: &str, batch: &str) -> HistoryRecord {
        let mut record = entry(id, at, &format!("/home/me/.claude/skills/x/{id}.md"));
        record.entry.batch = Some(batch.into());
        record
    }

    fn ids(records: &[HistoryEntry]) -> Vec<&str> {
        records.iter().map(|entry| entry.id.as_str()).collect()
    }

    async fn all(db: &Database) -> Vec<HistoryEntry> {
        HistoryRepo::list(db, &HistoryQuery { environment: None, path: None, search: None, feature: None, limit: 100 }).await.expect("list")
    }

    #[tokio::test]
    async fn nothing_of_a_deleted_entry_stays_in_the_file() {
        let folder = tempfile::tempdir().expect("tempdir");
        let path = folder.path().join("app.db");
        let holds = |marker: &str| {
            ["", "-wal"]
                .iter()
                .any(|side| std::fs::read(beside(&path, side)).is_ok_and(|bytes| bytes.windows(marker.len()).any(|part| part == marker.as_bytes())))
        };
        let record = |id: &str, marker: &str| HistoryRecord { before: Some(marker.repeat(2000)), ..entry(id, "2026-11-01T10:00:00Z", "/x/settings.json") };

        // Taken back after a save that failed.
        let db = Database::open(&path).await.expect("db");
        db.insert(&record("taken-back", "first-marker")).await.expect("insert");
        db.insert(&record("kept", "kept-marker")).await.expect("insert");
        HistoryRepo::remove(&db, "taken-back").await.expect("remove");
        db.close().await;
        assert!(!holds("first-marker") && holds("kept-marker"));

        // Left behind by a version that did not overwrite, then all deleted.
        let db = Database::open(&path).await.expect("db");
        let mut connection = db.pool().acquire().await.expect("connection");
        sqlx::query("PRAGMA secure_delete = OFF").execute(&mut *connection).await.expect("off");
        db.insert(&record("old", "old-marker")).await.expect("insert");
        sqlx::query("DELETE FROM change_history WHERE id = 'old'").execute(&mut *connection).await.expect("delete");
        sqlx::query("PRAGMA secure_delete = ON").execute(&mut *connection).await.expect("on");
        drop(connection);
        HistoryRepo::purge(&db, None, false).await.expect("purge");
        db.close().await;
        assert!(!holds("old-marker") && !holds("kept-marker"));
    }

    #[tokio::test]
    async fn the_steps_of_a_batch_come_back_in_the_order_they_were_recorded() {
        let db = Database::in_memory().await.expect("db");
        // Same second, and ids that sort the other way round.
        db.insert(&step("b", "2026-11-01T10:00:00Z", "batch-1")).await.expect("insert");
        let script = HistoryRecord { mode: Some(0o755), ..step("a", "2026-11-01T10:00:00Z", "batch-1") };
        db.insert(&script).await.expect("insert");
        db.insert(&entry("single", "2026-11-01T10:00:01Z", "/x/settings.json")).await.expect("insert");

        let steps = HistoryRepo::batch(&db, "batch-1").await.expect("batch");
        assert_eq!(steps.iter().map(|record| record.entry.id.as_str()).collect::<Vec<_>>(), vec!["b", "a"]);
        assert_eq!(steps[0].entry.batch.as_deref(), Some("batch-1"));
        assert_eq!(steps[0].before.as_deref(), Some("{}"));
        assert_eq!(steps.iter().map(|record| record.mode).collect::<Vec<_>>(), vec![None, Some(0o755)]);
        assert!(HistoryRepo::batch(&db, "missing").await.expect("batch").is_empty());
        let listed = all(&db).await;
        assert_eq!(listed.iter().find(|entry| entry.id == "single").and_then(|entry| entry.batch.clone()), None);
        assert_eq!(listed.iter().find(|entry| entry.id == "a").and_then(|entry| entry.batch.clone()).as_deref(), Some("batch-1"));
    }

    #[tokio::test]
    async fn history_is_searched_letter_for_letter_and_a_batch_is_found_whole() {
        let db = Database::in_memory().await.expect("db");
        db.insert(&entry("plain", "2026-11-01T10:00:00Z", "/x/settings.json")).await.expect("insert");
        db.insert(&entry("underscore", "2026-11-01T10:00:01Z", "/x/my_file 100%.json")).await.expect("insert");
        db.insert(&step("one", "2026-11-01T10:00:02Z", "batch")).await.expect("insert");
        db.insert(&step("two", "2026-11-01T10:00:03Z", "batch")).await.expect("insert");
        let found = |search: &'static str, feature: Option<&'static str>| {
            let query = HistoryQuery { environment: None, path: None, search: Some(search.into()), feature: feature.map(Into::into), limit: 100 };
            let db = &db;
            async move { HistoryRepo::list(db, &query).await.expect("list").into_iter().map(|entry| entry.id).collect::<Vec<_>>() }
        };
        assert_eq!(found("MY_FILE 100%", None).await, ["underscore"]);
        assert_eq!(found("%", None).await, ["underscore"], "not a wildcard");
        assert_eq!(found("\\", None).await, Vec::<String>::new());
        assert_eq!(found("two.md", None).await, ["two", "one"]);
        assert_eq!(found("set model", Some("profiles")).await, Vec::<String>::new());
        let mut other = entry("wsl", "2026-11-01T10:00:04Z", "/h/settings.json");
        other.entry.file.environment = EnvironmentId::wsl("Ubuntu");
        db.insert(&other).await.expect("insert");
        assert_eq!(db.purge_counts(None).await.expect("counts"), [(EnvironmentId::host(), 4), (EnvironmentId::wsl("Ubuntu"), 1)]);
    }

    #[tokio::test]
    async fn a_purge_takes_what_is_older_and_never_half_a_batch() {
        let db = Database::in_memory().await.expect("db");
        db.insert(&entry("old", "2026-10-01T10:00:00Z", "/x/settings.json")).await.expect("insert");
        db.insert(&step("old-batch-1", "2026-11-01T10:00:00Z", "old")).await.expect("insert");
        db.insert(&step("old-batch-2", "2026-11-01T10:00:00Z", "old")).await.expect("insert");
        // A batch that started before the cut and ended after it stays whole.
        db.insert(&step("across-1", "2026-11-14T23:59:59Z", "across")).await.expect("insert");
        db.insert(&step("across-2", "2026-11-15T00:00:01Z", "across")).await.expect("insert");
        db.insert(&entry("new", "2026-11-20T10:00:00Z", "/x/settings.json")).await.expect("insert");
        let cut = Some("2026-11-15T00:00:00Z");

        assert_eq!(db.purge(cut, true).await.expect("count"), 3);
        assert_eq!(all(&db).await.len(), 6, "counting deletes nothing");
        assert_eq!(db.purge(cut, false).await.expect("purge"), 3);
        assert_eq!(ids(&all(&db).await), vec!["new", "across-2", "across-1"]);
        assert_eq!(db.purge(cut, false).await.expect("again"), 0);

        assert_eq!(db.purge(None, true).await.expect("count all"), 3);
        assert_eq!(db.purge(None, false).await.expect("purge all"), 3);
        assert!(all(&db).await.is_empty());
    }

    #[tokio::test]
    async fn a_database_from_before_batches_keeps_its_history_when_upgraded() {
        let options = SqliteConnectOptions::from_str("sqlite::memory:").expect("options");
        let pool = SqlitePoolOptions::new().max_connections(1).connect_with(options).await.expect("pool");
        MIGRATOR.run_to(2, &pool).await.expect("the database as version 2 left it");
        sqlx::query(
            "INSERT INTO change_history (id, at, environment, path, kind, feature, summary, lines_added, lines_removed, before_text, after_text)
             VALUES ('earlier', '2026-11-01T10:00:00Z', 'host', '/home/me/.claude/CLAUDE.md', 'modified', 'documents', 'Edited CLAUDE.md', 1, 1, 'a', 'b')",
        )
        .execute(&pool)
        .await
        .expect("a change recorded by version 2");
        MIGRATOR.run(&pool).await.expect("upgrade");

        let db = Database::with(pool, None, None);
        let record = HistoryRepo::get(&db, "earlier").await.expect("get").expect("kept");
        assert_eq!((record.entry.batch, record.before.as_deref(), record.after.as_deref()), (None, Some("a"), Some("b")));
        db.insert(&step("later", "2026-12-01T10:00:00Z", "batch-1")).await.expect("a step of a batch");
        assert_eq!(ids(&all(&db).await), vec!["later", "earlier"]);
    }

    #[tokio::test]
    async fn history_round_trips_and_filters() {
        let db = Database::in_memory().await.expect("db");
        db.insert(&entry("a", "2026-11-17T10:00:00Z", "/x/settings.json")).await.expect("insert");
        db.insert(&entry("b", "2026-11-17T11:00:00Z", "/y/CLAUDE.md")).await.expect("insert");

        let all = HistoryRepo::list(&db, &HistoryQuery { environment: None, path: None, search: None, feature: None, limit: 10 }).await.expect("list");
        assert_eq!(all.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec!["b", "a"], "newest first");
        let filtered = HistoryRepo::list(
            &db,
            &HistoryQuery { environment: Some(EnvironmentId::host()), path: Some("/x/settings.json".into()), search: None, feature: None, limit: 10 },
        )
        .await
        .expect("list");
        assert_eq!(filtered.len(), 1);
        let other_env =
            HistoryRepo::list(&db, &HistoryQuery { environment: Some(EnvironmentId::wsl("Ubuntu")), path: None, search: None, feature: None, limit: 10 })
                .await
                .expect("list");
        assert!(other_env.is_empty());

        let record = HistoryRepo::get(&db, "a").await.expect("get").expect("exists");
        assert_eq!(record.before.as_deref(), Some("{}"));
        assert_eq!(record.after, None);
        assert_eq!(record.entry.kind, HistoryKind::Modified);
        assert!(HistoryRepo::get(&db, "nope").await.expect("get").is_none());
    }

    #[tokio::test]
    async fn preferences_set_update_and_clear() {
        let db = Database::in_memory().await.expect("db");
        db.set(&PrefEntry { key: "theme".into(), value: json!({"id": "workshop"}) }).await.expect("set");
        db.set(&PrefEntry { key: "theme".into(), value: json!({"id": "toybox"}) }).await.expect("update");
        assert_eq!(db.all().await.expect("all"), vec![PrefEntry { key: "theme".into(), value: json!({"id": "toybox"}) }]);
        db.set(&PrefEntry { key: "theme".into(), value: json!(null) }).await.expect("clear");
        assert!(db.all().await.expect("all").is_empty());
    }

    #[tokio::test]
    async fn a_damaged_arrangement_is_handed_on_to_be_reported() {
        let db = Database::in_memory().await.expect("db");
        for key in ["appearance", "shortcuts"] {
            sqlx::query("INSERT INTO preferences (key, value) VALUES (?, ?)").bind(key).bind(r#"{"search": "Mo"#).execute(&db.pool()).await.expect("insert");
        }
        assert_eq!(db.all().await.expect("all"), vec![PrefEntry { key: "shortcuts".into(), value: json!(r#"{"search": "Mo"#) }]);
    }

    #[tokio::test]
    async fn projects_upsert_list_and_remove() {
        let db = Database::in_memory().await.expect("db");
        let mut project = Project {
            id: "p1".into(),
            environment: EnvironmentId::wsl("Ubuntu"),
            path: "/home/me/app".into(),
            name: "app".into(),
            favorite: false,
            last_opened_at: None,
            exists: true,
            has_claude_dir: true,
            has_claude_md: false,
            has_mcp_json: true,
        };
        ProjectRepo::upsert(&db, &project).await.expect("insert");
        project.favorite = true;
        project.name = "App".into();
        ProjectRepo::upsert(&db, &project).await.expect("update");

        assert_eq!(ProjectRepo::list(&db, None).await.expect("list"), vec![project.clone()]);
        assert!(ProjectRepo::list(&db, Some(&EnvironmentId::host())).await.expect("list").is_empty());
        assert_eq!(ProjectRepo::get(&db, "p1").await.expect("get"), Some(project));
        ProjectRepo::remove(&db, "p1").await.expect("remove");
        assert!(ProjectRepo::list(&db, None).await.expect("list").is_empty());
    }

    #[tokio::test]
    async fn registry_snapshots_and_changes() {
        let db = Database::in_memory().await.expect("db");
        let env = EnvironmentId::host();
        assert!(db.latest(&env).await.expect("latest").is_none());
        let snapshot = RegistrySnapshot {
            data_stamp: String::new(),
            cli_version: Some("2.1.322".into()),
            created_at: "2026-11-17T10:00:00Z".into(),
            entries: vec![CapabilityEntry::new(CapabilityKind::CliOption, &[], "--model")],
            notes: vec![],
        };
        db.save(&env, &snapshot).await.expect("save");
        db.save(&env, &snapshot).await.expect("save again replaces");
        assert_eq!(db.latest(&env).await.expect("latest"), Some(snapshot));

        let notice = RegistryChangeNotice {
            id: "c1".into(),
            environment: env.clone(),
            created_at: "2026-11-17T10:05:00Z".into(),
            diff: RegistryDiff {
                from_version: Some("2.1.322".into()),
                to_version: Some("2.2.0".into()),
                changes: vec![RegistryChange {
                    id: "opt:claude:--turbo".into(),
                    kind: CapabilityKind::CliOption,
                    name: "--turbo".into(),
                    change: ChangeKind::Added,
                    fields: vec![],
                    summary: "Go faster".into(),
                }],
            },
            acknowledged: false,
        };
        db.add_change(&notice).await.expect("add");
        assert_eq!(db.changes(&env).await.expect("changes"), vec![notice.clone()]);
        db.acknowledge("c1").await.expect("ack");
        assert!(db.changes(&env).await.expect("changes")[0].acknowledged);
    }

    #[tokio::test]
    async fn profiles_round_trip() {
        let db = Database::in_memory().await.expect("db");
        let mut saved = Profile {
            id: "p".into(),
            name: "Mine".into(),
            description: "d".into(),
            settings: json!({"model": "opus", "permissions": {"allow": ["Read"]}}),
            owner: cct_contracts::dto::Owner::User,
            updated_at: Some("2026-11-17T10:00:00Z".into()),
        };
        ProfileRepo::upsert(&db, &saved).await.expect("insert");
        saved.name = "Renamed".into();
        ProfileRepo::upsert(&db, &saved).await.expect("update");
        assert_eq!(ProfileRepo::list(&db).await.expect("list"), vec![saved.clone()]);
        assert_eq!(ProfileRepo::get(&db, "p").await.expect("get"), Some(saved));
        ProfileRepo::remove(&db, "p").await.expect("remove");
        assert!(ProfileRepo::list(&db).await.expect("list").is_empty());
    }

    #[tokio::test]
    async fn file_database_persists_and_reopens() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("nested").join("app.db");
        {
            let db = Database::open(&path).await.expect("open");
            db.set(&PrefEntry { key: "k".into(), value: json!(1) }).await.expect("set");
            db.close().await;
        }
        let db = Database::open(&path).await.expect("reopen");
        assert_eq!(db.all().await.expect("all").len(), 1);
        assert!(!path.with_extension("db.pre-migration").exists(), "no backup when nothing is pending");
        db.close().await;
    }

    fn degraded(outcome: OpenOutcome) -> DatabaseProblem {
        match outcome {
            OpenOutcome::Degraded { problem, .. } => problem,
            OpenOutcome::Ready => panic!("must not open as ready"),
        }
    }

    const GARBAGE: &[u8] = b"this is not a sqlite database at all, just some text padding";

    #[tokio::test]
    async fn corrupt_database_is_left_alone_until_it_is_set_aside() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        std::fs::write(&path, GARBAGE).expect("write");
        std::fs::write(dir.path().join("app.db.set-aside"), b"an earlier one").expect("write");

        let (db, outcome) = Database::open_or_degrade(&path).await.expect("opens in memory");
        assert_eq!(degraded(outcome), DatabaseProblem::Damaged);
        assert_eq!(db.status().problem, Some(DatabaseProblem::Damaged));
        // The in-memory fallback works.
        db.set(&PrefEntry { key: "k".into(), value: json!(true) }).await.expect("set");
        assert_eq!(std::fs::read(&path).expect("original"), GARBAGE, "the original file is untouched");
        // Deleting history now must not take the copies with it.
        db.purge(None, false).await.expect("purge");
        assert!(dir.path().join("app.db.set-aside").exists());

        db.start_fresh().await.expect("start fresh");
        assert_eq!(db.status().problem, None);
        assert_eq!(std::fs::read(dir.path().join("app.db.set-aside")).expect("earlier"), b"an earlier one");
        assert_eq!(std::fs::read(dir.path().join("app.db.set-aside.2")).expect("kept"), GARBAGE);
        db.set(&PrefEntry { key: "k".into(), value: json!(2) }).await.expect("set");
        db.close().await;
        assert_eq!(Database::open(&path).await.expect("reopen").all().await.expect("all").len(), 1);
    }

    #[test]
    fn a_log_that_cannot_move_leaves_the_database_where_it_was() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        let log = dir.path().join("app.db-wal");
        std::fs::write(&path, GARBAGE).expect("write");
        std::fs::write(&log, b"log").expect("log");
        // A folder with something in it cannot be renamed over.
        let in_the_way = dir.path().join("kept-wal");
        std::fs::create_dir_all(in_the_way.join("something")).expect("folder");

        let files = [(path.clone(), dir.path().join("kept")), (log.clone(), in_the_way.clone())];
        assert!(move_together(&files).is_err());
        assert_eq!(std::fs::read(&path).expect("back"), GARBAGE);
        assert_eq!(std::fs::read(&log).expect("log"), b"log");
        assert!(in_the_way.join("something").is_dir(), "what was never moved stays");
        assert!(!dir.path().join("kept").exists());
    }

    #[tokio::test]
    async fn a_log_left_by_an_earlier_set_aside_is_not_taken_for_this_one() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        std::fs::write(&path, GARBAGE).expect("write");
        let (db, _) = Database::open_or_degrade(&path).await.expect("opens in memory");
        std::fs::write(dir.path().join("app.db-wal"), b"log").expect("log");
        std::fs::write(dir.path().join("app.db.set-aside-wal"), b"an earlier log").expect("earlier");

        db.start_fresh().await.expect("start fresh");
        assert_eq!(std::fs::read(dir.path().join("app.db.set-aside-wal")).expect("earlier"), b"an earlier log");
        assert_eq!(std::fs::read(dir.path().join("app.db.set-aside.2")).expect("kept"), GARBAGE);
        assert_eq!(std::fs::read(dir.path().join("app.db.set-aside.2-wal")).expect("its log"), b"log");
        db.close().await;
    }

    #[tokio::test]
    async fn a_database_from_a_newer_version_is_told_apart() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        {
            let db = Database::open(&path).await.expect("open");
            sqlx::query("INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) VALUES (9999, 'later', 1, x'00', 0)")
                .execute(&db.pool())
                .await
                .expect("insert");
            db.close().await;
        }
        let (_, outcome) = Database::open_or_degrade(&path).await.expect("opens in memory");
        assert_eq!(degraded(outcome), DatabaseProblem::Newer);
    }

    #[tokio::test]
    async fn a_database_that_cannot_be_upgraded_can_be_set_aside() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        {
            let db = Database::open(&path).await.expect("open");
            sqlx::query("UPDATE _sqlx_migrations SET checksum = x'00' WHERE version = 1").execute(&db.pool()).await.expect("update");
            db.close().await;
        }
        let (db, outcome) = Database::open_or_degrade(&path).await.expect("opens in memory");
        assert_eq!(degraded(outcome), DatabaseProblem::Upgrade);
        db.start_fresh().await.expect("start fresh");
        assert_eq!(db.status().problem, None);
        assert!(dir.path().join("app.db.set-aside").exists());
    }

    #[tokio::test]
    async fn a_database_that_cannot_be_opened_is_not_called_damaged() {
        let dir = tempfile::tempdir().expect("tempdir");
        // A folder where the file belongs refuses every user, also an administrator.
        let path = dir.path().join("app.db");
        std::fs::create_dir(&path).expect("folder");
        let (db, outcome) = Database::open_or_degrade(&path).await.expect("opens in memory");
        assert_eq!(degraded(outcome), DatabaseProblem::Unavailable);
        assert!(db.start_fresh().await.is_err(), "nothing is moved aside");
        assert!(path.is_dir());
    }

    #[tokio::test]
    async fn the_copy_from_before_an_upgrade_goes_at_the_next_start() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        let copy = dir.path().join("app.db.pre-migration");
        let set_aside = dir.path().join("app.db.set-aside");
        Database::open_or_degrade(&path).await.expect("first start").0.close().await;
        std::fs::write(&copy, b"before").expect("write");
        std::fs::write(&set_aside, b"kept").expect("write");
        Database::open_or_degrade(&path).await.expect("next start").0.close().await;
        assert!(!copy.exists());
        assert!(set_aside.exists(), "a database set aside is the user's to remove");
        assert!(!dir.path().join("app.db-wal").exists(), "a closed database is one file");
    }

    #[tokio::test]
    async fn deleting_all_history_removes_the_kept_copies() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        let db = Database::open(&path).await.expect("open");
        let kept = ["app.db.pre-migration", "app.db.unreadable", "app.db.set-aside.2", "app.db.set-aside.2-wal"].map(|name| dir.path().join(name));
        for copy in &kept {
            std::fs::write(copy, b"old history").expect("write");
        }
        db.purge(Some("2020-01-01T00:00:00Z"), false).await.expect("older");
        assert!(kept.iter().all(|copy| copy.exists()), "deleting only old changes keeps them");
        db.purge(None, false).await.expect("all");
        let (set_aside, history): (Vec<_>, Vec<_>) = kept.iter().partition(|copy| copy.to_string_lossy().contains("set-aside"));
        assert!(history.iter().all(|copy| !copy.exists()));
        assert!(set_aside.iter().all(|copy| copy.exists()), "a database set aside holds more than history");
        assert!(path.exists());
    }
}
