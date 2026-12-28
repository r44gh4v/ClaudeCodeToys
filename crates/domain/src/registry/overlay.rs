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
];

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
            "skipDangerousModePermissionPrompt"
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
    ("sandbox.allowUnsandboxedCommands", "sandbox.enabled", Needs::On),
    ("sandbox.autoAllowBashIfSandboxed", "sandbox.enabled", Needs::On),
    ("sandbox.credentials.allowPlaintextInject", "sandbox.enabled", Needs::On),
    ("sandbox.credentials.awsPairs", "sandbox.enabled", Needs::On),
    ("sandbox.credentials.envVars", "sandbox.enabled", Needs::On),
    ("sandbox.credentials.files", "sandbox.enabled", Needs::On),
    ("sandbox.credentials.sigv4", "sandbox.enabled", Needs::On),
    ("sandbox.enableWeakerNestedSandbox", "sandbox.enabled", Needs::On),
    ("sandbox.enableWeakerNetworkIsolation", "sandbox.enabled", Needs::On),
    ("sandbox.excludedCommands", "sandbox.enabled", Needs::On),
    ("sandbox.failIfUnavailable", "sandbox.enabled", Needs::On),
    ("sandbox.filesystem.allowRead", "sandbox.enabled", Needs::On),
    ("sandbox.filesystem.allowWrite", "sandbox.enabled", Needs::On),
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
    fn security_sensitivity() {
        assert!(is_security_sensitive_setting("permissions.allow", ""));
        assert!(is_security_sensitive_setting("sandbox.network.allowedDomains", ""));
        assert!(!is_security_sensitive_setting("model", "Model and responses"));
        assert!(is_security_sensitive_flag("--dangerously-skip-permissions"));
        assert!(!is_security_sensitive_flag("--verbose"));
        assert!(is_essential_setting("model"));
        assert!(!is_essential_setting("policyHelper.timeoutMs"));
    }
}
