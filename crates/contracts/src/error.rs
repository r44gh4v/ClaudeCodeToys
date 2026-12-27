//! The one error shape that crosses the IPC boundary.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Stable, closed set of failure categories. The frontend switches on this,
/// never on message text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// The file, project, history entry or other item does not exist.
    NotFound,
    /// The request itself is wrong (bad path, bad value, unknown id).
    InvalidInput,
    /// The file changed on disk since it was read. Reload and retry.
    Conflict,
    /// A configuration file does not parse and will not be overwritten.
    MalformedFile,
    /// The operating system refused access.
    PermissionDenied,
    /// The environment (for example a WSL distribution) cannot be reached.
    EnvUnavailable,
    /// No Claude Code executable was found in the environment.
    CliNotFound,
    /// A child process exited with an error.
    ProcessFailed,
    Timeout,
    Cancelled,
    /// The operation is not supported here (platform, version, scope).
    Unsupported,
    /// Refused by the application's own safety rules.
    SecurityBlocked,
    /// The change reduces protection and needs explicit confirmation.
    ConfirmationRequired,
    Internal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{message}")]
pub struct ApiError {
    pub code: ErrorCode,
    /// Safe to show to the user. Never contains secrets.
    pub message: String,
    /// Extra technical detail for the "details" disclosure.
    #[ts(optional = nullable)]
    pub detail: Option<String>,
    /// True when trying again without changes may succeed.
    pub retryable: bool,
}

impl ApiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), detail: None, retryable: matches!(code, ErrorCode::Conflict | ErrorCode::Timeout | ErrorCode::EnvUnavailable) }
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Unsupported, message)
    }

    pub fn blocked(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::SecurityBlocked, message)
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
