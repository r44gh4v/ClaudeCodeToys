/**
 * Journeys for typed text: it is neither lost nor written to the wrong
 * place when the file changes, when the user moves on, or when a save does
 * not happen.
 */
import { type Page } from "@playwright/test";
import { type Backend, expect, openPage, reviewDialog, test, USER_SETTINGS } from "./fixtures";

const MEMORY = "/home/me/.claude/CLAUDE.md";

/** Writes a file behind the interface's back, as an editor or Claude Code would. */
async function writeOutside(backend: Backend, path: string, text: string) {
  const state = await backend.call<{ revision: string }>("config_read", { environment: "host", path });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path }, baseRevision: state.revision, change: { kind: "replaceText", text } },
    confirmed: true,
    feature: "settings",
    summary: null,
  });
}

/** What happens to the page when the user switches to another program and back. */
async function comeBack(page: Page) {
  await page.evaluate(() => {
    window.dispatchEvent(new Event("blur"));
    window.dispatchEvent(new Event("focus"));
  });
}

async function openMemory(page: Page) {
  await openPage(page, "Instructions");
  await page.getByRole("navigation", { name: "Instructions" }).getByRole("button", { name: /CLAUDE\.md/ }).first().click();
  const text = page.getByRole("textbox", { name: "Contents" });
  await expect(text).toHaveValue(/My rules/);
  return text;
}

const question = (page: Page) => page.getByRole("alertdialog");

test("a file changing under an editor keeps what was typed and asks which to keep", async ({ app, backend }) => {
  const before = await backend.file(MEMORY);
  const text = await openMemory(app);
  await text.fill("# Mine\n");
  await writeOutside(backend, MEMORY, `${before}- Written elsewhere.\n`);
  await comeBack(app);

  await expect(app.getByText("This changed on disk while you were editing")).toBeVisible();
  await expect(text).toHaveValue("# Mine\n");
  await expect(app.getByRole("button", { name: "Save", exact: true })).toBeDisabled();
  await app.getByRole("button", { name: "Compare" }).click();
  await expect(app.getByLabel("The new version")).toContainText("Written elsewhere.");
  await app.getByRole("button", { name: "Keep mine" }).click();
  await app.getByRole("button", { name: "Save", exact: true }).click();
  await expect.poll(() => backend.file(MEMORY)).toBe("# Mine\n");
  await writeOutside(backend, MEMORY, before);
});

test("leaving unsaved text asks first", async ({ app }) => {
  const text = await openMemory(app);
  await text.fill("# Half written\n");

  await app.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Hooks", exact: true }).click();
  await question(app).getByRole("button", { name: "Keep editing" }).click();
  await expect(text).toHaveValue("# Half written\n");
  await expect(app).toHaveURL(/#\/instructions/);

  await app.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Hooks", exact: true }).click();
  await question(app).getByRole("button", { name: "Discard changes" }).click();
  await expect(app.getByRole("heading", { level: 1, name: "Hooks" })).toBeVisible();
  await expect(await openMemory(app)).not.toHaveValue("# Half written\n");
});

test("a new document belongs to its project: switching asks, then drops it", async ({ app, backend }) => {
  const website = await backend.call<{ id: string }>("projects_add", { environment: "host", path: "/work/website", name: "Website" });
  await app.reload();
  await openPage(app, "Instructions");
  await app.getByRole("button", { name: "New rule" }).click();
  const dialog = app.getByRole("dialog");
  await dialog.getByRole("textbox", { name: "Name" }).fill("style");
  await dialog.getByRole("button", { name: "Continue" }).click();
  await expect(app.getByRole("heading", { name: "New rule" })).toBeVisible();

  await app.getByRole("button", { name: /^Project:/ }).click();
  await app.getByRole("menuitem", { name: /Website/ }).click();
  await question(app).getByRole("button", { name: "Discard changes" }).click();
  await expect(app.getByRole("heading", { name: "New rule" })).toBeHidden();
  await backend.call("projects_remove", { id: website.id });
});

test("a value typed for one level stays there, and survives a cancelled save", async ({ app, backend }) => {
  const website = await backend.call<{ id: string }>("projects_add", { environment: "host", path: "/work/website", name: "Website" });
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: website.id }, advanced: false } });
  await app.reload();
  await openPage(app, "Settings");
  const row = app.locator('[data-setting="hooks"]');
  await row.getByRole("button", { expanded: false }).first().click();
  const box = row.getByRole("textbox", { name: /as JSON/ });
  const typed = '{ "Stop": [{ "hooks": [{ "type": "command", "command": "echo done" }] }] }';
  await box.fill(typed);

  await row.getByRole("button", { name: "Save value" }).click();
  await reviewDialog(app).getByRole("button", { name: "Cancel" }).click();
  await expect(box).toHaveValue(typed);

  await app.getByRole("main").getByText("Project", { exact: true }).click();
  await question(app).getByRole("button", { name: "Discard changes" }).click();
  await row.getByRole("button", { expanded: false }).first().click();
  await expect(box).not.toHaveValue(typed);
  await backend.call("projects_remove", { id: website.id });
});

test("undo after a later change shows what else it would take back", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  await openPage(app, "Settings");
  const model = app.getByRole("textbox", { name: "Model", exact: true });
  await model.fill("sonnet");
  await model.press("Enter");
  await expect(app.getByRole("button", { name: "Undo" })).toBeVisible();
  await writeOutside(backend, USER_SETTINGS, (await backend.file(USER_SETTINGS)).replace("{", '{\n  "outputStyle": "Terse",'));

  await app.getByRole("button", { name: "Undo" }).click();
  await expect(reviewDialog(app)).toContainText("This file changed afterwards");
  await reviewDialog(app).getByRole("button", { name: "Cancel" }).click();
  expect(await backend.file(USER_SETTINGS)).toContain('"outputStyle": "Terse"');
  await writeOutside(backend, USER_SETTINGS, before);
});

test("skip to content moves to the page, not to a page that does not exist", async ({ app }) => {
  await openPage(app, "Settings");
  await app.getByRole("link", { name: "Skip to content" }).focus();
  await app.keyboard.press("Enter");
  await expect(app.getByRole("main")).toBeFocused();
  await expect(app.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
});

test("a server form is not half submitted, and comes back when the command fails", async ({ app }) => {
  await openPage(app, "MCP servers");
  await app.getByRole("button", { name: "Add server" }).first().click();
  const dialog = app.getByRole("dialog", { name: "Add an MCP server" });
  await dialog.getByRole("textbox", { name: "Name", exact: true }).fill("tickets");
  await dialog.getByRole("textbox", { name: "Program" }).fill("npx");
  await dialog.getByRole("textbox", { name: "New name" }).fill("REGION");
  await dialog.getByRole("button", { name: "Add server" }).click();
  await expect(dialog.getByText("Press Add to include")).toBeVisible();

  await dialog.getByRole("textbox", { name: "New name" }).fill("");
  await dialog.getByRole("button", { name: "Add server" }).click();
  // The sample backend has no answer for this command, so it fails.
  await app.getByRole("button", { name: "Close", exact: true }).first().click();
  await expect(dialog.getByRole("textbox", { name: "Name", exact: true })).toHaveValue("tickets");
});

test("a profile being written is not replaced without asking", async ({ app }) => {
  await openPage(app, "Profiles");
  await app.getByRole("button", { name: "New profile" }).click();
  await app.getByRole("textbox", { name: "Name" }).fill("Mine");
  await app.getByRole("button", { name: "New profile" }).click();
  await question(app).getByRole("button", { name: "Keep editing" }).click();
  await expect(app.getByRole("textbox", { name: "Name" })).toHaveValue("Mine");
});

/** Makes one backend command fail, as a broken connection or a refusal would. */
async function failing(page: Page, command: string) {
  await page.route("**/__cct/call", (route) =>
    (route.request().postDataJSON() as { cmd: string }).cmd === command
      ? route.fulfill({ json: { error: { code: "INTERNAL", message: `No answer to ${command}.`, retryable: false } } })
      : route.continue(),
  );
}

test("closing the window asks while something is unsaved", async ({ app }) => {
  const asks = () => app.evaluate(() => !window.dispatchEvent(new Event("beforeunload", { cancelable: true })));
  const text = await openMemory(app);
  expect(await asks()).toBe(false);
  await text.fill("# Half written\n");
  expect(await asks()).toBe(true);
});

test("saving a profile twice in a row makes one profile", async ({ app, backend }) => {
  await openPage(app, "Profiles");
  await app.getByRole("button", { name: "New profile" }).click();
  await app.getByRole("textbox", { name: "Name" }).fill("Only once");
  await app.locator("form").evaluate((form: HTMLFormElement) => {
    form.requestSubmit();
    form.requestSubmit();
  });
  await expect(app.getByRole("heading", { level: 2, name: "Only once" })).toBeVisible();
  const made = (await backend.call<{ id: string; name: string }[]>("profiles_list")).filter((profile) => profile.name === "Only once");
  expect(made).toHaveLength(1);
  await backend.call("profiles_delete", { id: made[0]!.id });
});

test("there is nothing to copy while no command could be built", async ({ app }) => {
  await failing(app, "cli_compose");
  await openPage(app, "Launch options");
  await expect(app.getByText("No answer to cli_compose.")).toBeVisible();
  await expect(app.getByRole("button", { name: "Copy", exact: true })).toBeDisabled();
});

test("a server that cannot be checked says so", async ({ app }) => {
  await failing(app, "mcp_check");
  await openPage(app, "MCP servers");
  await app.getByRole("button", { name: "Add server" }).first().click();
  const dialog = app.getByRole("dialog", { name: "Add an MCP server" });
  await dialog.getByRole("textbox", { name: "Name", exact: true }).fill("tickets");
  await dialog.getByRole("textbox", { name: "Program" }).fill("npx");
  await dialog.getByRole("button", { name: "Add server" }).click();
  await expect(dialog.getByText("No answer to mcp_check.")).toBeVisible();
});

test("hook commands that cannot be shown say why", async ({ app }) => {
  await failing(app, "hooks_assess");
  await openPage(app, "Hooks");
  await expect(app.getByText("The hook commands could not be shown")).toBeVisible();
  await expect(app.getByRole("button", { name: "Try again" })).toBeVisible();
});
