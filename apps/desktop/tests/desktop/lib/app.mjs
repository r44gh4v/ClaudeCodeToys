// One run of the real app against throwaway folders: its own configuration,
// data, home, project and a stand-in for `claude`.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { cdpDriver, startWebkitDriver, webkitDriver } from "./driver.mjs";
import { install } from "./page.mjs";
import { alive, descendants, processOf, startedBy, system } from "./system.mjs";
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
  // An installed plugin, as Claude Code records one.
  const plugin = at("config/plugins/cache/shop/formatter/1.0.0");
  fs.mkdirSync(path.join(plugin, ".claude-plugin"), { recursive: true });
  fs.writeFileSync(path.join(plugin, ".claude-plugin", "plugin.json"), JSON.stringify({ name: "formatter", version: "1.0.0", description: "Formats files" }));
  const record = { scope: "user", installPath: plugin, version: "1.0.0", installedAt: "2026-01-01T00:00:00.000Z" };
  fs.writeFileSync(at("config/plugins/installed_plugins.json"), JSON.stringify({ version: 2, plugins: { "formatter@shop": [record] } }, null, 2));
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
  if (page && process.platform === "darwin") throw new Error("no driver reaches the web view on macOS: only trials that need no page run there");
  if (process.platform === "linux" && !process.env.CCT_VIRTUAL_SCREEN) throw new Error("these trials type and press keys: run them through on-virtual-screen.sh inside xvfb-run (docs/testing/desktop.md)");
  const env = environment(box, changes);
  const app = { box, code: undefined, driver: undefined, pid: undefined };
  const debugPort = ++port;
  const viaDriver = page && process.platform === "linux";
  if (page && !viaDriver) env.CCT_WEBVIEW_DEBUG_PORT = String(debugPort);
  const child = viaDriver ? startWebkitDriver(env, debugPort) : spawn(APP, args, { env, cwd: box.project, stdio: "ignore" });
  // Looked up at once: later the id alone could belong to somebody else's program.
  const begun = processOf(child.pid).catch(() => undefined);

  app.running = async () => (viaDriver ? (await alive([app.process])).length > 0 : app.code === undefined);
  app.windows = () => system.windows(app.pid);
  app.mainWindow = () => until(async () => (await app.windows()).find((window) => window.title === "ClaudeCodeToys" && !window.dialog), "the app's window", 30_000);
  app.dialog = (what = "a dialog of the system's own", timeout = 20_000) => until(async () => (await app.windows()).find((window) => window.dialog), what, timeout);
  app.closeWindow = async () => system.close((await app.mainWindow()).id);
  app.exited = async (timeout = 15_000) => {
    await until(async () => !(await app.running()), "the app to end", timeout);
    return app.code;
  };
  // The driver has the trial's folders too, and ends with the trial instead.
  const namesFolder = async () => (system.using ? (await system.using(box.folder)).filter((pid) => !viaDriver || pid !== child.pid) : []);
  /** None of these is left, nor, once the app has ended, any other process with this trial's folders. */
  app.nothingLeft = async (processes) => {
    let left = [];
    await until(
      async () => {
        left = (await alive(processes)).map((each) => `${each.name} ${each.pid}`);
        if (!(await app.running())) left.push(...(await namesFolder()));
        return left.length === 0;
      },
      "everything the app started to end",
      // On macOS WebKit gives its processes ten seconds to end by themselves before it stops them.
      process.platform === "darwin" ? 40_000 : 10_000,
    ).catch((error) => {
      throw new Error(`${error.message}; left: ${left.join(", ")}`);
    });
  };
  /** What the app itself has started so far. */
  app.started = async () => {
    const own = app.process ?? (await begun);
    return own ? descendants(own) : [];
  };
  /** Processes that carry this trial's folders: the web view's among them. */
  app.namesFolder = namesFolder;
  app.shot = async (name) => {
    fs.mkdirSync(OUT, { recursive: true });
    if (app.driver) await app.driver.screenshot(path.join(OUT, `${name}.png`)).catch(() => {});
  };
  app.stop = async () => {
    const own = [await begun, app.process].filter(Boolean);
    const all = await system.processes().catch(() => []);
    app.driver?.close();
    const left = (await alive([...own, ...own.flatMap((root) => startedBy(root, all))]).catch(() => [])).map((each) => each.pid);
    for (const pid of new Set([...left, ...(await namesFolder().catch(() => []))])) {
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

  // From here on a failure ends in the clean-up above.
  if (viaDriver) {
    app.driver = await webkitDriver(APP, child, debugPort);
    const host = await begun;
    app.process = await until(async () => (await descendants(host)).find((each) => each.name === "ClaudeCodeToys"), "the app's process");
    app.pid = app.process.pid;
  } else {
    child.on("exit", (code, signal) => (app.code = code ?? signal));
    app.pid = child.pid;
    if (page) app.driver = await cdpDriver(debugPort);
  }
  if (page) app.ui = await interfaceOf(app);
  return app;
}

const step = (role, name) => (name instanceof RegExp ? { role, match: name.source, flags: name.flags } : { role, name });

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
    /**
     * Shows the pages and opens every folded group, so that each page can be
     * seen. In a window too narrow for the sidebar, as a zoomed one is, the
     * pages are a drawer behind the Menu button.
     */
    async unfold() {
      const listed = async () => (await ui.count(["navigation", "Main"], ["link"])) > 0;
      await until(async () => (await listed()) || (await ui.count(["button", "Menu"])) > 0, "the pages, or the Menu button");
      if (!(await listed())) await ui.click(["button", "Menu"]);
      await ui.see(["navigation", "Main"], ["link"]);
      await driver.evaluate(() => {
        for (const head of document.querySelectorAll('nav[aria-label="Main"] button[aria-expanded="false"]')) head.click();
      });
    },
    async open(title) {
      await ui.unfold();
      await ui.click(["navigation", "Main"], ["link", title]);
      await ui.see(["heading1", title]);
      // The drawer and its veil lie over the page until they have gone.
      await until(() => driver.evaluate(() => !document.querySelector('[data-drawer], [data-slot="dialog-overlay"]')), "the drawer to close");
      await until(() => driver.evaluate(() => !document.querySelector('main [role="status"][aria-label^="Loading"]')), `${title} to load`, 45_000);
    },
    errors: async () => [...driver.errors, ...(await driver.evaluate(() => window.__trial.errors))],
  };
  // The welcome is shown once for each data folder, and only after the app has
  // looked that up. The same question is asked here to know whether it will come.
  await driver.evaluate(() => {
    const call = (cmd) => window.__TAURI_INTERNALS__.invoke("cct_call", { request: { cmd, args: null } });
    Promise.all([call("prefs_all"), call("database_status")]).then(
      ([prefs, database]) => (window.__trial.welcome = !prefs.some((pref) => pref.key === "welcome") && !database.problem ? "comes" : "stays away"),
      (error) => (window.__trial.welcome = `cannot tell: ${JSON.stringify(error)}`),
    );
  });
  const welcome = await until(() => driver.evaluate(() => window.__trial.welcome), "the answer whether the welcome is shown", 45_000);
  assert.match(welcome, /^(comes|stays away)$/);
  if (welcome === "comes") {
    const shown = async () => (await ui.count(["dialog", /Welcome/])) > 0;
    await until(shown, "the welcome", 45_000);
    // It is seen a moment before it listens to the keyboard, so Escape is pressed until it has gone.
    await until(async () => {
      if (!(await shown())) return true;
      await ui.press("Escape");
      await sleep(400);
      return false;
    }, "the welcome to close");
  }
  return ui;
}
