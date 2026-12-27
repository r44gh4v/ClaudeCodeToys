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
  await form.getByRole("textbox", { name: "Arguments, one per line" }).fill("server\n--api-key\nplainvalue123");
  await form.getByRole("button", { name: "Add server" }).click();

  const run = app.getByRole("dialog", { name: "Adding private" });
  await expect(run).toContainText("claude mcp add-json private");
  await expect(run).toContainText("--api-key");
  await expect(app.locator("body")).not.toContainText("plainvalue123");
});

test("the forms for a hook and the status line ask before showing a credential", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  const settings = JSON.parse(original) as Record<string, unknown>;
  const command = 'curl -H "x-api-key: plainvalue123" https://example.com/done';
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
    await expect(app.locator("body")).not.toContainText("plainvalue123");
    await expect(form.locator("textarea")).toHaveCount(0);

    await form.getByRole("button", { name: /Show and edit/ }).click();
    await expect(form.locator("textarea")).toHaveValue(command);
    await form.getByRole("button", { name: "Cancel" }).click();
  }

  await replace(backend, original);
});
