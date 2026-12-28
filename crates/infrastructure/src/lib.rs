//! Adapters: the real implementations of the application's ports.
//!
//! Filesystem, processes, WSL, SQLite and the desktop live here. Nothing in
//! this crate depends on Tauri, so the same adapters serve the desktop host
//! and the development bridge.

pub mod appfiles;
mod command_line;
pub mod crash;
pub mod datadir;
pub mod fetch;
pub mod fs;
pub mod probe;
pub mod process;
pub mod sqlite;
pub mod system;
mod wsl;

use std::path::Path;
use std::sync::Arc;

use cct_application::Ports;
use cct_application::ports::PortResult;

pub use sqlite::{Database, OpenOutcome};

/// The database's file name inside the data folder.
pub const DATABASE_FILE: &str = "claudecodetoys.db";

/// Builds the production ports for the app's data folder: the database in
/// it, and its own files (themes, templates) beside the database.
pub async fn build_ports(data_dir: &Path) -> PortResult<(Ports, OpenOutcome)> {
    let (database, outcome) = Database::open_or_degrade(&data_dir.join(DATABASE_FILE)).await?;
    let database = Arc::new(database);
    let ports = Ports {
        fs: Arc::new(fs::SystemFs::new()),
        runner: Arc::new(process::SystemRunner),
        fetcher: Arc::new(fetch::CurlFetcher::new(Arc::new(process::SystemRunner))),
        probe: Arc::new(probe::SystemProbe::new()),
        clock: Arc::new(system::SystemClock),
        ids: Arc::new(system::UuidGen),
        opener: Arc::new(system::DesktopOpener),
        saver: Arc::new(system::NoSaver),
        window: Arc::new(system::NoWindow),
        app_files: Arc::new(appfiles::DataDirFiles::new(data_dir)),
        store: database.clone(),
        history: database.clone(),
        prefs: database.clone(),
        projects: database.clone(),
        registry: database.clone(),
        profiles: database,
    };
    Ok((ports, outcome))
}
