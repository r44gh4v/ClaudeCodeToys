//! Streaming messages for long-running operations.
//!
//! Streams are carried over an ordered channel, not the event bus, so
//! output arrives complete and in order.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::dto::{EnvironmentId, McpCopyArgs, McpEditArgs};
use crate::error::ApiError;

/// A long-running operation the frontend can start and watch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "cmd", content = "args", rename_all = "snake_case")]
pub enum StreamRequest {
    /// Runs a `claude` subcommand that manages plugins, marketplaces or MCP
    /// servers and streams its output. The command is checked against an
    /// allow-list of management subcommands before it runs.
    ClaudeManage(ClaudeManageArgs),
    /// Changes an MCP server that Claude Code keeps in its own records, by
    /// asking Claude Code to remove it and add the changed one. The stored
    /// credentials stay in the backend throughout. It cannot be cancelled:
    /// stopping between the two would lose the server.
    McpEdit(McpEditArgs),
    /// Copies or moves a server into Claude Code's own records.
    McpCopy(McpCopyArgs),
    /// Runs `claude update`, only when the user asks. It may use the network.
    ClaudeUpdate(ClaudeUpdateArgs),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeUpdateArgs {
    pub environment: EnvironmentId,
    /// The caller's name for this run, to cancel it with `run_cancel`.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub run_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeManageArgs {
    pub environment: EnvironmentId,
    /// Arguments after `claude`, e.g. `["plugin", "install", "x@y"]`.
    pub args: Vec<String>,
    /// Working directory inside the environment, for project-scoped actions.
    #[ts(optional = nullable)]
    pub cwd: Option<String>,
    /// The caller's name for this run, to cancel it with `run_cancel`.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub run_id: Option<String>,
}

/// One message on a stream. `Exit` or `Failed` is always the last message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum StreamEvent {
    /// The command about to run, with secrets masked.
    Started {
        command_line: String,
    },
    Stdout {
        line: String,
    },
    Stderr {
        line: String,
    },
    Exit {
        code: Option<i32>,
        success: bool,
    },
    Failed {
        error: ApiError,
    },
}
