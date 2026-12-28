// Files changed outside, copied, exported and chosen in the system's dialogs.
import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";

import { SECRET, launch, sandbox } from "../lib/app.mjs";
import { addProject } from "../lib/steps.mjs";
import { system } from "../lib/system.mjs";
import { sleep, until } from "../lib/wait.mjs";

test("a settings file changed outside shows once the window is used again", async (t) => {
  const box = sandbox("outside");
  const app = await launch(t, box);
  await app.ui.open("Settings");
  await app.ui.fill("model", ["searchbox", "Filter settings"]);
  await until(async () => (await app.ui.value(["textbox", "Model"])) === "opus", "the model");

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
  await until(async () => (await app.ui.value(["textbox", "Model"])) === "haiku", "the new model to show");
});

test("an MCP server is copied to the project without its credential", async (t) => {
  const box = sandbox("copy");
  const app = await launch(t, box);
  await addProject(app);
  await app.ui.open("MCP servers");
  await app.ui.click(["button", "Copy or move tickets"]);
  const dialog = ["dialog", 'Copy the server "tickets"'];
  await app.ui.click(dialog, ["radio", "Project (shared)"]);
  // The first press works out what the copy holds, the second goes on to the review.
  await app.ui.click(dialog, ["button", "Copy server"]);
  await app.ui.see(dialog, ["button", "Review and continue"]);
  await app.ui.click(dialog, ["button", "Review and continue"]);
  await app.ui.click(["dialog", "Review before saving"], ["button", "Copy server"]);
  await until(() => box.read("project/.mcp.json").includes('"tickets"'), "the copy");
  assert.ok(!box.read("project/.mcp.json").includes(SECRET), "the credential went with it");
  assert.ok(box.read("config/.claude.json").includes(SECRET), "the original lost its credential");
});

test("an export is written where the save dialog points, and not at all when cancelled", async (t) => {
  const box = sandbox("export");
  const app = await launch(t, box);
  const target = box.at("exported.json");
  await app.ui.open("Preferences");

  await app.ui.click(["button", "Export…"]);
  const dialog = await app.dialog("the save dialog");
  await app.shot("save-dialog");
  await sleep(1000);
  await system.answerDialog(dialog.id, { cancel: true, button: "Cancel" });
  await until(async () => !(await app.windows()).some((window) => window.dialog), "the dialog to close");
  assert.ok(!fs.existsSync(target));
  assert.equal(await app.ui.count(["alert"]), 0);

  await app.ui.click(["button", "Export…"]);
  await app.dialog("the save dialog");
  await sleep(1000);
  // A dialog that is still loading can ignore the press, so it is pressed again while it is open.
  let pressed = 0;
  await until(
    async () => {
      if (fs.existsSync(target)) return JSON.parse(fs.readFileSync(target, "utf8"));
      const open = (await app.windows()).find((window) => window.dialog);
      if (open && Date.now() - pressed > 3000) {
        pressed = Date.now();
        await system.answerDialog(open.id, { text: target, button: "Save" });
      }
      if (!open && Date.now() - pressed > 5000) throw new Error(`the dialog closed; the page says: ${await app.ui.text(["main"])}`.slice(0, 200));
      return false;
    },
    "the exported file",
    30_000,
  );
});

test("a project folder is chosen in the folder dialog, or the choice is cancelled", async (t) => {
  const box = sandbox("folder");
  const app = await launch(t, box);
  await app.ui.open("Projects");

  await app.ui.click(["button", /Browse/]);
  let dialog = await app.dialog("the folder dialog");
  await sleep(1000);
  await system.answerDialog(dialog.id, { cancel: true, button: "Cancel" });
  await until(async () => !(await app.windows()).some((window) => window.dialog), "the dialog to close");
  assert.equal(await app.ui.count(["button", /^Rename /]), 0);
  // GTK's folder chooser does not answer typed keys once a path is in its box.
  if (process.platform === "linux") return;

  await app.ui.click(["button", /Browse/]);
  dialog = await app.dialog("the folder dialog");
  await app.shot("folder-dialog");
  await sleep(1000);
  await system.answerDialog(dialog.id, { text: box.project });
  // Windows' folder dialog only opens a typed folder at first; its button then chooses it.
  await sleep(2000);
  const still = (await app.windows()).find((window) => window.dialog);
  if (still) await system.answerDialog(still.id, { button: "Select Folder" });
  await app.ui.see(["button", /^Project: project/]);
});
