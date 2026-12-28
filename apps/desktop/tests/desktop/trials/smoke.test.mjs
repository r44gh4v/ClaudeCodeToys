// Starting, closing and starting again. These need no way into the page, so
// they run on every system.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";

import { APP, OUT, environment, launch, sandbox } from "../lib/app.mjs";
import { sleep, until } from "../lib/wait.mjs";

const mac = process.platform === "darwin";

test("the app starts, shows its window, closes and leaves nothing running", async (t) => {
  const app = await launch(t, sandbox("start"), { page: false });
  await app.mainWindow();
  await sleep(8000);
  assert.ok(await app.running(), "the app ended on its own");
  if (mac) {
    fs.mkdirSync(OUT, { recursive: true });
    execFileSync("screencapture", ["-x", path.join(OUT, "macos-window.png")]);
  }
  const started = await app.started();
  await app.closeWindow();
  await app.exited();
  await app.nothingLeft(started);
});

test("closing while the app is still starting leaves no process behind", { skip: mac && "quitting needs a finished start on macOS" }, async (t) => {
  const app = await launch(t, sandbox("early"), { page: false });
  await app.mainWindow();
  const started = await app.started();
  await app.closeWindow();
  await app.exited();
  await app.nothingLeft(started);
});

test("starting it again brings the first window forward and ends the second", { skip: mac && "not run on macOS" }, async (t) => {
  const box = sandbox("second");
  const app = await launch(t, box, { page: false });
  const window = await app.mainWindow();
  await sleep(3000);
  await (await import("../lib/system.mjs")).system.minimise(window.id);
  await until(async () => (await app.mainWindow()).minimised, "the window to be minimised");

  const second = spawn(APP, [], { env: environment(box), stdio: "ignore" });
  t.after(() => second.kill("SIGKILL"));
  await until(() => second.exitCode !== null, "the second start to end");
  await until(async () => !(await app.mainWindow()).minimised, "the first window to come back");
  assert.ok(await app.running());
});

test("a data folder that cannot be used is explained in a dialog, and the app ends", { skip: mac && "the dialog is not driven on macOS" }, async (t) => {
  const box = sandbox("unusable");
  // A file where the folder should be cannot be written into on any system.
  box.write("not-a-folder", "");
  const app = await launch(t, box, { page: false, env: { CCT_DATA_DIR: box.at("not-a-folder", "data") } });
  const dialog = await app.dialog("the start-up dialog", 30_000);
  assert.match(dialog.title, /could not start/);
  await app.shot("start-up-dialog");
  const { system } = await import("../lib/system.mjs");
  await system.answerDialog(dialog.id, { button: "OK" });
  await app.exited();
});
