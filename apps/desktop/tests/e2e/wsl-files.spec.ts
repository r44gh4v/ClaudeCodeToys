/**
 * What a slow environment such as WSL must not get wrong: saying that a save
 * is running, not waiting for slow looks, and naming the right place. The
 * sample backend answers at once, so answers are held back here.
 */
import type { Page, Route } from "@playwright/test";
import { expect, modelControl, openPage, openRowMenu, test } from "./fixtures";

const command = (route: Route) => (route.request().postDataJSON() as { cmd: string }).cmd;

/** Holds every call of `cmd` until released. */
async function hold(page: Page, cmd: string): Promise<() => void> {
  let release = () => {};
  const released = new Promise<void>((resolve) => (release = resolve));
  await page.route("**/__cct/call", async (route) => {
    if (command(route) === cmd) await released;
    await route.fallback();
  });
  return release;
}

test("a save says it is running, and says it is done before the views are read again", async ({ app }) => {
  await openPage(app, "Claude settings");
  const fastMode = app.getByRole("switch", { name: "Fast mode", exact: true });
  await expect(fastMode).toBeVisible();
  const commit = await hold(app, "config_commit");
  const reread = await hold(app, "settings_overview");
  const before = await fastMode.isChecked();
  await fastMode.click();
  await expect(app.getByText("Saving…")).toBeVisible();
  commit();
  await expect(app.getByText('Changed "Fast mode"')).toBeVisible();
  await expect(app.getByText("Saving…")).toBeHidden();
  reread();
  await expect(fastMode).toBeChecked({ checked: !before });
});

test("settings are shown while the installed version is still being read", async ({ app }) => {
  const release = await hold(app, "registry_get");
  await openPage(app, "Claude settings");
  await expect(modelControl(app)).toBeVisible();
  release();
});

test("a stopped distribution says that what it shows is from last time", async ({ app }) => {
  await app.route("**/__cct/call", async (route) => {
    if (command(route) !== "environments_list") return route.fallback();
    const response = await route.fetch();
    const reply = (await response.json()) as { ok: { wsl?: { state: string } | null }[] };
    for (const env of reply.ok) if (env.wsl) env.wsl.state = "stopped";
    await route.fulfill({ response, json: reply });
  });
  await app.reload();
  await openPage(app, "Environments");
  await app.getByRole("button", { name: "Check", exact: true }).click();
  await expect(app.getByText("Ubuntu is stopped", { exact: true })).toBeVisible();
  await expect(app.getByText("This is what was found last time.", { exact: false })).toBeVisible();
  await app.getByRole("button", { name: "Use this" }).click();
  await app.getByRole("button", { name: "Find environments" }).click();
  await expect(app.getByText("Looked again. Ubuntu is stopped, so it was not started.")).toBeVisible();
});

test("checking connections names the distribution the programs start in", async ({ app }) => {
  await openPage(app, "Environments");
  await app.getByRole("button", { name: "Use this" }).click();
  await openPage(app, "MCP servers");
  await app.getByRole("button", { name: "Check connections" }).click();
  await expect(app.getByRole("dialog")).toContainText("starts the programs below in Ubuntu");
});

test("save can be pressed while the cursor is still in a field", async ({ app }) => {
  await openPage(app, "Skills and commands");
  await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /review-pr/ }).click();
  const description = app.getByRole("textbox", { name: /^Description/ });
  await expect(description).toBeVisible();
  await description.fill("");
  await description.pressSequentially("Typed with spaces ");
  await expect(description).toHaveValue("Typed with spaces ");
  await expect(description).toBeFocused();
  await expect(app.getByRole("button", { name: "Save", exact: true })).toBeEnabled();
  await app.getByRole("button", { name: "Save", exact: true }).click();
  await expect(app.getByRole("textbox", { name: "The whole file" })).toHaveValue(/description: Typed with spaces\n/);
});

test("settings say when the installed version could not be read, and try again", async ({ app }) => {
  let failing = true;
  await app.route("**/__cct/call", async (route) => {
    // The files answer last, so the failure is there before the page first draws its rows.
    if (command(route) === "settings_overview" && failing) await new Promise((resolve) => setTimeout(resolve, 3000));
    if (command(route) !== "registry_get" || !failing) return route.fallback();
    await route.fulfill({ json: { error: { code: "ENV_UNAVAILABLE", retryable: true, message: "Ubuntu could not be reached." } } });
  });
  await app.reload();
  await openPage(app, "Claude settings");
  await expect(app.getByText("The installed version could not be read")).toBeVisible();
  await expect(app.getByText("Ubuntu could not be reached. What is shown comes from the list this app ships with and from your files.")).toBeVisible();
  await expect(modelControl(app)).toBeVisible();
  failing = false;
  await app.getByRole("button", { name: "Try again" }).click();
  await expect(app.getByText("The installed version could not be read")).toBeHidden();
});

test("duplicating a skill says it is done before the views are read again", async ({ app }) => {
  await openPage(app, "Skills and commands");
  await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /release-notes/ }).click();
  await (await openRowMenu(app, "More for this skill")).getByRole("menuitem", { name: "Duplicate" }).click();
  const dialog = app.getByRole("dialog");
  await dialog.getByRole("textbox").fill("notes-again");
  const reread = await hold(app, "docs_list");
  await dialog.getByRole("button", { name: "Continue" }).click();
  await expect(app.getByText('Copied as "notes-again"', { exact: false })).toBeVisible();
  await expect(dialog).toBeHidden();
  reread();
});

