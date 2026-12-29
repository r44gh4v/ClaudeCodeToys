/**
 * Every page, form, dialog, menu and list in the smallest window the app allows,
 * and in the room a window of the usual size has at 200% zoom (WCAG 1.4.4):
 * nothing is cut off, lies over something else, needs sideways scrolling or
 * goes missing, and every control can be reached.
 */
import fs from "node:fs";
import path from "node:path";
import type { Locator, Page } from "@playwright/test";
import { expect, test } from "./fixtures";
import { faults, offered } from "./fits";
import { forms } from "./forms";
import { NARROW, open, overlays } from "./overlays";
import { declared, goTo, settled } from "./pages";

const config = JSON.parse(fs.readFileSync(path.resolve(import.meta.dirname, "../../src-tauri/tauri.conf.json"), "utf8")) as {
  app: { windows: { width: number; height: number; minWidth: number; minHeight: number }[] };
};
const window_ = config.app.windows[0]!;

const sizes = [
  { name: "the smallest window", width: window_.minWidth, height: window_.minHeight },
  // At 200% a window of the usual size holds half as many pixels each way.
  { name: "200% zoom", width: window_.width / 2, height: window_.height / 2 },
];

/** Changes the size and waits until the page has followed. */
async function resize(page: Page, size: { width: number; height: number }) {
  await page.setViewportSize(size);
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  await expect.poll(() => page.evaluate(() => document.getAnimations().filter((animation) => animation.effect?.getComputedTiming().endTime !== Infinity && animation.playState === "running").length)).toBe(0);
}

type Size = (typeof sizes)[number];

/** Where a list and its editor do not fit side by side, the list is behind a way back. */
const stacked = (page: Page) => page.locator('[data-list-detail="stacked"]');
const listAway = async (page: Page) => (await stacked(page).locator("> [hidden]").count()) > 0;

/** What a part of the screen offers at the usual size, to compare a small window with. */
async function usual(page: Page, scope: string) {
  return {
    controls: await offered(page, scope),
    // Those of a list that stands beside an editor.
    listed: await offered(page, "[data-list-detail] > div:first-child"),
    // Text shortened with dots at the usual size too is a preview on purpose, not something a small window took.
    shortened: new Set((await faults(page, scope)).filter((fault) => fault.startsWith("shortened: "))),
  };
}

/** The faults of what is on screen at one size, and the controls it offers at the usual size but not now. */
async function wrong(page: Page, scope: string, size: Size, before: Awaited<ReturnType<typeof usual>>): Promise<string[]> {
  const now = await offered(page, scope);
  const away = await listAway(page);
  // The list is one press away, and so are its controls.
  if (away) await expect(stacked(page).getByRole("button", { name: /^All / })).toBeVisible();
  const missing = before.controls.filter((control) => !now.includes(control) && !(away && before.listed.includes(control))).map((control) => `missing: ${control}`);
  const found = (await faults(page, scope)).filter((fault) => !before.shortened.has(fault));
  return [...missing, ...found].map((fault) => `${size.name} (${size.width} by ${size.height}): ${fault}`);
}

const none = (problems: string[]) => expect(problems, problems.join("\n")).toEqual([]);

for (const { path: route, title } of declared) {
  test(`the ${title} page fits a small window`, async ({ app, backend }) => {
    await goTo(app, backend, route, title);
    await settled(app);
    const before = await usual(app, "body");
    const problems: string[] = [];
    for (const size of sizes) {
      await resize(app, size);
      problems.push(...(await wrong(app, "body", size, before)));
    }
    // A list that went behind the way back fits too, and has all it had.
    if (await listAway(app)) {
      await stacked(app).getByRole("button", { name: /^All / }).click();
      for (const size of sizes) {
        await resize(app, size);
        const now = await offered(app, "body");
        const found = (await faults(app, "body")).filter((fault) => !before.shortened.has(fault));
        const gone = before.listed.filter((control) => !now.includes(control)).map((control) => `missing: ${control}`);
        problems.push(...[...gone, ...found].map((fault) => `the list, ${size.name} (${size.width} by ${size.height}): ${fault}`));
      }
    }
    none(problems);
  });
}

for (const form of forms) {
  test(`${form.name} fits a small window`, async ({ app, backend }) => {
    const scope = form.part === "main" ? "body" : '[role="dialog"]';
    try {
      await form.show(app, backend);
      await settled(app);
      const before = await usual(app, scope);
      const problems: string[] = [];
      for (const size of sizes) {
        await resize(app, size);
        problems.push(...(await wrong(app, scope, size, before)));
      }
      none(problems);
    } finally {
      await form.restore?.(backend);
    }
  });
}

// What opens is opened again for each size, as it would be in a window of that size.
for (const overlay of overlays) {
  test(`${overlay.name} fits a small window`, async ({ app, backend }) => {
    const scope = `[role="${overlay.part}"]`;
    const full = overlay.narrow ? NARROW : app.viewportSize()!;
    const problems: string[] = [];
    let before: Awaited<ReturnType<typeof usual>> | null = null;
    for (const size of [null, ...sizes]) {
      if (before) {
        await resize(app, full);
        await app.goto("/");
        await expect(app.getByRole("heading", { level: 1 })).toBeVisible();
      }
      try {
        // What was open beside the list stays on screen when the window narrows, so a control of
        // the list is one press away.
        const narrow = async (opener: Locator) => {
          await resize(app, size!);
          if (!(await opener.isVisible()) && (await listAway(app))) await stacked(app).getByRole("button", { name: /^All / }).click();
        };
        await open(app, backend, overlay, "mouse", size ? narrow : undefined);
        await resize(app, size ?? full);
        if (size) problems.push(...(await wrong(app, scope, size, before!)));
        else before = await usual(app, scope);
      } finally {
        await overlay.restore?.(app, backend);
      }
    }
    none(problems);
  });
}
