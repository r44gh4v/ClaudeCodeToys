//! Capability registry: what Claude Code exposes, and where we learned it.

mod check;
pub mod convert;
mod documented;
mod merge;
mod model;
pub mod overlay;
mod texts;

pub use check::{ValueProblem, check_value};
pub use documented::{DEPRECATED_NOTE, DocumentedCapabilities, strip_wording};
pub use merge::{ChangeKind, RegistryChange, RegistryDiff, diff_snapshots, merge_entries};
pub use model::*;
pub use texts::{SettingText, SettingTexts};
