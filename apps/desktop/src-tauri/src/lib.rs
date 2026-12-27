//! Tauri host for ClaudeCodeToys.
//!
//! This crate only wires things together: it builds the ports, hands them
//! to the application layer and forwards IPC requests to it. There is no
//! product logic here.

mod close;

use std::sync::Arc;

use cct_application::AppApi;
use cct_contracts::dto::{AppInfo, InstallInfo, WindowReport};
use cct_contracts::stream::{StreamEvent, StreamRequest};
use cct_contracts::{ApiError, CONTRACT_VERSION, Request, dispatch};
use tauri::ipc::Channel;
use tauri::{Emitter, Manager};

/// The system's "Save as" dialog. The folder is chosen there and nowhere
/// else, which is what makes it safe to write outside the managed files.
struct DialogSaver {
    app: tauri::AppHandle,
}

#[async_trait::async_trait]
impl cct_application::ports::FileSaver for DialogSaver {
    async fn save_text(&self, suggested_name: &str, text: &str, private: bool) -> cct_application::ports::PortResult<Option<String>> {
        use cct_application::ports::PortError;
        use tauri_plugin_dialog::DialogExt;

        let (app, name, text) = (self.app.clone(), suggested_name.to_owned(), text.to_owned());
        // The dialog blocks until it is closed, so it runs off the async threads.
        let outcome = tauri::async_runtime::spawn_blocking(move || {
            let mut dialog = app.dialog().file().set_file_name(&name);
            if let Some((_, extension)) = name.rsplit_once('.') {
                dialog = dialog.add_filter(extension.to_uppercase(), &[extension]);
            }
            let Some(chosen) = dialog.blocking_save_file() else {
                return Ok(None);
            };
            let path = chosen.into_path().map_err(|error| PortError::Io(error.to_string()))?;
            cct_infrastructure::fs::save_export(&path, text.as_bytes(), private)
                .map_err(|error| PortError::Io(format!("could not write {}: {error}", path.display())))?;
            Ok(Some(path.to_string_lossy().into_owned()))
        })
        .await;
        outcome.map_err(|error| PortError::Io(error.to_string()))?
    }
}

/// How long the page has to say it received a request to close.
const PAGE_ANSWERS_WITHIN: std::time::Duration = std::time::Duration::from_secs(4);
/// The event that asks the page to put the question about unsaved text.
const CLOSE_ASKED: &str = "cct://close-asked";

/// Carries out what [`close::CloseGuard`] decides, on the real window.
struct MainWindow {
    app: tauri::AppHandle,
}

impl cct_application::ports::AppWindow for MainWindow {
    fn report(&self, report: WindowReport) {
        let guard = self.app.state::<close::SharedGuard>();
        match report {
            WindowReport::Unsaved { unsaved } => guard.lock().set_unsaved(unsaved),
            WindowReport::CloseReceived => guard.lock().page_received(),
            WindowReport::Close => destroy_main_window(&self.app),
        }
    }
}

/// Closes the window without any further question.
fn destroy_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main")
        && let Err(error) = window.destroy()
    {
        tracing::error!(%error, "the window could not be closed");
    }
}

/// Brings the window in front of the user, out of the taskbar or Dock.
fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// The window is being asked to close. Tauri's own `close-requested` listener
/// is not used: while a page has one, a page that no longer runs can never be
/// closed. So the decision is made here.
fn close_requested(app: &tauri::AppHandle, api: &tauri::CloseRequestApi) {
    let action = app.state::<close::SharedGuard>().lock().close_requested();
    if action == close::OnClose::Close {
        return;
    }
    api.prevent_close();
    // A question in a minimised window would look like nothing happening.
    show_main_window(app);
    let close::OnClose::AskPage(ticket) = action else {
        return;
    };
    if let Err(error) = app.emit_to("main", CLOSE_ASKED, ()) {
        tracing::warn!(%error, "the page could not be asked about closing");
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(PAGE_ANSWERS_WITHIN);
        if app.state::<close::SharedGuard>().lock().page_silent(ticket) {
            ask_natively(&app);
        }
    });
}

/// The page did not answer, so the system's own dialog asks.
fn ask_natively(app: &tauri::AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    tracing::warn!("the page did not answer a request to close");
    let mut dialog = app
        .dialog()
        .message("The window is not responding. You have text that is not saved, and it would be lost.\n\nClose ClaudeCodeToys anyway?")
        .title("ClaudeCodeToys is not responding")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("Close anyway".to_owned(), "Wait".to_owned()));
    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.parent(&window);
    }
    let app = app.clone();
    dialog.show(move |close_anyway| {
        app.state::<close::SharedGuard>().lock().native_answered();
        if close_anyway {
            destroy_main_window(&app);
        }
    });
}

struct AppState {
    api: Arc<AppApi>,
    /// Keeps the log writer alive for the lifetime of the app.
    _log_guard: Option<tracing_appender::non_blocking::WorkerGuard>,
}

/// Every request/response command of the contract arrives here.
#[tauri::command]
async fn cct_call(state: tauri::State<'_, AppState>, request: Request) -> Result<serde_json::Value, ApiError> {
    let name = request.name();
    let result = dispatch(&*state.api, request).await;
    if let Err(error) = &result {
        tracing::warn!(command = name, code = ?error.code, "command failed: {}", cct_application::api::log_message(error));
    }
    result
}

/// Long-running operations stream their events over an ordered channel.
#[tauri::command]
async fn cct_stream(state: tauri::State<'_, AppState>, request: StreamRequest, on_event: Channel<StreamEvent>) -> Result<(), ApiError> {
    let api = state.api.clone();
    let emit = move |event: StreamEvent| {
        let _ = on_event.send(event);
    };
    api.run_stream(request, &emit).await;
    Ok(())
}

fn start_logging(log_dir: &std::path::Path) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    std::fs::create_dir_all(log_dir).ok()?;
    let appender = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("claudecodetoys")
        .filename_suffix("log")
        .max_log_files(7)
        .build(log_dir)
        .ok()?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    tracing_subscriber::fmt().with_writer(writer).with_ansi(false).with_target(false).with_max_level(tracing::Level::INFO).try_init().ok()?;
    Some(guard)
}

/// The install channel built into this copy, used when no marker file and
/// no run-time signal answers (docs/specs/update-management.md).
///
/// `CCT_BUILD_CHANNEL`, when the build sets it, says it outright; the macOS
/// release job sets `direct`, because a disk image has no installer to
/// write a marker. A debug build is a development build. Otherwise the
/// bundler's own record decides: it writes the package type into the
/// executable of each Linux package, and `.deb` and `.rpm` copies are
/// updated by the system's package manager. A Windows installer writes a
/// marker instead, and anything else makes no claim.
fn built_channel() -> Option<&'static str> {
    use tauri::utils::config::BundleType;
    // An empty variable counts as unset: a build job may define it for every platform.
    if let Some(channel) = option_env!("CCT_BUILD_CHANNEL").filter(|channel| !channel.trim().is_empty()) {
        return Some(channel);
    }
    if cfg!(debug_assertions) {
        return Some("dev");
    }
    match tauri::utils::platform::bundle_type() {
        Some(BundleType::Deb) => Some("deb"),
        Some(BundleType::Rpm) => Some("rpm"),
        _ => None,
    }
}

/// `CCT_DATA_DIR` moves everything the app keeps for itself (database,
/// logs, the web view's own storage) to another folder, so tests and trial
/// runs leave the real history and preferences alone.
fn data_dir_override() -> Option<std::path::PathBuf> {
    std::env::var_os("CCT_DATA_DIR").filter(|dir| !dir.is_empty()).map(std::path::PathBuf::from)
}

/// The main window is described in `tauri.conf.json` and created here, so
/// the two run-time adjustments below can be applied to it.
fn create_main_window(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let config = app.config().app.windows.iter().find(|window| window.label == "main").ok_or("tauri.conf.json has no window labelled main")?;
    let mut builder = tauri::WebviewWindowBuilder::from_config(app.handle(), config)?;
    if let Some(dir) = data_dir_override() {
        builder = builder.data_directory(dir.join("webview"));
    }
    // Development builds only: `CCT_WEBVIEW_DEBUG_PORT` opens the web view's
    // debugging port so a test can drive the real window. A release build
    // must never do this, because the port lets any local program control
    // the app. Setting browser arguments replaces the defaults, so those
    // are repeated here.
    #[cfg(all(debug_assertions, windows))]
    if let Some(port) = std::env::var("CCT_WEBVIEW_DEBUG_PORT").ok().and_then(|port| port.parse::<u16>().ok()) {
        builder = builder.additional_browser_args(&format!("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port={port}"));
    }
    builder.build()?;
    Ok(())
}

fn build_state(app: &tauri::App) -> Result<AppState, Box<dyn std::error::Error>> {
    let (data_dir, log_dir) = match data_dir_override() {
        Some(dir) => (dir.clone(), dir.join("logs")),
        None => (app.path().app_data_dir()?, app.path().app_log_dir()?),
    };
    let _ = LOG_DIR.set(log_dir.clone());
    let unusable = |error: String| cct_infrastructure::crash::data_folder_error(&data_dir, &error);
    std::fs::create_dir_all(&data_dir).map_err(|error| unusable(error.to_string()))?;
    let log_guard = start_logging(&log_dir);

    let (mut ports, outcome) = tauri::async_runtime::block_on(cct_infrastructure::build_ports(&data_dir)).map_err(|error| unusable(error.to_string()))?;
    ports.saver = Arc::new(DialogSaver { app: app.handle().clone() });
    ports.window = Arc::new(MainWindow { app: app.handle().clone() });
    if let cct_infrastructure::OpenOutcome::Degraded { problem, reason } = &outcome {
        // The window says so too: it asks for the database's state.
        tracing::error!(%reason, ?problem, "the application database could not be opened; history and preferences are in memory for this session");
    }
    let info = AppInfo {
        name: app.package_info().name.clone(),
        version: app.package_info().version.to_string(),
        contract_version: CONTRACT_VERSION.to_owned(),
        os: cct_infrastructure::probe::host_environment().os,
        data_dir: data_dir.to_string_lossy().into_owned(),
        log_dir: log_dir.to_string_lossy().into_owned(),
        debug_build: cfg!(debug_assertions),
        install: InstallInfo::from_channel(cct_infrastructure::system::detect_install_channel(built_channel(), app.path().resource_dir().ok().as_deref())),
    };
    tracing::info!(version = %info.version, channel = info.install.channel.as_str(), "ClaudeCodeToys starting");
    let api = AppApi::new(info, ports);
    tauri::async_runtime::block_on(api.start_up());
    Ok(AppState { api: Arc::new(api), _log_guard: log_guard })
}

/// Where a panic is written, once the folder is known.
static LOG_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Says, in a dialog of the operating system's own, why the app could not start, then quits.
fn explain_startup_failure(handle: &tauri::AppHandle, error: &str) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    let Some(message) = cct_infrastructure::crash::startup_message(error, cfg!(windows)) else {
        handle.exit(1);
        return;
    };
    let quit = handle.clone();
    handle.dialog().message(message).title("ClaudeCodeToys could not start").kind(MessageDialogKind::Error).show(move |_| quit.exit(1));
}

pub fn run() {
    cct_infrastructure::crash::record_panics(&LOG_DIR, env!("CARGO_PKG_VERSION"));
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // A second launch focuses the window that is already open.
            show_main_window(app);
        }))
        .manage(close::SharedGuard::default())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
            {
                close_requested(window.app_handle(), api);
            }
        })
        .on_page_load(|webview, payload| {
            // A page that is loaded anew holds nothing typed.
            if payload.event() == tauri::webview::PageLoadEvent::Started {
                webview.state::<close::SharedGuard>().lock().page_loaded();
            }
        })
        .setup(|app| {
            // An error returned from here makes Tauri end the process with a crash, so the
            // user would never learn why. The system's own dialog needs no web view.
            match build_state(app) {
                Ok(state) => app.manage(state),
                Err(error) => {
                    tracing::error!(%error, "the app could not start");
                    explain_startup_failure(app.handle(), &error.to_string());
                    return Ok(());
                }
            };
            if let Err(error) = create_main_window(app) {
                tracing::error!(%error, "the main window could not be created");
                explain_startup_failure(app.handle(), &error.to_string());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![cct_call, cct_stream])
        .build(tauri::generate_context!());
    match result {
        Ok(app) => app.run(|handle, event| {
            // Commands still running are ended, with everything they started.
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = handle.try_state::<AppState>() {
                    tauri::async_runtime::block_on(state.api.runs.shut_down());
                }
                // Last, what discovery started, so that nothing is left behind.
                cct_infrastructure::process::end_programs();
            }
        }),
        Err(error) => {
            eprintln!("ClaudeCodeToys could not start: {error}");
            std::process::exit(1);
        }
    }
}
