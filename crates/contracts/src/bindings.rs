//! Generates the TypeScript side of the contract.
//!
//! The output is one file holding every type used by a command plus a
//! `Commands` map from command name to its argument and result types. The
//! frontend's typed client is built on that map, so a contract change that
//! is not reflected in the frontend fails type checking.

use std::any::TypeId;
use std::collections::{BTreeMap, HashSet};

use ts_rs::{Config, TS, TypeVisitor};

use cct_domain::registry::REMOVED_NOTE;

use crate::api::{CONTRACT_VERSION, command_specs, visit_api_types};
use crate::stream::{StreamEvent, StreamRequest};

struct Collector<'a> {
    cfg: &'a Config,
    seen: HashSet<TypeId>,
    declarations: BTreeMap<String, String>,
}

impl TypeVisitor for Collector<'_> {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        if !self.seen.insert(TypeId::of::<T>()) {
            return;
        }
        // Only named types have a declaration; containers and primitives
        // are reached through their generics and need none.
        if T::output_path().is_some() {
            let name = T::ident(self.cfg);
            let mut declaration = String::new();
            if let Some(docs) = T::docs() {
                declaration.push_str(docs.trim_end());
                declaration.push('\n');
            }
            declaration.push_str("export ");
            declaration.push_str(&T::decl(self.cfg));
            self.declarations.insert(name, declaration);
        }
        T::visit_dependencies(self);
        T::visit_generics(self);
    }
}

/// Produces the content of the generated TypeScript contract file.
pub fn generate() -> String {
    let cfg = Config::new().with_large_int("number");
    let mut collector = Collector { cfg: &cfg, seen: HashSet::new(), declarations: BTreeMap::new() };
    visit_api_types(&mut collector);
    collector.visit::<StreamRequest>();
    collector.visit::<StreamEvent>();
    collector.visit::<crate::error::ApiError>();

    let mut out = String::new();
    out.push_str("// Generated from crates/contracts by `pnpm contracts`. Do not edit by hand.\n");
    out.push_str("/* eslint-disable */\n\n");
    out.push_str(&format!("export const CONTRACT_VERSION = \"{CONTRACT_VERSION}\";\n\n"));
    out.push_str("/** The `deprecated` text of an entry the reference says was removed. */\n");
    out.push_str(&format!("export const REMOVED_NOTE = {};\n\n", serde_json::Value::from(REMOVED_NOTE)));
    for declaration in collector.declarations.values() {
        out.push_str(declaration);
        out.push_str("\n\n");
    }

    out.push_str("/** Every command: its argument type and its result type. */\n");
    out.push_str("export interface Commands {\n");
    let specs = command_specs(&cfg);
    for spec in &specs {
        for line in spec.doc.lines() {
            out.push_str(&format!("  /**{} */\n", line.trim_end()));
        }
        out.push_str(&format!("  {}: {{ args: {}; result: {} }};\n", spec.name, spec.args, spec.result));
    }
    out.push_str("}\n\n");

    out.push_str("export const COMMAND_NAMES = [\n");
    for spec in &specs {
        out.push_str(&format!("  \"{}\",\n", spec.name));
    }
    out.push_str("] as const satisfies readonly (keyof Commands)[];\n");
    out
}

/// Where the generated file lives, relative to the repository root.
pub const OUTPUT_PATH: &str = "apps/desktop/src/lib/ipc/generated/contract.ts";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_types_and_command_map() {
        let output = generate();
        assert!(output.contains("export type AppInfo ="));
        assert!(output.contains("export type CapabilityEntry ="));
        assert!(output.contains("export type StreamEvent ="));
        assert!(output.contains("app_info: { args: null; result: AppInfo };"));
        assert!(output.contains("environments_list: { args: RefreshArgs; result: Array<EnvironmentInfo> };"));
        assert!(!output.contains("bigint"), "large integers must map to number");
    }

    /// The committed bindings must match what the code generates. Run
    /// `pnpm contracts` after changing the contract.
    #[test]
    fn committed_bindings_are_up_to_date() {
        let path = format!("{}/../../{OUTPUT_PATH}", env!("CARGO_MANIFEST_DIR"));
        let committed = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert!(committed == generate(), "{OUTPUT_PATH} is out of date. Run `pnpm contracts` and commit the result.");
    }
}
