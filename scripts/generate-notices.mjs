#!/usr/bin/env node
// Writes THIRD_PARTY_NOTICES: the license texts and copyright notices of everything that ships
// inside the app. The file is generated, not committed; packages for distribution include it.
//
//   node scripts/generate-notices.mjs [--target <rust triple>]... [--out <file>]
//
// Without --target it covers the target that `tauri build` is building (TAURI_ENV_TARGET_TRIPLE,
// set when the release build runs this script) or else this machine's. Several --target options
// cover every one of them in one file, as the release page needs.
//
// What is covered and why: docs/legal/third-party-audit.md

import { execFileSync, execSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const option = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const options = (name) => args.flatMap((arg, at) => (arg === name && at + 1 < args.length ? [args[at + 1]] : []));
const outFile = resolve(option("--out") ?? join(root, "THIRD_PARTY_NOTICES"));

const sh = (command, commandArgs, cwd = root) => {
  const options = { cwd, encoding: "utf8", maxBuffer: 512 * 1024 * 1024, stdio: ["ignore", "pipe", "inherit"] };
  // On Windows pnpm is a .cmd script, which only a shell can start. The arguments used here are
  // fixed words, so they are written into the command line rather than passed one by one.
  if (process.platform === "win32" && command === "pnpm") {
    if (!commandArgs.every((arg) => /^[\w@./-]+$/.test(arg))) throw new Error(`refusing to pass ${commandArgs.join(" ")} through a shell`);
    return execSync([command, ...commandArgs].join(" "), options);
  }
  return execFileSync(command, commandArgs, options);
};

const LICENSE_FILE = /^(licen[sc]e|copying|notice|unlicense|copyright|authors)([-._].*)?$/i;

/** License, notice and copyright files at the top of a package folder, name and text. */
function licenseFiles(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((name) => LICENSE_FILE.test(name) && statSync(join(dir, name)).isFile())
    .sort()
    .map((name) => ({ name, text: readFileSync(join(dir, name), "utf8").replace(/\r\n/g, "\n").trim() }))
    .filter((file) => file.text.length > 0);
}

// --- Rust: everything linked into the desktop app for each target -----------

const targets = options("--target");
if (targets.length === 0) {
  const target = process.env.TAURI_ENV_TARGET_TRIPLE || /host: (\S+)/.exec(sh("rustc", ["-vV"]))?.[1];
  if (!target) throw new Error("could not determine the Rust target; pass --target");
  targets.push(target);
}
// Tauri's name for a macOS build of both chips is not a target cargo knows, and the Windows
// installer of a release carries the ARM64 program beside the x64 one.
const expanded = new Set(
  targets.flatMap((target) => (target === "universal-apple-darwin" ? ["x86_64-apple-darwin", "aarch64-apple-darwin"] : [target])),
);
if (process.env.CCT_REQUIRE_ARM64 && expanded.has("x86_64-pc-windows-msvc")) expanded.add("aarch64-pc-windows-msvc");
targets.splice(0, targets.length, ...expanded);
const packagesById = new Map();
const shipped = new Set();
for (const target of targets) {
  const metadata = JSON.parse(sh("cargo", ["metadata", "--format-version", "1", "--locked", "--filter-platform", target]));
  for (const pkg of metadata.packages) packagesById.set(pkg.id, pkg);
  const nodesById = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const workspace = new Set(metadata.workspace_members);
  const app = metadata.packages.find((pkg) => pkg.name === "cct-desktop");
  if (!app) throw new Error("cct-desktop is not in the workspace");

  // Follow normal dependencies only: build scripts and test helpers are not shipped.
  const seen = new Set();
  const queue = [app.id];
  while (queue.length > 0) {
    const id = queue.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    if (!workspace.has(id)) shipped.add(id);
    for (const dep of nodesById.get(id)?.deps ?? []) {
      if (dep.dep_kinds.some((kind) => kind.kind === null)) queue.push(dep.pkg);
    }
  }
}

const components = [];
for (const id of shipped) {
  const pkg = packagesById.get(id);
  components.push({
    kind: "Rust crate",
    name: pkg.name,
    version: pkg.version,
    license: pkg.license ?? `see ${pkg.license_file ?? "the package"}`,
    homepage: pkg.repository ?? pkg.homepage ?? `https://crates.io/crates/${pkg.name}`,
    files: licenseFiles(dirname(pkg.manifest_path)),
  });
}

// --- npm: what the interface bundle is built from ----------------------------

const npm = JSON.parse(sh("pnpm", ["--filter", "@cct/desktop", "licenses", "list", "--prod", "--json"]));
for (const [license, entries] of Object.entries(npm)) {
  for (const entry of entries) {
    for (const [index, path] of (entry.paths ?? []).entries()) {
      components.push({
        kind: "npm package",
        name: entry.name,
        version: entry.versions?.[index] ?? entry.versions?.[0] ?? "",
        license,
        homepage: entry.homepage ?? `https://www.npmjs.com/package/${entry.name}`,
        files: licenseFiles(path),
      });
    }
  }
}

// --- Material copied into the repository, which no package manager knows about ---

const extraDir = join(root, "packaging", "notices");
const extra = JSON.parse(readFileSync(join(extraDir, "vendored.json"), "utf8"));
for (const item of extra) {
  // An entry may name the platforms it ships on ("windows", "macos", "linux"); without one it ships everywhere.
  if (item.platforms && !targets.some((target) => item.platforms.some((platform) => target.includes(platform === "macos" ? "apple" : platform)))) continue;
  components.push({
    kind: "Included material",
    name: item.name,
    version: item.version ?? "",
    license: item.license,
    homepage: item.homepage,
    note: item.note,
    files: item.files.map((name) => ({ name, text: readFileSync(join(extraDir, name), "utf8").replace(/\r\n/g, "\n").trim() })),
  });
}

components.sort((a, b) => a.kind.localeCompare(b.kind) || a.name.localeCompare(b.name) || a.version.localeCompare(b.version));

// --- Write -------------------------------------------------------------------

// Identical texts (the Apache license, mostly) are printed once and referred to.
const texts = new Map();
const idOf = (text) => {
  const hash = createHash("sha256").update(text).digest("hex").slice(0, 12);
  if (!texts.has(hash)) texts.set(hash, { text, number: texts.size + 1 });
  return texts.get(hash).number;
};

const lines = [
  "THIRD-PARTY NOTICES",
  "",
  "ClaudeCodeToys includes the software and other material listed below. Each entry names its",
  "license; the license and notice texts follow the list, numbered. This file is generated by",
  `scripts/generate-notices.mjs for ${targets.length === 1 ? `the target ${targets[0]}` : `the targets ${targets.join(", ")}`}.`,
  "",
  "=".repeat(78),
  "",
];
const withoutText = [];
for (const component of components) {
  lines.push(`${component.name} ${component.version}`.trim());
  lines.push(`  ${component.kind}. License: ${component.license}`);
  lines.push(`  ${component.homepage}`);
  if (component.note) lines.push(`  ${component.note}`);
  if (component.files.length === 0) {
    withoutText.push(component);
    lines.push("  The package ships no license file. Its license is the one named above; see its homepage.");
  } else {
    lines.push(`  Texts: ${component.files.map((file) => `[${idOf(file.text)}] ${file.name}`).join(", ")}`);
  }
  lines.push("");
}
lines.push("=".repeat(78), "", "LICENSE AND NOTICE TEXTS", "");
for (const { text, number } of [...texts.values()].sort((a, b) => a.number - b.number)) {
  lines.push("-".repeat(78), `[${number}]`, "", text, "");
}
writeFileSync(outFile, `${lines.join("\n")}\n`);

const count = (kind) => components.filter((component) => component.kind === kind).length;
console.log(`notices   ${outFile}`);
console.log(`covers    ${count("Rust crate")} crates, ${count("npm package")} npm packages, ${count("Included material")} other items; ${texts.size} distinct texts`);
if (withoutText.length > 0) {
  console.log(`no license file in the package (${withoutText.length}): ${withoutText.map((component) => `${component.name} (${component.license})`).join(", ")}`);
}
