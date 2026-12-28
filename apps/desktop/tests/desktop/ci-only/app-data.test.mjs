// What the app does with its real data folder: taking over the one an earlier
// version used, and removing everything. These work on the folders of the
// signed-in account, so they run only on GitHub's machines, which are thrown
// away afterwards, and only when asked for.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawn } from "node:child_process";

import { launch, sandbox } from "../lib/app.mjs";
import { addProject, answer } from "../lib/steps.mjs";
import { system } from "../lib/system.mjs";
import { trial } from "../lib/trial.mjs";
import { until } from "../lib/wait.mjs";

const allowed = process.env.GITHUB_ACTIONS === "true" && process.env.RUNNER_ENVIRONMENT === "github-hosted" && process.env.CCT_DESTRUCTIVE_TRIALS === "1";
if (!allowed) throw new Error("refusing to run: these trials remove the app's real data and run only on GitHub's machines (GITHUB_ACTIONS, RUNNER_ENVIRONMENT=github-hosted and CCT_DESTRUCTIVE_TRIALS=1)");

const windows = process.platform === "win32";
const ID = "io.github.r44gh4v.claudecodetoys";
const home = os.homedir();
const current = windows ? path.join(process.env.LOCALAPPDATA, ID) : path.join(home, ".local/share", ID);
const earlier = windows ? path.join(process.env.APPDATA, ID) : null;
const cache = windows ? null : path.join(home, ".cache", ID);
const claude = path.join(home, ".claude");
const DATABASE = "claudecodetoys.db";

/** The app with its real folders: nothing about where its data lives is set. */
const real = { CCT_DATA_DIR: undefined, ...(!windows && { HOME: home, XDG_DATA_HOME: undefined, XDG_CACHE_HOME: undefined, XDG_CONFIG_HOME: undefined }) };

// The web view's processes hold their files a moment longer than the app runs.
const remove = (folder) => fs.rmSync(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 500 });

function clear() {
  for (const folder of [current, earlier, cache]) if (folder) remove(folder);
}

/** Every file below a folder with a digest of its content. */
function contents(folder) {
  return fs
    .readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => path.join(entry.parentPath, entry.name))
    .sort()
    .map((file) => `${path.relative(folder, file)} ${createHash("sha256").update(fs.readFileSync(file)).digest("hex")}`);
}

/** Claude Code's own folder beside the app's, which nothing here may touch. */
function claudeFolder() {
  fs.mkdirSync(path.join(claude, "skills/mine"), { recursive: true });
  fs.writeFileSync(path.join(claude, "settings.json"), '{ "model": "opus" }\n');
  fs.writeFileSync(path.join(claude, "skills/mine/SKILL.md"), "Mine.\n");
  return contents(claude);
}

/** A data folder as an earlier version left it, with a database holding a project. */
async function earlierData(t) {
  clear();
  const box = sandbox("earlier");
  const app = await launch(t, box, { env: { ...real, CCT_DATA_DIR: earlier } });
  await addProject(app);
  const started = await app.started();
  await app.closeWindow();
  await app.exited();
  assert.ok(fs.existsSync(path.join(earlier, DATABASE)));
  // Earlier versions kept the web view's files elsewhere. Its processes write
  // there a moment longer than the app runs, so they must have ended first.
  await app.nothingLeft(started);
  remove(path.join(earlier, "webview"));
  return box;
}

async function projectIsThere(t, box) {
  const app = await launch(t, box, { env: real });
  await app.ui.open("Projects");
  await app.ui.see(["button", /^Rename project$/]);
  const started = await app.started();
  await app.closeWindow();
  await app.exited();
  await app.nothingLeft(started);
  assert.ok(fs.existsSync(path.join(current, DATABASE)), "the database is not in the new place");
  assert.ok(!fs.existsSync(path.join(earlier, DATABASE)), "the old database is still there");
}

trial("an earlier data folder with a real database moves to the new place", { skip: !windows && "only Windows had an earlier place" }, async (t) => {
  await projectIsThere(t, await earlierData(t));
});

trial("a move that stopped half way is finished on the next start", { skip: !windows && "only Windows had an earlier place" }, async (t) => {
  const box = await earlierData(t);
  remove(current);
  fs.mkdirSync(current, { recursive: true });
  // What an interrupted copy leaves: part of the database, and a stale log.
  fs.writeFileSync(path.join(current, `${DATABASE}.moving`), "part of a copy");
  fs.writeFileSync(path.join(current, `${DATABASE}-wal`), "a stale log");
  await projectIsThere(t, box);
  assert.ok(!fs.existsSync(path.join(current, `${DATABASE}.moving`)));
});

/** Asks for the removal and returns once the app that was asked has ended. */
async function removeAppData(app) {
  await app.ui.open("Appearance");
  await app.ui.click(["button", "Remove app data…"]);
  await app.ui.click(["alertdialog"], ["button", "Remove and close"]);
  await until(async () => !(await app.running()), "the app to end", 30_000);
}

const appProcesses = async () => (await system.processes()).filter((each) => each.name.startsWith("ClaudeCodeToys"));

trial("Remove app data removes everything of the app's and nothing of Claude Code's", async (t) => {
  clear();
  const before = claudeFolder();
  const app = await launch(t, sandbox("remove"), { env: { ...real, CLAUDE_CONFIG_DIR: claude } });
  await addProject(app);
  assert.ok(fs.existsSync(path.join(current, DATABASE)));
  await removeAppData(app);
  // A second run of the program does the removing, after the first has ended.
  await until(async () => (await appProcesses()).length === 0, "the removal to finish", 30_000);
  const left = [current, earlier, cache].filter((folder) => folder && fs.existsSync(folder));
  assert.deepEqual(left.map((folder) => [folder, ...contents(folder)]), []);
  assert.deepEqual(contents(claude), before);
});

/** Makes one thing in the data folder impossible to delete. */
async function hold(t) {
  const stuck = path.join(current, "held");
  if (windows) {
    fs.writeFileSync(stuck, "held open");
    const holder = spawn("powershell", ["-NoProfile", "-Command", `$f = [IO.File]::Open('${stuck}', 'Open', 'Read', 'None'); 'held'; Start-Sleep 300`], { stdio: ["ignore", "pipe", "inherit"] });
    t.after(() => holder.kill());
    await new Promise((resolve) => holder.stdout.once("data", resolve));
    return;
  }
  fs.mkdirSync(stuck);
  fs.writeFileSync(path.join(stuck, "file"), "");
  fs.chmodSync(stuck, 0o500);
  t.after(() => fs.existsSync(stuck) && fs.chmodSync(stuck, 0o700));
}

trial("when something cannot be removed, a dialog says what is left", async (t) => {
  clear();
  const before = claudeFolder();
  const app = await launch(t, sandbox("stuck"), { env: { ...real, CLAUDE_CONFIG_DIR: claude } });
  await hold(t);
  await removeAppData(app);
  const purge = await until(async () => (await appProcesses())[0], "the removing run");
  // The removing run can own other windows of no interest before the dialog.
  const dialog = async () => (await system.windows(purge.pid)).find((window) => window.title === "ClaudeCodeToys");
  await until(dialog, "the failure dialog", 60_000);
  await answer(dialog, { button: "OK" });
  await until(async () => (await appProcesses()).length === 0, "the removing run to end");
  assert.ok(fs.existsSync(path.join(current, "held")));
  assert.deepEqual(contents(claude), before);
});
