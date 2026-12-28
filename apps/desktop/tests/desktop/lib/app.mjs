// One run of the real app against throwaway folders: its own configuration,
// data, home, project and a stand-in for `claude`.
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { cdpDriver, webkitDriver } from "./driver.mjs";
import { install } from "./page.mjs";
import { alive, descendants, system } from "./system.mjs";
import { sleep, until } from "./wait.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "../../../../..");
const windows = process.platform === "win32";

export const APP = process.env.CCT_TRIAL_APP ?? path.join(process.env.CARGO_TARGET_DIR ?? path.join(root, "target"), "debug", windows ? "ClaudeCodeToys.exe" : "ClaudeCodeToys");
/** Where throwaway folders and screenshots go. */
export const TRIALS = path.resolve(process.env.CCT_TRIAL_DIR ?? path.join(root, "target", "desktop-trials"));
export const OUT = path.join(TRIALS, "out");

export const SECRET = "made-up-made-up-made-up";

const SETTINGS = `{
  "model": "opus",
  "someFutureSetting": { "keep": ["me", "exactly"] },
  "permissions": { "deny": ["Read(./.env)"] },
  "hooks": {
    "PostToolUse": [{ "matcher": "Edit", "hooks": [{ "type": "command", "command": "prettier --write ." }] }]
  }
}
`;

const files = {
  "config/settings.json": SETTINGS,
  "config/CLAUDE.md": "# My rules\n\n- Be kind.\n",
  "config/skills/review/SKILL.md": "---\nname: review\ndescription: Look over a change\n---\n\nRead the change.\n",
  "config/agents/helper.md": "---\nname: helper\ndescription: Helps out\n---\n\nHelp.\n",
  "config/.claude.json": JSON.stringify({ mcpServers: { tickets: { type: "stdio", command: "tickets-server", env: { TICKETS_TOKEN: SECRET } } } }, null, 2),
  "project/.mcp.json": `{\n  "mcpServers": {\n    "files": { "type": "stdio", "command": "files-server", "args": ["./docs"] }\n  }\n}\n`,
};

let sandboxes = 0;

/** A fresh set of folders. Reusing one keeps what an earlier launch saved. */
export function sandbox(name) {
  const folder = path.join(TRIALS, `${name}-${process.pid}-${++sandboxes}`);
  fs.rmSync(folder, { recursive: true, force: true });
  const at = (...parts) => path.join(folder, ...parts);
  for (const [file, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(at(file)), { recursive: true });
    fs.writeFileSync(at(file), text);
  }
  for (const each of ["data", "home", "state", "bin"]) fs.mkdirSync(at(each), { recursive: true });
  const standIn = path.join(here, "..", "stand-in", "claude.mjs");
  if (windows) fs.writeFileSync(at("bin", "claude.cmd"), `@"${process.execPath}" "${standIn}" %*\r\n`);
  else fs.writeFileSync(at("bin", "claude"), `#!/bin/sh\nexec "${process.execPath}" "${standIn}" "$@"\n`, { mode: 0o755 });
  return {
    folder,
    at,
    config: at("config"),
    data: at("data"),
    project: at("project"),
    read: (file) => fs.readFileSync(at(file), "utf8"),
    write: (file, text) => fs.writeFileSync(at(file), text),
    exists: (file) => fs.existsSync(at(file)),
  };
}

export function environment(box, changes = {}) {
  const env = {
    ...process.env,
    CLAUDE_CONFIG_DIR: box.config,
    CCT_DATA_DIR: box.data,
    CCT_STANDIN_STATE: box.at("state"),
    DISABLE_AUTOUPDATER: "1",
  };
  for (const key of Object.keys(env)) if (/^CLAUDECODE|^CLAUDE_CODE_/i.test(key)) delete env[key];
  // Not on Windows: the web view does not open its debugging port with another
  // profile folder, and CLAUDE_CONFIG_DIR already keeps Claude Code's files apart.
  if (!windows) {
    const home = box.at("home");
    Object.assign(env, { HOME: home, XDG_CONFIG_HOME: path.join(home, ".config"), XDG_DATA_HOME: path.join(home, ".local/share"), XDG_CACHE_HOME: path.join(home, ".cache") });
  }
  const key = Object.keys(env).find((each) => each.toUpperCase() === "PATH") ?? "PATH";
  env[key] = `${box.at("bin")}${path.delimiter}${env[key]}`;
  for (const [name, value] of Object.entries(changes)) {
    if (value === undefined) delete env[name];
    else env[name] = value;
  }
  return env;
}

let port = 9400 + (process.pid % 200);

/**
 * Starts the app. With `page`, a driver is attached and `app.ui` works;
 * without, only its window and processes can be looked at.
 */
export async function launch(t, box, { page = true, env: changes = {}, args = [] } = {}) {
  if (!fs.existsSync(APP)) throw new Error(`no app at ${APP}: build it first (pnpm --filter @cct/desktop tauri build --debug --no-bundle)`);
  const env = environment(box, changes);
  const app = { box, code: undefined, driver: undefined, pid: undefined };
  const debugPort = ++port;
  if (page && process.platform === "linux") {
    app.driver = await webkitDriver(APP, env, debugPort);
    app.pid = (await until(async () => (await descendants(app.driver.process.pid)).find((each) => each.name === "ClaudeCodeToys"), "the app's process")).pid;
  } else {
    if (page) env.CCT_WEBVIEW_DEBUG_PORT = String(debugPort);
    const child = spawn(APP, args, { env, cwd: box.project, stdio: "ignore" });
    child.on("exit", (code, signal) => (app.code = code ?? signal));
    app.child = child;
    app.pid = child.pid;
    if (page) app.driver = await cdpDriver(debugPort);
  }

  app.running = async () => (app.child ? app.code === undefined : (await alive([app.pid])).length > 0);
  app.windows = () => system.windows(app.pid);
  app.mainWindow = () => until(async () => (await app.windows()).find((window) => window.title === "ClaudeCodeToys" && !window.dialog), "the app's window", 30_000);
  app.dialog = (what = "a dialog of the system's own", timeout = 20_000) => until(async () => (await app.windows()).find((window) => window.dialog), what, timeout);
  app.closeWindow = async () => system.close((await app.mainWindow()).id);
  app.exited = async (timeout = 15_000) => {
    await until(async () => !(await app.running()), "the app to end", timeout);
    return app.code;
  };
  /** After the app ended: nothing it started is left. */
  app.nothingLeft = async (pids) => until(async () => (await alive(pids)).length === 0, `these processes to end: ${pids.join(", ")}`, 10_000);
  app.started = async () => (await descendants(app.pid)).map((each) => each.pid);
  app.shot = async (name) => {
    fs.mkdirSync(OUT, { recursive: true });
    if (app.driver) await app.driver.screenshot(path.join(OUT, `${name}.png`)).catch(() => {});
  };
  app.stop = async () => {
    const left = await app.started().catch(() => []);
    app.driver?.close();
    for (const pid of [app.pid, ...left]) {
      try {
        process.kill(pid, "SIGKILL");
      } catch {
        /* already gone */
      }
    }
    // The next launch must not meet this one's single-instance lock.
    await sleep(500);
  };

  t.after(async () => {
    if (!t.passed) {
      await app.shot(`failed-${t.name.replace(/\W+/g, "-")}`);
      const logs = box.at("data", "logs");
      if (fs.existsSync(logs)) for (const file of fs.readdirSync(logs)) console.log(fs.readFileSync(path.join(logs, file), "utf8").slice(-3000));
    }
    await app.stop();
  });

  if (page) app.ui = await interfaceOf(app);
  return app;
}

const step = (role, name) => (name instanceof RegExp ? { role, match: name.source } : { role, name });

/**
 * The interface, by role and name. A place is a list such as
 * `["dialog", "Add a hook"], ["button", "Save"]`, outermost first.
 */
async function interfaceOf(app) {
  const { driver } = app;
  await until(() => driver.evaluate(() => document.querySelector("nav a") !== null), "the interface", 30_000);
  await driver.evaluate(install);
  const ask = (name, place, extra) => driver.evaluate(([method, steps, more]) => window.__trial[method](steps, more), [name, place.map(([role, label]) => step(role, label)), extra ?? null]);
  const target = (place) => until(() => ask("mark", place), `${JSON.stringify(place.map(([role, label]) => [role, String(label ?? "")]))}`, 45_000);
  const ui = {
    count: (...place) => ask("count", place),
    text: (...place) => ask("text", place),
    value: (...place) => ask("value", place),
    attribute: (attribute, ...place) => ask("attribute", place, attribute),
    names: (...place) => ask("names", place),
    see: (...place) => until(async () => (await ask("count", place)) > 0, `to see ${place.map((each) => each.join(" ")).join(" > ")}`),
    gone: (...place) => until(async () => (await ask("count", place)) === 0, `no more ${place.map((each) => each.join(" ")).join(" > ")}`),
    // Tried again while something is in the way, such as a dialog that is still closing.
    async click(...place) {
      await until(async () => (await driver.click(await target(place)), true), `a click on ${place.join(" > ")}`, 30_000);
    },
    async fill(text, ...place) {
      await until(async () => (await driver.fill(await target(place), text), true), `typing into ${place.join(" > ")}`, 30_000);
    },
    press: (key) => driver.press(key),
    async open(title) {
      await ui.click(["navigation", "Main"], ["link", title]);
      await ui.see(["heading1", title]);
      await until(() => driver.evaluate(() => !document.querySelector('main [role="status"][aria-label^="Loading"]')), `${title} to load`, 45_000);
    },
    errors: async () => [...driver.errors, ...(await driver.evaluate(() => window.__trial.errors))],
  };
  // The welcome is shown once for each data folder.
  await sleep(1000);
  if (await ui.count(["dialog", /Welcome/])) {
    await ui.press("Escape");
    await ui.gone(["dialog", /Welcome/]);
  }
  return ui;
}
