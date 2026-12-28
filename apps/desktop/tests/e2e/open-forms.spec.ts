/**
 * Journeys for open forms: what another program writes meanwhile is not
 * undone by saving them, and what is typed in them is not lost by accident.
 */
import { type Page } from "@playwright/test";
import { comeBack, expect, failing, openPage, test, USER_SETTINGS, writeOutside } from "./fixtures";

const question = (page: Page) => page.getByRole("alertdialog");
const hook = (command: string) => ({ hooks: [{ type: "command", command }] });
const settings = (more: object) => `${JSON.stringify(more, null, 2)}\n`;

test("a hook being changed is followed when it moves, and never saved over another", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  const commands = async () => (JSON.parse(await backend.file(USER_SETTINGS)) as { hooks: { PreToolUse: ReturnType<typeof hook>[] } }).hooks.PreToolUse.map((group) => group.hooks[0]!.command);
  await writeOutside(backend, USER_SETTINGS, settings({ hooks: { PreToolUse: [hook("echo one"), hook("echo two")] } }));
  await openPage(app, "Hooks");
  await app.getByRole("button", { name: "Change this PreToolUse hook" }).nth(1).click();
  const form = app.getByRole("dialog", { name: "Change a hook" });
  const command = form.getByRole("textbox", { name: "Command to run" });
  await command.fill("echo mine");

  await writeOutside(backend, USER_SETTINGS, settings({ hooks: { PreToolUse: [hook("echo new"), hook("echo one"), hook("echo two")] } }));
  await comeBack(app);
  await expect(app.getByText("echo new")).toBeAttached();
  await form.getByRole("button", { name: "Review and save" }).click();
  await app.getByRole("dialog", { name: "Review before saving" }).getByRole("button", { name: "Save hook" }).click();
  await expect.poll(commands).toEqual(["echo new", "echo one", "echo mine"]);

  await app.getByRole("button", { name: "Change this PreToolUse hook" }).nth(1).click();
  await command.fill("echo also mine");
  await writeOutside(backend, USER_SETTINGS, settings({ hooks: { PreToolUse: [hook("echo changed")] } }));
  await comeBack(app);
  await expect(form.getByText("This hook changed on disk while you were editing")).toBeVisible();
  await expect(form.getByRole("button", { name: "Review and save" })).toBeDisabled();
  await expect(command).toHaveValue("echo also mine");
  await writeOutside(backend, USER_SETTINGS, before);
});

test("a status line form keeps what another program changed in the fields left alone", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  const line = async () => (JSON.parse(await backend.file(USER_SETTINGS)) as { statusLine: unknown }).statusLine;
  await writeOutside(backend, USER_SETTINGS, settings({ statusLine: { type: "command", command: "echo old" } }));
  await openPage(app, "Status line");
  await app.getByRole("button", { name: "Change", exact: true }).click();
  const form = app.getByRole("dialog", { name: "Change the status line" });
  await form.getByRole("spinbutton", { name: /Refresh status line every/ }).fill("7");

  await writeOutside(backend, USER_SETTINGS, settings({ statusLine: { type: "command", command: "echo theirs" } }));
  await comeBack(app);
  await expect(form.getByRole("button", { name: "Review and save" })).toBeDisabled();
  await form.getByRole("button", { name: "Keep mine" }).click();
  await form.getByRole("button", { name: "Review and save" }).click();
  await app.getByRole("dialog", { name: "Review before saving" }).getByRole("button", { name: "Save status line" }).click();
  await expect.poll(line).toEqual({ type: "command", command: "echo theirs", refreshInterval: 7 });
  await writeOutside(backend, USER_SETTINGS, before);
});

test("Escape on a filled form asks before throwing it away", async ({ app }) => {
  await openPage(app, "Hooks");
  await app.getByRole("button", { name: "Add hook" }).first().click();
  const hookForm = app.getByRole("dialog", { name: "Add a hook" });
  await hookForm.getByRole("textbox", { name: "Command to run" }).fill("echo long");
  await app.keyboard.press("Escape");
  await question(app).getByRole("button", { name: "Keep editing" }).click();
  await expect(hookForm.getByRole("textbox", { name: "Command to run" })).toHaveValue("echo long");
  await app.keyboard.press("Escape");
  await question(app).getByRole("button", { name: "Discard changes" }).click();
  await expect(hookForm).toBeHidden();

  await openPage(app, "MCP servers");
  await app.getByRole("button", { name: "Add server" }).first().click();
  const server = app.getByRole("dialog", { name: "Add an MCP server" });
  await server.getByRole("textbox", { name: "Name", exact: true }).fill("tickets");
  await app.keyboard.press("Escape");
  await question(app).getByRole("button", { name: "Keep editing" }).click();
  await expect(server.getByRole("textbox", { name: "Name", exact: true })).toHaveValue("tickets");
});

test("a half-written rule or theme is not left without asking", async ({ app, backend }) => {
  const hooks = app.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Hooks", exact: true });
  await openPage(app, "Permissions");
  const rule = app.getByRole("textbox", { name: "Rule" });
  await rule.fill("Bash(ls)");
  await hooks.click();
  await question(app).getByRole("button", { name: "Keep editing" }).click();
  await expect(rule).toHaveValue("Bash(ls)");
  await hooks.click();
  await question(app).getByRole("button", { name: "Discard changes" }).click();

  await openPage(app, "Appearance");
  await app.getByRole("button", { name: "New theme" }).click();
  const create = app.getByRole("dialog", { name: "New theme" });
  await create.getByRole("textbox", { name: "Name" }).fill("Draft theme");
  await create.getByRole("button", { name: "Create theme" }).click();
  const accent = app.getByRole("textbox", { name: "Accent, light mode", exact: true });
  await accent.fill("#2f5fb3");
  await hooks.click();
  await question(app).getByRole("button", { name: "Keep editing" }).click();
  await app.getByRole("button", { name: "Back to Appearance" }).click();
  await question(app).getByRole("button", { name: "Keep editing" }).click();
  await expect(accent).toHaveValue("#2f5fb3");
  await app.getByRole("button", { name: "Back to Appearance" }).click();
  await question(app).getByRole("button", { name: "Discard changes" }).click();
  await expect(app.getByRole("heading", { level: 1, name: "Appearance" })).toBeVisible();
  await backend.call("themes_delete", { id: "draft-theme" });
  await backend.call("prefs_set", { key: "appearance", value: null });
});

test("text another program also wrote is no longer unsaved", async ({ app, backend }) => {
  const memory = "/home/me/.claude/CLAUDE.md";
  const before = await backend.file(memory);
  await openPage(app, "Instructions");
  await app.getByRole("navigation", { name: "Instructions" }).getByRole("button", { name: /CLAUDE\.md/ }).first().click();
  const text = app.getByRole("textbox", { name: "Contents" });
  await expect(text).toHaveValue(/My rules/);
  await text.fill("# The same\n");
  await writeOutside(backend, memory, "# The same\n");
  await comeBack(app);
  await expect(app.getByRole("button", { name: "Save", exact: true })).toBeDisabled();
  await openPage(app, "Hooks");
  await writeOutside(backend, memory, before);
});

test("a new document does not follow to another computer", async ({ app }) => {
  await openPage(app, "Instructions");
  await app.getByRole("button", { name: "New rule" }).click();
  const dialog = app.getByRole("dialog");
  await dialog.getByRole("textbox", { name: "Name" }).fill("style");
  await dialog.getByRole("button", { name: "Continue" }).click();
  // The page's heading, not the dialog's: that has the same words and is still there while it fades out.
  const unsaved = app.getByRole("main").getByRole("heading", { level: 2, name: "New rule" });
  await expect(unsaved).toBeVisible();
  await app.getByRole("button", { name: /^Environment:/ }).click();
  await app.getByRole("menuitem", { name: /Ubuntu/ }).click();
  await question(app).getByRole("button", { name: "Discard changes" }).click();
  await expect(unsaved).toBeHidden();
});

test("a server change that fails comes back as it was typed", async ({ app }) => {
  await openPage(app, "MCP servers");
  await app.getByRole("button", { name: "Change notion" }).click();
  const form = app.getByRole("dialog", { name: /Change the server/ });
  await form.getByRole("textbox", { name: "Address" }).fill("https://mcp.example.com/changed");
  await failing(app, "mcp_edit");
  await form.getByRole("button", { name: "Save changes" }).click();
  await app.getByRole("button", { name: "Close", exact: true }).first().click();
  await expect(form.getByRole("textbox", { name: "Address" })).toHaveValue("https://mcp.example.com/changed");
});

test("a status line command that cannot be shown says why", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  await writeOutside(backend, USER_SETTINGS, settings({ statusLine: { type: "command", command: "echo hi" } }));
  await failing(app, "hooks_assess");
  await openPage(app, "Status line");
  await expect(app.getByText("The command could not be shown")).toBeVisible();
  await writeOutside(backend, USER_SETTINGS, before);
});

test("a key, a link and a notice that do not work say so", async ({ app }) => {
  const notice = { id: "n1", environment: "host", detectedAt: "2026-01-01T00:00:00Z", acknowledged: false, diff: { fromVersion: "1.0.0", toVersion: "1.1.0", changes: [] } };
  await app.route("**/__cct/call", (route) => {
    const { cmd } = route.request().postDataJSON() as { cmd: string };
    return cmd === "registry_changes" ? route.fulfill({ json: { ok: [notice] } }) : route.fallback();
  });
  await failing(app, "registry_acknowledge");
  await failing(app, "open_external");
  await app.reload();
  await app.getByRole("button", { name: "See what changed" }).click();
  await app.getByRole("button", { name: "Mark as read" }).click();
  await expect(app.getByText("That could not be marked as read.")).toBeVisible();

  await app.evaluate(() => Object.defineProperty(navigator, "clipboard", { value: { writeText: () => Promise.reject(new Error("no")) } }));
  await openPage(app, "Settings");
  const more = app.getByRole("button", { name: "More actions for Default model", exact: true });
  await more.click();
  await app.getByRole("menuitem", { name: "Copy the key" }).click();
  await expect(app.getByText("The key could not be copied.")).toBeVisible();
  await more.click();
  await app.getByRole("menuitem", { name: /documentation|reference|docs/i }).click();
  await expect(app.getByText("The browser could not be opened.")).toBeVisible();
});
