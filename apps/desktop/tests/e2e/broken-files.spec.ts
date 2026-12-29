/**
 * A file that cannot be read says nothing: every page names it, leads to it
 * and claims nothing about what it holds.
 *
 * The sample backend refuses to save a broken file, so its answers are changed
 * on the way.
 */
import type { Page } from "@playwright/test";
import { expect, test, USER_SETTINGS } from "./fixtures";

const MANAGED = "/etc/claude-code/managed-settings.json";
const MCP_FILE = "/work/app/.mcp.json";
const problem = { line: 4, column: 5, message: "expected a comma" };

type Reply = { ok: Record<string, unknown> };
type Layer = { file: { path: string } };

/** Changes the sample backend's answers to the named commands. */
async function answering(app: Page, changes: Record<string, (ok: Record<string, unknown>) => void>) {
  await app.route("**/__cct/call", async (route) => {
    const { cmd } = route.request().postDataJSON() as { cmd: string };
    const response = await route.fetch();
    const change = changes[cmd];
    if (!change) return route.fulfill({ response });
    const reply = (await response.json()) as Reply;
    change(reply.ok);
    return route.fulfill({ response, json: reply });
  });
}

const broken =
  (...paths: string[]) =>
  (ok: Record<string, unknown>) => {
    for (const layer of ok.layers as Layer[]) {
      if (paths.includes(layer.file.path)) Object.assign(layer, { parseProblem: problem, value: {}, secretKeys: [] });
    }
  };

const note = (app: Page, path: string) => app.getByRole("alert").filter({ hasText: path });

async function chooseProject(app: Page, backend: { call<T>(cmd: string, args?: unknown): Promise<T> }) {
  const projects = await backend.call<{ id: string; path: string }[]>("projects_list", { environment: "host" });
  const project = projects.find((item) => item.path === "/work/app");
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project?.id }, advanced: false } });
}

test("an organisation file that cannot be read is never said to set nothing", async ({ app }) => {
  await answering(app, { settings_overview: broken(MANAGED) });
  const main = app.getByRole("main");
  for (const page of ["statusline", "permissions", "hooks", "settings"]) {
    await app.goto(`/#/${page}?scope=managed`);
    await app.reload();
    await expect(note(app, MANAGED), page).toContainText("Your organisation's settings file is not valid JSON");
    await expect(main, page).not.toContainText("has set nothing");
    await expect(main, page).not.toContainText("sets no status line");
    await expect(main, page).not.toContainText("sets no hooks");
    await expect(main, page).toContainText("Not known until the file is fixed.");
    await expect(main.getByRole("link", { name: "View as text" }), page).toBeVisible();
  }
});

test("a broken settings file is named on every page that reads it, with the way to it", async ({ app }) => {
  await answering(app, { settings_overview: broken(USER_SETTINGS) });
  const main = app.getByRole("main");
  for (const page of ["statusline", "permissions", "hooks", "settings", "plugins", "mcp"]) {
    await app.goto(`/#/${page}`);
    await app.reload();
    await expect(note(app, USER_SETTINGS), page).toContainText("This settings file is not valid JSON");
    await main.getByRole("link", { name: "Fix it as text" }).click();
    await expect(app.getByRole("heading", { level: 1, name: "Claude settings" }), page).toBeVisible();
    await expect(main.getByRole("heading", { name: "Edit as text" }), page).toBeVisible();
  }
});

test("the combined view names the file it leaves out, and claims nothing for it", async ({ app }) => {
  await answering(app, { settings_overview: broken(USER_SETTINGS) });
  const main = app.getByRole("main");
  for (const page of ["statusline", "permissions", "hooks", "settings"]) {
    await app.goto(`/#/${page}?scope=effective`);
    await app.reload();
    await expect(note(app, USER_SETTINGS), page).toBeVisible();
    await expect(main, page).not.toContainText("Nothing is blocked.");
    await expect(main, page).not.toContainText("No hooks yet.");
    await expect(main.getByText("No custom status line", { exact: true }), page).toHaveCount(0);
  }
});

test("comparing the files does not read a broken one as setting nothing", async ({ app }) => {
  await answering(app, { settings_overview: broken(USER_SETTINGS) });
  await app.goto("/#/settings?view=compare");
  await app.reload();
  const main = app.getByRole("main");
  await expect(note(app, USER_SETTINGS)).toBeVisible();
  await expect(main.getByRole("table")).toContainText("Not known");
});

test("a broken shared server file is named and opened as text on MCP servers", async ({ app, backend }) => {
  await chooseProject(app, backend);
  await answering(app, {
    mcp_list: (ok) => {
      Object.assign(ok.projectFile as object, { parseProblem: problem });
      (ok.notes as string[]).push("The project's .mcp.json is not valid JSON, so its servers are not loaded: expected a comma");
      ok.servers = [];
    },
  });
  await app.goto("/#/mcp");
  await app.reload();
  const main = app.getByRole("main");
  await expect(note(app, MCP_FILE)).toContainText("line 4");
  await expect(main).not.toContainText("No servers yet.");
  await note(app, MCP_FILE).getByRole("button", { name: "Fix it as text" }).click();
  await expect(main.getByRole("textbox", { name: /^Contents of / })).toBeFocused();
});

test("plugin lists that cannot be read are not shown as empty", async ({ app }) => {
  const installed = "Claude Code's list of installed plugins could not be read: /p/installed_plugins.json is not valid JSON.";
  const known = "Claude Code's list of marketplaces could not be read: /p/known_marketplaces.json is not valid JSON.";
  await answering(app, {
    plugins_list: (ok) => Object.assign(ok, { plugins: [], missing: [], marketplaces: [], notes: [installed, known] }),
    plugins_catalog: (ok) => Object.assign(ok, { plugins: [], notes: [known] }),
  });
  await app.goto("/#/plugins");
  await app.reload();
  const main = app.getByRole("main");
  await expect(main.getByText(installed)).toBeVisible();
  await expect(main).not.toContainText("No plugins installed yet.");
  await expect(main).not.toContainText("No marketplaces are known yet.");
  await expect(main).not.toContainText("No marketplace lists a plugin yet.");
});

test("settings Claude Code keeps in its own file are not said to be unset when it cannot be read", async ({ app }) => {
  await answering(app, { settings_overview: (ok) => Object.assign(ok, { globalValues: null }) });
  await app.goto("/#/settings?key=autoConnectIde");
  await app.reload();
  await expect(app.getByRole("main").locator('[data-setting="autoConnectIde"]')).toContainText("Not known");
});
