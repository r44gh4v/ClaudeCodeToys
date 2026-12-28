// Steps that several trials share.
import assert from "node:assert/strict";

import { until } from "./wait.mjs";

/** Adds the sandbox's project through the Projects page, which makes it the active one. */
export async function addProject(app) {
  await app.ui.open("Projects");
  await app.ui.fill(app.box.project, ["textbox", "Project folder path"]);
  await app.ui.click(["main"], ["button", "Add"]);
  await app.ui.see(["button", /^Project: (?!No project)/]);
}

export async function openInstructions(app) {
  await app.ui.open("Instructions");
  await app.ui.click(["navigation", "Instructions"], ["button", /CLAUDE\.md/]);
  await app.ui.see(["textbox", "Contents"]);
}

/** Confirms whatever review is open, ticking "I understand" when it asks. */
export async function confirmDialog(ui) {
  if ((await ui.attribute("aria-checked", ["dialog"], ["checkbox"])) === "false") await ui.click(["dialog"], ["checkbox"]);
  const names = await ui.names(["dialog"], ["button"]);
  const yes = names.find((name) => /^(Restore|Undo|Save|Apply|Turn)/.test(name));
  if (yes) await ui.click(["dialog"], ["button", yes]);
}

export const question = ["alertdialog"];

/** `act` saves something to `file`; History then puts the file back as it was. */
export async function savesAndUndoes(app, file, act, expected) {
  const before = app.box.read(file);
  await act();
  await until(() => app.box.read(file).includes(expected), `${expected} in ${file}`);
  const after = app.box.read(file);
  if (file.endsWith("settings.json")) assert.ok(after.includes('"someFutureSetting": { "keep": ["me", "exactly"] }'), "an unknown setting was not kept");
  await app.ui.open("History");
  await app.ui.click(["button", "Restore the version before this"]);
  await until(async () => {
    if (app.box.read(file) === before) return true;
    // Undoing a protection weakens it, so that is shown first and asked.
    if (await app.ui.count(["dialog"])) await confirmDialog(app.ui);
    return false;
  }, `${file} as it was before`);
}
