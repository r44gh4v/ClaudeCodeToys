//! Environments: the places a Claude Code installation can live.
//!
//! An environment is either the host operating system or one WSL
//! distribution. Paths, processes and configuration never cross between
//! environments implicitly.

use serde::{Deserialize, Serialize};
use std::fmt;

use crate::pathutil::PathStyle;

const HOST: &str = "host";
const WSL_PREFIX: &str = "wsl:";

/// Stable identifier of an environment: `host` or `wsl:<distro>`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(transparent)]
pub struct EnvironmentId(String);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("invalid environment id: {0:?}")]
pub struct InvalidEnvironmentId(pub String);

impl EnvironmentId {
    pub fn host() -> Self {
        Self(HOST.to_owned())
    }

    pub fn wsl(distro: &str) -> Self {
        Self(format!("{WSL_PREFIX}{distro}"))
    }

    pub fn parse(raw: &str) -> Result<Self, InvalidEnvironmentId> {
        if raw == HOST {
            return Ok(Self::host());
        }
        match raw.strip_prefix(WSL_PREFIX) {
            Some(distro) if is_valid_distro_name(distro) => Ok(Self::wsl(distro)),
            _ => Err(InvalidEnvironmentId(raw.to_owned())),
        }
    }

    pub fn is_host(&self) -> bool {
        self.0 == HOST
    }

    /// The WSL distribution name, when this is a WSL environment.
    pub fn wsl_distro(&self) -> Option<&str> {
        self.0.strip_prefix(WSL_PREFIX)
    }

    pub fn kind(&self) -> EnvKind {
        if self.is_host() { EnvKind::Host } else { EnvKind::Wsl }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EnvironmentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Distro names are passed to `wsl.exe -d`, so they are restricted to the
/// characters WSL itself permits for registration.
fn is_valid_distro_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && !name.starts_with('-') && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum EnvKind {
    Host,
    Wsl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum OsFamily {
    Windows,
    Macos,
    Linux,
}

impl OsFamily {
    pub fn path_style(self) -> PathStyle {
        match self {
            OsFamily::Windows => PathStyle::Windows,
            OsFamily::Macos | OsFamily::Linux => PathStyle::Posix,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            OsFamily::Windows => "Windows",
            OsFamily::Macos => "macOS",
            OsFamily::Linux => "Linux",
        }
    }
}

/// WSL-specific facts about a distribution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct WslDistro {
    pub name: String,
    /// WSL generation: 1 or 2.
    pub version: u8,
    pub is_default: bool,
    pub state: WslState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum WslState {
    Running,
    Stopped,
    Installing,
    Unknown,
}

/// Everything the application knows about one environment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentInfo {
    pub id: EnvironmentId,
    pub kind: EnvKind,
    /// Human-friendly name, for example "Windows" or "Ubuntu (WSL)".
    pub label: String,
    pub os: OsFamily,
    pub path_style: PathStyle,
    /// Home directory as seen inside the environment. Empty when unavailable.
    pub home: String,
    /// Claude Code configuration directory (`CLAUDE_CONFIG_DIR` or `~/.claude`).
    pub config_dir: String,
    /// Whether `CLAUDE_CONFIG_DIR` overrides the default location.
    pub config_dir_overridden: bool,
    pub available: bool,
    /// Plain-language reason shown when `available` is false.
    pub unavailable_reason: Option<String>,
    pub wsl: Option<WslDistro>,
}

/// Distributions that exist only to support other tools and never host a
/// user's Claude Code installation.
pub fn is_utility_distro(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("docker-desktop") || lower.starts_with("rancher-desktop") || lower == "podman-machine-default"
}

/// Parses the table printed by `wsl.exe --list --verbose`.
///
/// The text must already be decoded to UTF-8. The header row is localised, so
/// rows are recognised by shape (optional `*`, name, state, version) rather
/// than by header text.
pub fn parse_wsl_list_verbose(output: &str) -> Vec<WslDistro> {
    let mut distros = Vec::new();
    for line in output.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            continue;
        }
        let (is_default, rest) = match line.trim_start().strip_prefix('*') {
            Some(rest) => (true, rest),
            None => (false, line),
        };
        let cols: Vec<&str> = rest.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        // The version is the last column and the state the one before it.
        // Distro names cannot contain spaces, but stay defensive.
        let Ok(version) = cols[cols.len() - 1].parse::<u8>() else {
            continue; // header row or unexpected text
        };
        let state = match cols[cols.len() - 2].to_ascii_lowercase().as_str() {
            "running" => WslState::Running,
            "stopped" => WslState::Stopped,
            "installing" => WslState::Installing,
            _ => WslState::Unknown,
        };
        let name = cols[..cols.len() - 2].join(" ");
        distros.push(WslDistro { name, version, is_default, state });
    }
    distros
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip() {
        assert_eq!(EnvironmentId::parse("host"), Ok(EnvironmentId::host()));
        let ubuntu = EnvironmentId::parse("wsl:Ubuntu-24.04").expect("valid");
        assert_eq!(ubuntu.wsl_distro(), Some("Ubuntu-24.04"));
        assert_eq!(ubuntu.kind(), EnvKind::Wsl);
        assert_eq!(ubuntu.to_string(), "wsl:Ubuntu-24.04");
    }

    #[test]
    fn rejects_hostile_ids() {
        for bad in ["", "wsl:", "wsl:--exec", "wsl:a b", "wsl:a;rm", "other", "wsl:a/b"] {
            assert!(EnvironmentId::parse(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn parses_wsl_list() {
        let out = "  NAME              STATE           VERSION\n* Ubuntu            Stopped         2\n  docker-desktop    Running         2\n  Legacy            Stopped         1\n";
        let distros = parse_wsl_list_verbose(out);
        assert_eq!(distros.len(), 3);
        assert_eq!(distros[0].name, "Ubuntu");
        assert!(distros[0].is_default);
        assert_eq!(distros[0].state, WslState::Stopped);
        assert_eq!(distros[1].state, WslState::Running);
        assert_eq!(distros[2].version, 1);
        assert!(is_utility_distro(&distros[1].name));
        assert!(!is_utility_distro(&distros[0].name));
    }

    #[test]
    fn parses_localised_header_and_empty_output() {
        // German header; rows are still recognised by shape.
        let out = "  NAME      STATUS          VERSION\n* Debian    Beendet         2\n";
        let distros = parse_wsl_list_verbose(out);
        assert_eq!(distros.len(), 1);
        assert_eq!(distros[0].state, WslState::Unknown);
        assert!(parse_wsl_list_verbose("").is_empty());
        assert!(parse_wsl_list_verbose("Windows Subsystem for Linux has no installed distributions.\n").is_empty());
    }
}
