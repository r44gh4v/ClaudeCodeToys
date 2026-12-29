/**
 * Shared set-up for the browser tests.
 *
 * `app` is a page with the interface loaded, the first-run welcome already
 * dismissed, and the session back at its starting point. `backend` calls
 * the sample backend directly, to arrange state or to check what a save
 * really wrote.
 */
import { type APIRequestContext, type Locator, type Page, test as base, expect } from "@playwright/test";

interface Reply<T> {
  ok?: T;
  error?: { code: string; message: string };
}

export class Backend {
  constructor(private readonly request: APIRequestContext) {}

  async call<T = unknown>(cmd: string, args: unknown = null): Promise<T> {
    const response = await this.request.post("/__cct/call", { data: { cmd, args } });
    const reply = (await response.json()) as Reply<T>;
    if (reply.error) throw new Error(`${cmd}: ${reply.error.code} ${reply.error.message}`);
    return reply.ok as T;
  }

  /** The text of a file in the sample environment. */
  async file(path: string, environment = "host"): Promise<string> {
    const state = await this.call<{ text: string }>("config_read", { environment, path });
    return state.text;
  }
}

export const USER_SETTINGS = "/home/me/.claude/settings.json";

/** A value in the sample settings that looks like a credential. It must never reach the screen. */
export const SAMPLE_SECRET = "ghp_sample";

export const test = base.extend<{ backend: Backend; app: Page }>({
  // Sample data of this test's own: it starts untouched, and no other test sees what this one saves.
  extraHTTPHeaders: async ({ extraHTTPHeaders }, use, { parallelIndex, testId, retry, repeatEachIndex }) => {
    await use({ ...extraHTTPHeaders, "x-cct-session": `${parallelIndex}/${testId}-${retry}-${repeatEachIndex}` });
  },

  backend: async ({ request }, use) => {
    const backend = new Backend(request);
    // These tests save and delete things. They must only ever run against
    // the in-memory sample backend, never one connected to a real machine.
    const info = await backend.call<{ version: string }>("app_info");
    if (!info.version.includes("+fake")) throw new Error(`refusing to run: the backend is not the sample-data one (version ${info.version})`);
    await use(backend);
  },

  app: async ({ page, backend }, use) => {
    await backend.call("prefs_set", { key: "welcome", value: { seen: true } });
    // The same place for every test, whatever the app would choose by itself.
    await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: {}, advanced: false } });
    await page.goto("/");
    await expect(page.getByRole("heading", { level: 1, name: "Overview" })).toBeVisible();
    await use(page);
    // A test may end while a request it answers itself is still being answered. The page is
    // about to close, so what becomes of that answer says nothing about the app.
    await page.unrouteAll({ behavior: "ignoreErrors" });
  },
});

export { expect };

/** A page's entry in the sidebar, with the folded groups opened until it shows. */
export async function sidebarLink(page: Page, name: string): Promise<Locator> {
  const nav = page.getByRole("navigation", { name: "Main" });
  const link = nav.getByRole("link", { name, exact: true });
  await expect(nav.getByRole("link").first()).toBeVisible();
  const folded = nav.getByRole("button", { expanded: false });
  while (!(await link.isVisible()) && (await folded.count()) > 0) await folded.first().click();
  return link;
}

/** Opens a page of the app through the sidebar, as a user would. */
export async function openPage(page: Page, name: string): Promise<void> {
  await (await sidebarLink(page, name)).click();
  await expect(page.getByRole("heading", { level: 1, name, exact: true })).toBeVisible();
}

/**
 * Types into the filter on Claude settings and waits until the list shows what matches. The list
 * follows a moment after the last key, and a menu opened before that is left behind when the rows move.
 */
export async function filterSettings(page: Page, text: string): Promise<void> {
  await expect(page.locator("[data-setting]").first()).toBeVisible();
  const box = page.getByRole("searchbox", { name: "Filter settings" });
  await box.fill(text);
  await expect(box).toHaveAttribute("data-applied", text);
}

/** A choice of the level sentence, by how its words start. */
const LEVELS = {
  user: /^You, in every project/,
  project: /^Everyone on /,
  local: /^You, in (?!every project).+ only/,
  managed: /^Your organisation/,
  effective: /^What applies now/,
};

export type Level = keyof typeof LEVELS;

/** Chooses, in the level sentence, whose settings a page shows. */
export async function chooseLevel(page: Page, level: Level): Promise<void> {
  const trigger = page.getByRole("button", { name: /^Settings for:/ });
  await trigger.click();
  await page.getByRole("menuitemradio", { name: LEVELS[level] }).click();
  await expect(page.getByRole("menu")).toBeHidden();
}

/** Claude settings: shows the file of the level as text, and goes back to the list. */
export async function openAsText(page: Page): Promise<void> {
  const menu = await openRowMenu(page, "More for this file");
  await menu.getByRole("menuitem", { name: "Edit as text" }).click();
  await expect(menu).toBeHidden();
}

export async function closeText(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Back to the list" }).click();
}

/** Claude settings: the default model, a list of the usual names that also takes another. */
export function modelControl(page: Page) {
  return page.getByRole("combobox", { name: "Default model", exact: true });
}

/** Chooses one of the usual models, by the name the list gives it. */
export async function chooseModel(page: Page, name: string): Promise<void> {
  await modelControl(page).click();
  await page.getByRole("option", { name, exact: true }).click();
}

/** Claude settings: opens one of the categories folded under "More categories". */
export async function openCategory(page: Page, name: string): Promise<void> {
  await page.getByRole("main").getByRole("button", { name: new RegExp(`^${name}`), expanded: false }).click();
}

/** Claude settings: opens every folded category, so that every listed setting has its row. */
export async function openAllCategories(page: Page): Promise<void> {
  const categories = page.locator("[data-category] h3 > button");
  await expect(categories.first()).toBeVisible();
  const folded = categories.and(page.locator('[aria-expanded="false"]'));
  while ((await folded.count()) > 0) await folded.first().click();
}

/** Opens a "..." menu by the name of its button, and returns the menu. */
export async function openRowMenu(scope: Page | Locator, label: string | RegExp): Promise<Locator> {
  const button = scope.getByRole("button", { name: label, exact: typeof label === "string" });
  await button.click();
  const menu = button.page().getByRole("menu");
  await expect(menu).toBeVisible();
  return menu;
}

/** History: asks to delete recorded changes, through the page's menu. */
export async function deleteHistory(page: Page): Promise<void> {
  await (await openRowMenu(page, "More for History")).getByRole("menuitem", { name: "Delete history…" }).click();
}

/** History, one change open: saves a copy of the version before it, through the change's menu. */
export async function saveEarlierCopy(page: Page): Promise<void> {
  await (await openRowMenu(page, "More for this change")).getByRole("menuitem", { name: "Save a copy of the earlier version" }).click();
}

/** History: opens the newest change of the list. */
export async function openNewestChange(page: Page): Promise<void> {
  await page.getByRole("list", { name: "Changes, newest first" }).getByRole("link").first().click();
}

/** History: from one change back to the list. */
export async function allChanges(page: Page): Promise<void> {
  await page.getByRole("link", { name: "All changes" }).click();
}

/** The dialog that shows a change before it is saved. */
export function reviewDialog(page: Page) {
  return page.getByRole("dialog");
}

/** Makes a file that is not there yet, behind the interface's back. */
export async function createFile(backend: Backend, path: string, text: string) {
  await backend.call("config_commit", {
    request: { file: { environment: "host", path }, baseRevision: null, change: { kind: "replaceText", text } },
    confirmed: true,
    feature: "tests",
    summary: null,
  });
}

/** Removes a file a test made. One that is not there is left at that. */
export async function removeFile(backend: Backend, path: string) {
  const state = await backend.call<{ exists: boolean; revision: string }>("config_read", { environment: "host", path });
  if (!state.exists) return;
  await backend.call("config_commit", {
    request: { file: { environment: "host", path }, baseRevision: state.revision, change: { kind: "delete" } },
    confirmed: true,
    feature: "tests",
    summary: null,
  });
}

/** Writes a file behind the interface's back, as an editor or Claude Code would. */
export async function writeOutside(backend: Backend, path: string, text: string) {
  const state = await backend.call<{ revision: string }>("config_read", { environment: "host", path });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path }, baseRevision: state.revision, change: { kind: "replaceText", text } },
    confirmed: true,
    feature: "settings",
    summary: null,
  });
}

/** What happens to the page when the user switches to another program and back. */
export async function comeBack(page: Page) {
  await page.evaluate(() => {
    window.dispatchEvent(new Event("blur"));
    window.dispatchEvent(new Event("focus"));
  });
}

/** Makes one backend command fail, as a broken connection or a refusal would. */
export async function failing(page: Page, command: string) {
  await page.route("**/__cct/call", (route) =>
    (route.request().postDataJSON() as { cmd: string }).cmd === command
      ? route.fulfill({ json: { error: { code: "INTERNAL", message: `No answer to ${command}.`, retryable: false } } })
      : route.fallback(),
  );
}
