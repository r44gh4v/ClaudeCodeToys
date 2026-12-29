/**
 * Turned-off servers, copying a server, ready-made hooks, and taking
 * servers and hooks to a file and back.
 */
import type { Page } from "@playwright/test";
import { type Backend, USER_SETTINGS, expect, openPage, openRowMenu, test } from "./fixtures";

async function replace(backend: Backend, path: string, text: string): Promise<void> {
  const state = await backend.call<{ revision: string | null }>("config_read", { environment: "host", path });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path }, baseRevision: state.revision, change: { kind: "replaceText", text } },
    confirmed: true,
    feature: "tests",
    summary: null,
  });
}

async function chooseProject(page: Page, backend: Backend): Promise<void> {
  const [project] = await backend.call<{ id: string }[]>("projects_list", { environment: "host" });
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project!.id }, advanced: false } });
  await page.reload();
  await expect(page.getByRole("button", { name: /^Project:/ })).not.toContainText("No project");
}

const review = (page: Page) => page.getByRole("dialog").filter({ has: page.getByRole("button", { name: /^(Save change|Turn back on|Copy server|Add hook|Add server)$/ }) });

test("approving a server turned off in your own settings turns it back on", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  await replace(backend, USER_SETTINGS, JSON.stringify({ ...JSON.parse(original), disabledMcpjsonServers: ["github"] }, null, 2));
  try {
    await chooseProject(app, backend);
    await openPage(app, "MCP servers");
    const server = app.getByTestId("mcp-server-project-github");
    await expect(server).toContainText("Turned off");
    await server.getByRole("button", { name: "Turn on" }).click();
    await review(app).getByRole("button", { name: "Turn back on" }).click();
    // The row says nothing about an approved server; its details do.
    await expect(server).not.toContainText("Turned off");
    await server.getByRole("button", { name: "github", exact: true }).click();
    await expect(server).toContainText("Approved");
    expect(await backend.file(USER_SETTINGS)).not.toContain('"github"');
  } finally {
    await replace(backend, USER_SETTINGS, original);
  }
});

test("a server is copied into the project's shared file", async ({ app, backend }) => {
  const path = "/work/app/.mcp.json";
  const original = await backend.file(path);
  try {
    await chooseProject(app, backend);
    await openPage(app, "MCP servers");
    await app.getByRole("button", { name: "notion", exact: true }).click();
    await app.getByRole("button", { name: "Copy or move notion" }).click();
    const dialog = app.getByRole("dialog", { name: 'Copy the server "notion"' });
    await dialog.getByRole("radio", { name: /^Everyone on / }).click();
    await dialog.getByRole("button", { name: "Copy server" }).click();
    await review(app).getByRole("button", { name: "Copy server" }).click();
    await expect(app.getByTestId("mcp-server-project-notion")).toBeVisible();
    expect(await backend.file(path)).toContain("https://mcp.notion.com/mcp");
  } finally {
    await replace(backend, path, original);
  }
});

test("a ready-made hook is shown in full, reviewed and added", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  try {
    await openPage(app, "Hooks");
    await (await openRowMenu(app, "More for hooks")).getByRole("menuitem", { name: "Ready-made hooks" }).click();
    const dialog = app.getByRole("dialog", { name: "Ready-made hooks" });
    await expect(dialog).toContainText("prettier.cjs");
    await dialog.getByRole("button", { name: /^Add: (Show a notification|Play a sound)$/ }).click();
    await review(app).getByRole("button", { name: "Add hook" }).click();
    await expect.poll(() => backend.file(USER_SETTINGS)).toContain('"Notification"');
  } finally {
    await replace(backend, USER_SETTINGS, original);
  }
});

test("hooks go to a file and come back", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  try {
    await openPage(app, "Hooks");
    const downloading = app.waitForEvent("download");
    await (await openRowMenu(app, "More for hooks")).getByRole("menuitem", { name: "Export hooks" }).click();
    const file = await (await downloading).path();

    const settings = JSON.parse(original) as Record<string, unknown>;
    delete settings.hooks;
    await replace(backend, USER_SETTINGS, JSON.stringify(settings, null, 2));
    await app.getByLabel("Hooks file to import").setInputFiles(file);
    const dialog = app.getByRole("dialog", { name: "Import hooks" });
    await expect(dialog).toContainText("prettier");
    await dialog.getByRole("button", { name: "Review and add" }).click();
    await review(app).getByRole("button", { name: "Add hook" }).click();
    await expect.poll(() => backend.file(USER_SETTINGS)).toContain("prettier");
  } finally {
    await replace(backend, USER_SETTINGS, original);
  }
});

test("servers from a file are listed without credentials and added", async ({ app, backend }) => {
  const path = "/work/app/.mcp.json";
  const original = await backend.file(path);
  try {
    await chooseProject(app, backend);
    await openPage(app, "MCP servers");
    const text = JSON.stringify({ mcpServers: { tracker: { command: "npx", args: ["tracker", "--api-key", "9f8a7b6c5d"] } } });
    await app.getByLabel("Server file to import").setInputFiles({ name: "servers.json", mimeType: "application/json", buffer: Buffer.from(text) });
    const dialog = app.getByRole("dialog", { name: "Import servers" });
    await expect(dialog).toContainText("${API_KEY}");
    await expect(app.locator("body")).not.toContainText("9f8a7b6c5d");
    await dialog.getByRole("radio", { name: /^Everyone on / }).click();
    await dialog.getByRole("button", { name: "Add tracker" }).click();
    await review(app).getByRole("button", { name: "Add server" }).click();
    await expect.poll(() => backend.file(path)).toContain("tracker");
  } finally {
    await replace(backend, path, original);
  }
});

test("a removed hook is put back only after the same question as adding it", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  const run = { type: "command", command: "echo twice" };
  const hooks = async () => (JSON.parse(await backend.file(USER_SETTINGS)) as { hooks: { PreToolUse: { matcher?: string }[] } }).hooks.PreToolUse.map((group) => group.matcher);
  try {
    // The same command for two matchers, so that the command text alone does not tell them apart.
    await replace(backend, USER_SETTINGS, JSON.stringify({ hooks: { PreToolUse: [{ matcher: "Bash", hooks: [run] }, { matcher: "Edit", hooks: [run] }] } }, null, 2));
    await openPage(app, "Hooks");
    await app.getByRole("button", { name: "Change, duplicate or remove this PreToolUse hook" }).nth(1).click();
    await app.getByRole("menuitem", { name: "Remove" }).click();
    await expect.poll(hooks).toEqual(["Bash"]);

    await openPage(app, "History");
    await app.getByRole("list", { name: "Changes, newest first" }).getByRole("link").first().click();
    const restore = app.getByRole("button", { name: "Restore the version before this" });
    await restore.click();
    const question = app.getByRole("dialog", { name: "Restore a version with less protection?" });
    await expect(question).toContainText("The PreToolUse hook echo twice (matcher Edit) will run automatically with your permissions.");
    await question.getByRole("button", { name: "Cancel" }).click();
    await expect(question).toBeHidden();
    expect(await hooks()).toEqual(["Bash"]);

    await restore.click();
    await question.getByRole("button", { name: "Restore" }).click();
    await expect.poll(hooks).toEqual(["Bash", "Edit"]);
  } finally {
    await replace(backend, USER_SETTINGS, original);
  }
});
