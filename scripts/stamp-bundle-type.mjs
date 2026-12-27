#!/usr/bin/env node
// Marks the ARM64 program as installed by the NSIS installer, before that installer is built:
//
//   node scripts/stamp-bundle-type.mjs target/aarch64-pc-windows-msvc/release/ClaudeCodeToys.exe
//
// The installer hooks (apps/desktop/src-tauri/windows/installer-hooks.nsh) pack that program;
// Tauri marks only the one it packs itself.

import { readFileSync, writeFileSync } from "node:fs";

import { peArchitecture, stampNsisBundleType } from "./lib/release.mjs";

const path = process.argv[2];
if (!path) {
  console.error("stamp-bundle-type: name the program to mark.");
  process.exit(1);
}
const bytes = readFileSync(path);
if (peArchitecture(bytes) !== "arm64") {
  console.error(`stamp-bundle-type: ${path} is not an ARM64 program.`);
  process.exit(1);
}
writeFileSync(path, stampNsisBundleType(bytes));
console.log(`marked    ${path}`);
