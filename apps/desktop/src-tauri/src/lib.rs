//! Tauri host for ClaudeCodeToys.
//!
//! This crate only wires things together: it builds the ports, hands them
//! to the application layer and forwards IPC requests to it. There is no
//! product logic here.

mod address;
mod close;
mod menu;
mod theme;

use std::sync::Arc;

use cct_application::AppApi;
use cct_contracts::dto::{AppInfo, InstallInfo, WindowReport};
use cct_contracts::stream::{StreamEvent, StreamRequest};
use cct_contracts::{ApiError, CONTRACT_VERSION, Request, dispatch};
use cct_infrastructure::datadir::{self, Places};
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

/// Removing the app's data and reading its notices, which need the running app.
struct DesktopHost {
    app: tauri::AppHandle,
}

impl DesktopHost {
    fn places() -> Result<Places, String> {
        if data_dir_override().is_some() {
            return Err("This copy keeps its data in the folder named by CCT_DATA_DIR. Delete that folder yourself.".into());
        }
        Places::from_env().ok_or_else(|| "This computer does not say where your home folder is.".into())
    }
}

#[async_trait::async_trait]
impl cct_application::ports::AppHost for DesktopHost {
    fn removal_list(&self) -> Result<Vec<String>, String> {
        let places = Self::places()?;
        if let Some(problem) = places.removal_problem() {
            return Err(problem);
        }
        Ok(places.removal_list().into_iter().map(|place| place.to_string_lossy().into_owned()).collect())
    }

    async fn remove_app_data(&self) -> cct_application::ports::PortResult<()> {
        use cct_application::ports::PortError;
        // The files are in use until this process and its web view are gone, so a
        // second run of the program does the removing. Its input closes when this
        // process ends, which is how it knows.
        let mut child = std::env::current_exe()
            .and_then(|exe| std::process::Command::new(exe).arg(PURGE_ARG).stdin(std::process::Stdio::piped()).spawn())
            .map_err(|error| PortError::Io(format!("the removal could not be started: {error}")))?;
        std::mem::forget(child.stdin.take());
        let app = self.app.clone();
        // A moment for the window to receive the answer.
        tauri::async_runtime::spawn_blocking(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            app.exit(0);
        });
        Ok(())
    }

    fn third_party_notices(&self) -> Option<String> {
        std::fs::read_to_string(self.app.path().resource_dir().ok()?.join(LICENCES).join(NOTICES)).ok()
    }
}

/// Where the installers put the license texts, under the app's resource folder
/// (`tauri.release.conf.json`). A folder of their own, so that installing into
/// a folder that holds other files never touches one of the same name.
const LICENCES: &str = "licences";
const NOTICES: &str = "THIRD_PARTY_NOTICES.txt";

/// Started with this argument, the program only removes the app's data.
const PURGE_ARG: &str = "--purge-data";
/// Added by an uninstaller with nobody at the screen: a failure is then told by
/// the exit code alone, without a message somebody would have to close.
const QUIET_ARG: &str = "--quiet";

/// Whether this start only removes the data, and if so whether it stays quiet.
fn removal_run(mut arguments: impl Iterator<Item = std::ffi::OsString>) -> Option<bool> {
    (arguments.next()? == PURGE_ARG).then(|| arguments.any(|argument| argument == QUIET_ARG))
}

/// Waits for the app that started this run to end, then removes its data. (The
/// Windows uninstaller also runs this; it has closed the app already, and gives
/// no input to wait for.) The places are worked out here; none is taken from the
/// command line. Returns what to tell the user when something could not be
/// removed.
fn purge_data() -> Option<String> {
    let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
    let places = match DesktopHost::places() {
        Ok(places) => places,
        Err(problem) => return Some(datadir::removal_failure_message(&problem, &[])),
    };
    let outcome = places.remove_app_data_patiently(|| std::thread::sleep(std::time::Duration::from_millis(250)));
    outcome.err().map(|error| datadir::removal_failure_message(&error.to_string(), &places.removal_list()))
}

/// The only thing a removal run shows: there is no window left to say it in,
/// and a release build has no console.
fn report_failed_removal(message: String) {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
            let quit = app.handle().clone();
            app.dialog().message(message).title("ClaudeCodeToys").kind(MessageDialogKind::Error).show(move |_| quit.exit(1));
            Ok(())
        })
        .run(context());
    if let Err(error) = result {
        eprintln!("{error}");
    }
}

/// Generated once: on macOS the macro embeds a symbol that must not repeat.
fn context<R: tauri::Runtime>() -> tauri::Context<R> {
    tauri::generate_context!()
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
            WindowReport::Theme { theme } => {
                if let Some(theme) = self.app.state::<theme::KeptTheme>().choose(theme) {
                    set_window_theme(&self.app, theme);
                }
            }
        }
    }
}

/// `None` gives the window back to the system's light or dark.
fn set_window_theme(app: &tauri::AppHandle, theme: Option<tauri::Theme>) {
    if let Some(window) = app.get_webview_window("main")
        && let Err(error) = window.set_theme(theme)
    {
        tracing::warn!(%error, "the window's light or dark could not be set");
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
    // A quit that ends the program at once never comes here: the trial of
    // Quit in the macOS menu looks for this line.
    tracing::info!("the window was asked to close");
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
    /// The folder in use, which the web view's storage shares.
    data_dir: std::path::PathBuf,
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
    // The web view would otherwise keep what was typed into the forms, which
    // can be an address or a command with a key in it, and offer it again.
    let dev_server = app.config().build.dev_url.clone().filter(|_| cfg!(debug_assertions));
    let mut builder = tauri::WebviewWindowBuilder::from_config(app.handle(), config)?
        .general_autofill_enabled(false)
        .on_navigation(move |url| {
            let own = address::is_own(url, dev_server.as_ref(), cfg!(windows));
            if !own {
                tracing::warn!(scheme = url.scheme(), "the window was kept from leaving the app");
            }
            own
        })
        // Links go to the browser through `open_external`, never to a window of the app's.
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);
    if let Some(dir) = data_dir_override() {
        builder = builder.data_directory(dir.join("webview"));
    } else if let Some(state) = app.try_state::<AppState>() {
        // The web view's storage goes with the rest. macOS keeps its own.
        builder = builder.data_directory(state.data_dir.clone());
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
    let places = Places::from_env();
    let data_dir = match (data_dir_override(), &places) {
        (Some(dir), _) => dir,
        (None, Some(places)) => places.data_folder(),
        (None, None) => app.path().app_local_data_dir()?,
    };
    let log_dir = data_dir.join("logs");
    let _ = LOG_DIR.set(log_dir.clone());
    cct_infrastructure::crash::create_data_folder(&data_dir)?;
    let log_guard = start_logging(&log_dir);
    // An earlier build kept the database elsewhere on Windows.
    let data_dir = match places.filter(|_| data_dir_override().is_none()) {
        Some(places) => {
            let (used, problem) = places.adopt_previous_folder();
            if let Some(problem) = problem {
                tracing::warn!("{problem}");
            }
            used
        }
        None => data_dir,
    };

    let (mut ports, outcome) = tauri::async_runtime::block_on(cct_infrastructure::build_ports(&data_dir))
        .map_err(|error| cct_infrastructure::crash::data_folder_error(&data_dir, &error.to_string()))?;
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
    let api = AppApi::new(info, ports).with_host(Arc::new(DesktopHost { app: app.handle().clone() }));
    tauri::async_runtime::block_on(api.start_up());
    Ok(AppState { api: Arc::new(api), data_dir, _log_guard: log_guard })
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
    if let Some(quiet) = removal_run(std::env::args_os().skip(1)) {
        if let Some(message) = purge_data() {
            eprintln!("{message}");
            if !quiet {
                report_failed_removal(message);
            }
            std::process::exit(1);
        }
        return;
    }
    cct_infrastructure::crash::record_panics(&LOG_DIR, env!("CARGO_PKG_VERSION"));
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    // Elsewhere the app has no menu bar, as before.
    let builder = if cfg!(target_os = "macos") { builder.menu(menu::build).on_menu_event(menu::chosen) } else { builder };
    // Not on macOS, which brings an open app forward itself. The plugin would
    // find the running copy through a socket in the shared /tmp folder, where
    // another account could answer and keep the app from ever opening.
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        // A second launch focuses the window that is already open.
        show_main_window(app);
    }));
    let result = builder
        .manage(close::SharedGuard::default())
        .manage(theme::KeptTheme::default())
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::CloseRequested { api, .. } => close_requested(window.app_handle(), api),
                // On Linux a change of the system's light or dark also reaches a
                // window that was given one of its own.
                tauri::WindowEvent::ThemeChanged(now) => {
                    if let Some(theme) = window.state::<theme::KeptTheme>().restore(*now) {
                        set_window_theme(window.app_handle(), Some(theme));
                    }
                }
                _ => {}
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
        .build(context());
    match result {
        Ok(app) => app.run(|handle, event| {
            // Commands still running are ended, with everything they started, and
            // the database is closed.
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = handle.try_state::<AppState>() {
                    tauri::async_runtime::block_on(state.api.shut_down());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_removal_run_can_be_asked_to_stay_quiet() {
        let run = |arguments: &[&str]| removal_run(arguments.iter().map(Into::into));
        assert_eq!(run(&[]), None);
        assert_eq!(run(&["--quiet"]), None);
        assert_eq!(run(&["--purge-data"]), Some(false));
        assert_eq!(run(&["--purge-data", "--quiet"]), Some(true));
    }

    /// What Tauri answers when `window`, showing `url`, asks for `cct_call`.
    fn asked(window: &tauri::WebviewWindow<tauri::test::MockRuntime>, url: &str) -> String {
        let request = tauri::webview::InvokeRequest {
            cmd: "cct_call".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: url.parse().expect("an address"),
            body: tauri::ipc::InvokeBody::Json(serde_json::json!({ "request": { "cmd": "app_info" } })),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.to_owned(),
        };
        // No state is set up, so a request that gets through fails for that.
        tauri::test::get_ipc_response(window, request).map(|_| String::new()).unwrap_or_else(|error| error.to_string())
    }

    #[test]
    fn only_the_main_window_may_use_the_apps_commands() {
        let app = tauri::test::mock_builder().invoke_handler(tauri::generate_handler![cct_call, cct_stream]).build(context()).expect("an app");
        let open = |label: &str| tauri::WebviewWindowBuilder::new(&app, label, Default::default()).build().expect("a window");
        let (main, other) = (open("main"), open("other"));
        let own = main.url().expect("an address").to_string();

        let answer = asked(&main, &own);
        assert!(!answer.contains("not allowed"), "{answer}");
        assert!(asked(&other, &own).contains("not allowed"), "a second window was let through");
        assert!(asked(&main, "https://example.com/").contains("not allowed"), "a page from elsewhere was let through");
    }

    #[test]
    fn the_license_texts_are_installed_in_a_folder_of_their_own() {
        let release: serde_json::Value = serde_json::from_str(include_str!("../tauri.release.conf.json")).expect("JSON");
        let resources = release["bundle"]["resources"].as_object().expect("a map of resources");
        let installed: Vec<&str> = resources.values().filter_map(serde_json::Value::as_str).collect();
        assert!(installed.iter().all(|to| to.starts_with(&format!("{LICENCES}/"))), "{installed:?}");
        assert!(installed.contains(&format!("{LICENCES}/{NOTICES}").as_str()), "{installed:?}");
    }
}
