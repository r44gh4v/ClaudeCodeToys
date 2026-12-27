#!/usr/bin/env node
// Checks the architecture rules that the compilers do not enforce.
// Run from the repository root: `pnpm layers:check`. Exits 1 on any violation.
//
// The rules and their reasons are in docs/architecture/overview.md,
// docs/specs/theme-and-design-system.md and docs/specs/security-and-privacy.md.

import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, posix, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const src = join(root, "apps", "desktop", "src");
const violations = [];
const report = (rule, where, detail) => violations.push({ rule, where, detail });

// ---------------------------------------------------------------------------
// 1. Rust: inner crates must not depend on outer ones or on host technology.
// ---------------------------------------------------------------------------

const forbiddenCrateDeps = {
  "crates/domain": ["tauri", "sqlx", "tokio", "cct-contracts", "cct-application", "cct-infrastructure"],
  "crates/contracts": ["tauri", "sqlx", "cct-application", "cct-infrastructure"],
  "crates/application": ["tauri", "sqlx", "cct-infrastructure"],
  "crates/infrastructure": ["tauri"],
};

/** Names listed under [dependencies] and [build-dependencies]; dev-dependencies are free. */
function manifestDependencies(manifest) {
  const names = [];
  let section = "";
  for (const raw of manifest.split(/\r?\n/)) {
    const line = raw.trim();
    const header = line.match(/^\[(.+)\]$/);
    if (header) {
      section = header[1];
      const table = section.match(/^(?:target\..+\.)?(?:build-)?dependencies\.(.+)$/);
      if (table) names.push(table[1]);
      continue;
    }
    if (!/^(target\..+\.)?(build-)?dependencies$/.test(section)) continue;
    const entry = line.match(/^([A-Za-z0-9_-]+)\s*=/);
    if (entry) names.push(entry[1]);
  }
  return names;
}

for (const [crate, forbidden] of Object.entries(forbiddenCrateDeps)) {
  const manifest = readFileSync(join(root, crate, "Cargo.toml"), "utf8");
  for (const name of manifestDependencies(manifest)) {
    if (forbidden.some((bad) => name === bad || name.startsWith(`${bad}-`))) {
      report("crate-layers", `${crate}/Cargo.toml`, `depends on ${name}`);
    }
  }
}

// ---------------------------------------------------------------------------
// 2. The shipped app has no HTTP client or TLS library.
//    Adding one means updating the network table in
//    docs/specs/security-and-privacy.md and PRIVACY.md, then this list.
// ---------------------------------------------------------------------------

const networkCrates = ["reqwest", "hyper", "ureq", "curl", "isahc", "attohttpc", "surf", "h2", "h3", "quinn", "tungstenite", "tokio-tungstenite", "native-tls", "rustls", "openssl"];

function shippedCrates() {
  try {
    const out = execFileSync("cargo", ["tree", "-p", "cct-desktop", "-e", "normal", "--prefix", "none", "--locked"], {
      cwd: root,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
      maxBuffer: 64 * 1024 * 1024,
    });
    return new Set(out.split(/\r?\n/).map((line) => line.split(" ")[0]).filter(Boolean));
  } catch (error) {
    report("network-crates", "cargo tree", `could not list the dependencies of cct-desktop: ${String(error.message).split("\n")[0]}`);
    return new Set();
  }
}

if (!process.argv.includes("--skip-cargo")) {
  const shipped = shippedCrates();
  for (const name of networkCrates) {
    if (shipped.has(name)) report("network-crates", "cct-desktop", `links ${name}; the app is documented as making no network requests`);
  }
  if (shipped.has("cct-devbridge")) report("network-crates", "cct-desktop", "links the development bridge, which must never ship");
}

// ---------------------------------------------------------------------------
// 3. Frontend imports.
// ---------------------------------------------------------------------------

function walk(dir, found = []) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path, found);
    else if (/\.(svelte|ts)$/.test(name) && !name.endsWith(".d.ts")) found.push(path);
  }
  return found;
}

const toPosix = (path) => path.split(sep).join("/");

/** Where an import points, relative to src, or null for a package. */
function resolveImport(file, specifier) {
  if (specifier.startsWith("@/")) return specifier.slice(2);
  if (specifier.startsWith(".")) return posix.normalize(posix.join(posix.dirname(file), specifier));
  return null;
}

function imports(text) {
  const found = [];
  const pattern = /(?:\bfrom\s+|\bimport\s*\(\s*|\bimport\s+)(["'])([^"']+)\1/g;
  for (const match of text.matchAll(pattern)) found.push(match[2]);
  return found;
}

const topFolder = (path) => path.split("/")[0];
const featureOf = (path) => (path.startsWith("features/") ? path.split("/")[1] : null);

// Which top-level folders each folder may import from. Anything unlisted may import anything.
const mayImport = {
  // The toaster reads the resolved light or dark mode from the appearance state.
  "design-system": ["design-system", "lib", "themes"],
  themes: ["themes", "lib"],
  lib: ["lib"],
  components: ["components", "design-system", "lib", "stores", "navigation", "themes"],
  stores: ["stores", "lib", "navigation", "design-system"],
  navigation: ["navigation", "lib", "features"],
};

// The design system and themes may use types from the generated contract, never the backend client.
const typeOnlyIpc = /import\s+type\s+[^;]+from\s+["']@\/lib\/ipc(?:\/[^"']*)?["']/g;

const files = walk(src).map((path) => ({ path, file: toPosix(relative(src, path)), text: readFileSync(path, "utf8") }));

for (const { file, text } of files) {
  const folder = topFolder(file);
  const feature = featureOf(file);
  const withoutTypeImports = folder === "design-system" || folder === "themes" ? text.replace(typeOnlyIpc, "") : text;

  for (const specifier of imports(withoutTypeImports)) {
    if (specifier.startsWith("@tauri-apps/") && !(file.startsWith("lib/ipc/") || file === "lib/native.ts")) {
      report("tauri-only-in-lib", file, `imports ${specifier}; only lib/ipc and lib/native.ts talk to Tauri`);
    }
    const target = resolveImport(file, specifier);
    if (!target) continue;

    const targetFeature = featureOf(target);
    if (feature && targetFeature && targetFeature !== feature) {
      report("feature-isolation", file, `imports from the ${targetFeature} feature (${specifier}); move the shared part to components/ or lib/`);
    }
    if (target.startsWith("design-system/vendor/") && folder !== "design-system") {
      report("vendor-through-index", file, `imports ${specifier}; import from @/design-system instead`);
    }
    const allowed = mayImport[folder];
    const targetFolder = topFolder(target);
    if (allowed && !allowed.includes(targetFolder) && target.includes("/")) {
      report("frontend-layers", file, `${folder}/ may not import from ${targetFolder}/ (${specifier})`);
    }
  }

  // -------------------------------------------------------------------------
  // 4. No appearance decisions outside the design system and themes.
  // -------------------------------------------------------------------------
  if (["features", "layouts", "components"].includes(folder)) {
    const lines = text.split(/\r?\n/);
    lines.forEach((line, index) => {
      const at = `${file}:${index + 1}`;
      if (/#[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?\b/.test(line) || /\[#[0-9a-fA-F]{3,8}\]/.test(line)) report("no-colour-literals", at, line.trim().slice(0, 120));
      if (/\b(?:rgba?|hsla?|oklch|oklab|lab|lch|color-mix)\(/.test(line)) report("no-colour-literals", at, line.trim().slice(0, 120));
      if (/\b(?:bg|text|border|ring|outline|fill|stroke|from|via|to|divide|shadow|decoration|accent|caret)-(?:slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose|black|white)(?:-\d{2,3})?\b/.test(line)) {
        report("no-palette-utilities", at, line.trim().slice(0, 120));
      }
      // A theme id written out. `data-theme={theme.id}` in the theme picker is fine: it names no theme.
      if (/data-theme\s*=\s*["']|\[data-theme/.test(line)) report("no-theme-names", at, line.trim().slice(0, 120));
    });
  }
}

// ---------------------------------------------------------------------------
// 5. Every theme assigns every token of the contract, in its base block.
// ---------------------------------------------------------------------------

const themesDir = join(src, "themes");
const themeFiles = readdirSync(themesDir)
  .map((name) => join(themesDir, name, "theme.css"))
  .filter((path) => {
    try {
      return statSync(path).isFile();
    } catch {
      return false;
    }
  });

/** Custom properties assigned in the first block of a theme file. */
function baseTokens(css) {
  const open = css.indexOf("{");
  const close = css.indexOf("}", open);
  const block = css.slice(open + 1, close);
  return new Set([...block.matchAll(/(--[a-z0-9-]+)\s*:/g)].map((match) => match[1]));
}

// A token is optional when tokens.css gives it a default, either in its
// :root block or as the fallback of a var(). Every other token used by any
// theme is required of all of them.
const tokensCss = readFileSync(join(src, "design-system", "tokens.css"), "utf8");
const rootStart = tokensCss.search(/^:root\s*\{/m);
const rootBlock = rootStart < 0 ? "" : tokensCss.slice(rootStart, tokensCss.indexOf("\n}", rootStart));
const optional = new Set([
  ...[...rootBlock.matchAll(/^\s*(--[a-z0-9-]+)\s*:/gm)].map((match) => match[1]),
  ...[...tokensCss.matchAll(/var\((--[a-z0-9-]+)\s*,/g)].map((match) => match[1]),
]);

const tokenSets = themeFiles.map((path) => ({ name: toPosix(relative(src, path)), tokens: baseTokens(readFileSync(path, "utf8")) }));
const contract = new Set(tokenSets.flatMap((theme) => [...theme.tokens]).filter((token) => !optional.has(token)));
for (const theme of tokenSets) {
  const missing = [...contract].filter((token) => !theme.tokens.has(token));
  if (missing.length > 0) report("theme-contract", theme.name, `does not assign ${missing.join(", ")}`);
}

// ---------------------------------------------------------------------------
// 6. index.html has no inline <style>. Tauri would answer one by adding a
//    nonce to style-src, which switches off 'unsafe-inline', and with it the
//    style element user themes are written into (themes/user.svelte.ts).
// ---------------------------------------------------------------------------

const indexHtml = readFileSync(join(root, "apps", "desktop", "index.html"), "utf8");
if (/<style[\s>]/i.test(indexHtml)) {
  report("user-theme-styles", "apps/desktop/index.html", "has an inline <style>; user themes would stop applying in the desktop app");
}

// ---------------------------------------------------------------------------

if (violations.length === 0) {
  console.log(`layers: ok (${files.length} frontend files, ${Object.keys(forbiddenCrateDeps).length} crates, ${tokenSets.length} themes, ${contract.size} required tokens)`);
  process.exit(0);
}
const byRule = Map.groupBy(violations, (violation) => violation.rule);
for (const [rule, items] of byRule) {
  console.error(`\n${rule} (${items.length})`);
  for (const item of items) console.error(`  ${item.where}: ${item.detail}`);
}
console.error(`\n${violations.length} violation${violations.length === 1 ? "" : "s"}. The rules are explained in docs/architecture/overview.md.`);
process.exit(1);
