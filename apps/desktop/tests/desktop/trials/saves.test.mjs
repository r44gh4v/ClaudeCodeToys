// One save on every page that saves, checked in the file on disk, and its undo.
import assert from "node:assert/strict";

import { launch, sandbox } from "../lib/app.mjs";
import { addProject, openInstructions, savesAndUndoes } from "../lib/steps.mjs";
import { trial } from "../lib/trial.mjs";
import { until } from "../lib/wait.mjs";

const SETTINGS = "config/settings.json";
// The window asks about a change that lets Claude Code do more, a hook by naming
// what it will do by itself, and calls any other change a review.
const review = ["dialog", /^(Review before saving|Save this with less protection\?|Let a hook run this command by itself\?)$/];

/** Ticks "I understand" when the review asks for it, then confirms. */
async function confirm(ui, label) {
  await ui.see(review);
  if (await ui.count(review, ["checkbox"])) await ui.click(review, ["checkbox"]);
  await ui.click(review, ["button", label]);
}

trial("every page that writes Claude Code's files saves, and History undoes it", async (t) => {
  const box = sandbox("saves");
  const app = await launch(t, box);
  const { ui } = app;
  await addProject(app);

  await t.test("Claude settings", () =>
    savesAndUndoes(app, SETTINGS, async () => {
      await ui.open("Claude settings");
      await ui.fill("fast mode", ["searchbox", "Filter settings"]);
      // The list follows a moment after the last key. A click before that lands on a row that moves away.
      await until(async () => (await ui.attribute("data-applied", ["searchbox", "Filter settings"])) === "fast mode", "the filtered settings");
      await ui.click(["switch", "Fast mode"]);
    }, '"fastMode": true'));

  await t.test("Permissions", () =>
    savesAndUndoes(app, SETTINGS, async () => {
      await ui.open("Permissions");
      await ui.click(["radio", "Block"]);
      await ui.fill("Read(./private/**)", ["textbox", "Rule"]);
      await ui.click(["button", "Add rule"]);
    }, "Read(./private/**)"));

  await t.test("Instructions", () =>
    savesAndUndoes(app, "config/CLAUDE.md", async () => {
      await openInstructions(app);
      await ui.fill("# My rules\n\n- Be kind.\n- Be brief.\n", ["textbox", "Contents"]);
      await ui.click(["button", "Save"]);
    }, "Be brief"));

  await t.test("Status line", () =>
    savesAndUndoes(app, SETTINGS, async () => {
      await ui.open("Status line");
      await ui.click(["main"], ["button", "Set up a status line"]);
      const form = ["dialog", "Set up a status line"];
      await ui.fill("~/.claude/statusline.sh", form, ["textbox", "Status line command"]);
      await ui.click(form, ["button", "Review and save"]);
      await confirm(ui, "Save status line");
    }, "statusline.sh"));

  for (const [page, list, name, file] of [
    ["Skills and commands", "Skills and commands", /^review/, "config/skills/review/SKILL.md"],
    ["Agents", "Agents", /^helper/, "config/agents/helper.md"],
  ]) {
    await t.test(page, () =>
      savesAndUndoes(app, file, async () => {
        await ui.open(page);
        await ui.click(["navigation", list], ["button", name]);
        await ui.see(["textbox", "The whole file"]);
        await ui.fill(`${box.read(file)}Added in a trial.\n`, ["textbox", "The whole file"]);
        await ui.click(["main"], ["button", "Save"]);
      }, "Added in a trial."));
  }

  await t.test("Hooks", () =>
    savesAndUndoes(app, SETTINGS, async () => {
      await ui.open("Hooks");
      await ui.click(["button", "Change, duplicate or remove this PostToolUse hook"]);
      await ui.click(["menuitem", "Change"]);
      const form = ["dialog", "Change a hook"];
      await ui.fill("Edit|Write", form, ["textbox", "Only for (optional)"]);
      await ui.click(form, ["button", "Review and save"]);
      await confirm(ui, "Save hook");
    }, '"Edit|Write"'));

  await t.test("MCP servers", () =>
    savesAndUndoes(app, "project/.mcp.json", async () => {
      await ui.open("MCP servers");
      await ui.click(["button", "files"]);
      await ui.click(["button", "Change files"]);
      const form = ["dialog", 'Change the server "files"'];
      await ui.fill("./manuals", form, ["textbox", "Arguments, one per line"]);
      await ui.click(form, ["button", "Review and save"]);
      await confirm(ui, "Save server");
    }, "./manuals"));

  await t.test("Plugins", () =>
    savesAndUndoes(app, SETTINGS, async () => {
      await ui.open("Plugins");
      await ui.click(["switch", "Turn formatter on or off"]);
    }, '"formatter@shop": false'));

  await t.test("Profiles (applying one)", () =>
    savesAndUndoes(app, SETTINGS, async () => {
      await ui.open("Profiles");
      await ui.click(["navigation", "Profiles"], ["link", /Fewer prompts for edits/]);
      await ui.click(["button", "Review and apply"]);
      await ui.see(["dialog"], ["button", "Apply profile"]);
      if (await ui.count(["dialog"], ["checkbox"])) await ui.click(["dialog"], ["checkbox"]);
      await ui.click(["dialog"], ["button", "Apply profile"]);
    }, "acceptEdits"));

  assert.deepEqual(await ui.errors(), []);
});

trial("what the app keeps for itself is still there after a restart", async (t) => {
  const box = sandbox("own-data");
  let app = await launch(t, box);
  await addProject(app);

  await app.ui.open("Profiles");
  await app.ui.click(["button", "New profile"]);
  await app.ui.fill("Trial profile", ["main"], ["textbox", "Name"]);
  await app.ui.click(["button", "Save profile"]);
  // Saved, it opens under its own name. A narrow window shows it in place of the list.
  await app.ui.see(["heading", "Trial profile"]);

  await app.ui.open("Launch options");
  await app.ui.click(["button", "Save these choices"]);
  await app.ui.fill("Trial command", ["textbox", "Name for these choices"]);
  await app.ui.click(["main"], ["button", "Save"]);
  await app.ui.see(["button", "Use Trial command"]);

  await app.ui.open("Settings");
  await app.ui.click(["radio", "Dark"]);
  await until(async () => (await app.ui.attribute("aria-checked", ["radio", "Dark"])) === "true", "the dark mode");

  await app.closeWindow();
  await app.exited();
  app = await launch(t, box);
  await app.ui.open("Projects");
  await app.ui.see(["button", /^More for project$/]);
  await app.ui.open("Profiles");
  await app.ui.see(["navigation", "Profiles"], ["link", /Trial profile/]);
  await app.ui.open("Launch options");
  await app.ui.see(["button", "Use Trial command"]);
  await app.ui.open("Settings");
  assert.equal(await app.ui.attribute("aria-checked", ["radio", "Dark"]), "true");
});
