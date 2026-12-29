/**
 * The pages of the app, as its registry declares them, so that a new one is
 * checked without being named in a test.
 */
import fs from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { type Backend, expect, USER_SETTINGS, writeOutside } from "./fixtures";

const registry = fs.readFileSync(path.resolve(import.meta.dirname, "../../src/navigation/pages.ts"), "utf8");
export const declared = [...registry.matchAll(/path: "([^"]*)",\s+title: "([^"]+)"/g)].map((found) => ({ path: found[1]!, title: found[2]! }));

/** Waits until a page has drawn what it loads. */
export async function settled(page: Page): Promise<void> {
  await expect(page.locator('main [aria-busy="true"]')).toHaveCount(0);
  // The version of Claude Code, in the bar above every page.
  await expect(page.getByRole("banner")).not.toContainText("checking…");
  await expect(async () => {
    const count = await page.locator("main *").count();
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    expect(await page.locator("main *").count()).toBe(count);
  }).toPass();
}

/** History has nothing to show until something was changed: changes a setting and puts it back. */
async function someHistory(backend: Backend): Promise<void> {
  const before = await backend.file(USER_SETTINGS);
  await writeOutside(backend, USER_SETTINGS, before.replace('"opus"', '"sonnet"'));
  await writeOutside(backend, USER_SETTINGS, before);
}

/** Opens a page with a project chosen, so that it shows its project views and the controls that go with them. */
export async function goTo(app: Page, backend: Backend, route: string, title: string): Promise<void> {
  if (title === "History") await someHistory(backend);
  const [project] = await backend.call<{ id: string }[]>("projects_list", { environment: "host" });
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project?.id }, advanced: false } });
  await app.reload();
  await expect(app.getByRole("heading", { level: 1, name: "Overview" })).toBeVisible();
  // By its address: the sidebar may not show every page.
  await app.evaluate((hash) => (location.hash = hash), `/${route}`);
  await expect(app.getByRole("heading", { level: 1, name: title, exact: true })).toBeVisible();
  await settled(app);
  if (title === "History") {
    await app.getByRole("list", { name: "Changes, newest first" }).getByRole("link").first().click();
    await expect(app.getByRole("heading", { level: 3, name: "What changed" })).toBeVisible();
    await settled(app);
  }
}
