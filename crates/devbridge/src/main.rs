//! Development bridge: serves the application API over loopback HTTP.
//!
//! The desktop app talks to the backend through Tauri IPC. During
//! development and in browser-based UI tests there is no Tauri window, so
//! this small server exposes the same commands to the Vite dev server,
//! which proxies `/__cct/*` to it. It binds to 127.0.0.1 only, requires a
//! per-run token, and is never part of a release build.
//!
//! ```text
//! cargo run -p cct-devbridge            # real machine, separate dev database
//! cargo run -p cct-devbridge -- --fake  # in-memory sample data, touches nothing
//! cargo run -p cct-devbridge -- --fake --windows  # the sample computer runs Windows
//! cargo run -p cct-devbridge -- --fake --channel winget  # as if winget had installed it
//! ```
//!
//! With `--fake`, a request may name a session and gets sample data of its own (see `sessions`).

mod fake;
mod sessions;
mod windows;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use cct_application::AppApi;
use cct_contracts::dto::{AppInfo, InstallChannel, InstallInfo};
use cct_contracts::stream::{StreamEvent, StreamRequest};
use cct_contracts::{ApiError, CONTRACT_VERSION, dispatch};
use serde_json::json;
use sessions::Sessions;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::UnboundedReceiverStream;

struct Options {
    fake: bool,
    /// With `fake`: the sample computer runs Windows.
    windows: bool,
    port: u16,
    data_dir: PathBuf,
    /// Where to write the address and token for the Vite dev server.
    handoff: PathBuf,
    /// How the app says it was installed. A source build is `dev`;
    /// `--channel` shows what another kind of installation would see.
    channel: InstallChannel,
}

fn parse_options(repo_root: &std::path::Path) -> Options {
    let mut options = Options {
        fake: false,
        windows: false,
        port: 1421,
        data_dir: repo_root.join("target").join("dev-data"),
        handoff: repo_root.join("apps").join("desktop").join(".dev-bridge.json"),
        channel: InstallChannel::Dev,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--fake" => options.fake = true,
            "--windows" => options.windows = true,
            "--port" => options.port = args.next().and_then(|p| p.parse().ok()).unwrap_or(options.port),
            "--data-dir" => {
                if let Some(dir) = args.next() {
                    options.data_dir = PathBuf::from(dir);
                }
            }
            // Automated tests use their own file, so they never take over a
            // developer's running session or get pointed at one.
            "--handoff" => {
                if let Some(file) = args.next() {
                    options.handoff = PathBuf::from(file);
                }
            }
            "--channel" => {
                let name = args.next().unwrap_or_default();
                // A marker can never claim `unknown`, but the state is worth seeing.
                let channel = if name == "unknown" { Some(InstallChannel::Unknown) } else { InstallChannel::parse(&name) };
                let Some(channel) = channel else {
                    eprintln!("--channel: \"{name}\" is not an install channel");
                    std::process::exit(2);
                };
                options.channel = channel;
            }
            other => eprintln!("ignoring unknown argument {other}"),
        }
    }
    options
}

#[derive(Clone)]
struct Bridge {
    backend: Backend,
    token: Arc<str>,
}

/// What answers the calls.
#[derive(Clone)]
enum Backend {
    /// This machine. There is one, whoever asks.
    Real(Arc<AppApi>),
    /// Sample data, a separate copy for each session a request names.
    Sample(Arc<Sessions>),
}

impl Bridge {
    async fn api(&self, headers: &HeaderMap) -> Arc<AppApi> {
        match &self.backend {
            Backend::Real(api) => api.clone(),
            Backend::Sample(sessions) => sessions.get(headers).await,
        }
    }
}

async fn require_token(State(bridge): State<Bridge>, headers: HeaderMap, request: Request, next: Next) -> Response {
    let supplied = headers.get("x-cct-token").and_then(|value| value.to_str().ok());
    if supplied == Some(&*bridge.token) { next.run(request).await } else { (StatusCode::UNAUTHORIZED, "missing or wrong bridge token").into_response() }
}

/// `POST /call` with a contract `Request`; answers `{ "ok": value }` or
/// `{ "error": ApiError }`. Both are HTTP 200: the error is part of the API.
async fn call(State(bridge): State<Bridge>, headers: HeaderMap, Json(body): Json<serde_json::Value>) -> Json<serde_json::Value> {
    let request = match serde_json::from_value(body) {
        Ok(request) => request,
        Err(error) => {
            return Json(json!({ "error": ApiError::invalid("The request was not understood.").with_detail(error.to_string()) }));
        }
    };
    match dispatch(&*bridge.api(&headers).await, request).await {
        Ok(value) => Json(json!({ "ok": value })),
        Err(error) => Json(json!({ "error": error })),
    }
}

/// `POST /stream` with a `StreamRequest`; answers one JSON event per line.
async fn stream(State(bridge): State<Bridge>, headers: HeaderMap, Json(request): Json<StreamRequest>) -> Response {
    let api = bridge.api(&headers).await;
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel::<StreamEvent>();
    tokio::spawn(async move {
        let emit = move |event: StreamEvent| {
            let _ = sender.send(event);
        };
        api.run_stream(request, &emit).await;
    });
    let lines = UnboundedReceiverStream::new(receiver).map(|event| {
        let mut line = serde_json::to_string(&event).unwrap_or_else(|_| "{}".to_owned());
        line.push('\n');
        Ok::<_, std::convert::Infallible>(line)
    });
    Response::builder()
        .header(header::CONTENT_TYPE, "application/x-ndjson")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from_stream(lines))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn app_info(data_dir: &std::path::Path, fake: bool, windows: bool, channel: InstallChannel) -> AppInfo {
    AppInfo {
        name: "ClaudeCodeToys".to_owned(),
        version: format!("{}-dev{}", env!("CARGO_PKG_VERSION"), if fake { "+fake" } else { "" }),
        contract_version: CONTRACT_VERSION.to_owned(),
        os: match (fake, windows) {
            (false, _) => cct_infrastructure::probe::host_environment().os,
            (true, false) => cct_contracts::dto::OsFamily::Linux,
            (true, true) => cct_contracts::dto::OsFamily::Windows,
        },
        data_dir: data_dir.to_string_lossy().into_owned(),
        log_dir: data_dir.join("logs").to_string_lossy().into_owned(),
        debug_build: true,
        install: InstallInfo::from_channel(channel),
    }
}

/// Writes the handoff file, which holds the token, so that on macOS and Linux
/// only its owner can read it. On Windows it has the folder's permissions.
fn write_private(path: &std::path::Path, content: &str) -> std::io::Result<()> {
    use std::io::Write;
    // One left behind would keep its own permissions.
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(content.as_bytes())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt().with_target(false).init();
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let options = parse_options(&repo_root);

    let backend = if options.fake {
        let info = |windows| app_info(&options.data_dir, true, windows, options.channel);
        Backend::Sample(Arc::new(Sessions::new(info(false), info(true), options.windows, repo_root)))
    } else {
        let (ports, outcome) = cct_infrastructure::build_ports(&options.data_dir).await?;
        if let cct_infrastructure::OpenOutcome::Degraded { reason, .. } = outcome {
            tracing::warn!(%reason, "database unavailable, using memory");
        }
        let api = AppApi::new(app_info(&options.data_dir, false, false, options.channel), ports);
        api.start_up().await;
        Backend::Real(Arc::new(api))
    };

    let token: Arc<str> = std::env::var("CCT_BRIDGE_TOKEN").unwrap_or_else(|_| uuid::Uuid::new_v4().simple().to_string()).into();
    let bridge = Bridge { backend, token: token.clone() };
    let router = Router::new()
        .route("/call", post(call))
        .route("/stream", post(stream))
        .layer(middleware::from_fn_with_state(bridge.clone(), require_token))
        .route("/health", get(|| async { "ok" }))
        .with_state(bridge);

    let address = SocketAddr::from(([127, 0, 0, 1], options.port));
    let listener = tokio::net::TcpListener::bind(address).await?;
    // `--port 0` takes any free one, so the address is read back.
    let address = listener.local_addr()?;
    // The Vite dev server reads this file to find the bridge and its token.
    write_private(&options.handoff, &serde_json::to_string_pretty(&json!({ "url": format!("http://{address}"), "token": &*token }))?)?;
    tracing::info!("dev bridge listening on http://{address} ({})", if options.fake { "sample data" } else { "this machine" });
    axum::serve(listener, router).await?;
    Ok(())
}
