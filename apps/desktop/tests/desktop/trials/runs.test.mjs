// The run dialog with a real process behind it.
import assert from "node:assert/strict";

import { launch, sandbox } from "../lib/app.mjs";
import { alive, system } from "../lib/system.mjs";
import { trial } from "../lib/trial.mjs";
import { sleep, until } from "../lib/wait.mjs";

async function addMarketplace(app, source) {
  await app.ui.open("Plugins");
  await app.ui.fill(source, ["textbox", "Marketplace to add"]);
  await app.ui.click(["button", "Add marketplace"]);
  const dialog = ["dialog", `Adding the marketplace ${source}`];
  await app.ui.see(dialog, ["log", "Command output"]);
  return dialog;
}

/** The stand-in and the program it started, once both have said who they are. */
async function started(box) {
  const pids = await until(() => box.exists("state/pids") && box.read("state/pids").trim().split("\n").map(Number), "the command to start");
  const both = (await system.processes()).filter((each) => pids.includes(each.pid));
  assert.equal(both.length, 2, "the command and the program it started");
  return both;
}

trial("Escape leaves a running command alone; Cancel ends it and everything it started", async (t) => {
  const box = sandbox("cancel");
  const app = await launch(t, box);
  const dialog = await addMarketplace(app, "example/never-answers");
  const command = await started(box);
  await app.ui.press("Escape");
  await sleep(500);
  assert.equal(await app.ui.count(dialog), 1, "Escape closed the dialog");
  assert.equal((await alive(command)).length, 2, "Escape ended the command");

  await app.ui.click(dialog, ["button", "Cancel command"]);
  await app.ui.see(dialog, ["alert", /You stopped this command/]);
  await app.nothingLeft(command);
  // Once it has ended, Escape closes the dialog.
  await app.ui.press("Escape");
  await app.ui.gone(dialog);
});

trial("closing the window ends a running command and everything it started", async (t) => {
  const box = sandbox("close-running");
  const app = await launch(t, box);
  await addMarketplace(app, "example/never-answers");
  const command = await started(box);
  await app.closeWindow();
  await app.exited();
  await app.nothingLeft(command);
});

trial("a flood of output arrives complete and in order, from the very start", async (t) => {
  const app = await launch(t, sandbox("flood"));
  for (const round of [1, 2, 3]) {
    const dialog = await addMarketplace(app, "example/floods");
    await app.ui.see(dialog, ["button", "Close"]);
    const lines = await app.driver.evaluate(() => [...document.querySelector('[role="log"]').children].map((line) => line.textContent));
    assert.equal(await app.ui.count(dialog, ["alert"]), 0, `round ${round}: ${await app.ui.text(dialog, ["alert"])}`);
    assert.equal(lines.length, 4000, `round ${round}: lines shown`);
    lines.forEach((line, index) => assert.equal(line, `line ${index + 1}`, `round ${round}`));
    await app.ui.press("Escape");
    await app.ui.gone(dialog);
  }
});
