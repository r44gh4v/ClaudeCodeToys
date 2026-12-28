/**
 * Workflows cannot be run here, and release.yml only runs for a release. So the lines that guard
 * the draft are taken out of the workflow and run on made-up files, and the rest of what matters is
 * read from the workflow text.
 */
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { formatSha256sums } from "./release.mjs";

const workflow = (name) => readFileSync(fileURLToPath(new URL(`../../.github/workflows/${name}`, import.meta.url)), "utf8").replace(/\r\n/g, "\n");
const release = workflow("release.yml");
const installers = workflow("installers.yml");
const ci = workflow("ci.yml");

/** The text of each step of a workflow. */
const steps = (text) => text.split(/^ {6}- /m).slice(1).map((step) => step.split(/^ {2}\S/m)[0]);

/** The shell lines of the step with this name. */
function runLines(text, name) {
  const step = steps(text).find((candidate) => candidate.startsWith(`name: ${name}\n`));
  assert.ok(step, `there is no step "${name}"`);
  const block = /^ {8}run: \|\n((?: {10}.*\n|\n)+)/m.exec(step);
  assert.ok(block, `the step "${name}" has no run lines`);
  return block[1].replace(/^ {10}/gm, "");
}

// On Windows, Git's bash: a plain "bash" can be the one that starts a WSL distribution.
const bash = process.platform === "win32" ? join(execFileSync("git", ["--exec-path"], { encoding: "utf8" }).trim(), "..", "..", "..", "bin", "bash.exe") : "bash";
// macOS before 15 has `shasum` and no `sha256sum`; the runner of the draft job has `sha256sum`.
const prelude = 'command -v sha256sum > /dev/null || sha256sum() { shasum -a 256 "$@"; }\n';

const sha256 = (text) => createHash("sha256").update(text).digest("hex");
const built = {
  "ClaudeCodeToys_1.0.0_windows-setup.exe": "installer",
  "ClaudeCodeToys_1.0.0_linux_amd64.deb": "package",
  PKGBUILD: "recipe",
};
const sums = (files) => formatSha256sums(Object.entries(files).map(([name, text]) => ({ name, sha256: sha256(text) })));
const notes = "What is new";

/** Runs the draft job's check on a folder that was gathered as `built`, after `change`. */
function draftCheck(change = () => {}, handedOn = {}) {
  const trial = mkdtempSync(join(tmpdir(), "cct-release-"));
  try {
    const folder = join(trial, "release", "1.0.0");
    mkdirSync(folder, { recursive: true });
    for (const [name, text] of Object.entries({ ...built, SHA256SUMS: sums(built), "RELEASE_NOTES.md": notes })) writeFileSync(join(folder, name), text);
    change((name, text) => {
      mkdirSync(dirname(join(folder, name)), { recursive: true });
      if (text === null) rmSync(join(folder, name));
      else writeFileSync(join(folder, name), text);
    });
    const env = { ...process.env, VERSION: "1.0.0", SUMS_SHA256: sha256(sums(built)), NOTES_SHA256: sha256(notes), ...handedOn };
    const lines = prelude + runLines(release, "Check that these are the files that were built");
    const result = spawnSync(bash, ["--noprofile", "--norc", "-e", "-c", lines], { cwd: trial, env, encoding: "utf8" });
    assert.equal(result.error, undefined);
    return { passed: result.status === 0, output: result.stdout + result.stderr };
  } finally {
    rmSync(trial, { recursive: true, force: true });
  }
}

const refused = (change, handedOn) => {
  const { passed, output } = draftCheck(change, handedOn);
  assert.equal(passed, false, output);
  return output;
};

test("the files that were gathered are drafted", () => {
  const { passed, output } = draftCheck();
  assert.equal(passed, true, output);
});

test("another file under a name of the list is not, even with a list made to match", () => {
  refused((write) => write("ClaudeCodeToys_1.0.0_windows-setup.exe", "another installer"));
  refused((write) => {
    write("ClaudeCodeToys_1.0.0_windows-setup.exe", "another installer");
    write("SHA256SUMS", sums({ ...built, "ClaudeCodeToys_1.0.0_windows-setup.exe": "another installer" }));
  });
});

test("a file the list does not name is refused", () => {
  for (const name of ["ClaudeCodeToys_1.0.0_extra.exe", ".hidden", "packages/ClaudeCodeToys.rb"]) {
    assert.match(refused((write) => write(name, "more")), /SHA256SUMS does not name/);
  }
});

test("a file the list names must be there", () => {
  refused((write) => write("PKGBUILD", null));
  refused((write) => write("SHA256SUMS", null));
});

test("the notes, which the list leaves out, are the ones that were written", () => {
  refused((write) => write("RELEASE_NOTES.md", "something else"));
  refused((write) => write("RELEASE_NOTES.md", null));
});

test("with nothing handed on, nothing is drafted", () => {
  refused(undefined, { SUMS_SHA256: "" });
  refused(undefined, { NOTES_SHA256: "" });
});

test("the check comes before anything is attested or drafted", () => {
  const at = (text) => {
    assert.ok(release.includes(text), text);
    return release.indexOf(text);
  };
  assert.ok(at("name: Check that these are the files that were built") < at("actions/attest-build-provenance@"));
  assert.ok(at("actions/attest-build-provenance@") < at("gh release create"));
});

test("jobs take each other's files by the id of the upload, never by name", () => {
  const downloads = [...steps(installers), ...steps(release)].filter((step) => step.includes("actions/download-artifact@"));
  assert.ok(downloads.length >= 8, `${downloads.length} downloads found`);
  for (const step of downloads) {
    const inputs = step.split(/^ {8}with:\n/m)[1] ?? "";
    assert.match(inputs, /^ {10}artifact-ids: \$\{\{ needs\.[\w-]+\.outputs\.[\w-]+ \}\}$/m, step);
    assert.doesNotMatch(inputs, /^ {10}(name|pattern):/m, step);
  }
});

test("release.yml asks installers.yml only for what it hands on", () => {
  const declared = /^ {4}outputs:\n((?: {6}.*\n)+)/m.exec(installers)[1];
  const asked = [...release.matchAll(/needs\.installers\.outputs\.([\w-]+)/g)].map((match) => match[1]);
  assert.ok(asked.length > 0);
  for (const name of asked) assert.match(declared, new RegExp(`^ {6}${name}:`, "m"), name);
});

test("cargo-deny is a named release file, checked against its checksum before it runs", () => {
  const step = steps(ci).find((candidate) => candidate.startsWith("name: Rust dependencies against deny.toml\n"));
  assert.match(step, /^ {10}CARGO_DENY_VERSION: \d+\.\d+\.\d+$/m);
  assert.match(step, /^ {10}CARGO_DENY_SHA256: [0-9a-f]{64}$/m);
  const lines = runLines(ci, "Rust dependencies against deny.toml");
  const at = (part) => {
    assert.ok(lines.includes(part), part);
    return lines.indexOf(part);
  };
  assert.ok(at("curl -fsSL") < at("| sha256sum -c -"));
  assert.ok(at("| sha256sum -c -") < at("tar -xzf"));
  assert.ok(at("tar -xzf") < at("--all-features check"));
  // The rules of main wait for this job by its name.
  assert.match(ci, /^ {4}name: Dependency licenses and advisories$/m);
});

const repository = (path) => readFileSync(fileURLToPath(new URL(`../../${path}`, import.meta.url)), "utf8").replace(/\r\n/g, "\n");

test("code scanning leaves out tests and developer scripts, and nothing that builds or publishes a release", () => {
  const ignored = [...repository(".github/codeql/config.yml").split(/^paths-ignore:\n/m)[1].matchAll(/^ {2}- "?([^"\n]+)"?$/gm)].map(([, glob]) => {
    const pattern = glob.replace(/[.]/g, "\\.").replace(/\*\*\/|\/\*\*|\*/g, (part) => ({ "**/": "(.*/)?", "/**": "/.*", "*": "[^/]*" })[part]);
    return new RegExp(`^${pattern}$`);
  });
  const scanned = (path) => !ignored.some((pattern) => pattern.test(path));

  // Every script a release runs, and what those scripts import from beside them.
  const run = [release, installers, repository("apps/desktop/src-tauri/tauri.release.conf.json")].flatMap((text) => [...text.matchAll(/node (?:\.\.\/\.\.\/)?(scripts\/[\w./-]+\.mjs)/g)].map((match) => match[1]));
  const building = new Set([...run, "scripts/fill-package-manifests.mjs", "apps/desktop/vite.config.ts", "apps/desktop/src-tauri/build.rs"]);
  for (const script of [...building].filter((path) => path.startsWith("scripts/"))) {
    for (const [, name] of repository(script).matchAll(/from "\.\/(lib\/[\w.-]+\.mjs)"/g)) building.add(`scripts/${name}`);
  }
  assert.ok(building.has("scripts/release-commit.mjs") && building.has("scripts/lib/release-commit.mjs"), [...building].join(", "));
  for (const path of building) {
    repository(path);
    assert.ok(scanned(path), `${path} is left out of code scanning`);
  }

  for (const path of ["apps/desktop/src-tauri/src/lib.rs", "apps/desktop/src/main.ts", "crates/application/src/policy.rs", "crates/devbridge/src/main.rs"]) assert.ok(scanned(path), path);
  for (const path of ["apps/desktop/tests/desktop/lib/app.mjs", "apps/desktop/src/themes/contrast.test.ts", "crates/application/src/tests_secrets.rs", "crates/application/src/pipeline_tests.rs", "crates/application/src/testing.rs", "crates/infrastructure/tests/panic_hook.rs", "scripts/try-installer-in-sandbox.mjs"]) {
    repository(path);
    assert.ok(!scanned(path), `${path} is scanned`);
  }
});

test("code scanning may write results only in its own job, with pinned actions", () => {
  const codeql = workflow("codeql.yml");
  assert.match(codeql, /^permissions:\n {2}contents: read\n\n/m);
  assert.match(codeql, /^ {4}permissions:\n {6}contents: read\n {6}security-events: write\n/m);
  assert.match(codeql, /language: \[actions, javascript-typescript, rust\]/);
  for (const [, action] of codeql.matchAll(/uses: (\S+)/g)) assert.match(action, /@[0-9a-f]{40}$/);
});
