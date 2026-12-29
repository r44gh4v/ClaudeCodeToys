/**
 * Every dialog, menu and list (overlays.ts) without a mouse: it opens from
 * the keyboard, focus goes into it, reaches every control and stays there,
 * can be seen, Escape closes it, and focus returns to where it was opened
 * from, also after the work it started.
 */
import type { Locator, Page } from "@playwright/test";
import { expect, openPage, test, USER_SETTINGS, writeOutside } from "./fixtures";
import { focused, holdStill, look, unseen } from "./focus";
import { forms } from "./forms";
import { controls } from "./keyboard";
import { open, overlays } from "./overlays";

const within = (opened: Locator) => opened.evaluate((element) => element.contains(document.activeElement));

/**
 * Tabs through what is open, both ways: focus never leaves it, can be seen wherever it lands,
 * and each way reaches every control in it (in a set, the arrow keys do).
 */
async function walk(app: Page, opened: Locator, scope: string) {
  const all = await controls(app, scope);
  const reached = new Set<string>();
  for (const key of ["Tab", "Shift+Tab"]) {
    const visited = new Set<string>();
    for (let presses = 0; ; presses++) {
      expect(presses, `${key} never comes round`).toBeLessThan(all.length + 10);
      // Only where a key has brought focus is it drawn: focus moved by a click or by the app shows no ring.
      // What is open may itself hold the focus before the first Tab, and is not a control.
      const before = presses > 0 && !(await opened.evaluate((element) => element === document.activeElement)) ? await focused(app) : null;
      const seen = before ? await look(app, before.id) : null;
      await app.keyboard.press(key);
      expect(await within(opened), `${key} left what is open, after ${before?.name}`).toBe(true);
      const after = await focused(app);
      if (!after) break;
      if (before && seen && after.id !== before.id) {
        const without = await look(app, before.id);
        if (without) expect(unseen(seen, without), `focus cannot be seen on ${before.name}`).toEqual([]);
      }
      expect(after.hidden, `focus cannot be seen on ${after.name}`).toBeNull();
      // Once round is enough. Focus that did not move is caught below, by what it never reaches.
      if (visited.has(after.id)) break;
      visited.add(after.id);
    }
    // One stop stands for its set.
    const missed = all.filter((control) => !visited.has(control.id) && !all.some((other) => control.group && other.group === control.group && visited.has(other.id)));
    expect(missed.map((control) => control.name), `not reached with ${key}`).toEqual([]);
    for (const id of visited) reached.add(id);
  }
  // Within a set, the arrow keys reach what Tab passes by. Going once round leaves the choice as it was.
  for (const group of new Set(all.filter((control) => !reached.has(control.id)).map((control) => control.group))) {
    const members = all.filter((control) => control.group === group);
    await app.locator(`[data-kb="${members.find((member) => reached.has(member.id))!.id}"]`).focus();
    for (let presses = 0; presses < members.length; presses++) {
      await app.keyboard.press("ArrowRight");
      await app.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
      const now = await focused(app);
      if (now) reached.add(now.id);
    }
  }
  expect(all.filter((control) => !reached.has(control.id)).map((control) => control.name), "not reached with the keyboard").toEqual([]);
}

/** In a menu the arrow keys move, and reach every entry that can be chosen. */
async function arrowThroughMenu(app: Page, opened: Locator) {
  const entries = opened.locator('[role^="menuitem"]:not([aria-disabled="true"])');
  const count = await entries.count();
  expect(count).toBeGreaterThan(0);
  const reached = new Set<string>();
  for (let presses = 0; presses < count; presses++) {
    await app.keyboard.press("ArrowDown");
    const now = await focused(app);
    if (now) reached.add(now.name);
    expect(await within(opened)).toBe(true);
  }
  expect(reached.size, `the arrow keys reach each entry: ${[...reached].join(", ")}`).toBe(count);
}

/** A list keeps focus on its control: the arrow keys move through it and bring each entry into view. */
async function arrowThrough(app: Page, opened: Locator) {
  const count = await opened.getByRole("option").count();
  for (const [key, end] of [["ArrowDown", "last"], ["ArrowUp", "first"]] as const) {
    for (let presses = 0; presses < count; presses++) await app.keyboard.press(key);
    const option = opened.getByRole("option")[end]();
    await expect(option, `${key} reaches the ${end} entry`).toHaveAttribute("data-highlighted", "");
    await expect(option, `the ${end} entry is scrolled into view`).toBeInViewport({ ratio: 0.9 });
  }
}

for (const overlay of overlays) {
  test(`${overlay.name} can be used with the keyboard alone`, async ({ app, backend }) => {
    try {
      const { opener, opened } = await open(app, backend, overlay, "keyboard");
      await holdStill(app);
      await app.mouse.move(0, 0);
      if (overlay.part === "listbox") {
        await expect.poll(async () => (await within(opened)) || opener.evaluate((element) => element === document.activeElement), "focus is on the list or its control").toBe(true);
        await arrowThrough(app, opened);
      } else {
        await expect.poll(() => within(opened), "focus goes in").toBe(true);
        if (overlay.part !== "menu") await walk(app, opened, `[role="${overlay.part}"]`);
        else {
          // In a menu the arrow keys move. Tab leaves it, as menus do: it closes, and focus goes on
          // along the page. It is opened again for Escape.
          await arrowThroughMenu(app, opened);
          await app.keyboard.press("Tab");
          await expect(opened, "Tab closes a menu").toBeHidden();
          expect(await focused(app), "focus is not lost").not.toBeNull();
          await opener.focus();
          await app.keyboard.press("Enter");
          await expect.poll(() => within(opened), "focus goes in").toBe(true);
        }
      }

      await app.keyboard.press("Escape");
      if (overlay.stays) {
        await expect(opened, "a running command is not left by accident").toBeVisible();
        await app.getByRole("button", { name: "Cancel command" }).focus();
        await app.keyboard.press("Enter");
        // Not left before the command has ended.
        await expect(opened.getByRole("alert")).toBeVisible();
        expect(await within(opened), "focus stays in when the command ends").toBe(true);
        await app.keyboard.press("Escape");
      }
      await expect(opened, "Escape closes it").toBeHidden();
      await expect(overlay.returnsTo?.(app) ?? opener, "focus returns to where it was opened from").toBeFocused();
    } finally {
      await overlay.restore?.(app, backend);
    }
  });
}

// The forms that replace part of a page are walked through in keyboard-pages.spec.ts.
for (const form of forms.filter((form) => form.part === "dialog")) {
  test(`${form.name} can be used with the keyboard alone`, async ({ app, backend }) => {
    try {
      await form.show(app, backend);
      await holdStill(app);
      await app.mouse.move(0, 0);
      await walk(app, app.getByRole("dialog"), '[role="dialog"]');
    } finally {
      await form.restore?.(backend);
    }
  });
}

test("focus comes back after a change that was confirmed, once the page is idle again", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  try {
    await openPage(app, "Profiles");
    // Busy while the change is saved, so it cannot take focus back at once.
    const apply = app.getByRole("button", { name: "Review and apply" });
    await apply.focus();
    await app.keyboard.press("Enter");
    const review = app.getByRole("dialog", { name: "Review before saving" });
    const confirm = review.getByRole("button", { name: /^(Save|Apply)/ });
    await confirm.focus();
    await app.keyboard.press("Enter");
    await expect(review).toBeHidden();
    await expect.poll(() => backend.file(USER_SETTINGS)).not.toBe(before);
    await expect(apply).toBeFocused();
  } finally {
    await writeOutside(backend, USER_SETTINGS, before);
  }
});

test("focus goes back to the box when the button that added has nothing left to add", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  try {
    await openPage(app, "Permissions");
    const rule = app.getByRole("textbox", { name: "Rule" });
    const add = app.getByRole("button", { name: "Add rule" });
    // A block is saved straight away, and a broad allow is asked about first.
    for (const [list, text, asks] of [["Block", "Bash(shutdown)", false], ["Allow", "Bash", true]] as const) {
      await app.getByRole("radio", { name: list, exact: true }).click();
      await rule.fill(text);
      await add.focus();
      await app.keyboard.press("Enter");
      if (asks) {
        const review = app.getByRole("dialog", { name: "Allow this without asking?" });
        // Every tool without a question: it has to be acknowledged before it can be saved.
        const acknowledge = review.getByRole("checkbox");
        await acknowledge.focus();
        await app.keyboard.press("Space");
        await expect(acknowledge).toBeChecked();
        await review.getByRole("button", { name: "Allow without asking" }).focus();
        await app.keyboard.press("Enter");
        await expect(review).toBeHidden();
      }
      await expect(rule).toHaveValue("");
      await expect(add).toBeDisabled();
      await expect(rule, `after adding to ${list}`).toBeFocused();
    }
  } finally {
    await writeOutside(backend, USER_SETTINGS, before);
  }
});

test("focus goes back to the box after a command that emptied it", async ({ app, backend }) => {
  const known = "/home/me/.claude/plugins/known_marketplaces.json";
  const before = await backend.file(known);
  try {
    await openPage(app, "Plugins");
    const box = app.getByRole("textbox", { name: "Marketplace to add" });
    await box.fill("example/tools");
    await app.getByRole("button", { name: "Add marketplace" }).focus();
    await app.keyboard.press("Enter");
    const running = app.getByRole("dialog");
    const close = running.getByRole("button", { name: "Close" }).last();
    await close.focus();
    await app.keyboard.press("Enter");
    await expect(running).toBeHidden();
    await expect(box).toHaveValue("");
    await expect(box).toBeFocused();
  } finally {
    if ((await backend.file(known)) !== before) await writeOutside(backend, known, before);
  }
});
