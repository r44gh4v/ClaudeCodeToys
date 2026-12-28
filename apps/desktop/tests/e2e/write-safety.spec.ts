/**
 * Journeys for saves that must not lose anything: applying a profile that
 * holds empty entries, and putting back an earlier version that the app
 * would not accept as an edit.
 */
import { type Backend, SAMPLE_SECRET, USER_SETTINGS, chooseLevel, expect, openNewestChange, openPage, reviewDialog, test } from "./fixtures";

const WEBSITE_SETTINGS = "/work/website/.claude/settings.json";

async function save(backend: Backend, path: string, text: string) {
  const state = await backend.call<{ revision: string }>("config_read", { environment: "host", path });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path }, baseRevision: state.revision, change: { kind: "replaceText", text } },
    confirmed: true,
    feature: "settings",
    summary: null,
  });
}

test("apply a profile with empty entries: what it does not name stays", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  const profile = await backend.call<{ id: string }>("profiles_save", {
    id: null,
    name: "Terse answers",
    description: "Holds empty entries",
    settings: { outputStyle: "Terse", env: {}, permissions: { deny: [] } },
  });
  await openPage(app, "Profiles");
  await app.getByRole("navigation", { name: "Profiles" }).getByRole("link", { name: /Terse answers/ }).click();
  await app.getByRole("button", { name: "Review and apply" }).click();
  await reviewDialog(app).getByRole("button", { name: "Apply profile" }).click();
  await expect(reviewDialog(app)).toBeHidden();

  const after = JSON.parse(await backend.file(USER_SETTINGS));
  const original = JSON.parse(before);
  expect(after.outputStyle).toBe("Terse");
  expect(after.env).toEqual(original.env);
  expect(after.permissions).toEqual(original.permissions);

  await save(backend, USER_SETTINGS, before);
  await backend.call("profiles_delete", { id: profile.id });
});

test("put back an earlier version that has a problem, and save a copy of it", async ({ app, backend }) => {
  // The sample backend knows this folder; only a registered project may be read.
  const website = await backend.call<{ id: string }>("projects_add", { environment: "host", path: "/work/website", name: "Website" });
  const earlier = await backend.file(WEBSITE_SETTINGS);
  await save(backend, WEBSITE_SETTINGS, '{\n  "cleanupPeriodDays": 60\n}\n');

  await openPage(app, "History");
  await openNewestChange(app);
  await expect(app.getByText("The earlier version has a problem that it would bring back")).toBeVisible();
  await app.getByRole("button", { name: "Save a copy of the earlier version" }).click();
  await expect(app.getByText("Saved a copy of the earlier version")).toBeVisible();

  await app.getByRole("button", { name: "Restore the version before this" }).click();
  await reviewDialog(app).getByRole("button", { name: "Restore" }).click();
  await expect.poll(() => backend.file(WEBSITE_SETTINGS)).toBe(earlier);
  await backend.call("projects_remove", { id: website.id });
});

test("a copy of a version holding a token is saved only after a second yes", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  expect(before).toContain(SAMPLE_SECRET);
  await save(backend, USER_SETTINGS, before.replace('"opus"', '"sonnet"'));

  await openPage(app, "History");
  await openNewestChange(app);
  await app.getByRole("button", { name: "Save a copy of the earlier version" }).click();
  const question = app.getByRole("alertdialog");
  await expect(question).toContainText("password or token");
  await expect(app.getByText("Saved a copy of the earlier version")).toBeHidden();
  await question.getByRole("button", { name: "Save the copy" }).click();
  await expect(app.getByText("Saved a copy of the earlier version")).toBeVisible();

  await save(backend, USER_SETTINGS, before);
});

test("a file set to read-only says so on every page that would change it", async ({ app, backend }) => {
  const website = await backend.call<{ id: string }>("projects_add", { environment: "host", path: "/work/website", name: "Website" });
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: website.id }, advanced: false } });
  await app.reload();
  for (const name of ["Claude settings", "Permissions", "Hooks", "Status line"]) {
    await openPage(app, name);
    await chooseLevel(app, "local");
    await expect(app.getByText("This file is set to read-only on disk")).toBeVisible();
  }
  await backend.call("projects_remove", { id: website.id });
});
