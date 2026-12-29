/**
 * Journeys for what the user arranges on the app's Settings page: keyboard
 * shortcuts, the sidebar, the Overview, sharing them as a file, and the project
 * order. Each checks what the backend holds afterwards and leaves the defaults
 * in place.
 */
import fs from "node:fs";
import type { Page } from "@playwright/test";
import { type Backend, expect, openPage, test } from "./fixtures";

const ARRANGED = ["shortcuts", "sidebar", "dashboard", "projects.order"];

async function stored(backend: Backend): Promise<Record<string, unknown>> {
  const entries = await backend.call<{ key: string; value: unknown }[]>("prefs_all");
  return Object.fromEntries(entries.filter((entry) => ARRANGED.includes(entry.key)).map((entry) => [entry.key, entry.value]));
}

async function heading(page: Page, name: string) {
  await expect(page.getByRole("heading", { level: 1, name, exact: true })).toBeVisible();
}

function sidebarLinks(page: Page) {
  return page.getByRole("navigation", { name: "Main" }).getByRole("link");
}

/** Opens the app's Settings page with one of its long editors under its row. */
async function openEditor(page: Page, button: "Change keyboard shortcuts" | "Choose sidebar entries" | "Choose Overview parts") {
  await openPage(page, "Settings");
  await page.getByRole("button", { name: button }).click();
}

// One backend serves the whole run: leave nothing arranged for the tests after these.
test.afterEach(async ({ backend }) => {
  for (const key of ARRANGED) await backend.call("prefs_set", { key, value: null });
});

test("change a keyboard shortcut: refused while taken, works at once and after a restart, then reset", async ({ app, backend }) => {
  await openEditor(app, "Change keyboard shortcuts");
  await app.getByRole("button", { name: "Change the shortcut for Go to Claude settings" }).click();
  const dialog = app.getByRole("dialog", { name: "Shortcut for “Go to Claude settings”" });
  const box = dialog.getByRole("textbox", { name: "New shortcut" });
  await expect(box).toBeFocused();

  // Keys another action has are refused, with that action's name.
  await app.keyboard.press("Control+Shift+H");
  await expect(dialog.getByRole("status")).toHaveText("Ctrl+Shift+H is already used by “Go to History”. Change that one first, or choose other keys.");
  await expect(dialog.getByRole("button", { name: "Save" })).toBeDisabled();
  // So are keys kept for editing text.
  await app.keyboard.press("Control+C");
  await expect(dialog.getByRole("status")).toContainText("Ctrl+C is used for copying");

  await app.keyboard.press("Control+Shift+P");
  await expect(box).toHaveValue("Ctrl+Shift+P");
  await dialog.getByRole("button", { name: "Save" }).click();
  await expect(dialog).toBeHidden();
  await expect(app.getByText("Changed from Ctrl+Shift+S.")).toBeVisible();
  await expect.poll(async () => (await stored(backend)).shortcuts).toEqual({ "go.settings": "Mod+Shift+P" });

  // It works at once; the old keys do nothing now.
  await app.keyboard.press("Control+Shift+P");
  await heading(app, "Claude settings");
  await app.keyboard.press("Control+Shift+O");
  await heading(app, "Overview");
  await app.keyboard.press("Control+Shift+S");
  await heading(app, "Overview");

  // Search shows the new keys next to the page.
  await app.keyboard.press("Control+K");
  const search = app.getByRole("dialog");
  await search.getByRole("combobox").fill("Claude settings");
  await expect(search.getByRole("option", { name: /^Claude settings/ })).toContainText("Control Shift P");
  await app.keyboard.press("Escape");

  // After a restart it still works, also while typing in a box.
  await app.reload();
  await heading(app, "Overview");
  await app.keyboard.press("Control+Shift+P");
  await heading(app, "Claude settings");
  const filter = app.getByRole("searchbox", { name: "Filter settings" });
  await filter.fill("model");
  await filter.press("Control+Shift+H");
  await heading(app, "History");

  // Reset brings the default back, and removes the preference.
  await openEditor(app, "Change keyboard shortcuts");
  await app.getByRole("button", { name: "Reset the shortcut for Go to Claude settings" }).click();
  await expect(app.getByText("Changed from Ctrl+Shift+S.")).toHaveCount(0);
  await app.keyboard.press("Control+Shift+S");
  await heading(app, "Claude settings");
  await expect.poll(async () => (await stored(backend)).shortcuts).toBeUndefined();
});

test("a recorded shortcut is still there after going back with Shift+Tab", async ({ app }) => {
  await openEditor(app, "Change keyboard shortcuts");
  await app.getByRole("button", { name: "Change the shortcut for Go to Claude settings" }).click();
  const dialog = app.getByRole("dialog", { name: "Shortcut for “Go to Claude settings”" });
  const box = dialog.getByRole("textbox", { name: "New shortcut" });
  await app.keyboard.press("Control+Shift+P");
  await app.keyboard.press("Shift+Tab");
  await expect(box).not.toBeFocused();
  await expect(box).toHaveValue("Ctrl+Shift+P");
  await expect(dialog.getByRole("button", { name: "Save" })).toBeEnabled();
});

test("turn a shortcut off, and reset every shortcut at once", async ({ app, backend }) => {
  await openEditor(app, "Change keyboard shortcuts");
  await app.getByRole("button", { name: "Change the shortcut for Go to History" }).click();
  await app.getByRole("dialog").getByRole("button", { name: "Turn off" }).click();
  await expect(app.getByText("Turned off. It was Ctrl+Shift+H.")).toBeVisible();
  await app.keyboard.press("Control+Shift+H");
  await heading(app, "Settings");

  await app.getByRole("button", { name: "Reset all" }).click();
  await expect(app.getByText("Turned off. It was Ctrl+Shift+H.")).toHaveCount(0);
  await expect.poll(async () => (await stored(backend)).shortcuts).toBeUndefined();
  await app.keyboard.press("Control+Shift+H");
  await heading(app, "History");
});

test("hide a page from the sidebar, reach it through search, move another, and put both back", async ({ app, backend }) => {
  // Every group of the sidebar open, so that what is missing from it was hidden, not folded away.
  await app.evaluate(() => localStorage.setItem("cct.sidebar.folded", "[]"));
  await app.reload();
  await openEditor(app, "Choose sidebar entries");
  await app.getByRole("switch", { name: "Show Usage in the sidebar" }).click();
  await expect(sidebarLinks(app).filter({ hasText: "Usage" })).toHaveCount(0);
  await expect.poll(async () => (await stored(backend)).sidebar).toMatchObject({ hidden: ["usage"] });

  // A hidden page is still found by search, and the choice survives a restart.
  await app.reload();
  await heading(app, "Settings");
  await expect(sidebarLinks(app).filter({ hasText: "Usage" })).toHaveCount(0);
  await app.keyboard.press("Control+K");
  await app.getByRole("dialog").getByRole("combobox").fill("Usage");
  await app.keyboard.press("Enter");
  await heading(app, "Usage");

  // History moves above Environments, within its own group, from the keyboard.
  await openEditor(app, "Choose sidebar entries");
  const moveUp = app.getByRole("button", { name: "Move History up" });
  await moveUp.focus();
  await app.keyboard.press("Enter");
  await expect(moveUp).toBeFocused();
  const names = async () => (await sidebarLinks(app).allTextContents()).map((text) => text.trim());
  await expect.poll(async () => {
    const list = await names();
    return list.indexOf("History") < list.indexOf("Environments");
  }).toBe(true);

  // Show the page again, then reset the order.
  await app.getByRole("switch", { name: "Show Usage in the sidebar" }).click();
  await expect(sidebarLinks(app).filter({ hasText: "Usage" })).toHaveCount(1);
  await app.getByRole("button", { name: "Reset sidebar" }).click();
  await expect.poll(async () => {
    const list = await names();
    return list.indexOf("History") > list.indexOf("Environments");
  }).toBe(true);
  await expect.poll(async () => (await stored(backend)).sidebar).toBeUndefined();
  // The page that changes all this cannot be hidden.
  await expect(app.getByRole("switch", { name: "Show Settings in the sidebar", exact: true })).toHaveCount(0);
});

test("arrange the Overview: move a section up, hide one, and reset", async ({ app, backend }) => {
  const sections = async () => (await app.getByRole("main").getByRole("heading", { level: 2 }).allTextContents()).map((title) => title.trim());
  await expect.poll(sections).toEqual(expect.arrayContaining(["Where your settings come from", "Recent changes"]));

  // The Overview links to its own arrangement.
  await app.getByRole("button", { name: "More for the Overview" }).click();
  await app.getByRole("menuitem", { name: /^Arrange/ }).click();
  await heading(app, "Settings");
  await expect(app.getByRole("list", { name: "Sections of the Overview" })).toBeInViewport();

  await app.getByRole("button", { name: "Move Recent changes up" }).click();
  await app.getByRole("button", { name: "Move Recent changes up" }).click();
  await app.getByRole("switch", { name: "Show “What ClaudeCodeToys knows about your version” on the Overview" }).click();
  await expect.poll(async () => (await stored(backend)).dashboard).toMatchObject({ hidden: ["registry"] });

  await openPage(app, "Overview");
  await expect.poll(async () => {
    const titles = await sections();
    return titles.indexOf("Recent changes") >= 0 && titles.indexOf("Recent changes") < titles.indexOf("Where your settings come from");
  }).toBe(true);
  await expect(app.getByRole("heading", { level: 2, name: "What ClaudeCodeToys knows about your version" })).toHaveCount(0);

  await app.reload();
  await expect(app.getByRole("heading", { level: 2, name: "Recent changes" })).toBeVisible();
  await expect(app.getByRole("heading", { level: 2, name: "What ClaudeCodeToys knows about your version" })).toHaveCount(0);

  await openEditor(app, "Choose Overview parts");
  await app.getByRole("button", { name: "Reset Overview" }).click();
  await openPage(app, "Overview");
  await expect(app.getByRole("heading", { level: 2, name: "What ClaudeCodeToys knows about your version" })).toBeVisible();
  await expect.poll(async () => {
    const titles = await sections();
    return titles.indexOf("Recent changes") > titles.indexOf("Where your settings come from");
  }).toBe(true);
  await expect.poll(async () => (await stored(backend)).dashboard).toBeUndefined();
});

test("put the projects in an order of your own, and go back to the automatic one", async ({ app, backend }) => {
  const added = await backend.call<{ id: string }>("projects_add", { environment: "host", path: "/work/website", name: "Website" });
  try {
    await openPage(app, "Projects");
    const rows = () => app.getByRole("main").getByText(/^(App|Website)$/).allTextContents();
    await expect.poll(rows).toEqual(["App", "Website"]);

    await app.getByRole("button", { name: "Change order" }).click();
    await app.getByRole("button", { name: "Move Website up" }).click();
    await app.getByRole("button", { name: "Done" }).click();
    await expect.poll(rows).toEqual(["Website", "App"]);
    await expect.poll(async () => (await stored(backend))["projects.order"]).toEqual({ host: [added.id, expect.any(String)] });

    // The project menu in the top bar follows, and so does a restart.
    await app.reload();
    await openPage(app, "Projects");
    await expect.poll(rows).toEqual(["Website", "App"]);
    await app.getByRole("button", { name: /^Project:/ }).click();
    await expect(app.getByRole("menuitem").nth(1)).toContainText("Website");
    await app.keyboard.press("Escape");

    await app.getByRole("button", { name: "Change order" }).click();
    await app.getByRole("button", { name: "Use the automatic order" }).click();
    await app.getByRole("button", { name: "Done" }).click();
    await expect.poll(rows).toEqual(["App", "Website"]);
    await expect.poll(async () => (await stored(backend))["projects.order"]).toBeUndefined();
  } finally {
    await backend.call("projects_remove", { id: added.id });
  }
});

test("export the preferences to a file and import them back", async ({ app, backend }) => {
  await backend.call("prefs_set", { key: "shortcuts", value: { "go.usage": "Mod+Alt+U", "go.history": null } });
  await backend.call("prefs_set", { key: "dashboard", value: { order: ["history", "status"], hidden: ["registry"] } });
  await app.reload();
  await openPage(app, "Settings");

  const [download] = await Promise.all([app.waitForEvent("download"), app.getByRole("button", { name: "Export", exact: true }).click()]);
  expect(download.suggestedFilename()).toBe("claudecodetoys-preferences.json");
  const exported = fs.readFileSync(await download.path(), "utf8");
  expect(JSON.parse(exported)).toEqual({
    kind: "claudecodetoys.preferences",
    formatVersion: 1,
    preferences: { shortcuts: { "go.usage": "Mod+Alt+U", "go.history": null }, sidebar: null, dashboard: { order: ["history", "status"], hidden: ["registry"] } },
  });

  // Everything back to the defaults, then the file brings it back after a look at what it changes.
  await app.getByRole("button", { name: "Change keyboard shortcuts" }).click();
  await app.getByRole("button", { name: "Reset all" }).click();
  await app.getByRole("button", { name: "Choose Overview parts" }).click();
  await app.getByRole("button", { name: "Reset Overview" }).click();
  await expect.poll(() => stored(backend)).toEqual({});

  await app.locator('input[type="file"]').setInputFiles({ name: "mine.json", mimeType: "application/json", buffer: Buffer.from(exported) });
  const dialog = app.getByRole("dialog", { name: "Import preferences from mine.json?" });
  await expect(dialog).toContainText("2 shortcuts differ from the defaults");
  await expect(dialog).toContainText("A different order, 1 section hidden");
  await expect.poll(() => stored(backend)).toEqual({});
  await dialog.getByRole("button", { name: "Apply" }).click();
  await expect(dialog).toBeHidden();
  await expect.poll(() => stored(backend)).toEqual({
    shortcuts: { "go.usage": "Mod+Alt+U", "go.history": null },
    dashboard: { order: ["history", "status"], hidden: ["registry"] },
  });
  await app.getByRole("button", { name: "Change keyboard shortcuts" }).click();
  await expect(app.getByText("Turned off. It was Ctrl+Shift+H.")).toBeVisible();

  // A file of another kind is refused with the reason.
  await app.locator('input[type="file"]').setInputFiles({
    name: "a-profile.json",
    mimeType: "application/json",
    buffer: Buffer.from(JSON.stringify({ kind: "claudecodetoys.profile", formatVersion: 1, settings: {} })),
  });
  await expect(app.getByText("This is a ClaudeCodeToys file of another kind (claudecodetoys.profile), not preferences.")).toBeVisible();
});

test("an address of the earlier pages opens that part of Settings", async ({ app }) => {
  await app.goto("/#/preferences?section=overview");
  await heading(app, "Settings");
  await expect(app.getByRole("list", { name: "Sections of the Overview" })).toBeInViewport();

  await app.goto("/#/appearance");
  await expect(app.getByRole("radiogroup", { name: "Light or dark" })).toBeInViewport();
});

test("restore the defaults after being asked, and undo it", async ({ app, backend }) => {
  await backend.call("prefs_set", { key: "sidebar", value: { order: [], hidden: ["usage"] } });
  await app.reload();
  await openPage(app, "Settings");

  await app.getByRole("button", { name: "Restore defaults" }).click();
  const dialog = app.getByRole("alertdialog", { name: "Restore defaults?" });
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toBeHidden();
  await expect.poll(async () => (await stored(backend)).sidebar).toMatchObject({ hidden: ["usage"] });

  await app.getByRole("button", { name: "Restore defaults" }).click();
  await dialog.getByRole("button", { name: "Restore defaults" }).click();
  await expect.poll(async () => (await stored(backend)).sidebar).toBeUndefined();

  await app.getByRole("button", { name: "Undo" }).click();
  await expect.poll(async () => (await stored(backend)).sidebar).toMatchObject({ hidden: ["usage"] });
});
