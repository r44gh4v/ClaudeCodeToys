// What the trials with the real Claude Code share: its official installer into
// a throwaway home, the app's real backend through the development bridge, and
// the program itself to read back what it thinks. docs/testing/claude-code.md.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after } from "node:test";
import { fileURLToPath } from "node:url";

// The trials download and run Claude Code and let it run commands, so they
// stay on machines that are thrown away.
if (process.env.GITHUB_ACTIONS !== "true") throw new Error("run these on GitHub, or in a throwaway container with GITHUB_ACTIONS=true");

export const windows = process.platform === "win32";
export const macos = process.platform === "darwin";
export const root = fileURLToPath(new URL("../../../../../", import.meta.url));
/** Everything the trials write goes in here. */
export const work = process.env.CCT_CLAUDE_DIR ?? path.join(process.env.RUNNER_TEMP ?? os.tmpdir(), "cct-claude-code");
export const ENV = "host";
/** Never a real key: the only server it is sent to is the stand-in. */
export const MADE_UP_KEY = "sk-ant-api03-trial-made-up-key-0000000000";

/** A folder with nothing in it, below the trials' own. Links are followed, as Claude Code records folders. */
export function fresh(...names) {
  const folder = path.join(work, ...names);
  fs.rmSync(folder, { recursive: true, force: true });
  fs.mkdirSync(folder, { recursive: true });
  return fs.realpathSync.native(folder);
}

export const readJson = (file) => JSON.parse(fs.readFileSync(file, "utf8"));

export function writeFile(file, content) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, typeof content === "string" ? content : `${JSON.stringify(content, null, 2)}\n`);
}

/** The variables every program here gets: nothing of an account, and the throwaway folders. */
export function environment({ home, config }, extra = {}) {
  const env = {};
  const pathKey = Object.keys(process.env).find((key) => key.toUpperCase() === "PATH") ?? "PATH";
  for (const [key, value] of Object.entries(process.env)) {
    // Sign-ins and settings of whoever runs this must not reach the trial.
    if (/^(ANTHROPIC_|CLAUDE|XDG_)/i.test(key)) continue;
    env[key] = value;
  }
  env[pathKey] = [path.join(home, ".local", "bin"), process.env[pathKey]].join(path.delimiter);
  return { ...env, HOME: home, USERPROFILE: home, CLAUDE_CONFIG_DIR: config, DISABLE_AUTOUPDATER: "1", ...extra };
}

/** What a session needs to talk to the stand-in instead of Anthropic. */
export const standInEnvironment = (api) => ({ ANTHROPIC_BASE_URL: api.url, ANTHROPIC_API_KEY: MADE_UP_KEY, CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1" });

/**
 * Runs a program to its end. It never rejects for a failed program: the trial
 * says what it expected. `onLine` may answer on standard input.
 */
export function run(program, args, { cwd, env, input, timeout = 120_000, verbatim = false } = {}) {
  return new Promise((resolve, reject) => {
    const child = spawn(program, args, { cwd, env, stdio: ["pipe", "pipe", "pipe"], windowsVerbatimArguments: verbatim });
    let stdout = "";
    let stderr = "";
    child.stdout.setEncoding("utf8").on("data", (data) => (stdout += data));
    child.stderr.setEncoding("utf8").on("data", (data) => (stderr += data));
    const timer = setTimeout(() => child.kill("SIGKILL"), timeout);
    child.on("error", reject);
    child.on("close", (code) => {
      clearTimeout(timer);
      resolve({ code, stdout, stderr });
    });
    child.stdin.on("error", () => {});
    child.stdin.end(input);
  });
}

export const claudeProgram = (home) => path.join(home, ".local", "bin", windows ? "claude.exe" : "claude");

async function installer(name) {
  const file = path.join(work, name);
  if (!fs.existsSync(file)) {
    const response = await fetch(`https://claude.ai/${name}`);
    assert.ok(response.ok, `The official installer could not be downloaded (claude.ai/${name} answered ${response.status}). Has it moved?`);
    writeFile(file, await response.text());
  }
  return file;
}

/** Runs Claude Code's official installer into a home of its own; `version` installs that one. */
export async function install({ home, config }, version) {
  const env = environment({ home, config });
  const result = windows
    ? await run("pwsh", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", await installer("install.ps1"), ...(version ? [version] : [])], { env, timeout: 600_000 })
    : await run("bash", [await installer("install.sh"), ...(version ? [version] : [])], { env, timeout: 600_000 });
  assert.ok(
    fs.existsSync(claudeProgram(home)),
    `The app looks for Claude Code in ~/.local/bin, where its installer has put it until now. After installing ${version ?? "the current version"} it is not there (exit ${result.code}):\n${result.stdout}\n${result.stderr}`,
  );
}

/**
 * The home the current version is installed in, once for all the trials of a
 * run. What the installer adds to a shell's profile is written for it, as the
 * app asks the user's login shell where `claude` is.
 */
export async function installedHome() {
  const home = path.join(work, "installed");
  if (!fs.existsSync(claudeProgram(home))) {
    fresh("installed");
    fresh("installed-config");
    await install({ home, config: path.join(work, "installed-config") });
    for (const file of [".profile", ".zprofile"]) writeFile(path.join(home, file), 'export PATH="$HOME/.local/bin:$PATH"\n');
  }
  return fs.realpathSync.native(home);
}

/** `claude --version`, the number only. */
export async function versionOf(home, env) {
  const result = await run(claudeProgram(home), ["--version"], { env });
  const version = /\d+\.\d+\.\d+/.exec(result.stdout)?.[0];
  assert.ok(version, `The app reads a version number from \`claude --version\`. It printed: ${result.stdout}${result.stderr}`);
  return version;
}

/**
 * Where a line the app gives to paste is tried on this system: `shell` is the
 * app's name for it. Windows has two PowerShells, which hand arguments on in
 * different ways, and either may be the one in front of a person.
 */
export const shells = windows
  ? [
      { shell: "powershell", name: "Windows PowerShell", program: "powershell.exe" },
      { shell: "powershell", name: "PowerShell 7", program: "pwsh" },
      { shell: "cmd", name: "Command Prompt", program: "cmd.exe" },
    ]
  : [{ shell: "posix", name: "bash", program: "bash" }];

/** Runs a line in one of `shells`. */
export function inShell({ shell, program }, line, options) {
  if (shell === "posix") return run(program, ["-c", line], options);
  if (shell === "cmd") return run(program, ["/d", "/s", "/c", `"${line}"`], { ...options, verbatim: true });
  // The other edition's module folders would be in the way: each finds its own.
  const env = Object.fromEntries(Object.entries(options.env).filter(([key]) => key.toUpperCase() !== "PSMODULEPATH"));
  // Encoded, so that nothing but PowerShell reads the line.
  return run(program, ["-NoProfile", "-NonInteractive", "-OutputFormat", "Text", "-EncodedCommand", Buffer.from(line, "utf16le").toString("base64")], { ...options, env });
}

const bridgeProgram = () => path.join(process.env.CARGO_TARGET_DIR ?? path.join(root, "target"), "debug", windows ? "cct-devbridge.exe" : "cct-devbridge");

// What a trial file started is stopped when the file ends. Registered here, at
// the top: inside a hook it would run as soon as the hook does.
const running = [];
after(async () => {
  for (const stop of running.splice(0)) await stop();
});

/**
 * Starts the app's real backend with the given variables and answers with its
 * commands. It is stopped when the trial file ends.
 */
export async function startApp(name, env) {
  const program = bridgeProgram();
  assert.ok(fs.existsSync(program), `Build the backend first: cargo build -p cct-devbridge (looked for ${program})`);
  const folder = fresh("app", name);
  const handoff = path.join(folder, "handoff.json");
  const log = path.join(folder, "backend.log");
  const out = fs.openSync(log, "w");
  const child = spawn(program, ["--port", "0", "--data-dir", path.join(folder, "data"), "--handoff", handoff], { env, cwd: folder, stdio: ["ignore", out, out] });
  fs.closeSync(out);
  const stopped = new Promise((resolve) => child.on("close", resolve));
  running.push(async () => {
    child.kill();
    await stopped;
  });
  const until = Date.now() + 60_000;
  while (!fs.existsSync(handoff) || !fs.readFileSync(handoff, "utf8").endsWith("}")) {
    assert.ok(child.exitCode === null && Date.now() < until, `The backend did not start:\n${fs.readFileSync(log, "utf8")}`);
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  const { url, token } = readJson(handoff);
  const post = (route, body) => fetch(`${url}${route}`, { method: "POST", headers: { "content-type": "application/json", "x-cct-token": token }, body: JSON.stringify(body) });

  async function call(cmd, args = null) {
    const response = await post("/call", { cmd, args });
    assert.ok(response.ok, `The bridge answered ${response.status} to ${cmd}.`);
    const body = await response.json();
    if (body.error) assert.fail(`The app's ${cmd} failed: ${body.error.message}${body.error.detail ? ` (${body.error.detail})` : ""}`);
    return body.ok;
  }

  /** A streamed command: its events, each with the time it arrived. */
  async function stream(cmd, args) {
    const response = await post("/stream", { cmd, args });
    assert.ok(response.ok, `The bridge answered ${response.status} to ${cmd}.`);
    const events = [];
    let text = "";
    for await (const chunk of response.body.pipeThrough(new TextDecoderStream())) {
      text += chunk;
      const lines = text.split("\n");
      text = lines.pop();
      for (const line of lines) if (line) events.push({ ...JSON.parse(line), at: performance.now() });
    }
    return events;
  }

  /** A streamed command that must succeed. */
  async function streamed(cmd, args) {
    const events = await stream(cmd, args);
    const last = events.at(-1);
    assert.ok(last?.type === "exit" && last.success, `The app ran "${events.find((event) => event.type === "started")?.commandLine ?? cmd}" and Claude Code refused it:\n${said(events)}`);
    return events;
  }

  /** `claude` with a management command, as the MCP and Plugins pages run it once the user has agreed. */
  const manage = (args, cwd = null) => streamed("claude_manage", { environment: ENV, args, cwd, confirmed: true });

  /** A configuration change the way every page makes one: preview, then commit. */
  async function save(request, feature = "trial") {
    const preview = await call("config_preview", request);
    assert.deepEqual(preview.problems, [], `The app refused to save ${request.file.path}.`);
    return call("config_commit", { request, confirmed: true, feature, summary: "Trial change" });
  }

  /** Edits to a file as it is now. */
  async function edit(file, edits, feature) {
    const state = await call("config_read", { environment: ENV, path: file });
    return save({ file: state.file, baseRevision: state.revision ?? null, change: { kind: "jsonEdits", edits } }, feature);
  }

  /** Registers a folder, as the Projects page does. */
  const addProject = (folder) => call("projects_add", { environment: ENV, path: folder });

  return { call, stream, streamed, manage, save, edit, addProject, log };
}

/** What a streamed command printed. */
export const said = (events) =>
  events
    .filter((event) => event.line !== undefined || event.error)
    .map((event) => event.line ?? event.error.message)
    .join("\n");
