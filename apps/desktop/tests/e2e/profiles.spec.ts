/**
 * Journeys for profiles: making one with the form, going between the form and
 * JSON, the values that are refused, and being asked before one is deleted.
 */
import type { Page } from "@playwright/test";
import { type Backend, expect, openPage, test } from "./fixtures";

interface Saved {
  id: string;
  name: string;
  owner: string;
  settings: unknown;
}

const mine = async (backend: Backend) => (await backend.call<Saved[]>("profiles_list")).filter((profile) => profile.owner === "user");

test.afterEach(async ({ backend }) => {
  for (const profile of await mine(backend)) await backend.call("profiles_delete", { id: profile.id });
});

async function newProfile(page: Page, name: string) {
  await openPage(page, "Profiles");
  await page.getByRole("button", { name: "New profile" }).click();
  await page.getByRole("textbox", { name: "Name", exact: true }).fill(name);
}

/** Finds a setting with the search and puts it into the profile being edited. */
async function addSetting(page: Page, key: string) {
  await page.getByRole("searchbox", { name: "Add a setting" }).fill(key);
  await page
    .getByRole("list", { name: "Settings that can be added" })
    .getByRole("button")
    .filter({ has: page.getByText(key, { exact: true }) })
    .click();
}

/** One setting of the profile: the group around its row. */
const setting = (page: Page, key: string) => page.getByRole("main").locator(`[data-setting="${key}"]`);
const save = (page: Page) => page.getByRole("button", { name: "Save profile" });
const view = (page: Page, name: "Form" | "JSON") => page.getByRole("radio", { name });
const json = (page: Page) => page.getByRole("textbox", { name: "Settings", exact: true });

test("a profile is made from nothing without seeing JSON", async ({ app, backend }) => {
  await newProfile(app, "Made by hand");
  await expect(app.getByText("This profile sets nothing yet.")).toBeVisible();

  await addSetting(app, "model");
  // A text setting starts empty, and is not saved that way.
  await expect(setting(app, "model")).toContainText("Type a value, or take this setting out.");
  await expect(save(app)).toBeDisabled();
  await setting(app, "model").getByRole("textbox").fill("opus");
  await setting(app, "model").getByRole("textbox").blur();

  await addSetting(app, "permissions.allow");
  await expect(setting(app, "permissions.allow")).toContainText("Applying the profile adds these to the list in the file.");
  await setting(app, "permissions.allow").getByRole("textbox").fill("Bash(git status)");
  // Typed and not added: it would be lost, so saving waits.
  await expect(save(app)).toBeDisabled();
  await setting(app, "permissions.allow").getByRole("button", { name: "Add" }).click();

  // A setting that only organisations may set is not offered.
  await app.getByRole("searchbox", { name: "Add a setting" }).fill("allowManagedHooksOnly");
  await expect(app.getByRole("list", { name: "Settings that can be added" })).toContainText("No setting that can be added matches.");
  await app.getByRole("searchbox", { name: "Add a setting" }).fill("");

  // What weakens protection is marked while editing.
  await addSetting(app, "sandbox.enabled");
  await expect(setting(app, "sandbox.enabled")).toContainText(/sandbox/i);
  await setting(app, "sandbox.enabled").getByRole("button", { name: /^Take .+ out of the profile$/ }).click();
  await expect(setting(app, "sandbox.enabled")).toHaveCount(0);

  await save(app).click();
  await expect.poll(async () => (await mine(backend)).map((profile) => profile.settings)).toEqual([{ model: "opus", permissions: { allow: ["Bash(git status)"] } }]);
  // Looked at again, it is the same form, with nothing to change.
  await expect(setting(app, "model").getByRole("textbox")).toBeDisabled();
  await expect(app.getByRole("button", { name: /out of the profile$/ })).toHaveCount(0);
});

test("the form and the JSON view show one draft, and a key nothing describes stays", async ({ app, backend }) => {
  await newProfile(app, "Both views");
  await view(app, "JSON").click();
  await json(app).fill('{ "aKeyFromTheFuture": { "kept": [1] }, "model": "opus" }');
  await view(app, "Form").click();
  await expect(setting(app, "aKeyFromTheFuture").getByRole("textbox")).toHaveValue(/"kept"/);
  await setting(app, "model").getByRole("textbox").fill("haiku");
  await setting(app, "model").getByRole("textbox").blur();
  await view(app, "JSON").click();
  await expect(json(app)).toHaveValue(/"aKeyFromTheFuture"[\s\S]*"haiku"/);

  // Text that cannot be read is said to be so, and the view stays on it.
  await json(app).fill('{ "model": ');
  await view(app, "Form").click();
  await expect(app.getByRole("alert")).toContainText("Not valid JSON");
  await expect(view(app, "JSON")).toBeChecked();
  await expect(json(app)).toHaveValue('{ "model": ');
  await expect(save(app)).toBeDisabled();

  await json(app).fill('{ "model": "sonnet", "aKeyFromTheFuture": true }');
  await view(app, "Form").click();
  // Text in a box of the form that was not saved is not dropped by switching.
  await setting(app, "aKeyFromTheFuture").getByRole("textbox").fill("false");
  await view(app, "JSON").click();
  await expect(app.getByRole("main")).toContainText("before switching to JSON");
  await expect(view(app, "Form")).toBeChecked();
  await setting(app, "aKeyFromTheFuture").getByRole("button", { name: "Save value" }).click();

  // Nor by Cancel, which asks first.
  await app.getByRole("button", { name: "Cancel" }).click();
  await app.getByRole("alertdialog").getByRole("button", { name: "Keep editing" }).click();
  await save(app).click();
  await expect.poll(async () => (await mine(backend)).map((profile) => profile.settings)).toEqual([{ model: "sonnet", aKeyFromTheFuture: false }]);
});

test("a value that cannot be saved is refused beside its setting", async ({ app, backend }) => {
  await newProfile(app, "Checked");
  await addSetting(app, "cleanupPeriodDays");
  const days = setting(app, "cleanupPeriodDays").getByRole("spinbutton");
  await days.fill("-1");
  await days.blur();
  await expect(setting(app, "cleanupPeriodDays").getByRole("alert")).toContainText("cleanupPeriodDays");
  await expect(save(app)).toBeDisabled();
  await days.fill("7");
  await days.blur();
  await expect(setting(app, "cleanupPeriodDays").getByRole("alert")).toHaveCount(0);
  await expect(save(app)).toBeEnabled();

  // Two credentials: hidden in the form, refused, and said once.
  const tokens = ["ghp_abcdefghijklmnopqrstuvwxyz0123456789", ["ghp", "zyxwvutsrqponmlkjihgfedcba9876543210"].join("_")];
  await view(app, "JSON").click();
  await json(app).fill(JSON.stringify({ env: { GITHUB_TOKEN: tokens[0], GH_TOKEN: tokens[1] } }));
  await view(app, "Form").click();
  await expect(setting(app, "env").getByRole("alert")).toHaveCount(1);
  await expect(setting(app, "env").getByRole("alert")).toContainText("looks like a credential");
  await expect(save(app)).toBeDisabled();
  await expect(setting(app, "env").getByRole("textbox", { name: "Value of GITHUB_TOKEN" })).toHaveAttribute("type", "password");
  // The JSON view cannot mask, so it asks before showing them.
  await view(app, "JSON").click();
  await expect(json(app)).toHaveCount(0);
  await app.getByRole("button", { name: "Show the JSON, including the credential" }).click();
  await expect(json(app)).toHaveValue(new RegExp(tokens[0]!));
  expect(await mine(backend)).toEqual([]);
});

test("deleting a profile asks first, offers to export it, and can be undone", async ({ app, backend }) => {
  const settings = { model: "opus" };
  const saved = await backend.call<Saved>("profiles_save", { id: null, name: "Keep me", description: "", settings });
  await openPage(app, "Profiles");
  await app.getByRole("navigation", { name: "Profiles" }).getByRole("link", { name: /Keep me/ }).click();

  await app.getByRole("button", { name: "Delete the profile Keep me" }).click();
  const question = app.getByRole("alertdialog");
  await expect(question).toContainText('Delete the profile "Keep me"?');
  await question.getByRole("button", { name: "Keep it" }).click();
  await expect(question).toBeHidden();
  expect(await mine(backend)).toHaveLength(1);

  await app.getByRole("button", { name: "Delete the profile Keep me" }).click();
  const [download] = await Promise.all([app.waitForEvent("download"), question.getByRole("button", { name: "Export first" }).click()]);
  expect(download.suggestedFilename()).toBe("keep-me.profile.json");
  // Exporting is not deleting: the question stays.
  await expect(question).toBeVisible();
  expect(await mine(backend)).toHaveLength(1);
  await question.getByRole("button", { name: "Delete", exact: true }).click();
  await expect.poll(async () => (await mine(backend)).length).toBe(0);

  await app.getByRole("button", { name: "Undo" }).click();
  await expect.poll(async () => await mine(backend)).toEqual([expect.objectContaining({ id: saved.id, name: "Keep me", settings })]);
});
