// Closing with text that is not saved, and with a page that no longer runs.
import assert from "node:assert/strict";

import { launch, sandbox } from "../lib/app.mjs";
import { answer, openDialog, openInstructions, question } from "../lib/steps.mjs";
import { system } from "../lib/system.mjs";
import { trial } from "../lib/trial.mjs";
import { sleep, until } from "../lib/wait.mjs";

const typed = "# Half written\n";

async function editor(app) {
  await openInstructions(app);
  await app.ui.fill(typed, ["textbox", "Contents"]);
  return ["textbox", "Contents"];
}

async function form(app) {
  await app.ui.open("MCP servers");
  await app.ui.click(["button", "Add server"]);
  const name = ["textbox", "Name"];
  await app.ui.fill("half-written", ["dialog", "Add an MCP server"], name);
  return name;
}

for (const [kind, write] of [
  ["an editor", editor],
  ["a form", form],
]) {
  trial(`closing with unsaved text in ${kind} asks, keeps it or discards it`, async (t) => {
    const app = await launch(t, sandbox("closing"));
    const field = await write(app);
    const before = await app.ui.value(field);
    await sleep(500);

    await app.closeWindow();
    await app.ui.see(question);
    await app.closeWindow();
    await sleep(5000);
    assert.equal(await app.ui.count(question), 1, "more than one question, or none");
    assert.ok(!(await app.windows()).some((window) => window.dialog), "the system asked although the page answered");

    await app.ui.click(question, ["button", "Keep editing"]);
    await app.ui.gone(question);
    assert.equal(await app.ui.value(field), before);
    assert.ok(await app.running());

    await app.closeWindow();
    await app.ui.click(question, ["button", "Discard changes"]);
    await app.exited();
  });
}

trial("a minimised window comes back to ask about unsaved text", async (t) => {
  const app = await launch(t, sandbox("minimised"));
  await editor(app);
  await sleep(500);
  const { id } = await app.mainWindow();
  await system.minimise(id);
  await until(async () => (await app.mainWindow()).minimised, "the window to be minimised");
  await app.closeWindow();
  await until(async () => !(await app.mainWindow()).minimised, "the window to come back");
  await app.ui.click(question, ["button", "Discard changes"]);
  await app.exited();
});

/** Ends the page's process, as a crash of the web view would. */
async function kill(app) {
  if (app.driver.crash) return app.driver.crash();
  const page = (await app.started()).find((each) => each.name.startsWith("WebKitWebProc"));
  assert.ok(page, "no web process to end");
  process.kill(page.pid, "SIGKILL");
}

trial("the window closes when the page is dead", async (t) => {
  const app = await launch(t, sandbox("dead"));
  await kill(app);
  await sleep(1500);
  await app.closeWindow();
  await app.exited();
});

trial("a dead page with unsaved text is answered for by the system's dialog", async (t) => {
  const app = await launch(t, sandbox("dead-unsaved"));
  await editor(app);
  await sleep(800);
  await kill(app);
  await sleep(1500);
  await app.closeWindow();
  const dialog = await app.dialog("the system's question");
  assert.match(dialog.title, /not responding/);
  await app.shot("not-responding");
  await answer(openDialog(app), { button: "Close anyway" });
  await app.exited();
});
