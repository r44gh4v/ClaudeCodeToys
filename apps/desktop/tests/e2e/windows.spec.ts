/**
 * The same interface over a sample Windows computer (the backend started with
 * `--fake --windows`): drive letters, backslashes, organisation files under
 * Program Files and two WSL distributions, one of them stopped.
 */
import { type Page } from "@playwright/test";
import {
  type Backend,
  chooseLevel,
  expect,
  modelControl,
  openNewestChange,
  openPage,
  openRowMenu,
  test,
} from "./fixtures";

const SETTINGS = "C:\\home\\me\\.claude\\settings.json";

async function switchEnvironment(page: Page, name: RegExp) {
  await page.getByRole("button", { name: /^Environment:/ }).click();
  await page.getByRole("menuitem", { name }).click();
}

async function projects(backend: Backend) {
  return backend.call<{ id: string; path: string }[]>("projects_list", { environment: "host" });
}

test("a Windows file is changed, listed in History by name, and put back", async ({ app, backend }) => {
  const before = await backend.file(SETTINGS);
  await openPage(app, "Claude settings");
  const fastMode = app.getByRole("switch", { name: "Fast mode", exact: true });
  await fastMode.click();
  await expect.poll(() => backend.file(SETTINGS)).toContain('"fastMode": true');

  await openPage(app, "History");
  const changes = app.getByRole("list", { name: "Changes, newest first" });
  await expect(changes.getByRole("link").first()).toContainText("settings.json");
  // The list names the file, not the whole Windows path.
  await expect(changes.getByRole("link").first()).not.toContainText("C:\\home");
  await openNewestChange(app);
  await app.getByRole("button", { name: "Restore the version before this" }).click();
  await expect.poll(() => backend.file(SETTINGS)).toBe(before);
});

test("a folder is suggested with its drive letter and added once, however it is typed", async ({ app, backend }) => {
  await openPage(app, "Projects");
  await expect(app.getByRole("main")).toContainText("C:\\work\\app");
  await app.locator("button:enabled").filter({ hasText: /^Add$/ }).click();
  await expect.poll(async () => (await projects(backend)).map((item) => item.path)).toEqual(["C:\\work\\app", "C:\\work\\website"]);

  // Windows does not tell names apart by case or by the slash used.
  const again = await backend.call<{ path: string }>("projects_add", { environment: "host", path: "c:/WORK/Website/", name: null });
  expect(again.path).toBe("C:\\work\\website");
  expect(await projects(backend)).toHaveLength(2);

  const added = (await projects(backend))[1]!;
  await backend.call("projects_remove", { id: added.id });
});

test("the sandbox is said not to work on Windows, where it is set and in Diagnostics", async ({ app }) => {
  await openPage(app, "Permissions");
  await expect(app.getByText("Not available on Windows")).toBeVisible();
  await openPage(app, "Diagnostics");
  await expect(app.getByText("The sandbox is turned on, but it does not work on Windows")).toBeVisible();
});

test("a launch command is written for PowerShell unless another shell is chosen", async ({ app }) => {
  await openPage(app, "Launch options");
  await expect(app.getByRole("radio", { name: "PowerShell" })).toBeChecked();
});

test("hooks from two organisation files are both shown", async ({ app }) => {
  const failures: string[] = [];
  app.on("pageerror", (error) => failures.push(error.message));
  await openPage(app, "Hooks");
  await chooseLevel(app, "managed");
  await expect.poll(() => failures).toEqual([]);
  await expect.poll(() => failures).toEqual([]);
  await expect(app.getByRole("main")).toContainText("team-notes.cmd");
  await chooseLevel(app, "effective");
  await expect(app.getByRole("main")).toContainText("team-notes.cmd");
});

test("organisation settings list every file they come from, and offer no change", async ({ app }) => {
  await openPage(app, "Claude settings");
  await chooseLevel(app, "managed");
  const main = app.getByRole("main");
  await expect(main).toContainText("C:\\Program Files\\ClaudeCode\\managed-settings.json");
  await expect(main).toContainText("C:\\Program Files\\ClaudeCode\\managed-settings.d\\10-team.json");
  const menu = await openRowMenu(app, "More for this file");
  await expect(menu.getByRole("menuitem", { name: /^Reset this file/ })).toHaveAttribute("aria-disabled", "true");
});

test("each WSL distribution has its own settings, and a stopped one is left alone until asked", async ({ app }) => {
  await openPage(app, "Environments");
  const main = app.getByRole("main");
  await expect(main).toContainText("C:\\home\\me\\.claude");
  await expect(main).toContainText("This distribution is stopped");

  await switchEnvironment(app, /Ubuntu/);
  await openPage(app, "Claude settings");
  await app.getByRole("searchbox", { name: "Filter settings" }).fill("model");
  await expect(modelControl(app)).toHaveText("Haiku");
});

test("Usage counts what was recorded in a Windows folder", async ({ app }) => {
  await openPage(app, "Usage");
  await expect(app.getByRole("main").getByTitle("C:\\work\\app")).toBeVisible();
});

test("a distribution without Claude Code is shown how to install it, on both pages", async ({ app }) => {
  await openPage(app, "Environments");
  const debian = app.locator("section").filter({ has: app.getByRole("heading", { name: "Debian (WSL)" }) });
  await debian.getByRole("button", { name: "Check", exact: true }).click();
  await expect(debian).toContainText("Claude Code is not installed here");
  await debian.getByRole("button", { name: "How to install" }).click();
  await expect(debian).toContainText("type Debian and press Enter");
  await expect(debian).toContainText("curl -fsSL https://claude.ai/install.sh | bash");

  await debian.getByRole("button", { name: "Use this" }).click();
  await openPage(app, "Overview");
  const main = app.getByRole("main");
  await expect(main.getByText("Not installed", { exact: true })).toBeVisible();
  await main.getByRole("button", { name: "How to install" }).click();
  await expect(main).toContainText("curl -fsSL https://claude.ai/install.sh | bash");
  await main.getByRole("button", { name: "Check again" }).click();
  await expect(app.getByText("Claude Code was not found yet.")).toBeVisible();
  // The sample is shared, so the choice is put back for what runs next.
  await switchEnvironment(app, /^Windows/);
});

test("a folder of a distribution typed for Windows is added to that distribution", async ({ app, backend }) => {
  await openPage(app, "Projects");
  await app.getByRole("textbox", { name: "Project folder path" }).fill("\\\\wsl.localhost\\Ubuntu\\home\\dev\\api");
  await app.getByRole("button", { name: "Add", exact: true }).first().click();
  await expect(app.getByText("That folder is inside Ubuntu (WSL)")).toBeVisible();
  expect((await projects(backend)).map((project) => project.path)).not.toContain("/home/dev/api");

  await app.getByRole("button", { name: "Add it in Ubuntu (WSL)" }).click();
  await expect(app.getByRole("button", { name: /^Environment:/ })).toContainText("Ubuntu");
  await expect(app.getByRole("main").getByText("/home/dev/api", { exact: true })).toBeVisible();

  // The sample is shared, so it is put back for what runs next.
  await (await openRowMenu(app, "More for api")).getByRole("menuitem", { name: "Remove from the list" }).click();
  await app.getByRole("button", { name: "Remove from list" }).click();
  await switchEnvironment(app, /^Windows/);
});
