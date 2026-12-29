/**
 * What the system asks for: its own colours (Windows contrast themes) and
 * more contrast. Both are answered by tokens, so this checks that what has
 * to stay visible does.
 */
import type { Locator } from "@playwright/test";
import { expect, test } from "./fixtures";

const styleOf = (element: Locator, ...names: string[]) =>
  element.evaluate((element, names) => names.map((name) => getComputedStyle(element).getPropertyValue(name)), names);

test("under the system's own colours, switch states, chosen entries and focus stay visible", async ({ app }) => {
  await app.emulateMedia({ forcedColors: "active" });
  await app.addStyleTag({ content: "*, *::before, *::after { transition: none !important; animation: none !important; }" });
  await app.evaluate(() => {
    window.location.hash = "#/launch";
  });

  const current = app.getByRole("navigation", { name: "Main" }).locator('[aria-current="page"]');
  expect(await styleOf(current, "outline-style")).toEqual(["solid"]);
  // The chosen page is a link like the others: its words must not turn link blue.
  const unchosen = app.getByRole("navigation", { name: "Main" }).locator("a:not([aria-current])").first();
  expect(await styleOf(current, "color")).toEqual(await styleOf(unchosen, "color"));

  const toggle = app.getByRole("main").getByRole("switch").first();
  await expect(toggle).toHaveAttribute("aria-checked", "false");
  const thumb = toggle.locator('[data-slot="switch-thumb"]');
  const [off] = await styleOf(toggle, "background-color");
  expect((await styleOf(thumb, "background-color"))[0]).not.toBe(off);
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-checked", "true");
  const [on] = await styleOf(toggle, "background-color");
  expect(on).not.toBe(off);
  expect((await styleOf(thumb, "background-color"))[0]).not.toBe(on);

  // Reached with the keyboard, the switch has a solid ring.
  await app.keyboard.press("Shift+Tab");
  await app.keyboard.press("Tab");
  await expect(toggle).toBeFocused();
  expect(await styleOf(toggle, "outline-style", "outline-width")).toEqual(["solid", "2px"]);

  // The mark of the levels is made of fills alone: a level that sets the value still looks different.
  await app.evaluate(() => {
    window.location.hash = "#/settings?key=model";
  });
  // The mark stands in a setting's details, beside the files that set it.
  const setting = app.locator('[data-setting="model"]');
  await setting.getByRole("button", { name: "Default model", exact: true }).click();
  const stack = setting.locator("[data-scope-stack]");
  const [set] = await styleOf(stack.locator("[data-set]").first(), "background-color");
  const [unset] = await styleOf(stack.locator("span:not([data-set])").first(), "background-color");
  expect(set).not.toBe(unset);
  expect(set).not.toBe("rgba(0, 0, 0, 0)");

  // The chosen entry of a list, which only a fill set apart, has a ring and the others have none.
  await app.evaluate(() => {
    window.location.hash = "#/skills";
  });
  const list = app.getByRole("navigation", { name: "Skills and commands" });
  await list.getByRole("button", { name: /review-pr/ }).click();
  expect(await styleOf(list.locator('[aria-current="true"]'), "outline-style")).toEqual(["solid"]);
  expect(await styleOf(list.getByRole("button").and(list.locator(":not([aria-current])")).first(), "outline-style")).toEqual(["none"]);

  // A floating layer, which only a shadow set apart, has an edge.
  await app.keyboard.press("Control+k");
  const dialog = app.getByRole("dialog");
  await expect(dialog).toBeVisible();
  expect(await styleOf(dialog, "outline-style")).toEqual(["solid"]);

  // Only the chosen result has a ring, and the letters that matched can still be read.
  await app.keyboard.type("set");
  const results = dialog.getByRole("option");
  await expect(results.nth(1)).toBeVisible();
  const [chosen] = await styleOf(dialog.locator('[role="option"][data-selected]'), "outline-color");
  const [other] = await styleOf(dialog.locator('[role="option"]:not([data-selected])').first(), "outline-color");
  expect(chosen).not.toBe(other);
  const [behind] = await styleOf(dialog.locator("mark").first(), "background-color");
  expect(behind).not.toBe("rgba(0, 0, 0, 0)");
});

test("more contrast, when the system asks for it, strengthens lines and quiet text", async ({ app }) => {
  const tokens = () =>
    app.evaluate(() => ["--line", "--fg-muted", "--focus", "--field-line"].map((name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim()));
  for (const mode of ["light", "dark"]) {
    await app.evaluate((mode) => {
      document.documentElement.dataset.mode = mode;
    }, mode);
    await app.emulateMedia({ contrast: "no-preference" });
    const usual = await tokens();
    await app.emulateMedia({ contrast: "more" });
    const more = await tokens();
    for (const [index, value] of more.entries()) expect(value, `${mode}: ${usual[index]}`).not.toBe(usual[index]);
  }
});
