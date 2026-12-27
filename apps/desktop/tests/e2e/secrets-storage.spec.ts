/**
 * Credentials with no shape that gives them away: in a new server's command
 * line, and in the forms for changing a hook or the status line.
 */
import { type Backend, USER_SETTINGS, expect, openPage, test } from "./fixtures";

async function replace(backend: Backend, text: string): Promise<void> {
  const state = await backend.call<{ revision: string }>("config_read", { environment: "host", path: USER_SETTINGS });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path: USER_SETTINGS }, baseRevision: state.revision, change: { kind: "replaceText", text } },
    confirmed: true,
    feature: "tests",
    summary: null,
  });
}

test("adding a server never shows its credentials in the run dialog", async ({ app }) => {
  await openPage(app, "MCP servers");
  await app.getByRole("main").getByRole("button", { name: "Add server" }).first().click();
  const form = app.getByRole("dialog");
  await form.getByRole("textbox", { name: "Name", exact: true }).fill("private");
  await form.getByRole("radio", { name: /everywhere/ }).click();
  await form.getByRole("textbox", { name: "Program" }).fill("npx");
  await form.getByRole("textbox", { name: "Arguments, one per line" }).fill("server\n--api-key\n9f8a7b6c5d");
  await form.getByRole("button", { name: "Add server" }).click();

  const run = app.getByRole("dialog", { name: "Adding private" });
  await expect(run).toContainText("claude mcp add-json private");
  await expect(run).toContainText("--api-key");
  await expect(app.locator("body")).not.toContainText("9f8a7b6c5d");
});

test("the forms for a hook and the status line ask before showing a credential", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  const settings = JSON.parse(original) as Record<string, unknown>;
  const command = 'curl -H "x-api-key: 9f8a7b6c5d" https://example.com/done'; // gitleaks:allow (made up)
  settings.hooks = { Stop: [{ hooks: [{ type: "command", command }] }] };
  settings.statusLine = { type: "command", command };
  await replace(backend, JSON.stringify(settings, null, 2));

  for (const [page, open] of [
    ["Hooks", "Change this Stop hook"],
    ["Status line", "Change"],
  ] as const) {
    await openPage(app, page);
    await app.getByRole("main").getByRole("button", { name: open, exact: true }).click();
    const form = app.getByRole("dialog");
    await expect(form.getByTestId("hidden-credential")).toContainText("x-api-key:");
    await expect(app.locator("body")).not.toContainText("9f8a7b6c5d");
    await expect(form.locator("textarea")).toHaveCount(0);

    await form.getByRole("button", { name: /Show and edit/ }).click();
    await expect(form.locator("textarea")).toHaveValue(command);
    await form.getByRole("button", { name: "Cancel" }).click();
  }

  // The review before saving and History show the file's own lines, where the
  // command's quotes are escaped.
  await openPage(app, "Status line");
  await app.getByRole("main").getByRole("button", { name: "Change", exact: true }).click();
  const form = app.getByRole("dialog");
  await form.getByRole("button", { name: /Show and edit/ }).click();
  await form.locator("textarea").fill(`${command}?v=2`);
  await form.getByRole("button", { name: /Save|Review/ }).click();
  const review = app.getByRole("dialog").filter({ hasText: "?v=2" });
  await expect(review.getByText("x-api-key:").first()).toBeVisible();
  await expect(review).not.toContainText("9f8a7b6c5d");
  await review.getByRole("button", { name: "Cancel" }).click();
  // Leaving the changed form asks first, and says nothing of what was typed.
  await app.keyboard.press("Escape");
  const question = app.getByRole("alertdialog");
  await expect(question).not.toContainText("9f8a7b6c5d");
  await question.getByRole("button", { name: /Discard/ }).click();
  await expect(app.getByRole("dialog")).toHaveCount(0);

  await replace(backend, original);
  await openPage(app, "History");
  await app.getByRole("list", { name: "Changes, newest first" }).getByRole("link").first().click();
  await expect(app.locator("body")).toContainText("x-api-key:");
  await expect(app.locator("body")).not.toContainText("9f8a7b6c5d");
});
