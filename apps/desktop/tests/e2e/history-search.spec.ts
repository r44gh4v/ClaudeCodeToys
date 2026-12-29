/**
 * Finding things again: older changes, search, the Overview, past
 * conversations and comparing profiles.
 */
import { type Backend, SAMPLE_SECRET, USER_SETTINGS, deleteHistory, expect, openPage, test, writeOutside, failing } from "./fixtures";

async function change(backend: Backend, key: string, value: unknown) {
  const state = await backend.call<{ revision: string }>("config_read", { environment: "host", path: USER_SETTINGS });
  await backend.call("config_commit", {
    request: {
      file: { environment: "host", path: USER_SETTINGS },
      baseRevision: state.revision,
      change: { kind: "jsonEdits", edits: [{ op: "set", path: [key], value }] },
    },
    confirmed: true,
    feature: "settings",
    summary: `Set ${key}`,
  });
}

// One sample backend serves the whole run, so what these journeys change is put
// back: the settings file, the registered projects and the recorded history.
let settings = "";
let registered = new Set<string>();
const projects = (backend: Backend) => backend.call<{ id: string }[]>("projects_list", { environment: "host" });
test.beforeEach(async ({ backend }) => {
  settings = await backend.file(USER_SETTINGS);
  registered = new Set((await projects(backend)).map((project) => project.id));
});
test.afterEach(async ({ backend }) => {
  if ((await backend.file(USER_SETTINGS)) !== settings) await writeOutside(backend, USER_SETTINGS, settings);
  for (const project of await projects(backend)) {
    if (!registered.has(project.id)) await backend.call("projects_remove", { id: project.id });
  }
  await backend.call("history_purge", { olderThanDays: null, dryRun: false });
});

test("changes older than the first 300 can be reached and searched", async ({ app, backend }) => {
  await change(backend, "language", "french");
  for (let number = 0; number < 305; number += 1) await change(backend, "model", `model-${number}`);

  await openPage(app, "History");
  const rows = app.getByRole("list", { name: "Changes, newest first" }).getByRole("listitem");
  await expect(rows).toHaveCount(300);
  await app.getByRole("button", { name: "Show older changes" }).click();
  await expect.poll(() => rows.count()).toBeGreaterThan(300);

  await app.getByRole("searchbox", { name: "Search history by file or description" }).fill("language");
  await expect(rows.first()).toContainText("Set language");
  await expect(rows.filter({ hasText: "Set model" })).toHaveCount(0);

  await deleteHistory(app);
  await app.getByRole("radio", { name: "All of them" }).click();
  await expect(app.getByRole("dialog")).toContainText(/covers all environments \(.+: \d+/);
});

test("search finds a skill and a server, and opens them", async ({ app }) => {
  await app.keyboard.press("Control+k");
  const box = app.getByRole("dialog").getByRole("combobox");
  await box.fill("review-pr");
  await app.getByRole("option", { name: /review-pr/ }).first().click();
  await expect(app.getByRole("heading", { level: 1, name: "Skills and commands" })).toBeVisible();
  await expect(app).toHaveURL(/file=.*review-pr/);

  await app.keyboard.press("Control+k");
  await box.fill("notion");
  await expect(app.getByRole("option", { name: /notion/ })).toBeVisible();
  // Names only: no value of a setting or a server is offered.
  await box.fill(SAMPLE_SECRET);
  await expect(app.getByRole("option")).toHaveCount(0);
});

test("search marks the first result, which Enter opens", async ({ app }) => {
  await app.keyboard.press("Control+k");
  const dialog = app.getByRole("dialog");
  const box = dialog.getByRole("combobox");
  const first = dialog.getByRole("option").first();
  const chosen = dialog.locator('[role="option"][aria-selected="true"]');

  await box.fill("mod");
  // A setting under its friendly name, with its key after it.
  await expect(first).toHaveAccessibleName(/^Default model\s*model/);
  await expect(chosen).toHaveCount(1);
  await expect(first).toHaveAttribute("aria-selected", "true");

  // The choice follows the arrow keys, and goes back to the first result when the words change.
  await app.keyboard.press("ArrowDown");
  await expect(dialog.getByRole("option").nth(1)).toHaveAttribute("aria-selected", "true");
  await box.fill("permissions");
  await expect(first).toHaveAttribute("aria-selected", "true");
  await app.keyboard.press("Enter");
  await expect(dialog).toHaveCount(0);
  await expect(app.getByRole("heading", { level: 1, name: "Permissions" })).toBeVisible();
});

test("search opens again at once after it was closed", async ({ app }) => {
  const dialog = app.getByRole("dialog");
  for (let time = 0; time < 3; time++) {
    await app.keyboard.press("Control+k");
    await expect(dialog.getByRole("combobox")).toBeFocused();
    await app.keyboard.press("Escape");
  }
  await app.keyboard.press("Control+k");
  await dialog.getByRole("combobox").fill("notion");
  await expect(app.getByRole("option", { name: /notion/ })).toBeVisible();

  // The same keys close it.
  await app.keyboard.press("Control+k");
  await expect(dialog).toHaveCount(0);
});

test("picking a flag in search filters the Launch options page that is already open", async ({ app }) => {
  await openPage(app, "Launch options");
  await app.keyboard.press("Control+k");
  await app.getByRole("dialog").getByRole("combobox").fill("--model");
  await app.getByRole("option", { name: /^--model/ }).first().click();
  const filter = app.getByRole("searchbox", { name: /Search|Filter/ }).first();
  await expect(filter).toHaveValue("--model");

  // Asking for the same flag again, after clearing the box, filters again.
  await filter.fill("");
  await app.keyboard.press("Control+k");
  await app.getByRole("dialog").getByRole("combobox").fill("--model");
  await app.getByRole("option", { name: /^--model/ }).first().click();
  await expect(filter).toHaveValue("--model");
});

test("a project whose folder is gone cannot be chosen in the top bar", async ({ app, backend }) => {
  await backend.call("projects_add", { environment: "host", path: "/work/website", name: null });
  await app.route("**/__cct/call", async (route) => {
    if ((route.request().postDataJSON() as { cmd: string }).cmd !== "projects_list") return route.fallback();
    const reply = (await (await route.fetch()).json()) as { ok: { exists: boolean }[] };
    await route.fulfill({ json: { ok: reply.ok.map((project) => ({ ...project, exists: false })) } });
  });
  await app.reload();
  await app.getByRole("button", { name: /Project:/ }).click();
  const item = app.getByRole("menuitem", { name: /website/ });
  await expect(item).toContainText("Folder not found");
  await expect(item).toBeDisabled();
});

test("the Overview says when its history and checks cannot be read", async ({ app }) => {
  await failing(app, "history_list");
  await failing(app, "diagnostics_run");
  await app.reload();
  await expect(app.getByText("Diagnostics could not be checked", { exact: false })).toBeVisible();
  await expect(app.getByText("No answer to history_list").first()).toBeVisible();
  await expect(app.getByText("Could not be read from History.")).toBeVisible();
});

test("Projects says when folders cannot be suggested", async ({ app }) => {
  await failing(app, "projects_discover");
  await openPage(app, "Projects");
  await expect(app.getByText("No answer to projects_discover.", { exact: false })).toBeVisible();
});

test("the Overview shows a broken server and the profile applied last", async ({ app, backend }) => {
  const project = await backend.call<{ id: string }>("projects_add", { environment: "host", path: "/work/app", name: null });
  const mcp = "/work/app/.mcp.json";
  const servers = await backend.file(mcp);
  await writeOutside(backend, mcp, '{ "mcpServers": { "half-made": { "type": "stdio" } } }\n');
  try {
    await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project.id }, advanced: false } });
    await app.reload();
    await expect(app.getByText('The MCP server "half-made" has a problem')).toBeVisible();
    await expect(app.getByRole("main").getByRole("link", { name: /MCP servers/ })).toHaveText(/^\s*Warning: MCP servers\s*1 with a problem\s*\d+\s*$/);
    await expect(app.getByText("Last profile applied")).toBeVisible();
  } finally {
    await writeOutside(backend, mcp, servers);
  }
});

test("choosing a project in the top bar counts as opening it", async ({ app, backend }) => {
  const project = await backend.call<{ id: string }>("projects_add", { environment: "host", path: "/work/website", name: null });
  await app.reload();
  await app.getByRole("button", { name: /Project:/ }).click();
  await app.getByRole("menuitem", { name: /website/ }).click();
  await expect
    .poll(async () => (await backend.call<{ id: string; lastOpenedAt: string | null }[]>("projects_list", { environment: "host" })).find((item) => item.id === project.id)?.lastOpenedAt)
    .toBeTruthy();
});

test("past conversations can be picked up again, without showing what was said", async ({ app }) => {
  await openPage(app, "Conversations");
  await expect(app.getByRole("button", { name: "Copy command" }).first()).toBeVisible();
  // The command itself is in the details of its row.
  await app.getByRole("main").locator("button[data-row-title]").last().click();
  await expect(app.getByText("claude --resume sample-0", { exact: false })).toBeVisible();
  await expect(app.getByText("private", { exact: false })).toHaveCount(0);
});

test("a profile can be compared with the current settings", async ({ app }) => {
  await openPage(app, "Profiles");
  await app.getByRole("link", { name: /Plan first/ }).click();
  await app.getByRole("button", { name: "Compare", exact: true }).click();
  const compare = app.getByRole("region", { name: "Compare" });
  await expect(compare.getByRole("rowheader", { name: "permissions.defaultMode" })).toBeVisible();
  await expect(compare.getByRole("status")).toContainText("Applying this profile would change");
});
