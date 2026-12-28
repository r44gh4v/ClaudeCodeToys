//! The application's API: one handler per contract command.
//!
//! `AppApi` owns the services and implements the contract's `ApiHandler`.
//! Hosts (the Tauri shell, the development bridge, tests) build one from
//! ports and call `cct_contracts::dispatch`.

use std::sync::Arc;
use std::time::Duration;

use crate::hooks::{HookService, command_warning};
use crate::mcp::masked_command;
use cct_contracts::ApiHandler;
use cct_contracts::dto::*;
use cct_contracts::error::{ApiError, ApiResult, ErrorCode};
use cct_contracts::stream::{ClaudeManageArgs, ClaudeUpdateArgs, StreamEvent, StreamRequest};
use cct_domain::distribution::InstallChannel;
use cct_domain::mcp_health::strip_terminal_codes;
use cct_domain::pathutil::wsl_to_unc;
use cct_domain::permissions::{analyse_rule, explain_rule};
use cct_domain::redaction::{MASK, mask_credentials, mask_secrets_in_output, redact_text};

use crate::cli;
use crate::config::ConfigService;
use crate::conversations::ConversationService;
use crate::diagnostics::DiagnosticsService;
use crate::documents::DocumentService;
use crate::elsewhere::GuardedFs;
use crate::environments::EnvironmentService;
use crate::history::HistoryService;
use crate::knowledge::Knowledge;
use crate::mcp::{CheckOutput, McpService, PlannedEdit, connection_outcome, valid_name};
use crate::plugins::PluginService;
use crate::policy::check_file;
use crate::ports::{
    AppFiles, AppHost, AppWindow, Clock, EnvFs, EnvironmentProbe, FileSaver, HistoryRepo, IdGen, NoHost, OutputChunk, OutputSink, PortError, PrefRepo,
    ProcessOutput, ProcessRunner, ProcessSpec, ProfileRepo, ProjectRepo, ReferenceFetcher, RegistryRepo, Store, SystemOpener,
};
use crate::preferences;
use crate::profiles::ProfileService;
use crate::projects::{ProjectService, registered_root};
use crate::reference::ReferenceService;
use crate::registry::RegistryService;
use crate::runs::Runs;
use crate::settings::SettingsService;
use crate::templates::TemplateService;
use crate::themes::ThemeService;
use crate::usage::UsageService;

/// Largest export the app will write. Exports are small text files.
const MAX_EXPORT_BYTES: usize = 4 * 1024 * 1024;

/// How long a connection check may take. Claude Code tries the servers
/// side by side, each with its own limit; this only stops one that hangs.
const MCP_CHECK_TIMEOUT: Duration = Duration::from_secs(90);
/// How long one command of a plugin or MCP change may take.
const MANAGE_TIMEOUT: Duration = Duration::from_secs(600);
/// The same for each step of an MCP server edit, which only rewrites Claude
/// Code's own records and cannot be cancelled.
pub(crate) const MCP_EDIT_TIMEOUT: Duration = Duration::from_secs(60);
/// How long `claude update` may take.
/// Long, because reaching it stops the update part-way.
const UPDATE_TIMEOUT: Duration = Duration::from_secs(1800);
/// How long `claude auth status` may take.
const AUTH_TIMEOUT: Duration = Duration::from_secs(30);
/// Lines of a connection check kept. A few per server is normal.
const MCP_CHECK_MAX_LINES: usize = 2000;

/// Everything the application needs from its host.
pub struct Ports {
    pub store: Arc<dyn Store>,
    pub fs: Arc<dyn EnvFs>,
    pub runner: Arc<dyn ProcessRunner>,
    pub probe: Arc<dyn EnvironmentProbe>,
    pub clock: Arc<dyn Clock>,
    pub ids: Arc<dyn IdGen>,
    pub opener: Arc<dyn SystemOpener>,
    pub saver: Arc<dyn FileSaver>,
    pub window: Arc<dyn AppWindow>,
    /// The app's own files in its data folder: user themes and templates.
    pub app_files: Arc<dyn AppFiles>,
    /// The one way out to the network, used only when the user allows it.
    pub fetcher: Arc<dyn ReferenceFetcher>,
    pub history: Arc<dyn HistoryRepo>,
    pub prefs: Arc<dyn PrefRepo>,
    pub projects: Arc<dyn ProjectRepo>,
    pub registry: Arc<dyn RegistryRepo>,
    pub profiles: Arc<dyn ProfileRepo>,
}

pub struct AppApi {
    info: AppInfo,
    ports: Ports,
    pub environments: Arc<EnvironmentService>,
    pub config: Arc<ConfigService>,
    pub history: Arc<HistoryService>,
    pub registry: Arc<RegistryService>,
    pub settings: Arc<SettingsService>,
    pub projects: Arc<ProjectService>,
    pub documents: Arc<DocumentService>,
    pub mcp: Arc<McpService>,
    pub plugins: Arc<PluginService>,
    pub hooks: Arc<HookService>,
    pub usage: Arc<UsageService>,
    pub conversations: Arc<ConversationService>,
    pub profiles: Arc<ProfileService>,
    pub diagnostics: Arc<DiagnosticsService>,
    pub themes: Arc<ThemeService>,
    pub templates: Arc<TemplateService>,
    pub reference: Arc<ReferenceService>,
    pub runs: Runs,
    host: Arc<dyn AppHost>,
}

impl AppApi {
    /// Adds what only the desktop app can do.
    pub fn with_host(mut self, host: Arc<dyn AppHost>) -> Self {
        self.host = host;
        self
    }

    /// Run as the app quits: ends what is still running and closes the database.
    pub async fn shut_down(&self) {
        self.runs.shut_down().await;
        self.ports.store.close().await;
    }

    /// Why this copy cannot remove its own data, or the places it would.
    fn removable(&self) -> Result<Vec<String>, String> {
        if self.info.install.channel == InstallChannel::MsStore {
            return Err("Windows removes this data when you uninstall ClaudeCodeToys.".into());
        }
        self.host.removal_list()
    }

    pub fn new(info: AppInfo, ports: Ports) -> Self {
        // Every service reads through this, so no path a file names can reach
        // another computer. Only a folder the user picks is looked at as is.
        let chosen = ports.fs.clone();
        let ports = Ports { fs: Arc::new(GuardedFs::new(ports.fs.clone(), ports.projects.clone())), ..ports };
        let environments = Arc::new(EnvironmentService::new(ports.probe.clone(), ports.runner.clone(), ports.fs.clone(), ports.clock.clone()));
        let knowledge = Arc::new(Knowledge::bundled());
        let config = Arc::new(ConfigService::new(
            environments.clone(),
            ports.fs.clone(),
            ports.projects.clone(),
            ports.history.clone(),
            ports.clock.clone(),
            ports.ids.clone(),
            knowledge.clone(),
            ports.store.clone(),
        ));
        let history = Arc::new(HistoryService::new(config.clone(), ports.history.clone(), ports.clock.clone()));
        let registry = Arc::new(RegistryService::new(
            environments.clone(),
            ports.runner.clone(),
            ports.fs.clone(),
            ports.registry.clone(),
            ports.clock.clone(),
            ports.ids.clone(),
            knowledge.clone(),
        ));
        let settings = Arc::new(SettingsService::new(environments.clone(), config.clone(), registry.clone(), ports.projects.clone(), ports.fs.clone()));
        let projects =
            Arc::new(ProjectService::new(environments.clone(), ports.fs.clone(), chosen, ports.projects.clone(), ports.clock.clone(), ports.ids.clone()));
        let plugins = Arc::new(PluginService::new(environments.clone(), ports.fs.clone(), settings.clone(), ports.projects.clone()));
        let documents = Arc::new(DocumentService::new(environments.clone(), ports.fs.clone(), ports.projects.clone(), config.clone(), plugins.clone()));
        let mcp = Arc::new(McpService::new(environments.clone(), ports.fs.clone(), config.clone(), settings.clone(), ports.projects.clone()));
        let hooks = Arc::new(HookService::new(environments.clone(), ports.fs.clone(), config.clone(), settings.clone(), documents.clone(), plugins.clone()));
        let usage = Arc::new(UsageService::new(environments.clone(), ports.fs.clone(), ports.clock.clone()));
        let conversations = Arc::new(ConversationService::new(environments.clone(), ports.fs.clone()));
        let profiles = Arc::new(ProfileService::new(
            environments.clone(),
            config.clone(),
            ports.profiles.clone(),
            ports.projects.clone(),
            ports.clock.clone(),
            ports.ids.clone(),
            knowledge.clone(),
        ));
        let diagnostics = Arc::new(DiagnosticsService::new(
            environments.clone(),
            settings.clone(),
            registry.clone(),
            documents.clone(),
            mcp.clone(),
            plugins.clone(),
            hooks.clone(),
            knowledge.clone(),
            ports.fs.clone(),
            ports.store.clone(),
            ports.clock.clone(),
        ));
        let themes = Arc::new(ThemeService::new(ports.app_files.clone()));
        let templates = Arc::new(TemplateService::new(ports.app_files.clone()));
        let reference = Arc::new(ReferenceService::new(knowledge, ports.fetcher.clone(), ports.app_files.clone(), ports.prefs.clone(), ports.clock.clone()));
        Self {
            host: Arc::new(NoHost),
            info,
            ports,
            environments,
            config,
            history,
            registry,
            settings,
            projects,
            documents,
            mcp,
            plugins,
            hooks,
            usage,
            conversations,
            profiles,
            diagnostics,
            themes,
            templates,
            reference,
            runs: Runs::default(),
        }
    }

    /// Work done once when the app starts, before the window asks for
    /// anything: the history retention the user chose is applied. A failure
    /// is logged and the app starts anyway.
    pub async fn start_up(&self) {
        // A downloaded copy of the reference information is read from disk;
        // nothing is fetched.
        if let Err(error) = self.reference.apply_choice().await {
            tracing::warn!(code = ?error.code, "the downloaded reference information was not used: {}", log_message(&error));
        }
        match self.history.apply_retention(&*self.ports.prefs).await {
            Ok(0) => {}
            Ok(removed) => tracing::info!(removed, "changes older than the chosen retention were deleted from history"),
            Err(error) => tracing::warn!(code = ?error.code, "the history retention could not be applied: {}", log_message(&error)),
        }
    }

    /// Runs a streaming operation, sending events to `emit`. The final
    /// event is always `Exit` or `Failed`.
    pub async fn run_stream(&self, request: StreamRequest, emit: &(dyn Fn(StreamEvent) + Send + Sync)) {
        let outcome = match request {
            StreamRequest::ClaudeManage(args) => {
                let id = args.run_id.clone();
                self.runs.cancellable(id.as_deref(), self.claude_manage(args, emit)).await
            }
            StreamRequest::McpEdit(args) => self.runs.uncancellable(self.mcp_edit(args, emit)).await,
            StreamRequest::McpCopy(args) => self.runs.uncancellable(self.mcp_copy(args, emit)).await,
            // Stopping a package manager part-way can leave claude unable to start.
            StreamRequest::ClaudeUpdate(args) => self.runs.uncancellable(self.claude_update(args, emit)).await,
        };
        match outcome {
            Ok(code) => emit(StreamEvent::Exit { code, success: code == Some(0) }),
            Err(error) => emit(StreamEvent::Failed { error }),
        }
    }

    async fn claude_manage(&self, args: ClaudeManageArgs, emit: &(dyn Fn(StreamEvent) + Send + Sync)) -> ApiResult<Option<i32>> {
        check_manage_args(&args.args)?;
        if !only_reads(&args.args) {
            self.require_database()?;
        }
        check_plugin_scope(&args.args, args.cwd.as_deref())?;
        if installs_a_plugin(&args.args) && !args.confirmed {
            return Err(ApiError::new(
                ErrorCode::ConfirmationRequired,
                "A plugin can run code on this computer, so installing one needs your agreement first.",
            ));
        }
        let (env, installation) = self.environments.active_claude(&args.environment).await?;
        if let Some(cwd) = &args.cwd {
            let registered = self.ports.projects.list(Some(&env.id)).await?;
            if !registered.iter().any(|project| project.path == *cwd) {
                return Err(ApiError::invalid("The working folder must be a registered project."));
            }
        }
        let (shown, _) = masked_command(&args.args);
        emit(StreamEvent::Started { command_line: format!("claude {}", shown.join(" ")) });
        self.run_claude(&env, installation.path, args.args, args.cwd, MANAGE_TIMEOUT, emit).await
    }

    /// `claude update`, with its output shown. Not on the allow-list of
    /// [`check_manage_args`]: it has a button of its own.
    async fn claude_update(&self, args: ClaudeUpdateArgs, emit: &(dyn Fn(StreamEvent) + Send + Sync)) -> ApiResult<Option<i32>> {
        self.require_database()?;
        let (env, installation) = self.environments.active_claude(&args.environment).await?;
        emit(StreamEvent::Started { command_line: "claude update".to_owned() });
        let mask = |event: StreamEvent| match event {
            StreamEvent::Stdout { line } => emit(StreamEvent::Stdout { line: mask_account(&line) }),
            StreamEvent::Stderr { line } => emit(StreamEvent::Stderr { line: mask_account(&line) }),
            other => emit(other),
        };
        let code = self.run_claude(&env, installation.path, vec!["update".to_owned()], None, UPDATE_TIMEOUT, &mask).await;
        // The version may have changed; a status that cannot be read now is read later.
        let _ = self.environments.status(&args.environment, true).await;
        code
    }

    async fn auth_status(&self, args: EnvArgs) -> ApiResult<AuthStatus> {
        let (env, installation) = self.environments.active_claude(&args.environment).await?;
        let env_vars = self.environments.claude_env(&env).await;
        let cwd = Some(env.home.clone()).filter(|home| !home.is_empty());
        let spec = ProcessSpec { program: installation.path, args: vec!["auth".to_owned(), "status".to_owned()], cwd, env_vars, timeout: AUTH_TIMEOUT };
        Ok(read_auth_status(&self.ports.runner.run(&env, spec).await?))
    }

    /// A command that changes Claude Code's files is refused like a save is:
    /// the notice about the database says that nothing is changed.
    fn require_database(&self) -> ApiResult<()> {
        if self.ports.store.status().problem.is_some() {
            return Err(ApiError::unsupported("Nothing was changed: the app's database cannot be used. The notice at the top of the window says what to do."));
        }
        Ok(())
    }

    /// The command [`run_claude`](Self::run_claude) runs for `args`.
    async fn claude_spec(&self, env: &EnvironmentInfo, program: &str, args: Vec<String>, cwd: Option<String>, timeout: Duration) -> ProcessSpec {
        let env_vars = self.environments.claude_env(env).await;
        ProcessSpec { program: program.to_owned(), args, cwd, env_vars, timeout }
    }

    /// Refuses a change made of several commands before the first of them runs
    /// when one could not be started at all.
    async fn check_all_start(&self, env: &EnvironmentInfo, program: &str, commands: Vec<(Vec<String>, Option<String>)>) -> ApiResult<()> {
        for (args, cwd) in commands {
            let spec = self.claude_spec(env, program, args, cwd, MCP_EDIT_TIMEOUT).await;
            self.ports.runner.check_start(env, &spec).await?;
        }
        Ok(())
    }

    /// Runs `claude` with an argument vector and forwards its output. What
    /// Claude Code prints can repeat a server's command line or address, so
    /// every line is masked before it leaves the backend.
    async fn run_claude(
        &self,
        env: &EnvironmentInfo,
        program: String,
        args: Vec<String>,
        cwd: Option<String>,
        timeout: Duration,
        emit: &(dyn Fn(StreamEvent) + Send + Sync),
    ) -> ApiResult<Option<i32>> {
        // A credential given to the command may come back in what it prints.
        let (_, hidden) = masked_command(&args);
        let spec = self.claude_spec(env, &program, args, cwd, timeout).await;
        struct Forward<'a>(&'a (dyn Fn(StreamEvent) + Send + Sync), Vec<String>);
        impl OutputSink for Forward<'_> {
            fn send(&self, chunk: OutputChunk) {
                // Colour codes first: one glued to a token hides its shape.
                let mask = |line: String| redact_text(&mask_secrets_in_output(&strip_terminal_codes(&line), &self.1));
                (self.0)(match chunk {
                    OutputChunk::Stdout(line) => StreamEvent::Stdout { line: mask(line) },
                    OutputChunk::Stderr(line) => StreamEvent::Stderr { line: mask(line) },
                });
            }
        }
        Ok(self.ports.runner.run_streaming(env, spec, &Forward(emit, hidden)).await?)
    }

    /// Changes a server Claude Code keeps in its own records. Claude Code
    /// refuses to add a name that exists, so the server is removed and the
    /// changed one added; if that fails, the server is put back as it was.
    async fn mcp_edit(&self, args: McpEditArgs, emit: &(dyn Fn(StreamEvent) + Send + Sync)) -> ApiResult<Option<i32>> {
        let scope = match args.scope {
            McpScope::User => "user",
            McpScope::Local => "local",
            McpScope::Project | McpScope::Managed => {
                return Err(ApiError::unsupported("Only a server Claude Code keeps for you is changed this way."));
            }
        };
        check_server_name(&args.name)?;
        self.require_database()?;
        let planned = self.mcp.planned(&args).await?;
        // The change removes the server first. A name Claude Code no longer
        // takes could be neither added nor put back.
        if !valid_name(&args.name) {
            return Err(ApiError::invalid(format!(
                "Nothing was changed: Claude Code cannot add a server called \"{}\" again, so changing it would lose it. Rename it in the file first, using only letters, digits, hyphens and underscores.",
                args.name
            )));
        }
        let (env, installation) = self.environments.active_claude(&args.environment).await?;
        let cwd = if args.scope == McpScope::Local { planned.root.clone() } else { None };
        let name = args.name.clone();
        let add = |entry: &serde_json::Value| vec!["mcp".to_owned(), "add-json".to_owned(), name.clone(), entry.to_string(), "-s".to_owned(), scope.to_owned()];
        let remove = vec!["mcp".to_owned(), "remove".to_owned(), name.clone(), "-s".to_owned(), scope.to_owned()];
        let say = |line: &str| emit(StreamEvent::Stderr { line: line.to_owned() });
        let run = |command: Vec<String>| self.run_claude(&env, installation.path.clone(), command, cwd.clone(), MCP_EDIT_TIMEOUT, emit);
        // Both ways of adding it, so that there is a way back.
        let commands = [remove.clone(), add(&planned.next), add(&planned.original)].map(|command| (command, cwd.clone()));
        self.check_all_start(&env, &installation.path, commands.to_vec()).await?;
        // The line that is shown carries the masked entry; the real one goes only to Claude Code.
        let show_add = |entry: &serde_json::Value| {
            emit(StreamEvent::Started { command_line: format!("claude mcp add-json {name} {} -s {scope}", McpService::masked(entry)) });
        };

        emit(StreamEvent::Started { command_line: format!("claude mcp remove {name} -s {scope}") });
        match run(remove.clone()).await {
            Ok(Some(0)) => {}
            Ok(code) => {
                say("The server was left as it was.");
                return Ok(code);
            }
            // No answer: it may have been removed all the same.
            Err(error) => {
                say("Claude Code did not finish removing the server, so it is being added again in case it is gone.");
                show_add(&planned.original);
                if run(add(&planned.original)).await.is_ok_and(|code| code == Some(0)) {
                    say("It is back as it was. Nothing changed.");
                } else {
                    say(&format!(
                        "Check that \"{name}\" is still listed. If it is not, add it again with \"Add server\". {}",
                        self.keep_original(&args, &planned).await
                    ));
                }
                return Err(error);
            }
        }

        show_add(&planned.next);
        let added = run(add(&planned.next)).await;
        if matches!(added, Ok(Some(0))) {
            return added;
        }
        say("The changed server could not be added, so it is being put back as it was.");
        if added.is_err() {
            // The changed one may have been written before the answer was
            // lost, and would stand in the way.
            let _ = self.run_claude(&env, installation.path.clone(), remove, cwd.clone(), MCP_EDIT_TIMEOUT, &|_| {}).await;
        }
        show_add(&planned.original);
        if run(add(&planned.original)).await.is_ok_and(|code| code == Some(0)) {
            say("It is back as it was. Nothing changed.");
        } else {
            say(&format!("It could not be put back either. Add it again with \"Add server\". {}", self.keep_original(&args, &planned).await));
        }
        added
    }

    /// Writes a server that could not be put back to a file in the app's data
    /// folder, values and all, and says where. "Remove app data" deletes it
    /// with the rest of the folder.
    async fn keep_original(&self, args: &McpEditArgs, planned: &PlannedEdit) -> String {
        // Without the server's name, which can be too long for a file name and
        // is inside the file anyway.
        let path = format!("recovered/server-{}.json", self.ports.ids.new_id());
        let document = serde_json::json!({
            "projectFolder": planned.root,
            "mcpServers": { args.name.clone(): planned.original },
        });
        let written = match serde_json::to_vec_pretty(&document) {
            Ok(bytes) => self.ports.app_files.write(&path, &bytes).await.is_ok(),
            Err(_) => false,
        };
        if written {
            let separator = if self.info.os == OsFamily::Windows { "\\" } else { "/" };
            let file = [self.info.data_dir.as_str(), "recovered", path.trim_start_matches("recovered/")].join(separator);
            format!("The entry as it was, with its values, is kept in {file}. Delete that file once the server is back.")
        } else {
            format!("It could not be kept in a file either. It was: {}", McpService::masked(&planned.original))
        }
    }

    /// Adds a copy of a server to Claude Code's own records, and for a move
    /// takes the original out of them once the copy is there.
    async fn mcp_copy(&self, args: McpCopyArgs, emit: &(dyn Fn(StreamEvent) + Send + Sync)) -> ApiResult<Option<i32>> {
        let (Some(to), from) = (claude_scope(args.to_scope), claude_scope(args.scope)) else {
            return Err(ApiError::unsupported("A copy into a project's file is saved like any other change."));
        };
        check_server_name(&args.name)?;
        self.require_database()?;
        let copy = self.mcp.copy(&args).await?;
        let (env, installation) = self.environments.active_claude(&args.environment).await?;
        let name = &args.name;
        let entry = copy.entry.to_string();
        let add = ["mcp", "add-json", name, &entry, "-s", to].map(str::to_owned).to_vec();
        let to_cwd = if args.to_scope == McpScope::Local { copy.to_root.clone() } else { None };
        let from = from.filter(|_| args.remove_source);
        let remove = from.map(|from| ["mcp", "remove", name, "-s", from].map(str::to_owned).to_vec());
        let cwd = if args.scope == McpScope::Local { copy.root.clone() } else { None };
        // A move whose second half cannot be started would leave two servers.
        let commands = [Some((add.clone(), to_cwd.clone())), remove.clone().map(|remove| (remove, cwd.clone()))];
        self.check_all_start(&env, &installation.path, commands.into_iter().flatten().collect()).await?;
        emit(StreamEvent::Started { command_line: format!("claude mcp add-json {name} {} -s {to}", McpService::masked(&copy.entry)) });
        let added = self.run_claude(&env, installation.path.clone(), add, to_cwd, MCP_EDIT_TIMEOUT, emit).await?;
        let (Some(from), Some(remove), Some(0)) = (from, remove, added) else {
            return Ok(added);
        };
        emit(StreamEvent::Started { command_line: format!("claude mcp remove {name} -s {from}") });
        let removed = self.run_claude(&env, installation.path, remove, cwd, MCP_EDIT_TIMEOUT, emit).await;
        if !matches!(removed, Ok(Some(0))) {
            emit(StreamEvent::Stderr { line: "The copy was added, but the original could not be removed. It is still where it was.".to_owned() });
        }
        removed
    }
}

/// Credentials and e-mail addresses masked: what `claude` prints about the
/// account never leaves the backend whole.
fn mask_account(line: &str) -> String {
    redact_text(line)
        .split(' ')
        .map(|word| {
            // `package@2.1.3` is a version, not an address.
            let version = |text: &str| text.split('.').take(2).all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
            let email = word.split_once('@').is_some_and(|(name, rest)| !name.is_empty() && rest.contains('.') && !version(rest));
            if email { MASK } else { word }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Reads the JSON `claude auth status` prints. Only whether it is signed in
/// and how are taken from it: nothing else it prints is passed on.
fn read_auth_status(output: &ProcessOutput) -> AuthStatus {
    let parsed: Option<serde_json::Value> = serde_json::from_str(output.stdout.trim()).ok();
    let signed_in = parsed.as_ref().and_then(|value| value.get("loggedIn")).and_then(serde_json::Value::as_bool);
    if let Some(signed_in) = signed_in {
        let method = parsed
            .as_ref()
            .and_then(|value| value.get("authMethod"))
            .and_then(serde_json::Value::as_str)
            .filter(|method| *method != "none" && method.len() < 40 && method.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)))
            .map(str::to_owned);
        return AuthStatus { signed_in: Some(signed_in), method };
    }
    AuthStatus { signed_in: None, method: None }
}

/// The name Claude Code's commands give a level it keeps itself.
fn claude_scope(scope: McpScope) -> Option<&'static str> {
    match scope {
        McpScope::User => Some("user"),
        McpScope::Local => Some("local"),
        McpScope::Project | McpScope::Managed => None,
    }
}

impl AppApi {
    /// Runs `claude mcp list` and reads its answer into a status per
    /// server, in the chosen project's folder so that project servers are
    /// included. The command starts every local server, so it runs only when
    /// the request says the user agreed, and no other request runs it. What
    /// has been printed when the time limit is reached is still read.
    async fn check_connections(&self, query: &McpConnectionArgs) -> ApiResult<McpConnectionReport> {
        if !query.confirmed {
            return Err(ApiError::new(ErrorCode::ConfirmationRequired, "Checking connections starts your local servers, so it needs your agreement first."));
        }
        let args = vec!["mcp".to_owned(), "list".to_owned()];
        let (env, installation) = self.environments.active_claude(&query.environment).await?;
        let root = match &query.project_root {
            Some(root) => Some(registered_root(&*self.ports.projects, &env, root).await?),
            None => None,
        };
        let command_line = format!("claude {}", args.join(" "));
        // Without a project it runs in the home folder, so that whatever
        // folder the app was started from cannot add servers of its own.
        let cwd = root.clone().or_else(|| Some(env.home.clone()).filter(|home| !home.is_empty()));
        let env_vars = self.environments.claude_env(&env).await;
        let spec = ProcessSpec { program: installation.path, args, cwd, env_vars, timeout: MCP_CHECK_TIMEOUT };

        struct Collect(std::sync::Mutex<CheckOutput>);
        impl OutputSink for Collect {
            fn send(&self, chunk: OutputChunk) {
                let line = match chunk {
                    OutputChunk::Stdout(line) => (false, line),
                    OutputChunk::Stderr(line) => (true, line),
                };
                if let Ok(mut lines) = self.0.lock()
                    && lines.len() < MCP_CHECK_MAX_LINES
                {
                    lines.push(line);
                }
            }
        }
        let (names, hidden) = self.mcp.hidden(&env, root.as_deref()).await?;
        let collected = Collect(std::sync::Mutex::new(Vec::new()));
        let (exit_code, timed_out) = match self.ports.runner.run_streaming(&env, spec, &collected).await {
            Ok(code) => (code, false),
            Err(PortError::Timeout) => (None, true),
            Err(error) => return Err(error.into()),
        };
        let output = collected.0.into_inner().unwrap_or_default();
        let (servers, output) = connection_outcome(&output, &names, &hidden);
        Ok(McpConnectionReport {
            environment: env.id,
            project_root: root,
            checked_at: self.ports.clock.now(),
            command_line,
            servers,
            output,
            exit_code,
            timed_out,
        })
    }
}

/// An error message as it may be written to the log. A message can repeat
/// what the user typed, so anything shaped like a credential is masked.
pub fn log_message(error: &ApiError) -> String {
    cct_domain::redaction::redact_text(&error.message)
}

/// Subcommands the app may run on the user's behalf: plugin, marketplace
/// and MCP management. Anything that starts a session, spends money, serves
/// or evaluates is refused.
pub fn check_manage_args(args: &[String]) -> ApiResult<()> {
    let refuse = || ApiError::blocked("That Claude Code command is not one ClaudeCodeToys runs for you.");
    if args.len() > 64 || args.iter().any(|a| a.contains('\0') || a.len() > 8192) {
        return Err(ApiError::invalid("The command is not valid."));
    }
    let words: Vec<&str> = args.iter().map(String::as_str).take_while(|a| !a.starts_with('-')).collect();
    let allowed = match words.as_slice() {
        ["plugin" | "plugins", "marketplace", action, ..] => matches!(*action, "add" | "list" | "remove" | "rm" | "update"),
        // Not `enable` or `disable`: the switch changes the settings file, so
        // that the change is shown first and stands in History.
        ["plugin" | "plugins", action, ..] => {
            matches!(*action, "install" | "i" | "uninstall" | "remove" | "update" | "list" | "details" | "validate" | "prune" | "autoremove")
        }
        // Not `get` or `list`: they start the project's local servers. The
        // connection check runs `list` itself, once the user has agreed.
        ["mcp", action, ..] => matches!(*action, "add" | "add-json" | "remove" | "logout" | "reset-project-choices" | "add-from-claude-desktop"),
        _ => false,
    };
    if !allowed {
        return Err(refuse());
    }
    if let ["mcp", action @ ("add-json" | "remove" | "logout"), ..] = words.as_slice() {
        if let Some(name) = args.get(2) {
            check_server_name(name)?;
        }
        if *action == "logout" && args.len() != 3 {
            return Err(refuse());
        }
    }
    Ok(())
}

/// A server's name goes to `claude` as a word of its own, so one that starts
/// with a hyphen would be read as an option.
fn check_server_name(name: &str) -> ApiResult<()> {
    if name.starts_with('-') {
        return Err(ApiError::blocked(
            "Claude Code would read a server name that starts with a hyphen as an option, so ClaudeCodeToys does not run this. Rename the server in its file first.",
        ));
    }
    Ok(())
}

/// True for the commands of [`check_manage_args`] that bring a plugin's code
/// onto the computer for the first time.
fn installs_a_plugin(args: &[String]) -> bool {
    let words: Vec<&str> = args.iter().map(String::as_str).take_while(|a| !a.starts_with('-')).collect();
    matches!(words.as_slice(), ["plugin" | "plugins", "install" | "i", ..])
}

/// True for the commands of [`check_manage_args`] that only look.
fn only_reads(args: &[String]) -> bool {
    let words: Vec<&str> = args.iter().map(String::as_str).take_while(|a| !a.starts_with('-')).collect();
    matches!(words.as_slice(), ["plugin" | "plugins", "marketplace", "list", ..] | ["plugin" | "plugins", "list" | "details" | "validate", ..])
}

/// A plugin command for a project or local level acts on the folder it runs
/// in, so it needs one; the organisation's level is never changed.
fn check_plugin_scope(args: &[String], cwd: Option<&str>) -> ApiResult<()> {
    if !matches!(args.first().map(String::as_str), Some("plugin" | "plugins")) {
        return Ok(());
    }
    let mut words = args.iter().map(String::as_str);
    while let Some(word) = words.next() {
        let scope = match word {
            "-s" | "--scope" => words.next(),
            _ => word.strip_prefix("--scope=").or_else(|| word.strip_prefix("-s")),
        };
        match scope.map(|scope| scope.trim_start_matches('=')) {
            Some("managed") => return Err(ApiError::blocked("Plugins your organisation manages cannot be changed here.")),
            Some("project" | "local") if cwd.is_none() => return Err(ApiError::invalid("Choose the project this is for.")),
            _ => {}
        }
    }
    Ok(())
}

impl ApiHandler for AppApi {
    async fn app_info(&self, _: ()) -> ApiResult<AppInfo> {
        Ok(self.info.clone())
    }

    async fn prefs_all(&self, _: ()) -> ApiResult<Vec<PrefEntry>> {
        Ok(self.ports.prefs.all().await?)
    }

    async fn prefs_set(&self, args: PrefEntry) -> ApiResult<()> {
        preferences::store(self.ports.prefs.as_ref(), &args).await?;
        if args.key == cct_domain::preferences::REFERENCE_DOWNLOAD {
            self.reference.apply_choice().await?;
        }
        Ok(())
    }

    async fn reference_status(&self, _: ()) -> ApiResult<ReferenceStatus> {
        self.reference.status().await
    }

    async fn reference_update(&self, _: ()) -> ApiResult<ReferenceStatus> {
        self.reference.update().await
    }

    async fn prefs_export(&self, _: ()) -> ApiResult<ExportedFile> {
        preferences::export(self.ports.prefs.as_ref()).await
    }

    async fn prefs_import(&self, args: ImportPrefsArgs) -> ApiResult<ImportedPrefs> {
        preferences::import(&args.text)
    }

    async fn run_cancel(&self, args: IdArgs) -> ApiResult<()> {
        self.runs.cancel(&args.id);
        Ok(())
    }

    async fn database_status(&self, _: ()) -> ApiResult<DatabaseStatus> {
        Ok(self.ports.store.status())
    }

    async fn database_start_fresh(&self, _: ()) -> ApiResult<DatabaseStatus> {
        self.ports.store.start_fresh().await?;
        Ok(self.ports.store.status())
    }

    async fn app_data(&self, _: ()) -> ApiResult<AppData> {
        let (removes, unavailable) = match self.removable() {
            Ok(removes) => (removes, None),
            Err(reason) => (Vec::new(), Some(reason)),
        };
        Ok(AppData { folder: self.info.data_dir.clone(), removes, unavailable })
    }

    async fn app_data_reveal(&self, _: ()) -> ApiResult<()> {
        Ok(self.ports.opener.reveal(&self.info.data_dir).await?)
    }

    async fn app_data_remove(&self, _: ()) -> ApiResult<()> {
        self.removable().map_err(ApiError::unsupported)?;
        Ok(self.host.remove_app_data().await?)
    }

    async fn app_licenses(&self, _: ()) -> ApiResult<AppLicenses> {
        Ok(AppLicenses {
            license: include_str!("../../../LICENSE").to_owned(),
            notice: include_str!("../../../NOTICE").to_owned(),
            third_party: self.host.third_party_notices(),
            privacy_url: cct_domain::distribution::PRIVACY_PAGE.to_owned(),
        })
    }

    async fn open_external(&self, args: UrlArgs) -> ApiResult<()> {
        let url = args.url.trim();
        let safe = url.starts_with("https://") && url.len() <= 2048 && !url.chars().any(|c| c.is_control() || c.is_whitespace() || c == '"' || c == '\'');
        if !safe {
            return Err(ApiError::blocked("Only https links can be opened."));
        }
        Ok(self.ports.opener.open_url(url).await?)
    }

    async fn reveal_path(&self, args: FileRef) -> ApiResult<()> {
        let env = self.environments.ready(&args.environment).await?;
        let resolved = self.ports.fs.resolve(&env, &args.path).await?;
        let projects = self.ports.projects.list(Some(&env.id)).await?;
        // Folders are revealed too; allow a project root or anything the
        // file policy allows.
        let mut is_project_root = false;
        for project in &projects {
            is_project_root = is_project_root || self.ports.fs.resolve(&env, &project.path).await? == resolved;
        }
        if !is_project_root {
            check_file(self.ports.fs.as_ref(), &env, &projects, &args.path, &resolved).await?;
        }
        let host_path = match env.id.wsl_distro() {
            Some(distro) => wsl_to_unc(distro, &resolved).ok_or_else(|| PortError::Misnamed(resolved.clone()))?,
            None => resolved,
        };
        Ok(self.ports.opener.reveal(&host_path).await?)
    }

    async fn environments_list(&self, args: RefreshArgs) -> ApiResult<Vec<EnvironmentInfo>> {
        self.environments.list(args.refresh).await
    }

    async fn environment_status(&self, args: EnvArgs) -> ApiResult<EnvironmentStatus> {
        self.environments.status(&args.environment, args.refresh).await
    }

    async fn claude_auth_status(&self, args: EnvArgs) -> ApiResult<AuthStatus> {
        self.auth_status(args).await
    }

    async fn config_read(&self, args: FileRef) -> ApiResult<FileState> {
        self.config.read(&args).await
    }

    async fn config_preview(&self, args: ChangeRequest) -> ApiResult<ChangePreview> {
        self.config.preview(&args).await
    }

    async fn config_commit(&self, args: CommitRequest) -> ApiResult<CommitResult> {
        self.config.commit(&args).await
    }

    async fn history_list(&self, args: HistoryQuery) -> ApiResult<Vec<HistoryEntry>> {
        self.history.list(&args).await
    }

    async fn history_detail(&self, args: IdArgs) -> ApiResult<HistoryDetail> {
        self.history.detail(&args.id).await
    }

    async fn history_restore(&self, args: RestoreArgs) -> ApiResult<CommitResult> {
        self.history.restore(&args).await
    }

    async fn history_batch(&self, args: BatchArgs) -> ApiResult<HistoryBatch> {
        self.history.batch(&args.batch).await
    }

    async fn history_restore_batch(&self, args: RestoreBatchArgs) -> ApiResult<BatchRestoreResult> {
        self.history.restore_batch(&args).await
    }

    async fn history_purge(&self, args: PurgeHistoryArgs) -> ApiResult<PurgeResult> {
        self.history.purge(&args).await
    }

    async fn settings_overview(&self, args: SettingsQuery) -> ApiResult<SettingsOverview> {
        self.settings.overview(&args).await
    }

    async fn registry_get(&self, args: RegistryQuery) -> ApiResult<RegistryView> {
        self.registry.get(&args).await
    }

    async fn registry_bundled(&self, args: RegistryQuery) -> ApiResult<RegistryView> {
        self.registry.bundled(&args).await
    }

    async fn registry_refresh(&self, args: EnvArgs) -> ApiResult<RegistryView> {
        self.registry.refresh(&args.environment).await
    }

    async fn registry_changes(&self, args: EnvArgs) -> ApiResult<Vec<RegistryChangeNotice>> {
        self.registry.changes(&args.environment).await
    }

    async fn registry_acknowledge(&self, args: IdArgs) -> ApiResult<()> {
        self.registry.acknowledge(&args.id).await
    }

    async fn projects_list(&self, args: ProjectsQuery) -> ApiResult<Vec<Project>> {
        self.projects.list(args.environment.as_ref()).await
    }

    async fn projects_discover(&self, args: EnvArgs) -> ApiResult<Vec<DiscoveredProject>> {
        self.projects.discover(&args.environment).await
    }

    async fn projects_add(&self, args: AddProjectArgs) -> ApiResult<Project> {
        self.projects.add(&args).await
    }

    async fn projects_update(&self, args: UpdateProjectArgs) -> ApiResult<Project> {
        self.projects.update(&args).await
    }

    async fn projects_remove(&self, args: IdArgs) -> ApiResult<()> {
        self.projects.remove(&args.id).await
    }

    async fn docs_list(&self, args: DocsQuery) -> ApiResult<DocsOverview> {
        let mut overview = self.documents.overview(&args).await?;
        // A list is handed out without being asked for; descriptions and
        // problems are masked where they are read, the fields here.
        for item in &mut overview.items {
            item.frontmatter = mask_credentials(&item.frontmatter);
        }
        Ok(overview)
    }

    async fn docs_new(&self, args: NewDocArgs) -> ApiResult<NewDoc> {
        self.documents.plan_new(&args).await
    }

    async fn docs_copy(&self, args: CopyDocArgs) -> ApiResult<DocCopy> {
        self.documents.plan_copy(&args).await
    }

    async fn docs_rename(&self, args: RenameDocArgs) -> ApiResult<RenamedDoc> {
        self.documents.rename(&args).await
    }

    async fn docs_inspect(&self, args: DocInspectArgs) -> ApiResult<DocInspection> {
        Ok(DocumentService::inspect(&args))
    }

    async fn frontmatter_apply(&self, args: FrontmatterEditArgs) -> ApiResult<TextResult> {
        DocumentService::apply_frontmatter(&args)
    }

    async fn docs_copy_folder(&self, args: CopyDocArgs) -> ApiResult<CopiedDoc> {
        self.documents.copy_folder(&args).await
    }

    async fn docs_export(&self, args: DocFileArgs) -> ApiResult<ExportedFile> {
        self.documents.export(&args).await
    }

    async fn docs_import(&self, args: ImportDocArgs) -> ApiResult<NewDoc> {
        self.documents.plan_import(&args).await
    }

    async fn docs_search(&self, args: SearchDocsArgs) -> ApiResult<Vec<String>> {
        self.documents.search(&args).await
    }

    async fn docs_skill_files(&self, args: DocFileArgs) -> ApiResult<SkillFiles> {
        self.documents.other_files(&args).await
    }

    async fn docs_check_name(&self, args: DocNameArgs) -> ApiResult<Vec<String>> {
        self.documents.check_new_name(&args).await
    }

    async fn templates_list(&self, args: TemplatesQuery) -> ApiResult<Vec<DocTemplate>> {
        self.templates.list(&args.kinds).await
    }

    async fn templates_save(&self, args: SaveTemplateArgs) -> ApiResult<DocTemplate> {
        self.templates.save(&args).await
    }

    async fn templates_delete(&self, args: TemplateRef) -> ApiResult<()> {
        self.templates.delete(&args).await
    }

    async fn docs_new_from_template(&self, args: NewFromTemplateArgs) -> ApiResult<NewDoc> {
        let planned = self
            .documents
            .plan_new(&NewDocArgs {
                environment: args.environment,
                project_root: args.project_root,
                kind: args.kind,
                scope: args.scope,
                name: args.name.clone(),
            })
            .await?;
        let template = self.templates.text_for(args.kind, &args.template, args.name.trim()).await?;
        Ok(NewDoc { file: planned.file, template })
    }

    async fn hooks_assess(&self, args: AssessCommandsArgs) -> ApiResult<Vec<CommandAssessment>> {
        Ok(args
            .commands
            .into_iter()
            .take(500)
            .map(|command| {
                let warning = command_warning(&command);
                CommandAssessment { shown: cct_domain::redaction::redact_text(&command), command, warning }
            })
            .collect())
    }

    async fn hooks_list(&self, args: SettingsQuery) -> ApiResult<HooksOverview> {
        self.hooks.list(&args).await
    }

    async fn hooks_plan_add(&self, args: HooksAddArgs) -> ApiResult<ChangeRequest> {
        self.hooks.plan_add(&args).await
    }

    async fn hooks_export(&self, args: HooksExportArgs) -> ApiResult<ExportedFile> {
        self.hooks.export(&args).await
    }

    async fn hooks_import(&self, args: ImportTextArgs) -> ApiResult<HooksImport> {
        HookService::import(&args.text)
    }

    async fn permissions_explain(&self, args: ExplainRulesArgs) -> ApiResult<Vec<RuleReport>> {
        Ok(args
            .rules
            .iter()
            .take(500)
            .map(|query| {
                let analysis = analyse_rule(&query.rule, query.list);
                RuleReport { explanation: explain_rule(&analysis, query.list), analysis }
            })
            .collect())
    }

    async fn mcp_list(&self, args: SettingsQuery) -> ApiResult<McpOverview> {
        self.mcp.overview(&args).await
    }

    async fn mcp_plan_edit(&self, args: McpEditArgs) -> ApiResult<ChangeRequest> {
        self.mcp.plan_edit(&args).await
    }

    async fn mcp_check(&self, args: McpCheckArgs) -> ApiResult<Vec<String>> {
        self.mcp.check(&args).await
    }

    async fn mcp_cautions(&self, args: McpCautionArgs) -> ApiResult<Vec<String>> {
        self.mcp.cautions(&args).await
    }

    async fn mcp_plan_copy(&self, args: McpCopyArgs) -> ApiResult<McpCopyPlan> {
        Ok(self.mcp.copy(&args).await?.plan)
    }

    async fn mcp_export(&self, args: McpExportArgs) -> ApiResult<ExportedFile> {
        self.mcp.export(&args).await
    }

    async fn mcp_import(&self, args: ImportTextArgs) -> ApiResult<McpImport> {
        McpService::import(&args.text)
    }

    async fn mcp_check_connections(&self, args: McpConnectionArgs) -> ApiResult<McpConnectionReport> {
        self.runs.cancellable(args.run_id.as_deref(), self.check_connections(&args)).await
    }

    async fn plugins_list(&self, args: SettingsQuery) -> ApiResult<PluginsOverview> {
        self.plugins.overview(&args).await
    }

    async fn plugins_catalog(&self, args: SettingsQuery) -> ApiResult<PluginCatalog> {
        self.plugins.catalog(&args).await
    }

    async fn diagnostics_run(&self, args: SettingsQuery) -> ApiResult<DiagnosticsReport> {
        self.diagnostics.run(&args).await
    }

    async fn sandbox_check(&self, args: SettingsQuery) -> ApiResult<Vec<Finding>> {
        self.diagnostics.sandbox(&args).await
    }

    async fn usage_summary(&self, args: UsageQuery) -> ApiResult<UsageSummary> {
        self.usage.summary(&args).await
    }

    async fn conversations_list(&self, args: ConversationsQuery) -> ApiResult<ConversationList> {
        self.conversations.list(&args).await
    }

    async fn profiles_compare(&self, args: ProfileCompareArgs) -> ApiResult<Vec<ProfileCompareRow>> {
        self.profiles.compare(&args).await
    }

    async fn profiles_list(&self, _: ()) -> ApiResult<Vec<Profile>> {
        self.profiles.list().await
    }

    async fn profiles_save(&self, args: SaveProfileArgs) -> ApiResult<Profile> {
        self.profiles.save(&args).await
    }

    async fn profiles_delete(&self, args: IdArgs) -> ApiResult<()> {
        self.profiles.delete(&args.id).await
    }

    async fn profiles_restore(&self, args: IdArgs) -> ApiResult<Profile> {
        self.profiles.restore(&args.id).await
    }

    async fn profiles_check(&self, args: ProfileCheckArgs) -> ApiResult<Vec<ProfileFinding>> {
        Ok(self.profiles.check(&args.settings))
    }

    async fn profiles_plan(&self, args: ProfileTarget) -> ApiResult<ChangeRequest> {
        self.profiles.plan(&args).await
    }

    async fn profiles_capture(&self, args: ProfileTarget) -> ApiResult<Profile> {
        self.profiles.capture(&args).await
    }

    async fn profiles_export(&self, args: IdArgs) -> ApiResult<ExportedFile> {
        self.profiles.export(&args.id).await
    }

    async fn profiles_import(&self, args: ImportProfileArgs) -> ApiResult<ImportedProfile> {
        ProfileService::import(&args.text)
    }

    async fn history_export(&self, args: HistoryExportArgs) -> ApiResult<SavedExport> {
        let (name, text) = self.history.earlier_version(&args.id, args.confirmed).await?;
        // An earlier version is unmasked and may hold tokens.
        Ok(SavedExport { path: self.ports.saver.save_text(&name, &text, true).await? })
    }

    async fn export_save(&self, args: SaveExportArgs) -> ApiResult<SavedExport> {
        // The dialog decides the folder. The name is only a suggestion, and
        // must not be able to point anywhere by itself.
        let name = args.name.trim();
        let plain = !name.is_empty() && name.chars().count() <= 100 && !name.starts_with('.') && !name.contains(['/', '\\', ':', '\0']);
        if !plain {
            return Err(ApiError::invalid("That is not a usable file name."));
        }
        if args.text.len() > MAX_EXPORT_BYTES {
            return Err(ApiError::invalid("That is too large to save as one file."));
        }
        Ok(SavedExport { path: self.ports.saver.save_text(name, &args.text, false).await? })
    }

    async fn window_report(&self, report: WindowReport) -> ApiResult<()> {
        self.ports.window.report(report);
        Ok(())
    }

    async fn cli_compose(&self, args: ComposeArgs) -> ApiResult<ComposedCommand> {
        let snapshot = self.registry.entries(&args.environment).await?;
        cli::compose(&snapshot.entries, &args)
    }

    async fn themes_list(&self, _: ()) -> ApiResult<ThemesOverview> {
        self.themes.list().await
    }

    async fn themes_save(&self, args: SaveThemeArgs) -> ApiResult<UserTheme> {
        self.themes.save(&args).await
    }

    async fn themes_rename(&self, args: RenameThemeArgs) -> ApiResult<UserTheme> {
        self.themes.rename(&args).await
    }

    async fn themes_delete(&self, args: IdArgs) -> ApiResult<()> {
        self.themes.delete(&args.id).await
    }

    async fn themes_export(&self, args: IdArgs) -> ApiResult<ExportedFile> {
        self.themes.export(&args.id).await
    }

    async fn themes_import(&self, args: ImportThemeArgs) -> ApiResult<ImportedTheme> {
        self.themes.import(&args.text).await
    }
}

/// Maps an unexpected panic-free failure into the contract error.
pub fn internal(detail: impl std::fmt::Display) -> ApiError {
    ApiError::new(ErrorCode::Internal, "Something went wrong inside ClaudeCodeToys.").with_detail(detail.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| (*a).to_owned()).collect()
    }

    #[test]
    fn a_logged_message_masks_a_typed_credential() {
        let token = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789";
        let logged = log_message(&ApiError::invalid(format!("--max-turns takes a number, and \"{token}\" is not one.")));
        assert!(!logged.contains(token), "{logged}");
        assert!(logged.starts_with("--max-turns takes a number"), "{logged}");
    }

    #[test]
    fn management_allow_list() {
        for ok in [
            &["plugin", "install", "x@y", "-s", "user"][..],
            &["plugins", "marketplace", "add", "owner/repo"],
            &["plugin", "list", "--json"],
            &["mcp", "add-json", "srv", "{}", "-s", "user"],
            &["mcp", "remove", "srv"],
            &["mcp", "logout", "srv"],
        ] {
            assert!(check_manage_args(&args(ok)).is_ok(), "{ok:?} should be allowed");
        }
        for bad in [
            &[][..],
            &["--print", "do something"],
            &["mcp", "serve"],
            &["plugin", "eval", "x"],
            &["plugin", "enable", "x@y"],
            &["plugins", "disable", "x@y"],
            &["update"],
            &["setup-token"],
            &["-p", "plugin", "install"],
            &["purge", "--all", "-y"],
            &["auth", "logout"],
            // A name is never read as an option.
            &["mcp", "logout", "-x"],
            &["mcp", "remove", "--all", "-s", "user"],
            &["mcp", "add-json", "-x", "{}"],
            // These start the project's local servers, so only the connection
            // check runs one, and only after the user agreed.
            &["mcp", "list"],
            &["mcp", "get", "srv"],
            // Signing out takes one server and nothing else.
            &["mcp", "logout"],
            &["mcp", "logout", "srv", "--all"],
        ] {
            assert_eq!(check_manage_args(&args(bad)).map_err(|e| e.code), Err(ErrorCode::SecurityBlocked), "{bad:?} should be refused");
        }
    }
}
