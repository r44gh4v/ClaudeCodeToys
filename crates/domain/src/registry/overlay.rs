//! The small curated overlay.
//!
//! Discovery sources say what exists. This module only adds presentation
//! hints that no source provides: which entries are everyday essentials,
//! which change the security posture, which do nothing until another setting
//! is set, how to group flags and environment variables, and how to guess a
//! variable's shape from its name. It never adds an option or setting of its
//! own.
//!
//! It also holds a few descriptions written for this project, for
//! important entries that no source the app may show describes. They are
//! used only when an entry would otherwise have no description at all.

use super::model::{CapabilityKind, Requirement, ValueType};
use crate::Json;

/// Descriptions in this project's own words. The documentation's wording
/// is not shipped, the settings schema does not cover these, and they are
/// the entries a newcomer is most likely to meet.
const OWN_DESCRIPTIONS: &[(CapabilityKind, &str, &str)] = &[
    (CapabilityKind::EnvVar, "ANTHROPIC_API_KEY", "An API key to use in place of signing in. Usage is charged to that key."),
    (CapabilityKind::EnvVar, "ANTHROPIC_AUTH_TOKEN", "A token sent with every request, for a gateway or proxy that expects one."),
    (CapabilityKind::EnvVar, "ANTHROPIC_BASE_URL", "A different address for the service, such as a company gateway."),
    (CapabilityKind::EnvVar, "ANTHROPIC_MODEL", "The model to use, in place of the model setting."),
    (
        CapabilityKind::EnvVar,
        "BASH_DEFAULT_TIMEOUT_MS",
        "How long a shell command may run before it is stopped, in milliseconds, when nothing else sets a limit.",
    ),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_EFFORT_LEVEL", "How much thinking effort to use, in place of the effort setting."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_USE_BEDROCK", "Reach Claude through Amazon Bedrock."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_USE_FOUNDRY", "Reach Claude through Microsoft Foundry."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_USE_VERTEX", "Reach Claude through Google Cloud."),
    (CapabilityKind::EnvVar, "CLAUDE_CONFIG_DIR", "A different folder for Claude Code's own files, in place of the .claude folder in your home folder."),
    (CapabilityKind::EnvVar, "DISABLE_AUTOUPDATER", "Stops Claude Code from updating itself."),
    (CapabilityKind::EnvVar, "DISABLE_TELEMETRY", "Stops usage statistics being sent."),
    (CapabilityKind::EnvVar, "HTTP_PROXY", "A proxy server for outgoing connections."),
    (CapabilityKind::EnvVar, "HTTPS_PROXY", "A proxy server for outgoing secure connections."),
    (CapabilityKind::EnvVar, "NO_PROXY", "Addresses to reach directly, without the proxy."),
    (CapabilityKind::EnvVar, "MAX_THINKING_TOKENS", "The most the model may spend on thinking before it answers, in tokens."),
    (CapabilityKind::EnvVar, "MCP_TIMEOUT", "How long to wait for an MCP server to start, in milliseconds."),
    (CapabilityKind::HookEvent, "PreModelSwitch", "Runs before the session changes to another model."),
    (CapabilityKind::HookEvent, "PostModelSwitch", "Runs after the session has changed to another model."),
    (CapabilityKind::Setting, "promptSuggestionEnabled", "Offer a suggested next message in the input box."),
    (CapabilityKind::EnvVar, "ANTHROPIC_CONFIG_DIR", "Another folder for the sign-in profiles that Anthropic's tools share."),
    (
        CapabilityKind::EnvVar,
        "CLAUDE_AX_ANNOUNCEMENT_HOLD_MS",
        "With a screen reader, how long the screen stays still after you approve a plan, in milliseconds.",
    ),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_ATTRIBUTION_PROJECT", "The claude.ai Project that usage reports count this work under."),
    (
        CapabilityKind::EnvVar,
        "CLAUDE_CODE_AUTO_BACKGROUND_TIMEOUT_MS",
        "How long a command may hold up the conversation before it carries on in the background, in milliseconds.",
    ),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_CUSTOM_HEADERS_HELPER_TTL_MS", "How often your own command for request headers is run again, in milliseconds."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_DIM_BEHIND_DIALOGS", "In full screen, 1 fades the conversation behind a dialog and 0 keeps it bright."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_DISABLE_AGENT_PROGRESS_SUMMARIES", "Stops the short progress lines written for helpers at work."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_DISABLE_DEFERRED_TOOL_RESUME", "Leaves a postponed tool call alone when a one-off run carries on a conversation."),
    (
        CapabilityKind::EnvVar,
        "CLAUDE_CODE_DISABLE_EARLY_KEY_GUARD",
        "Lets a question over a full-screen panel take keys at once, without a pause in your typing.",
    ),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_DISABLE_IN_PROCESS_SHELL_READS", "On Windows, runs commands that only read through Git Bash like all the others."),
    (
        CapabilityKind::EnvVar,
        "CLAUDE_CODE_DISABLE_LOOPED_CROSS_CERT_DROP",
        "Keeps certificates from the system's store that vouch for each other, instead of leaving them out.",
    ),
    (
        CapabilityKind::EnvVar,
        "CLAUDE_CODE_DISABLE_NESTED_SESSION_ID",
        "On a self-hosted runner, gives a run started inside a session that session's identifier and record.",
    ),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_DISABLE_PROXY_SCHEME_REPAIR", "Stops at start on a proxy address without http:// in front, instead of adding it."),
    (
        CapabilityKind::EnvVar,
        "CLAUDE_CODE_DISABLE_REPLAYED_THINKING_PROBE",
        "Behind a gateway, turns off the extra retries that test whether earlier thinking caused an error.",
    ),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_DISABLE_RESPONSE_COMPRESSION", "Asks for answers without compression, for a proxy that cuts compressed ones short."),
    (
        CapabilityKind::EnvVar,
        "CLAUDE_CODE_DISABLE_SHELL_HEAD_START",
        "Stops your shell's startup files from running early, before the first command is allowed.",
    ),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_DISABLE_SHIP", "Turns off the /ship and /steward commands."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_DISABLE_STREAM_DAMAGE_CHECK", "Turns off the check that rejects an answer damaged on its way to you."),
    (
        CapabilityKind::EnvVar,
        "CLAUDE_CODE_DISABLE_UNCHECKED_ACTIONS_ERROR",
        "Keeps a scripted run marked as successful when auto mode could not check one of its actions.",
    ),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_EMIT_STARTUP_TIMING", "Adds how long each part of starting took to the first message of a scripted run."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_ENABLE_DEPRECATED_ADVISOR", "Keeps the old advisor tool in use after it is switched off."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_EXPERIMENTAL_MCP_EVENTS", "Turns on events from MCP servers, which are still experimental."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_FULL_SIGN_IN_LINK", "Prints the whole sign-in address instead of the short one."),
    (
        CapabilityKind::EnvVar,
        "CLAUDE_CODE_GOOGLE_CREDENTIAL_HOSTS",
        "Hosts besides Google's that your Google Cloud credential file may point to. Add only your company's own.",
    ),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_IMAGE_THUMBNAILS", "Where the terminal can draw them, 1 shows small pictures of images and 0 hides them."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_LOOP_KEEPALIVE", "Gives a repeating task that sets its own pace one more round when nothing was scheduled."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_MAX_TOOL_USE_CONCURRENCY", "The most tool calls from one reply that run at the same time."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_MCP_TOOL_DISCOVERY", "Tells MCP servers when tools are looked up only as needed. 0 leaves that out."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_NEW_PAINTER", "In the new terminal display, 0 draws with the earlier code and 1 with the new."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_NEW_RENDERER", "0 keeps the earlier terminal display and 1 chooses the new one."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_NEW_VIRTUAL_LIST", "In full screen, 0 scrolls with the earlier code and 1 with the new."),
    (
        CapabilityKind::EnvVar,
        "CLAUDE_CODE_RESTORE_CONFIG_FROM_BACKUP",
        "In a one-off run, restores a damaged .claude.json from a backup. Later changes are lost.",
    ),
    (
        CapabilityKind::EnvVar,
        "CLAUDE_CODE_SHOW_HIDDEN_CHARACTERS",
        "1 shows invisible characters in replies and command output as codes, 0 leaves them invisible.",
    ),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_STRICT_INLINE_SHELL_RM_PROMPT", "Asks about more inline scripts that cannot be checked for deleting files."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_SUBAGENT_EFFORT", "How much thinking effort helpers use when nothing else says."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_SUBAGENT_HISTORY", "0 hides helpers that have finished from the list of tasks."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_WEBFETCH_SILENCE_MS", "How long fetching a web page may go without receiving anything, in milliseconds."),
    (CapabilityKind::EnvVar, "CLAUDE_CODE_WEB_SEARCH_MODEL", "The model that searches the web and sums up what it finds."),
    (CapabilityKind::EnvVar, "CLAUDE_GATEWAY_KEY_EXCHANGES", "The key exchanges a gateway host offers when it opens an encrypted connection, best first."),
    (CapabilityKind::EnvVar, "OTEL_RESOURCE_INCLUDE_HOST", "Adds this computer's name and identifier to the statistics sent to your own collector."),
    (CapabilityKind::EnvVar, "VERTEX_REGION_CLAUDE_5_6_OPUS", "The Google Cloud region to use for Claude Opus 5.6."),
    (CapabilityKind::EnvVar, "VERTEX_REGION_CLAUDE_5_6_SONNET", "The Google Cloud region to use for Claude Sonnet 5.6."),
    (CapabilityKind::HookEvent, "Interrupt", "Runs when you stop Claude in the middle of its turn, for instance with Esc."),
    (CapabilityKind::HookEvent, "PreSkillShellCommand", "Runs before a shell command that a skill runs while it loads. Hooks for tool use do not see those."),
    (CapabilityKind::CliOption, "--allow-account-switch", "Lets a one-off run carry on a conversation under the account you are signed in to now."),
    (CapabilityKind::CliOption, "--correlation-id", "An identifier of your own, handed to the script that starts a runner for the session."),
    (CapabilityKind::CliOption, "--metadata", "Labels a new session with a name and a value for your orchestrator. Do not put secrets in it."),
    (CapabilityKind::CliCommand, "claude mcp add", "Add an MCP server."),
    (
        CapabilityKind::CliCommand,
        "claude self-hosted-agent-proxy",
        "Run a proxy of your own that adds saved credentials to requests from self-hosted sessions.",
    ),
    (
        CapabilityKind::Setting,
        "allowMobileSimulatorToolsOutsideSandbox",
        "Lets Claude use the desktop app's iOS Simulator where the sandbox is required. What it starts there runs outside the sandbox.",
    ),
    (
        CapabilityKind::Setting,
        "allowNestedModelAccessUnderForceLogin",
        "On a self-hosted runner, lets runs inside a session reach the model although sign-in is restricted.",
    ),
    (CapabilityKind::Setting, "allowedAdminConsoleOrgUUIDs", "The Enterprise Admin Console organisations whose settings this computer accepts at sign-in."),
    (CapabilityKind::Setting, "attributionProject", "The claude.ai Project that your organisation's usage reports count your work under."),
    (CapabilityKind::Setting, "attributionProjectPolicy", "The Project your organisation's usage reports use when nothing else names one."),
    (CapabilityKind::Setting, "customHeadersHelper", "Your own command that makes extra headers for requests to a gateway, such as a short-lived token."),
    (
        CapabilityKind::Setting,
        "desktopMcpServersListScope",
        "Where the desktop app holds servers you add against the organisation's allowed and blocked lists.",
    ),
    (
        CapabilityKind::Setting,
        "disableDirectMcpSkills",
        "Turns skills that MCP servers bring on or off for the organisation. Connectors from claude.ai are not covered.",
    ),
    (
        CapabilityKind::Setting,
        "disableWindowsBashCommandSplit",
        "On Windows, hands a long command to Git Bash in one piece, so security tools see all of it. It may then be cut off.",
    ),
    (CapabilityKind::Setting, "enforceAnthropicSignIn", "Requires signing in with a claude.ai account or through the Enterprise Admin Console."),
    (CapabilityKind::Setting, "inferenceIdpOidc", "Has people sign in to your company's model gateway with their work account."),
    (
        CapabilityKind::Setting,
        "precomputeCompactionEnabled",
        "Prepares the summary of a long conversation ahead of time, so you wait less when it is shortened.",
    ),
    (
        CapabilityKind::Setting,
        "sandbox.allowNewRepositories",
        "Lets sandboxed commands on macOS start a new repository inside your project, in a folder of its own. Needs Claude Code 2.1.346 or later.",
    ),
    (
        CapabilityKind::Setting,
        "sandbox.credentials.preset",
        "\"standard\" hides the usual places for keys and passwords, such as ~/.ssh and ~/.aws, from sandboxed commands. \"none\" leaves them readable. Needs Claude Code 2.1.341 or later.",
    ),
    (
        CapabilityKind::Setting,
        "sandbox.allowNestedUserNamespaces",
        "Lets sandboxed commands on Linux and WSL create user namespaces, which can let code get out of the sandbox.",
    ),
    (
        CapabilityKind::Setting,
        "sandbox.credentials.awsPairs",
        "Names the variables that hold an AWS key, so that the sandbox's proxy can sign requests with the real one.",
    ),
    (CapabilityKind::Setting, "sandbox.credentials.sigv4", "What the sandbox's proxy does with AWS requests it cannot sign again: stop them or send them on."),
    (
        CapabilityKind::Setting,
        "sandbox.filesystem.ask",
        "Files and folders that sandboxed commands may use only after you say yes. Needs Claude Code 2.1.354 or later.",
    ),
    (
        CapabilityKind::Setting,
        "showNotificationPreviews",
        "Whether a desktop notification quotes the beginning of what Claude said or asked. Needs Claude Code 2.1.348 or later.",
    ),
];

/// The whole table, so that a test can hold it against what is discovered.
pub fn own_descriptions() -> impl Iterator<Item = (CapabilityKind, &'static str, &'static str)> {
    OWN_DESCRIPTIONS.iter().copied()
}

/// This project's own description of an entry, when it has one.
pub fn own_description(kind: CapabilityKind, name: &str) -> Option<&'static str> {
    OWN_DESCRIPTIONS.iter().find(|(entry_kind, entry_name, _)| *entry_kind == kind && *entry_name == name).map(|(_, _, text)| *text)
}

/// Settings shown in basic mode. Everything else appears under "advanced".
const ESSENTIAL_SETTINGS: &[&str] = &[
    "model",
    "effortLevel",
    "alwaysThinkingEnabled",
    "outputStyle",
    "language",
    "theme",
    "editorMode",
    "viewMode",
    "verbose",
    "autoCompactEnabled",
    "autoMemoryEnabled",
    "cleanupPeriodDays",
    "includeGitInstructions",
    "attribution",
    "attribution.commit",
    "attribution.pr",
    "permissions",
    "permissions.defaultMode",
    "permissions.allow",
    "permissions.ask",
    "permissions.deny",
    "permissions.additionalDirectories",
    "sandbox.enabled",
    "env",
    "hooks",
    "statusLine",
    "enabledPlugins",
    "enableAllProjectMcpServers",
    "autoUpdatesChannel",
    "preferredNotifChannel",
    "prefersReducedMotion",
    "showTurnDuration",
    "spinnerTipsEnabled",
    "respectGitignore",
    "defaultShell",
    "fastMode",
    "promptSuggestionEnabled",
];

pub fn is_essential_setting(key: &str) -> bool {
    ESSENTIAL_SETTINGS.contains(&key)
}

/// Settings whose text Claude Code runs as a command by itself, with the
/// user's permissions: a new or changed one is confirmed like a new hook
/// (hooks, and commands inside a list or an object, have their own rules in
/// `security.rs`). The `env.` ones are variables a settings
/// file sets. How the list is kept complete is told by the test
/// `every_setting_of_the_bundled_schema_that_speaks_of_a_command_is_sorted`.
pub const COMMAND_SETTINGS: &[&str] = &[
    "apiKeyHelper",
    "awsAuthRefresh",
    "awsCredentialExport",
    "gcpAuthRefresh",
    "otelHeadersHelper",
    "processWrapper",
    "statusLine.command",
    "subagentStatusLine.command",
    "fileSuggestion.command",
    "sandbox.ripgrep.command",
    "env.CLAUDE_CODE_PROCESS_WRAPPER",
    "env.CLAUDE_CODE_SHELL",
    "env.CLAUDE_CODE_SHELL_PREFIX",
    "env.CLAUDE_CODE_GIT_BASH_PATH",
    "env.CLAUDE_ENV_FILE",
];

/// Settings whose change can reduce protection and so deserves a warning.
pub fn is_security_sensitive_setting(key: &str, topic: &str) -> bool {
    let topic = topic.to_ascii_lowercase();
    COMMAND_SETTINGS.contains(&key)
        || key.starts_with("permissions")
        || key.starts_with("sandbox")
        || key.starts_with("autoMode")
        || topic.contains("permission")
        || topic.contains("sandbox")
        || matches!(
            key,
            "customHeadersHelper"
                | "processWrapper"
                | "allowMobileSimulatorToolsOutsideSandbox"
                | "allowNestedModelAccessUnderForceLogin"
                | "disableDirectMcpSkills"
                | "skipDangerousModePermissionPrompt"
                | "skipAutoPermissionPrompt"
                | "enableAllProjectMcpServers"
                | "enabledMcpjsonServers"
                | "disableAllHooks"
                | "allowedHttpHookUrls"
                | "httpHookAllowedEnvVars"
                | "skipWebFetchPreflight"
                | "disableSkillShellExecution"
        )
}

pub fn is_security_sensitive_flag(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("dangerously")
        || lower.contains("permission")
        || lower.contains("allowedtools")
        || lower.contains("allowed-tools")
        || lower == "--tools"
        || lower == "--add-dir"
        || lower == "--settings"
        || lower == "--mcp-config"
        || lower == "--plugin-dir"
        || lower == "--plugin-url"
}

/// What the other setting has to be.
#[derive(Clone, Copy)]
enum Needs {
    On,
    Off,
    Text(&'static str),
}

/// Settings that do nothing until another one has a certain value: the
/// setting (with everything inside it), the one it needs, and the value. Only what the settings reference
/// states plainly. A key that also acts without the other one is left out, and
/// so is one where that is not certain, such as the organisation's locks on
/// lists and the paths to the sandbox's helper programs.
const REQUIREMENTS: &[(&str, &str, Needs)] = &[
    ("sandbox.allowAppleEvents", "sandbox.enabled", Needs::On),
    ("sandbox.allowNestedUserNamespaces", "sandbox.enabled", Needs::On),
    ("sandbox.allowNewRepositories", "sandbox.enabled", Needs::On),
    ("sandbox.allowUnsandboxedCommands", "sandbox.enabled", Needs::On),
    ("sandbox.autoAllowBashIfSandboxed", "sandbox.enabled", Needs::On),
    ("sandbox.credentials.allowPlaintextInject", "sandbox.enabled", Needs::On),
    ("sandbox.credentials.awsPairs", "sandbox.enabled", Needs::On),
    ("sandbox.credentials.envVars", "sandbox.enabled", Needs::On),
    ("sandbox.credentials.files", "sandbox.enabled", Needs::On),
    ("sandbox.credentials.preset", "sandbox.enabled", Needs::On),
    ("sandbox.credentials.sigv4", "sandbox.enabled", Needs::On),
    ("sandbox.enableWeakerNestedSandbox", "sandbox.enabled", Needs::On),
    ("sandbox.enableWeakerNetworkIsolation", "sandbox.enabled", Needs::On),
    ("sandbox.excludedCommands", "sandbox.enabled", Needs::On),
    ("sandbox.failIfUnavailable", "sandbox.enabled", Needs::On),
    ("sandbox.filesystem.allowRead", "sandbox.enabled", Needs::On),
    ("sandbox.filesystem.allowWrite", "sandbox.enabled", Needs::On),
    ("sandbox.filesystem.ask", "sandbox.enabled", Needs::On),
    ("sandbox.filesystem.denyRead", "sandbox.enabled", Needs::On),
    ("sandbox.filesystem.denyWrite", "sandbox.enabled", Needs::On),
    ("sandbox.filesystem.disabled", "sandbox.enabled", Needs::On),
    ("sandbox.ignoreViolations", "sandbox.enabled", Needs::On),
    ("sandbox.network.allowAllUnixSockets", "sandbox.enabled", Needs::On),
    ("sandbox.network.allowLocalBinding", "sandbox.enabled", Needs::On),
    ("sandbox.network.allowMachLookup", "sandbox.enabled", Needs::On),
    ("sandbox.network.allowUnixSockets", "sandbox.enabled", Needs::On),
    ("sandbox.network.allowedDomains", "sandbox.enabled", Needs::On),
    ("sandbox.network.deniedDomains", "sandbox.enabled", Needs::On),
    ("sandbox.network.httpProxyPort", "sandbox.enabled", Needs::On),
    ("sandbox.network.socksProxyPort", "sandbox.enabled", Needs::On),
    ("sandbox.network.strictAllowlist", "sandbox.enabled", Needs::On),
    ("sandbox.network.tlsTerminate", "sandbox.enabled", Needs::On),
    ("sandbox.ripgrep", "sandbox.enabled", Needs::On),
    ("vimInsertModeRemaps", "editorMode", Needs::Text("vim")),
    ("fileSuggestion", "disableAllHooks", Needs::Off),
    ("hooks", "disableAllHooks", Needs::Off),
    ("statusLine", "disableAllHooks", Needs::Off),
];

fn requirement_from(needed: &str, needs: Needs) -> Requirement {
    let value = match needs {
        Needs::On => Json::Bool(true),
        Needs::Off => Json::Bool(false),
        Needs::Text(text) => Json::String(text.to_owned()),
    };
    // Turning hooks off in your own files does not stop the organisation's.
    Requirement { setting: needed.to_owned(), value, spares_managed: needed == "disableAllHooks" }
}

/// What a setting needs before it does anything, when it needs something.
/// What a group needs, its members need too: the Settings page lists the
/// members and not the group.
pub fn requirement(key: &str) -> Option<Requirement> {
    let is_in = |group: &str| key.strip_prefix(group).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
    REQUIREMENTS.iter().find(|(setting, _, _)| is_in(setting)).map(|(_, needed, needs)| requirement_from(needed, *needs))
}

/// The whole table, so that a test can hold it against what is discovered.
pub fn requirements() -> impl Iterator<Item = (&'static str, Requirement)> {
    REQUIREMENTS.iter().map(|(setting, needed, needs)| (*setting, requirement_from(needed, *needs)))
}

const ESSENTIAL_ENV_VARS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_MODEL",
    "CLAUDE_CONFIG_DIR",
    "CLAUDE_CODE_EFFORT_LEVEL",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "DISABLE_TELEMETRY",
    "DISABLE_AUTOUPDATER",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "MAX_THINKING_TOKENS",
    "MCP_TIMEOUT",
    "BASH_DEFAULT_TIMEOUT_MS",
];

pub fn is_essential_env_var(name: &str) -> bool {
    ESSENTIAL_ENV_VARS.contains(&name)
}

/// Groups environment variables into families for browsing.
pub fn env_var_family(name: &str) -> &'static str {
    if name.starts_with("OTEL_") || name.contains("TELEMETRY") {
        "Telemetry"
    } else if name.contains("BEDROCK")
        || name.starts_with("AWS_")
        || name.contains("VERTEX")
        || name.contains("FOUNDRY")
        || name.starts_with("CLOUD_ML")
        || name.contains("GOOGLE")
        || name.contains("MANTLE")
    {
        "Cloud providers"
    } else if name.starts_with("MCP_") || name.contains("_MCP_") || name.ends_with("_MCP") {
        "MCP"
    } else if name.contains("PROXY") || name.contains("CERT") || name.contains("TLS") || name.contains("SSL") {
        "Network"
    } else if name.starts_with("ANTHROPIC_") {
        "Anthropic API and models"
    } else if name.starts_with("DISABLE_") || name.starts_with("CLAUDE_CODE_DISABLE_") {
        "Switches that turn features off"
    } else if name.starts_with("CLAUDE_CODE_") || name.starts_with("CLAUDE_") {
        "Claude Code behaviour"
    } else if name.starts_with("BASH_") || name.contains("SHELL") {
        "Shell and tools"
    } else {
        "Other"
    }
}

/// Guesses a variable's shape from naming conventions. The boolean is true
/// only when the convention is strong; otherwise the caller should offer a
/// plain text editor.
pub fn env_var_type(name: &str) -> (ValueType, bool) {
    let numeric = ["_MS", "_TOKENS", "_TTL", "_DAYS", "_SECONDS", "_TIMEOUT", "_PORT", "_RETRIES", "_COUNT", "_LIMIT", "_SIZE", "_CHARS", "_LENGTH"];
    if numeric.iter().any(|suffix| name.ends_with(suffix)) || name.starts_with("MAX_") || name.contains("_MAX_") {
        return (ValueType::Number, true);
    }
    let boolean_prefix = ["DISABLE_", "CLAUDE_CODE_DISABLE_", "CLAUDE_CODE_USE_", "CLAUDE_CODE_ENABLE_", "CLAUDE_CODE_SKIP_", "ENABLE_", "USE_"];
    if boolean_prefix.iter().any(|prefix| name.starts_with(prefix)) {
        return (ValueType::Boolean, true);
    }
    (ValueType::String, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_convention() {
        assert_eq!(env_var_type("BASH_DEFAULT_TIMEOUT_MS"), (ValueType::Number, true));
        assert_eq!(env_var_type("MAX_THINKING_TOKENS"), (ValueType::Number, true));
        assert_eq!(env_var_type("CLAUDE_CODE_USE_BEDROCK"), (ValueType::Boolean, true));
        assert_eq!(env_var_type("ANTHROPIC_MODEL"), (ValueType::String, false));
        assert_eq!(env_var_family("OTEL_METRICS_EXPORTER"), "Telemetry");
        assert_eq!(env_var_family("HTTPS_PROXY"), "Network");
        assert_eq!(env_var_family("ANTHROPIC_MODEL"), "Anthropic API and models");
    }

    #[test]
    fn what_a_group_needs_its_members_need() {
        assert_eq!(requirement("sandbox.ripgrep.command"), requirement("sandbox.ripgrep"));
        assert!(requirement("sandbox.ripgrep.command").is_some());
        assert!(requirement("statusLine.padding").is_some());
        assert_eq!(requirement("sandbox.ripgrepOther"), None);
        assert_eq!(requirement("sandbox.enabled"), None);
        assert_eq!(requirement("sandbox"), None);
    }

    #[test]
    fn the_newer_sandbox_settings_need_the_sandbox_on() {
        for key in ["sandbox.allowNewRepositories", "sandbox.credentials.preset", "sandbox.filesystem.ask"] {
            assert_eq!(requirement(key).map(|needed| needed.setting).as_deref(), Some("sandbox.enabled"), "{key}");
        }
    }

    #[test]
    fn security_sensitivity() {
        assert!(is_security_sensitive_setting("permissions.allow", ""));
        assert!(is_security_sensitive_setting("sandbox.network.allowedDomains", ""));
        assert!(!is_security_sensitive_setting("model", "Model and responses"));
        for key in [
            "customHeadersHelper",
            "processWrapper",
            "allowMobileSimulatorToolsOutsideSandbox",
            "allowNestedModelAccessUnderForceLogin",
            "disableDirectMcpSkills",
        ] {
            assert!(is_security_sensitive_setting(key, ""), "{key}");
        }
        assert!(is_security_sensitive_flag("--dangerously-skip-permissions"));
        assert!(!is_security_sensitive_flag("--verbose"));
        assert!(is_essential_setting("model"));
        assert!(!is_essential_setting("policyHelper.timeoutMs"));
    }
}
