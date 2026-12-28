// Steps that several trials share.
import assert from "node:assert/strict";

import { system } from "./system.mjs";
import { sleep, until } from "./wait.mjs";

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

/**
 * Answers a dialog of the system's own and waits until it has closed. `find`
 * returns its window while it is open. A dialog that is still loading can
 * ignore a press, so it is pressed again while it stays. Typing again would
 * reopen a list of suggestions that the first press for cancelling closed.
 */
export async function answer(find, reply) {
  await sleep(1000);
  let pressed = 0;
  let presses = 0;
  await until(
    async () => {
      const open = await find();
      if (!open) return true;
      if (Date.now() - pressed > 3000) {
        pressed = Date.now();
        await system.answerDialog(open.id, reply.cancel && presses++ > 0 ? { ...reply, text: null } : reply);
      }
      return false;
    },
    "the dialog to close",
    30_000,
  );
}

/** The dialog the app has open, if any. */
export const openDialog = (app) => async () => (await app.windows()).find((window) => window.dialog);

/** `act` saves something to `file`; History then puts the file back as it was. */
export async function savesAndUndoes(app, file, act, expected) {
  const before = app.box.read(file);
  await act();
  await until(() => app.box.read(file).includes(expected), `${expected} in ${file}`);
  const after = app.box.read(file);
  if (file.endsWith("settings.json")) assert.ok(after.includes('"someFutureSetting": { "keep": ["me", "exactly"] }'), "an unknown setting was not kept");
  await app.ui.open("History");
  // The newest change, which is the one just made.
  await app.ui.click(["list", "Changes, newest first"], ["link"]);
  await app.ui.click(["button", "Restore the version before this"]);
  await until(async () => {
    if (app.box.read(file) === before) return true;
    // Undoing a protection weakens it, so that is shown first and asked.
    if (await app.ui.count(["dialog"])) await confirmDialog(app.ui);
    return false;
  }, `${file} as it was before`);
}
