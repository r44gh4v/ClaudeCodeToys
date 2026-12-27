//! The frontend/backend contract for ClaudeCodeToys.
//!
//! This crate is the single definition of what crosses the IPC boundary:
//! data shapes (`dto`), the error shape (`error`), the command catalogue
//! (`api`) and streaming messages (`stream`). The TypeScript bindings are
//! generated from it by the `export-bindings` binary, and CI fails when the
//! committed bindings differ from what the code generates.

pub mod api;
pub mod bindings;
pub mod dto;
mod dto_custom;
mod dto_features;
pub mod error;
pub mod stream;

pub use api::{ApiHandler, CONTRACT_VERSION, Request, dispatch};
pub use error::{ApiError, ApiResult, ErrorCode};
