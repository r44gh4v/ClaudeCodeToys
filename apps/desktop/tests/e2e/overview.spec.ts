/**
 * What the Overview says about recent changes, checked where saying it wrongly
 * would mislead.
 */
import { USER_SETTINGS, expect, test } from "./fixtures";

test("a change of several files is one row among the recent changes", async ({ app, backend }) => {
  const skill = "/home/me/.claude/skills/review-pr/SKILL.md";
  const original = await backend.file(skill);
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
    summary: "Turned spinner tips off",
  });
  const renamed = await backend.call<{ batch: string }>("docs_rename", { environment: "host", kind: "skill", source: skill, name: "review-changes" });

  try {
    await app.reload();
    const recent = app.locator("section").filter({ has: app.getByRole("heading", { name: "Recent changes", exact: true }) });
    await expect(recent.getByText("2 steps")).toBeVisible();
    // The steps are not listed one by one, each with an Undo that would take back half the change.
    await expect(recent.getByText(/review-changes/)).toHaveCount(1);
    await expect(recent.getByText("Turned spinner tips off")).toBeVisible();

    await recent.getByRole("button", { name: "Open in History" }).first().click();
    await expect(app.getByRole("heading", { level: 1, name: "History" })).toBeVisible();
    await expect(app.getByRole("button", { name: "Undo all" })).toBeVisible();
  } finally {
    await backend.call("history_restore_batch", { batch: renamed.batch, confirmed: true });
    const { revision } = await backend.call<{ revision: string }>("config_read", { environment: "host", path: USER_SETTINGS });
    await backend.call("history_restore", { id: single.historyId, baseRevision: revision, confirmed: true });
  }
  expect(await backend.file(skill)).toBe(original);
});
