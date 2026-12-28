// Starting, closing and starting again. These need no way into the page, so
// they run on every system.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

import { APP, OUT, environment, launch, sandbox } from "../lib/app.mjs";
import { answer, openDialog } from "../lib/steps.mjs";
import { system } from "../lib/system.mjs";
import { trial } from "../lib/trial.mjs";
import { sleep, until } from "../lib/wait.mjs";

const mac = process.platform === "darwin";

// On macOS the system starts the web view's processes, not the app, so they are told by being new.
const webKit = async () => (mac ? (await system.processes()).filter((each) => each.name.startsWith("com.apple.WebKit")) : []);

trial("the app starts, shows its window, closes and leaves nothing running", async (t) => {
  const earlier = new Set((await webKit()).map((each) => each.pid));
  const app = await launch(t, sandbox("start"), { page: false });
  await app.mainWindow();
  await sleep(8000);
  assert.ok(await app.running(), "the app ended on its own");
  if (mac) {
    fs.mkdirSync(OUT, { recursive: true });
    execFileSync("screencapture", ["-x", path.join(OUT, "macos-window.png")]);
  }
  const started = [...(await app.started()), ...(await webKit()).filter((each) => !earlier.has(each.pid))];
  assert.ok(started.length > 0, "no process of the web view was found, so nothing would be checked");
  if (!mac) assert.ok((await app.namesFolder()).length > 0, "no process names the trial's folder, so nothing would be checked");
  await app.closeWindow();
  await app.exited();
  await app.nothingLeft(started);
});

// Tauri's own menu would end the program at once, with whatever is typed.
// The app's own asks the window to close, which is where unsaved text is asked
// about (trials/closing, on the systems whose page a driver reaches).
trial("Quit in the app's own menu asks the window to close", { skip: !mac && "only macOS has a menu bar" }, async (t) => {
  const earlier = new Set((await webKit()).map((each) => each.pid));
  const box = sandbox("menu");
  const app = await launch(t, box, { page: false });
  await app.mainWindow();
  await sleep(8000);
  const started = [...(await app.started()), ...(await webKit()).filter((each) => !earlier.has(each.pid))];
  await system.quitFromMenu(app.pid);
  await app.exited();
  const logs = box.at("data", "logs");
  const log = fs.readdirSync(logs).map((file) => fs.readFileSync(path.join(logs, file), "utf8")).join("");
  assert.match(log, /the window was asked to close/, "Quit ended the program without asking the window");
  await app.nothingLeft(started);
});

trial("closing while the app is still starting leaves no process behind", { skip: mac && "quitting needs a finished start on macOS" }, async (t) => {
  const app = await launch(t, sandbox("early"), { page: false });
  await app.mainWindow();
  const started = await app.started();
  await app.closeWindow();
  await app.exited();
  await app.nothingLeft(started);
});

trial("starting it again brings the first window forward and ends the second", { skip: mac && "not run on macOS" }, async (t) => {
  const box = sandbox("second");
  const app = await launch(t, box, { page: false });
  const window = await app.mainWindow();
  await sleep(3000);
  await system.minimise(window.id);
  await until(async () => (await app.mainWindow()).minimised, "the window to be minimised");

  const second = spawn(APP, [], { env: environment(box), stdio: "ignore" });
  t.after(() => second.kill("SIGKILL"));
  await until(() => second.exitCode !== null, "the second start to end");
  await until(async () => !(await app.mainWindow()).minimised, "the first window to come back");
  assert.ok(await app.running());
});

trial("a data folder that cannot be used is explained in a dialog, and the app ends", { skip: mac && "the dialog is not driven on macOS" }, async (t) => {
  const box = sandbox("unusable");
  // A file where the folder should be cannot be written into on any system.
  box.write("not-a-folder", "");
  const app = await launch(t, box, { page: false, env: { CCT_DATA_DIR: box.at("not-a-folder", "data") } });
  const dialog = await app.dialog("the start-up dialog", 30_000);
  assert.match(dialog.title, /could not start/);
  await app.shot("start-up-dialog");
  await answer(openDialog(app), { button: "OK" });
  await app.exited();
});
