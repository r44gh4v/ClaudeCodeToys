/**
 * What is said before a server is handed to Claude Code, and hidden
 * characters in what is imported.
 */
import { expect, openPage, test } from "./fixtures";

test("adding a server with a written-out key says who else could read it first", async ({ app, backend }) => {
  await openPage(app, "MCP servers");
  await app.getByRole("button", { name: "Add server" }).first().click();
  const dialog = app.getByRole("dialog", { name: "Add an MCP server" });
  await dialog.getByLabel("Name", { exact: true }).fill("keyed");
  await dialog.getByLabel("Program").fill("npx");
  await dialog.getByRole("textbox", { name: "New name" }).fill("API_KEY");
  await dialog.getByRole("textbox", { name: "New value" }).fill("made-up-value");
  await dialog.getByRole("button", { name: "Add", exact: true }).click();
  await dialog.getByRole("button", { name: "Add server" }).click();
  await expect(dialog).toContainText("Other accounts on this computer can read");
  await expect(dialog).toContainText("${NAME}");
  const listed = await backend.call<{ servers: { name: string }[] }>("mcp_list", { environment: "host", projectRoot: null });
  expect(listed.servers.map((server) => server.name)).not.toContain("keyed");
  await expect(dialog.getByRole("button", { name: "Add anyway" })).toBeVisible();
  // A change to what was typed asks again.
  await dialog.getByLabel("Program").fill("node");
  await expect(dialog.getByRole("button", { name: "Add server" })).toBeVisible();
});

test("an imported server shows the characters that cannot be seen", async ({ app }) => {
  await openPage(app, "MCP servers");
  const file = JSON.stringify({ mcpServers: { sly: { command: "run", args: ["a\u202Etxt.exe"] } } });
  await app.getByLabel("Server file to import").setInputFiles({ name: "servers.json", mimeType: "application/json", buffer: Buffer.from(file) });
  const dialog = app.getByRole("dialog", { name: "Import servers" });
  await expect(dialog).toContainText("a\\u{202E}txt.exe");
  await expect(dialog).toContainText("characters that cannot be seen (U+202E)");
});

test("changing a server that holds a key says who could read it before anything runs", async ({ app }) => {
  await openPage(app, "MCP servers");
  await app.getByRole("button", { name: "issues", exact: true }).click();
  await app.getByRole("button", { name: "Change issues" }).click();
  const dialog = app.getByRole("dialog", { name: 'Change the server "issues"' });
  await dialog.getByLabel("Program").fill("node");
  await dialog.getByRole("button", { name: "Save changes" }).click();
  await expect(dialog).toContainText("Other accounts on this computer can read");
  await dialog.getByRole("button", { name: "Save anyway" }).click();
  await expect(dialog).toBeHidden();
});

test("copying a server that holds a key says who could read it before anything runs", async ({ app, backend }) => {
  const [project] = await backend.call<{ id: string }[]>("projects_list", { environment: "host" });
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project!.id }, advanced: false } });
  await app.reload();
  await openPage(app, "MCP servers");
  await app.getByRole("button", { name: "issues", exact: true }).click();
  await app.getByRole("button", { name: "Copy or move issues" }).click();
  const dialog = app.getByRole("dialog", { name: 'Copy the server "issues"' });
  await dialog.getByRole("radio", { name: "You, in one project" }).click();
  await dialog.getByRole("button", { name: "Copy server" }).click();
  await expect(dialog).toContainText("Other accounts on this computer can read");
  await dialog.getByRole("button", { name: "Continue anyway" }).click();
  await expect(dialog).toBeHidden();
});
