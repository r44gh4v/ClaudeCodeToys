// Files changed outside, copied, exported and chosen in the system's dialogs.
import assert from "node:assert/strict";
import fs from "node:fs";

import { SECRET, launch, sandbox } from "../lib/app.mjs";
import { addProject, answer, openDialog } from "../lib/steps.mjs";
import { system } from "../lib/system.mjs";
import { trial } from "../lib/trial.mjs";
import { sleep, until } from "../lib/wait.mjs";

trial("a settings file changed outside shows once the window is used again", async (t) => {
  const box = sandbox("outside");
  const app = await launch(t, box);
  await app.ui.open("Claude settings");
  await app.ui.fill("model", ["searchbox", "Filter settings"]);
  const model = async () => (await app.ui.text(["combobox", "Default model"]))?.trim().toLowerCase();
  await until(async () => (await model()) === "opus", "the model");

  await app.driver.evaluate(() => window.addEventListener("focus", () => (window.__focused = true)));
  const { id } = await app.mainWindow();
  await system.minimise(id);
  await sleep(1000);
  box.write("config/settings.json", box.read("config/settings.json").replace('"opus"', '"haiku"'));
  await system.restore(id);
  const focused = () => app.driver.evaluate(() => window.__focused === true);
  // Windows gives the focus to no window on a desktop nobody is using, which
  // GitHub's runners and hidden desktops are. The virtual screen on Linux does.
  await until(focused, "the focus", 10_000).catch(() => {});
  if (!(await focused())) {
    if (process.platform === "win32") return t.skip("this desktop gives no window the focus");
    assert.fail("the window never got the focus back");
  }
  await until(async () => (await model()) === "haiku", "the new model to show");
});

trial("an MCP server is copied to the project without its credential", async (t) => {
  const box = sandbox("copy");
  const app = await launch(t, box);
  await addProject(app);
  await app.ui.open("MCP servers");
  await app.ui.click(["button", "tickets"]);
  await app.ui.click(["button", "Copy or move tickets"]);
  const dialog = ["dialog", 'Copy the server "tickets"'];
  await app.ui.click(dialog, ["radio", /^Everyone on /]);
  // The first press works out what the copy holds, the second goes on to the review.
  await app.ui.click(dialog, ["button", "Copy server"]);
  await app.ui.see(dialog, ["button", "Review and continue"]);
  await app.ui.click(dialog, ["button", "Review and continue"]);
  await app.ui.click(["dialog", "Review before saving"], ["button", "Copy server"]);
  await until(() => box.read("project/.mcp.json").includes('"tickets"'), "the copy");
  assert.ok(!box.read("project/.mcp.json").includes(SECRET), "the credential went with it");
  assert.ok(box.read("config/.claude.json").includes(SECRET), "the original lost its credential");
});

trial("an export is written where the save dialog points, and not at all when cancelled", async (t) => {
  const box = sandbox("export");
  const app = await launch(t, box);
  const target = box.at("exported.json");
  await app.ui.open("Settings");

  await app.ui.click(["button", "Export"]);
  await app.dialog("the save dialog");
  await app.shot("save-dialog");
  // The place is typed first, so that a file written in spite of the cancelling is noticed.
  await answer(openDialog(app), { text: target, cancel: true, button: "Cancel" });
  await sleep(1500);
  assert.ok(!fs.existsSync(target), "a cancelled export was written");
  const says = (text) => app.driver.evaluate((part) => document.body.textContent.includes(part), text);
  assert.equal(await says("Saved your preferences"), false, "a cancelled export is called saved");
  assert.equal(await app.ui.count(["alert"]), 0);

  await app.ui.click(["button", "Export"]);
  await app.dialog("the save dialog");
  await answer(openDialog(app), { text: target, button: "Save" });
  await until(() => fs.existsSync(target) && JSON.parse(fs.readFileSync(target, "utf8")), "the exported file");
  await until(() => says("Saved your preferences"), "the message that it was saved");
});

trial("a project folder is chosen in the folder dialog, or the choice is cancelled", async (t) => {
  const box = sandbox("folder");
  const app = await launch(t, box);
  await app.ui.open("Projects");

  await app.ui.click(["button", /Browse/]);
  await app.dialog("the folder dialog");
  await answer(openDialog(app), { cancel: true, button: "Cancel" });
  assert.equal(await app.ui.count(["button", /^More for /]), 0);
  // GTK's folder chooser does not answer typed keys once a path is in its box.
  if (process.platform === "linux") return;

  await app.ui.click(["button", /Browse/]);
  const dialog = await app.dialog("the folder dialog");
  await app.shot("folder-dialog");
  await sleep(1000);
  await system.answerDialog(dialog.id, { text: box.project });
  // Windows' folder dialog only opens a typed folder at first; its button then chooses it.
  await answer(openDialog(app), { button: "Select Folder" });
  await app.ui.see(["button", /^Project: project/]);
});
