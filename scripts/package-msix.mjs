#!/usr/bin/env node
// Builds the MSIX package for the Microsoft Store from an already built release executable.
// It only produces a file. Uploading it to Partner Center is done by the project owner, by hand.
//
//   pnpm tauri build --no-bundle          (in apps/desktop; produces target/release/ClaudeCodeToys.exe)
//   node scripts/package-msix.mjs         (needs packaging/msix/identity.json)
//   node scripts/package-msix.mjs --test  (made-up identity, for trying the package locally)
//
// Options: --arch x64|arm64   --exe <path>   --out <dir>
//   --bundle   one .msixbundle holding an x64 and an ARM64 package, which is what the Store is
//              sent. --exe-x64 <path> and --exe-arm64 <path> name the two programs.
// Background and the submission checklist: docs/distribution/microsoft-store.md

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { peArchitecture } from "./lib/release.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const fail = (message) => {
  console.error(`package-msix: ${message}`);
  process.exit(1);
};

// --- options ---------------------------------------------------------------

const args = process.argv.slice(2);
const flag = (name) => args.includes(name);
const option = (name) => {
  const at = args.indexOf(name);
  return at >= 0 ? args[at + 1] : undefined;
};

if (process.platform !== "win32") fail("MSIX packages can only be built on Windows, with the Windows SDK installed.");

const test = flag("--test");
const arch = option("--arch") ?? (process.arch === "arm64" ? "arm64" : "x64");
if (!["x64", "arm64"].includes(arch)) fail(`unsupported architecture "${arch}". Use x64 or arm64.`);
const outDir = resolve(option("--out") ?? join(root, "target", "msix"));
const bundle = flag("--bundle");
const targetDir = resolve(process.env.CARGO_TARGET_DIR || join(root, "target"));
const TRIPLE = { x64: "x86_64-pc-windows-msvc", arm64: "aarch64-pc-windows-msvc" };
// `tauri build` names the executable after the product (mainBinaryName in tauri.conf.json); a
// plain cargo build leaves the crate's name. A build for a named target has a folder of its own.
function programFor(arch) {
  const folders = [join(targetDir, TRIPLE[arch], "release"), ...(arch === "x64" ? [join(targetDir, "release")] : [])];
  const built = folders.flatMap((folder) => ["ClaudeCodeToys.exe", "cct-desktop.exe"].map((name) => join(folder, name))).find((path) => existsSync(path));
  const exe = resolve((bundle ? option(`--exe-${arch}`) : option("--exe")) ?? built ?? join(folders[0], "ClaudeCodeToys.exe"));
  if (!existsSync(exe)) fail(`no executable at ${exe}. Build it first: pnpm --filter @cct/desktop tauri build --no-bundle --target ${TRIPLE[arch]}`);
  const found = peArchitecture(readFileSync(exe));
  if (found !== arch) fail(`${exe} is ${found ?? "not a Windows program"}, not ${arch}.`);
  return exe;
}
const programs = new Map((bundle ? ["x64", "arm64"] : [arch]).map((each) => [each, programFor(each)]));

// --- what goes in the manifest ----------------------------------------------

const tauri = JSON.parse(readFileSync(join(root, "apps", "desktop", "src-tauri", "tauri.conf.json"), "utf8"));
const identityFile = join(root, "packaging", "msix", test ? "identity.example.json" : "identity.json");
if (!existsSync(identityFile)) {
  fail(
    "packaging/msix/identity.json is missing. Reserve the app name in Partner Center, copy identity.example.json to identity.json " +
      "and fill in the values Partner Center shows. To try the package without them, pass --test.",
  );
}
const identity = JSON.parse(readFileSync(identityFile, "utf8"));
for (const key of ["identityName", "publisher", "publisherDisplayName", "displayName"]) {
  if (typeof identity[key] !== "string" || identity[key].trim() === "") fail(`${identityFile} has no "${key}".`);
}
if (!test && identity.publisher.includes("00000000-0000")) fail("identity.json still holds the example publisher. Use the values from Partner Center.");
if (!/^CN=/.test(identity.publisher)) fail(`the publisher must be a certificate subject such as "CN=...", as Partner Center shows it. Got "${identity.publisher}".`);

/**
 * The Store wants four numbers, the first at least 1 and the last 0. Every channel carries the
 * app's own version, so the Store version is that version with ".0" appended, and an app below
 * 1.0.0 cannot go to the Store yet. Test packages get a first number of 1 so they can be installed.
 */
function storeVersion() {
  const [major, minor, patch] = tauri.version.split(/[.+-]/).map(Number);
  if (![major, minor, patch].every((part) => Number.isInteger(part) && part >= 0 && part <= 65535)) fail(`"${tauri.version}" is not a version of the form a.b.c.`);
  if (major >= 1) return `${major}.${minor}.${patch}.0`;
  if (test) return `1.${minor}.${patch}.0`;
  fail(
    `the app is at version ${tauri.version}. The Microsoft Store does not accept a version whose first number is 0, and every channel ` +
      "carries the same version, so the Store listing opens with version 1.0.0. Until then only test packages can be built: pass --test.",
  );
}
const version = storeVersion();

// --- Windows SDK ------------------------------------------------------------

function sdkBin() {
  if (process.env.WINDOWS_SDK_BIN) return process.env.WINDOWS_SDK_BIN;
  const kits = join(process.env["ProgramFiles(x86)"] ?? "C:\\Program Files (x86)", "Windows Kits", "10", "bin");
  if (!existsSync(kits)) fail("the Windows SDK was not found. Install it, or set WINDOWS_SDK_BIN to the folder that holds makeappx.exe.");
  const versions = readdirSync(kits)
    .filter((name) => /^10\.\d+\.\d+\.\d+$/.test(name) && existsSync(join(kits, name, "x64", "makeappx.exe")))
    .sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
  if (versions.length === 0) fail(`no makeappx.exe under ${kits}. Install the Windows SDK.`);
  return join(kits, versions.at(-1), "x64");
}
const sdk = sdkBin();
const sdkVersion = /\\(10\.\d+\.\d+\.\d+)\\/.exec(`${sdk}\\`)?.[1] ?? "10.0.26100.0";
const run = (tool, toolArgs) => {
  try {
    return execFileSync(join(sdk, tool), toolArgs, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  } catch (error) {
    fail(`${tool} failed:\n${error.stdout ?? ""}${error.stderr ?? ""}`.trim());
  }
};

// --- layout and package -----------------------------------------------------

/** One package for one architecture, written into `folder`. */
function pack(arch, folder) {
  const layout = join(outDir, `layout-${arch}`);
  rmSync(layout, { recursive: true, force: true });
  mkdirSync(join(layout, "Assets"), { recursive: true });

  const executable = `${tauri.productName}.exe`;
  copyFileSync(programs.get(arch), join(layout, executable));

  // Tells the app it came from the Store, so it never tries to update itself.
  // See docs/specs/update-management.md.
  writeFileSync(join(layout, "install-channel"), "ms-store\n");

  // The same folder the installers use (tauri.release.conf.json), where About looks.
  const licences = join(layout, "licences");
  mkdirSync(licences);
  copyFileSync(join(root, "LICENSE"), join(licences, "LICENSE.txt"));
  copyFileSync(join(root, "NOTICE"), join(licences, "NOTICE.txt"));
  const notices = join(root, "THIRD_PARTY_NOTICES");
  if (existsSync(notices)) copyFileSync(notices, join(licences, "THIRD_PARTY_NOTICES.txt"));
  else if (!test) fail("THIRD_PARTY_NOTICES is missing. A package for upload must carry the notices of what it contains (docs/legal/third-party-audit.md).");

  const icons = join(root, "apps", "desktop", "src-tauri", "icons");
  const assets = {
    "StoreLogo.png": "StoreLogo.png",
    "Square150x150Logo.png": "Square150x150Logo.png",
    "Square44x44Logo.png": "Square44x44Logo.png",
    // Exact-size icons for the taskbar, Start and Alt+Tab, shown without a coloured plate.
    "Square44x44Logo.targetsize-32.png": "32x32.png",
    "Square44x44Logo.targetsize-32_altform-unplated.png": "32x32.png",
    "Square44x44Logo.targetsize-44_altform-unplated.png": "Square44x44Logo.png",
    "Square44x44Logo.targetsize-256.png": "128x128@2x.png",
    "Square44x44Logo.targetsize-256_altform-unplated.png": "128x128@2x.png",
  };
  for (const [name, source] of Object.entries(assets)) copyFileSync(join(icons, source), join(layout, "Assets", name));

  const xml = (text) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  const values = {
    identityName: identity.identityName,
    publisher: identity.publisher,
    publisherDisplayName: identity.publisherDisplayName,
    displayName: identity.displayName,
    description: tauri.bundle?.shortDescription ?? identity.displayName,
    version,
    arch,
    executable,
    maxVersionTested: sdkVersion,
  };
  let manifest = readFileSync(join(root, "packaging", "msix", "AppxManifest.template.xml"), "utf8");
  manifest = manifest.replace(/\{\{(\w+)\}\}/g, (whole, key) => {
    if (!(key in values)) fail(`the manifest template uses {{${key}}}, which this script does not provide.`);
    return xml(values[key]);
  });
  writeFileSync(join(layout, "AppxManifest.xml"), manifest);

  // The resource index is what lets Windows pick the exact-size icons above.
  const priConfig = join(outDir, `priconfig-${arch}.xml`);
  run("makepri.exe", ["createconfig", "/cf", priConfig, "/dq", "en-US", "/o"]);
  run("makepri.exe", ["new", "/pr", layout, "/cf", priConfig, "/of", join(layout, "resources.pri"), "/o"]);
  rmSync(priConfig, { force: true });

  const name = `${tauri.productName}_${version}_${arch}${test ? "_TEST-IDENTITY" : ""}.msix`;
  const packagePath = join(folder, name);
  run("makeappx.exe", ["pack", "/o", "/d", layout, "/p", packagePath]);
  return packagePath;
}

let packagePath;
if (bundle) {
  const parts = join(outDir, "bundle-input");
  rmSync(parts, { recursive: true, force: true });
  mkdirSync(parts, { recursive: true });
  for (const each of programs.keys()) pack(each, parts);
  packagePath = join(outDir, `${tauri.productName}_${version}_windows${test ? "_TEST-IDENTITY" : ""}.msixbundle`);
  run("makeappx.exe", ["bundle", "/o", "/d", parts, "/p", packagePath, "/bv", version]);
} else {
  mkdirSync(outDir, { recursive: true });
  packagePath = pack(arch, outDir);
}

const bytes = readFileSync(packagePath);
console.log(`package   ${packagePath}`);
console.log(`size      ${(statSync(packagePath).size / 1024 / 1024).toFixed(1)} MB`);
console.log(`sha256    ${createHash("sha256").update(bytes).digest("hex")}`);
console.log(`identity  ${identity.identityName}  ${version}  ${[...programs.keys()].join(" and ")}`);
console.log(
  test
    ? "This package uses a made-up identity. It can be signed with a test certificate and installed for a trial, but Partner Center will refuse it."
    : "Unsigned, as the Store expects: it signs the package itself after certification. Upload it in Partner Center under Packages.",
);
