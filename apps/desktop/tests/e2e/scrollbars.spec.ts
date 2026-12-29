/**
 * The app's own scroll bars: a thumb in the theme's colours and no arrow
 * buttons, which rounded corners would cut. A headless browser draws no bars
 * unless it is told to, so this file starts one that does.
 */
import { type Locator } from "@playwright/test";
import { expect, openPage, test } from "./fixtures";

test.use({ launchOptions: { ignoreDefaultArgs: ["--hide-scrollbars"] }, viewport: { width: 1000, height: 420 } });

/** The room a bar takes on the side it stands on. The page keeps as much free on the other side. */
const barWidth = (box: Locator) => box.evaluate((node: HTMLElement) => (node.offsetWidth - node.clientWidth) / (getComputedStyle(node).scrollbarGutter.includes("both-edges") ? 2 : 1));
const standard = (box: Locator) => box.evaluate((node) => [getComputedStyle(node).scrollbarWidth, getComputedStyle(node).scrollbarColor]);

test("the page's scroll bar is a narrow thumb of the app's own, and the system's in contrast themes", async ({ app }) => {
  await openPage(app, "Claude settings");
  const page = app.locator("[data-page-body]");
  // The standard properties would switch the app's own rules off in this engine.
  expect(await standard(page)).toEqual(["auto", "auto"]);
  expect(await barWidth(page)).toBe(10);

  await app.emulateMedia({ forcedColors: "active" });
  await expect.poll(() => barWidth(page)).not.toBe(10);
  expect(await standard(page)).toEqual(["auto", "auto"]);
});

test("the sidebar and the search list keep no bar", async ({ app }) => {
  const list = app.getByRole("navigation", { name: "Main" }).locator(".overflow-y-auto");
  await expect(list).toHaveCount(1);
  expect(await barWidth(list)).toBe(0);

  await app.keyboard.press("Control+k");
  const results = app.getByRole("dialog").locator('[data-slot="command-list"]');
  await expect(results).toBeVisible();
  // More results than fit, so a bar would show if the list had one.
  await expect.poll(() => results.evaluate((node) => node.scrollHeight > node.clientHeight)).toBe(true);
  expect(await barWidth(results)).toBe(0);
});
