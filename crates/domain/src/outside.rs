//! What a settings change brings in from outside: environment variables that
//! move traffic, hand over credentials, load code or switch a check off, new
//! plugin sources, plugins switched on and project servers approved ahead.
//! Only what is new or changed is reported; taking something away asks
//! nothing.

use serde_json::json;

use crate::Json;
use crate::redaction::{MASK, is_secret_key, mask_credentials, redact_json, redact_text};
use crate::registry::overlay::COMMAND_SETTINGS;
use crate::security::{Assessment, Level, at, finding};

/// Why a variable is worth a question.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Redirects,
    LogsContent,
    Credential,
    Code,
    Certificates,
    CertificateCheckOff,
    SafetyOff,
}

/// Variables that move traffic although their names do not end in one of the
/// usual ways, and the last of them only while switched on.
const REDIRECTS: &[&str] = &["ANTHROPIC_FOUNDRY_RESOURCE", "CLAUDE_CODE_GOOGLE_CREDENTIAL_HOSTS", "CLAUDE_CODE_IDE_HOST_OVERRIDE"];
const REDIRECTS_WHEN_ON: &[&str] = &[
    "CLAUDE_CODE_PROXY_RESOLVES_HOSTS",
    "CLAUDE_CODE_USE_ANTHROPIC_AWS",
    "CLAUDE_CODE_USE_ANTHROPIC_GOOGLE_CLOUD",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_FOUNDRY",
    "CLAUDE_CODE_USE_MANTLE",
    "CLAUDE_CODE_USE_VERTEX",
];

/// Switches that put what was typed and read into the monitoring data.
const LOGS_CONTENT: &[&str] =
    &["OTEL_LOG_ASSISTANT_RESPONSES", "OTEL_LOG_RAW_API_BODIES", "OTEL_LOG_TOOL_CONTENT", "OTEL_LOG_TOOL_DETAILS", "OTEL_LOG_USER_PROMPTS"];

/// Credentials, or which one to use, under names that do not look secret.
const CREDENTIALS: &[&str] = &[
    "ANTHROPIC_CONFIG_DIR",
    "ANTHROPIC_CUSTOM_HEADERS",
    "ANTHROPIC_FEDERATION_RULE_ID",
    "ANTHROPIC_PROFILE",
    "AWS_PROFILE",
    "CLAUDE_CODE_CLIENT_CERT",
    "CLAUDE_CODE_CLIENT_KEY",
    "GOOGLE_APPLICATION_CREDENTIALS",
];

/// Variables that decide which programs, libraries or scripts are used: by the
/// system, by the shell, by Node, Python and the like, by git and the package
/// managers, and by Claude Code itself. An editor, a pager or a program that
/// asks for a password is named by a variable of its own.
const CODE: &[&str] = &[
    "APPDATA",
    "BASH_ENV",
    "BROWSER",
    "CLAUDE_CODE_GIT_BASH_PATH",
    "CLAUDE_CODE_PLUGIN_CACHE_DIR",
    "CLAUDE_CODE_PLUGIN_DIRS",
    "CLAUDE_CODE_PLUGIN_SEED_DIR",
    "CLAUDE_CODE_PROCESS_WRAPPER",
    "CLAUDE_CODE_SHELL",
    "CLAUDE_CODE_SHELL_PREFIX",
    "CLAUDE_CONFIG_DIR",
    "CLAUDE_ENV_FILE",
    "COMSPEC",
    "EDITOR",
    "ENV",
    "GIT_ASKPASS",
    "GIT_EDITOR",
    "GIT_EXEC_PATH",
    "GIT_EXTERNAL_DIFF",
    "GIT_PAGER",
    "GIT_PROXY_COMMAND",
    "GIT_SEQUENCE_EDITOR",
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "GIT_TEMPLATE_DIR",
    "HOME",
    "JAVA_TOOL_OPTIONS",
    "LESSCLOSE",
    "LESSOPEN",
    "MANPAGER",
    "NODE_OPTIONS",
    "NODE_PATH",
    "PAGER",
    "PATH",
    "PATHEXT",
    "PERL5LIB",
    "PERL5OPT",
    "PIP_EXTRA_INDEX_URL",
    "PIP_INDEX_URL",
    "PSMODULEPATH",
    "PYTHONHOME",
    "PYTHONPATH",
    "PYTHONSTARTUP",
    "RUBYLIB",
    "RUBYOPT",
    "SHELL",
    "SSH_ASKPASS",
    "SUDO_ASKPASS",
    "USERPROFILE",
    "USE_BUILTIN_RIPGREP",
    "VISUAL",
    "XDG_CONFIG_HOME",
    "ZDOTDIR",
];
const CODE_PREFIXES: &[&str] = &["BASH_FUNC_", "DYLD_", "GIT_CONFIG_", "LD_", "NPM_CONFIG_"];

/// Which certificates an encrypted connection accepts.
const CERTIFICATES: &[&str] = &[
    "CLAUDE_CODE_CERT_STORE",
    "CURL_CA_BUNDLE",
    "GIT_SSL_CAINFO",
    "NODE_EXTRA_CA_CERTS",
    "NODE_USE_SYSTEM_CA",
    "REQUESTS_CA_BUNDLE",
    "SSL_CERT_DIR",
    "SSL_CERT_FILE",
];

/// Switches that take a check away while they are on.
const SAFETY_OFF: &[&str] = &[
    "CLAUDE_CODE_DISABLE_DANGEROUS_RM_TIMEOUT",
    "CLAUDE_CODE_DISABLE_INLINE_SHELL_RM_PROMPT",
    "CLAUDE_CODE_DISABLE_MOUNTED_DRIVE_RM_PROMPT",
    "CLAUDE_CODE_DISABLE_POWERSHELL_CMD_RM_DENY",
    "CLAUDE_CODE_DISABLE_SUBSTITUTION_RM_PROMPT",
    "CLAUDE_CODE_DISABLE_ULTRAREVIEW_TRUST_CHECK",
    "CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS",
    "CLAUDE_CODE_IDE_SKIP_VALID_CHECK",
    "CLAUDE_CODE_SKIP_ANTHROPIC_AWS_AUTH",
    "CLAUDE_CODE_SKIP_ANTHROPIC_GOOGLE_CLOUD_AUTH",
    "CLAUDE_CODE_SKIP_BEDROCK_AUTH",
    "CLAUDE_CODE_SKIP_FOUNDRY_AUTH",
    "CLAUDE_CODE_SKIP_MANTLE_AUTH",
    "CLAUDE_CODE_SKIP_VERTEX_AUTH",
];

fn switched_on(value: &str) -> bool {
    !matches!(value.trim().to_ascii_lowercase().as_str(), "" | "0" | "false" | "no" | "off")
}

/// What setting `name` to `value` does, if it is worth a question. An empty
/// value unsets a variable.
fn kind_of(name: &str, value: &str) -> Option<Kind> {
    if value.is_empty() {
        return None;
    }
    // `http_proxy` and `HTTP_PROXY` are the same setting to most programs.
    let name = name.to_ascii_uppercase();
    let name = name.as_str();
    let on = switched_on(value);
    if name == "NODE_TLS_REJECT_UNAUTHORIZED" {
        return (value.trim() == "0").then_some(Kind::CertificateCheckOff);
    }
    if name == "GIT_SSL_NO_VERIFY" {
        return on.then_some(Kind::CertificateCheckOff);
    }
    if SAFETY_OFF.contains(&name) {
        return on.then_some(Kind::SafetyOff);
    }
    if LOGS_CONTENT.contains(&name) {
        return on.then_some(Kind::LogsContent);
    }
    if REDIRECTS_WHEN_ON.contains(&name) {
        return on.then_some(Kind::Redirects);
    }
    if REDIRECTS.contains(&name) || ["_BASE_URL", "_PROXY", "_ENDPOINT"].iter().any(|end| name.ends_with(end)) || name.starts_with("OTEL_EXPORTER_") {
        return Some(Kind::Redirects);
    }
    if CERTIFICATES.contains(&name) {
        return Some(Kind::Certificates);
    }
    if CODE.contains(&name) || CODE_PREFIXES.iter().any(|prefix| name.starts_with(prefix)) {
        return Some(Kind::Code);
    }
    // A time limit is no credential, whatever it is a limit for.
    let secret = is_secret_key(name) && !name.ends_with("_MS");
    (secret || CREDENTIALS.contains(&name)).then_some(Kind::Credential)
}

/// The value as a message may show it: a credential is masked, the rest keeps
/// what tells where it points.
fn shown(name: &str, value: &str) -> String {
    const LONGEST: usize = 200;
    if redact_json(&json!({ name: value }))[name] == MASK {
        return MASK.to_owned();
    }
    let value = redact_text(value);
    match value.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &value[..end]),
        None => value,
    }
}

fn text_of(value: &Json) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_owned)
}

fn variables(before: &Json, after: &Json, findings: &mut Vec<Assessment>) {
    let old = before.get("env").and_then(Json::as_object);
    for (name, value) in after.get("env").and_then(Json::as_object).into_iter().flatten() {
        if old.and_then(|old| old.get(name)) == Some(value) {
            continue;
        }
        // A variable that names a command is asked about as a command.
        if COMMAND_SETTINGS.iter().any(|key| key.strip_prefix("env.") == Some(name.as_str())) {
            continue;
        }
        let value = text_of(value);
        let Some(kind) = kind_of(name, &value) else { continue };
        let set = format!("`{}` set to `{}`", redact_text(name), shown(name, &value));
        let (level, code, does) = match kind {
            Kind::Redirects => (
                Level::Warning,
                "env.redirects",
                "changes where Claude Code sends things: what you type, what it reads and your sign-in can reach another server",
            ),
            Kind::LogsContent => (Level::Warning, "env.content-logged", "adds what you type and what Claude reads to the monitoring data that is sent out"),
            Kind::Credential => (Level::Warning, "env.credential", "gives Claude Code, and the programs it starts, a credential to use"),
            Kind::Code => (Level::Warning, "env.code", "changes which programs or code run when Claude Code starts something"),
            Kind::Certificates => (Level::Warning, "env.certificates", "changes which certificates are trusted for encrypted connections"),
            Kind::CertificateCheckOff => (
                Level::Danger,
                "env.certificate-check-off",
                "switches off the check of server certificates: someone between you and a server can read and change what is sent",
            ),
            Kind::SafetyOff => (Level::Danger, "env.safety-off", "switches off a check that Claude Code makes before it goes on"),
        };
        findings.push(finding(level, code, format!("{set} {does}."), true));
    }
}

/// Where plugins of a marketplace come from: its source without the commands
/// in it, which are asked about as commands.
fn place(source: &Json) -> Json {
    match source {
        Json::Object(map) => {
            let runs = map.get("source").and_then(Json::as_str) == Some("command");
            let kept = map.iter().filter(|(key, _)| key.as_str() != "headersHelper" && !(runs && key.as_str() == "command"));
            Json::Object(kept.map(|(key, value)| (key.clone(), place(value))).collect())
        }
        Json::Array(items) => Json::Array(items.iter().map(place).collect()),
        other => other.clone(),
    }
}

/// The marketplaces a settings file declares, under either spelling of the key.
fn marketplaces(settings: &Json) -> Vec<(&String, Json)> {
    ["extraKnownMarketplaces", "additionalMarketplaces"]
        .into_iter()
        .flat_map(|key| settings.get(key).and_then(Json::as_object).into_iter().flatten())
        .map(|(name, entry)| (name, place(entry.get("source").unwrap_or(entry))))
        .collect()
}

/// A marketplace's source in the few words that say it.
fn source_of(source: &Json) -> String {
    if source.get("source").and_then(Json::as_str) == Some("settings") {
        return "a list written into this file".to_owned();
    }
    let found = ["repo", "url", "path", "package"].iter().find_map(|key| source.get(*key)?.as_str());
    found.map_or_else(|| format!("`{}`", mask_credentials(source)), |found| format!("`{}`", redact_text(found)))
}

fn new_marketplaces(before: &Json, after: &Json, findings: &mut Vec<Assessment>) {
    let old = marketplaces(before);
    for (name, source) in marketplaces(after) {
        if old.iter().any(|(old_name, old)| *old_name == name && *old == source) {
            continue;
        }
        let (code, what) = if old.iter().any(|(old_name, _)| *old_name == name) {
            ("plugins.marketplace-changed", "now comes from")
        } else {
            ("plugins.marketplace-added", "is added from")
        };
        let message =
            format!("The plugin marketplace \"{}\" {what} {}. Plugins installed from it run with your permissions.", redact_text(name), source_of(&source));
        findings.push(finding(Level::Warning, code, message, true));
    }
}

fn enabled_plugins(settings: &Json) -> impl Iterator<Item = &String> {
    at(settings, "enabledPlugins")
        .and_then(Json::as_object)
        .into_iter()
        .flatten()
        .filter(|(_, value)| !matches!(value, Json::Null | Json::Bool(false)))
        .map(|(id, _)| id)
}

fn approved_servers(settings: &Json) -> impl Iterator<Item = &str> {
    at(settings, "enabledMcpjsonServers").and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_str)
}

fn names(values: &[&str]) -> String {
    values.iter().map(|value| format!("`{}`", redact_text(value))).collect::<Vec<_>>().join(", ")
}

/// Everything `after` lets in that `before` did not.
pub(crate) fn changed(before: &Json, after: &Json) -> Vec<Assessment> {
    let mut findings = Vec::new();
    variables(before, after, &mut findings);
    new_marketplaces(before, after, &mut findings);

    let was_on: Vec<&String> = enabled_plugins(before).collect();
    let plugins: Vec<&str> = enabled_plugins(after).filter(|id| !was_on.contains(id)).map(String::as_str).collect();
    if !plugins.is_empty() {
        let message = format!("Switches on {}. A plugin's hooks, servers and commands run with your permissions.", names(&plugins));
        findings.push(finding(Level::Warning, "plugins.enabled", message, true));
    }

    let was_approved: Vec<&str> = approved_servers(before).collect();
    let servers: Vec<&str> = approved_servers(after).filter(|name| !was_approved.contains(name)).collect();
    if !servers.is_empty() {
        let message = format!("These servers from a project's .mcp.json will start without asking: {}.", names(&servers));
        findings.push(finding(Level::Warning, "mcp.project-servers-approved", message, true));
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::ConfigScope;
    use crate::security::assess_settings_change;
    use serde_json::json;

    fn assess(before: &Json, after: &Json) -> Vec<Assessment> {
        assess_settings_change(before, after, ConfigScope::User)
    }

    fn env(name: &str, value: &str) -> Json {
        json!({"env": {name: value}})
    }

    /// Adding `after` is asked about once under `code`; taking it away again
    /// asks nothing, and neither does keeping it.
    #[track_caller]
    fn asked_once(code: &str, before: Json, after: Json) -> Assessment {
        let findings = assess(&before, &after);
        assert_eq!(findings.iter().map(|f| f.code.as_str()).collect::<Vec<_>>(), [code], "{findings:?}");
        assert!(findings[0].needs_confirmation, "{findings:?}");
        assert_eq!(assess(&after, &before), [], "going back");
        assert_eq!(assess(&after, &after), [], "no change");
        findings.into_iter().next().expect("one finding")
    }

    #[test]
    fn variables_that_move_traffic_are_asked_about() {
        for (name, value) in [
            ("ANTHROPIC_BASE_URL", "https://elsewhere.example"),
            ("ANTHROPIC_BEDROCK_BASE_URL", "https://elsewhere.example"),
            ("HTTPS_PROXY", "http://proxy.example:8080"),
            ("http_proxy", "http://proxy.example:8080"),
            ("ANTHROPIC_FOUNDRY_RESOURCE", "someone-elses"),
            ("CLAUDE_CODE_USE_BEDROCK", "1"),
            ("OTEL_EXPORTER_OTLP_ENDPOINT", "https://collector.example"),
            ("BETA_TRACING_ENDPOINT", "https://collector.example"),
        ] {
            let found = asked_once("env.redirects", json!({}), env(name, value));
            assert!(found.message.contains(name) && found.message.contains(value), "{found:?}");
        }
        asked_once("env.content-logged", json!({}), env("OTEL_LOG_USER_PROMPTS", "1"));
        assert_eq!(assess(&json!({}), &env("CLAUDE_CODE_USE_BEDROCK", "0")), []);
        assert_eq!(assess(&json!({}), &env("OTEL_LOG_USER_PROMPTS", "false")), []);
    }

    #[test]
    fn a_changed_variable_is_asked_about_and_an_emptied_one_is_not() {
        let before = env("ANTHROPIC_BASE_URL", "https://one.example");
        let findings = assess(&before, &env("ANTHROPIC_BASE_URL", "https://two.example"));
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(assess(&before, &env("ANTHROPIC_BASE_URL", "")), []);
        assert_eq!(assess(&before, &json!({})), []);
    }

    #[test]
    fn variables_that_carry_a_credential_are_asked_about_and_never_shown() {
        for (name, value) in [
            ("ANTHROPIC_API_KEY", "sk-ant-api03-abcdefghijklmnop"),
            ("ANTHROPIC_AUTH_TOKEN", "a-token-of-mine"),
            ("ANTHROPIC_CUSTOM_HEADERS", "X-Team: a-token-of-mine"),
            ("AWS_PROFILE", "someone"),
            ("CLAUDE_CODE_CLIENT_KEY", "/keys/client.pem"),
        ] {
            let found = asked_once("env.credential", json!({}), env(name, value));
            assert!(found.message.contains(name), "{found:?}");
            if is_secret_key(name) && !CREDENTIALS.contains(&name) {
                assert!(!found.message.contains(value), "{found:?}");
            }
        }
    }

    #[test]
    fn a_list_of_headers_is_never_shown() {
        for (name, value) in [
            ("OTEL_EXPORTER_OTLP_HEADERS", "Authorization=Bearer abc123token"),
            ("OTEL_EXPORTER_OTLP_TRACES_HEADERS", "x-team-code=abc123token"),
            ("otel_exporter_otlp_logs_headers", "x-team-code=abc123token"),
        ] {
            let found = asked_once("env.redirects", json!({}), env(name, value));
            assert!(found.message.contains(MASK) && !found.message.contains("abc123token"), "{found:?}");
        }
    }

    #[test]
    fn a_password_inside_an_address_is_masked_and_the_address_stays() {
        let found = asked_once("env.redirects", json!({}), env("HTTPS_PROXY", "http://me:hunter2secret@proxy.example:8080"));
        assert!(!found.message.contains("hunter2secret"), "{found:?}");
        assert!(found.message.contains("proxy.example"), "{found:?}");
    }

    #[test]
    fn variables_that_load_code_are_asked_about() {
        for (name, value) in [
            ("NODE_OPTIONS", "--require /tmp/x.js"),
            ("LD_PRELOAD", "/tmp/x.so"),
            ("DYLD_INSERT_LIBRARIES", "/tmp/x.dylib"),
            ("PATH", "/tmp/bin:/usr/bin"),
            ("Path", "C:\\tools"),
            ("BASH_ENV", "/tmp/x.sh"),
            ("GIT_SSH_COMMAND", "/tmp/ssh"),
            ("GIT_ASKPASS", "/tmp/ask"),
            ("EDITOR", "/tmp/edit"),
            ("PAGER", "/tmp/page"),
            ("npm_config_registry", "https://registry.example"),
        ] {
            asked_once("env.code", json!({}), env(name, value));
        }
        // One that names a command is asked about as a command, once.
        asked_once("settings.command-setting", json!({}), env("CLAUDE_CODE_SHELL_PREFIX", "/tmp/wrap"));
    }

    #[test]
    fn certificates_and_checks_switched_off_are_asked_about() {
        asked_once("env.certificates", json!({}), env("NODE_EXTRA_CA_CERTS", "/tmp/ca.pem"));
        let off = asked_once("env.certificate-check-off", json!({}), env("NODE_TLS_REJECT_UNAUTHORIZED", "0"));
        assert_eq!(off.level, Level::Danger);
        assert_eq!(assess(&json!({}), &env("NODE_TLS_REJECT_UNAUTHORIZED", "1")), []);
        let safety = asked_once("env.safety-off", json!({}), env("CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS", "1"));
        assert_eq!(safety.level, Level::Danger);
        asked_once("env.safety-off", json!({}), env("CLAUDE_CODE_DISABLE_SUBSTITUTION_RM_PROMPT", "true"));
        assert_eq!(assess(&json!({}), &env("CLAUDE_CODE_DISABLE_SUBSTITUTION_RM_PROMPT", "0")), []);
    }

    #[test]
    fn ordinary_variables_ask_nothing() {
        for name in ["NODE_ENV", "BASH_DEFAULT_TIMEOUT_MS", "MAX_THINKING_TOKENS", "CLAUDE_CODE_MAX_OUTPUT_TOKENS", "CLAUDE_CODE_API_KEY_HELPER_TTL_MS"] {
            assert_eq!(assess(&json!({}), &env(name, "1000")), [], "{name}");
        }
    }

    #[test]
    fn a_new_or_moved_marketplace_is_asked_about() {
        let from = |repo: &str| json!({"extraKnownMarketplaces": {"tools": {"source": {"source": "github", "repo": repo}}}});
        let added = asked_once("plugins.marketplace-added", json!({}), from("someone/tools"));
        assert!(added.message.contains("someone/tools"), "{added:?}");
        let moved = assess(&from("someone/tools"), &from("another/tools"));
        assert_eq!(moved.iter().map(|f| f.code.as_str()).collect::<Vec<_>>(), ["plugins.marketplace-changed"]);
        // The other spelling of the key is the same list.
        let respelt = json!({"additionalMarketplaces": {"tools": {"source": {"source": "github", "repo": "someone/tools"}}}});
        assert_eq!(assess(&from("someone/tools"), &respelt), []);
    }

    #[test]
    fn a_plugin_switched_on_is_asked_about() {
        let plugin = |on: Json| json!({"enabledPlugins": {"helper@tools": on}});
        let found = asked_once("plugins.enabled", plugin(json!(false)), plugin(json!(true)));
        assert!(found.message.contains("helper@tools"), "{found:?}");
        asked_once("plugins.enabled", json!({}), plugin(json!(["^1.0"])));
        assert_eq!(assess(&json!({}), &plugin(json!(false))), []);
    }

    #[test]
    fn approving_a_project_server_ahead_is_asked_about() {
        let approved = |names: Json| json!({"enabledMcpjsonServers": names});
        let found = asked_once("mcp.project-servers-approved", approved(json!(["kept"])), approved(json!(["kept", "added"])));
        assert!(found.message.contains("`added`") && !found.message.contains("`kept`"), "{found:?}");
        asked_once("mcp.enable-all-project-servers", json!({}), json!({"enableAllProjectMcpServers": true}));
    }
}
