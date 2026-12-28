/**
 * Every dialog, menu and list (overlays.ts) without a mouse: it opens from
 * the keyboard, focus goes into it and stays there, can be seen, Escape
 * closes it, and focus returns to where it was opened from.
 */
import type { Locator, Page } from "@playwright/test";
import { expect, openPage, test, USER_SETTINGS, writeOutside } from "./fixtures";
import { focused, hidden, holdStill, look, unseen } from "./focus";
import { open, overlays } from "./overlays";

const within = (opened: Locator) => opened.evaluate((element) => element.contains(document.activeElement));

/** Tabs through what is open, both ways: focus never leaves it, and can be seen wherever it lands. */
async function walk(app: Page, opened: Locator) {
  for (const key of ["Tab", "Shift+Tab"]) {
    const visited = new Set<string>();
    for (let presses = 0; presses < 60; presses++) {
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
      expect(await hidden(app), `focus cannot be seen on ${after.name}`).toBeNull();
      // Once round is enough.
      if (visited.has(after.id)) break;
      visited.add(after.id);
    }
  }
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
        if (overlay.part !== "menu") await walk(app, opened);
        else {
          // In a menu the arrow keys move. Tab leaves it, as menus do: it closes, and focus goes on
          // along the page. It is opened again for Escape.
          await app.keyboard.press("ArrowDown");
          expect(await within(opened)).toBe(true);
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

test("focus comes back after a change that was confirmed, once the page is idle again", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  try {
    await openPage(app, "Hooks");
    await app.getByRole("button", { name: "Ready-made hooks" }).focus();
    await app.keyboard.press("Enter");
    const add = app.getByRole("dialog", { name: "Ready-made hooks" }).getByRole("button", { name: /^Add: (Show a notification|Play a sound)$/ });
    await add.focus();
    await app.keyboard.press("Enter");
    const review = app.getByRole("dialog", { name: "Review before saving" });
    await review.getByRole("button", { name: "Add hook" }).focus();
    await app.keyboard.press("Enter");
    await expect(review).toBeHidden();
    await expect.poll(() => backend.file(USER_SETTINGS)).toContain('"Notification"');
    await expect.poll(() => focused(app), "focus is not lost to the page").not.toBeNull();
  } finally {
    await writeOutside(backend, USER_SETTINGS, before);
  }
});
