// Every page, the keyboard, zoom and a database that cannot be used.
import assert from "node:assert/strict";

import { launch, sandbox } from "../lib/app.mjs";
import { trial } from "../lib/trial.mjs";
import { until } from "../lib/wait.mjs";

trial("every page opens without an error", async (t) => {
  const app = await launch(t, sandbox("pages"));
  await app.ui.unfold();
  const titles = await app.ui.names(["navigation", "Main"], ["link"]);
  assert.ok(titles.length >= 18, `only ${titles.join(", ")}`);
  for (const title of titles) {
    await app.ui.open(title);
    assert.deepEqual(await app.ui.errors(), [], `errors on ${title}`);
    assert.equal(await app.ui.text(["main"], ["[data-failed]"]), null, `${title} could not be shown`);
    assert.equal(await app.ui.count(["main"], ["alert", /could not|went wrong/i]), 0, `${title} says something failed`);
  }
});

trial("one setting is saved with the keyboard alone", async (t) => {
  const box = sandbox("keyboard");
  const app = await launch(t, box);
  const { ui, driver } = app;
  // A row's name opens its details and comes first, so a control is asked for by what it is too.
  const tabTo = async (pattern, role) => {
    for (let presses = 0; presses < 250; presses++) {
      const focused = await driver.evaluate(() => window.__trial.focused());
      if (focused && pattern.test(focused.name) && (!role || focused.role === role)) return;
      await ui.press("Tab");
    }
    throw new Error(`Tab never reached ${pattern}`);
  };
  await tabTo(/^Claude settings$/);
  await ui.press("Enter");
  await ui.see(["heading1", "Claude settings"]);
  await ui.see(["searchbox", "Filter settings"]);
  await tabTo(/^Filter settings$/);
  for (const letter of "fast mode") await ui.press(letter === " " ? "Space" : letter);
  await ui.see(["switch", "Fast mode"]);
  await tabTo(/^Fast mode$/, "switch");
  await ui.press("Space");
  await until(() => box.read("config/settings.json").includes('"fastMode": true'), "the setting in the file");
});

trial("at 200% zoom every control of three pages can be reached", async (t) => {
  const app = await launch(t, sandbox("zoom"));
  if (!app.driver.zoom) return t.skip("this driver cannot zoom the page");
  await app.driver.zoom(640, 410);
  for (const title of ["Claude settings", "Permissions", "MCP servers"]) {
    await app.ui.open(title);
    const hidden = await app.driver.evaluate(() => {
      const controls = document.querySelectorAll("main :is(a[href], button, input:not([type=hidden], [type=file]), textarea, select, [role=switch], [role=radio])");
      return [...controls]
        .filter((control) => control.getClientRects().length > 0 && !control.disabled)
        .filter((control) => {
          control.scrollIntoView({ block: "center", inline: "center" });
          const box = control.getBoundingClientRect();
          const at = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
          return !(at && (control.contains(at) || at.contains(control) || at.closest("label")?.control === control));
        })
        .map((control) => (control.getAttribute("aria-label") ?? control.textContent ?? control.tagName).trim().slice(0, 60));
    });
    await app.shot(`zoom-${title.replace(/\W+/g, "-")}`);
    assert.deepEqual(hidden, [], `out of reach on ${title}`);
  }
});

trial("a damaged database is said plainly, and nothing is written over it", async (t) => {
  const box = sandbox("damaged");
  box.write("data/claudecodetoys.db", "this is not a database".repeat(400));
  const app = await launch(t, box);
  await app.ui.see(["main"]);
  await until(() => app.driver.evaluate(() => document.body.textContent.includes("History and preferences cannot be saved")), "the notice");
  assert.ok(box.read("data/claudecodetoys.db").startsWith("this is not a database"));
});
