/**
 * What the Overview says about the installation and about recent changes,
 * checked where saying it wrongly would mislead.
 */
import { USER_SETTINGS, expect, test } from "./fixtures";

interface Status {
  installations: { active: boolean; version: string | null; path: string; problem: string | null }[];
}

test("an installation that reports no version is not called missing", async ({ app, backend }) => {
  const status = await backend.call<Status>("environment_status", { environment: "host", refresh: false });
  status.installations = status.installations.slice(0, 1).map((found) => ({ ...found, active: false, version: null, problem: "It did not answer." }));
  await app.route("**/__cct/call", (route) =>
    (route.request().postDataJSON() as { cmd: string }).cmd === "environment_status" ? route.fulfill({ json: { ok: status } }) : route.fallback(),
  );
  await app.reload();

  await expect(app.getByRole("main").getByText("No version", { exact: true })).toBeVisible();
  await expect(app.getByRole("main").getByText("Not installed", { exact: true })).toHaveCount(0);
  await app.getByRole("button", { name: "See why" }).click();
  await expect(app.getByRole("heading", { level: 1, name: "Environments" })).toBeVisible();
});

test("a change of several files is one row among the recent changes", async ({ app, backend }) => {
  const skill = "/home/me/.claude/skills/review-pr/SKILL.md";
  const original = await backend.file(skill);
  const before = await backend.file(USER_SETTINGS);
  // Names of this run only: what earlier journeys changed is in the list too.
  const tag = Date.now().toString(36);
  const [name, summary] = [`review-${tag}`, `Turned spinner tips off (${tag})`];
  // Something of one file as well, which keeps its own Undo.
  const settings = await backend.call<{ revision: string }>("config_read", { environment: "host", path: USER_SETTINGS });
  const single = await backend.call<{ historyId: string }>("config_commit", {
    request: {
      file: { environment: "host", path: USER_SETTINGS },
      baseRevision: settings.revision,
      change: { kind: "jsonEdits", edits: [{ op: "set", path: ["spinnerTipsEnabled"], value: false }] },
    },
    confirmed: false,
    feature: "tests",
    summary,
  });
  const renamed = await backend.call<{ batch: string }>("docs_rename", { environment: "host", kind: "skill", source: skill, name });

  try {
    await app.reload();
    const recent = app.locator("section").filter({ has: app.getByRole("heading", { name: "Recent changes", exact: true }) });
    await expect(recent.getByText("2 steps").first()).toBeVisible();
    // The steps are not listed one by one, each with an Undo that would take back half the change.
    await expect(recent.getByText(new RegExp(name))).toHaveCount(1);
    await expect(recent.getByText(summary, { exact: true })).toBeVisible();

    // The change of one file keeps its Undo, and it is the only Undo above the rename.
    await recent.getByRole("button", { name: "Undo" }).first().click();
    await expect.poll(() => backend.file(USER_SETTINGS)).toBe(before);

    await recent.getByRole("button", { name: "Open in History" }).first().click();
    await expect(app.getByRole("heading", { level: 1, name: "History" })).toBeVisible();
    await expect(app.getByRole("button", { name: "Undo all" })).toBeVisible();
  } finally {
    await backend.call("history_restore_batch", { batch: renamed.batch, confirmed: true });
    // Only when the Undo above was not reached.
    const now = await backend.call<{ revision: string; text: string }>("config_read", { environment: "host", path: USER_SETTINGS });
    if (now.text !== before) await backend.call("history_restore", { id: single.historyId, baseRevision: now.revision, confirmed: true });
  }
  expect(await backend.file(skill)).toBe(original);
});

test("a hidden section asks for nothing", async ({ app, backend }) => {
  const hidden = ["status", "attention", "settings", "extensions", "history", "registry"];
  await backend.call("prefs_set", { key: "dashboard", value: { order: hidden, hidden } });
  const asked: string[] = [];
  // Away from the page that is already loaded, which may still be asking for what it shows.
  await app.goto("about:blank");
  app.on("request", (request) => {
    if (request.url().endsWith("/__cct/call")) asked.push((request.postDataJSON() as { cmd: string }).cmd);
  });
  try {
    await app.goto("/");
    await expect(app.getByText("Every section is hidden")).toBeVisible();
    await app.waitForLoadState("networkidle");
    // What only the sections read. Settings, history and diagnostics have no other reader on this page.
    for (const command of ["settings_overview", "history_list", "diagnostics_run", "mcp_list", "docs_list", "hooks_list", "plugins_list", "registry_get", "registry_changes"]) {
      expect(asked).not.toContain(command);
    }
  } finally {
    await backend.call("prefs_set", { key: "dashboard", value: null });
  }
});
