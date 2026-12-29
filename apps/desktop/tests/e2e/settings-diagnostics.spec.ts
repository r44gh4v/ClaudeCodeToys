/**
 * Fixing a finding, resetting part of a file, finding a variable, comparing
 * files, and the two buttons that run Claude Code.
 */
import { USER_SETTINGS, chooseLevel, expect, openCategory, openPage, openRowMenu, reviewDialog, test, writeOutside } from "./fixtures";

test("Diagnostics checks again when it is opened, whatever the Overview found before", async ({ app, backend }) => {
  // Loaded anew, so that the answer waited for is not one of the first load.
  await app.goto("about:blank");
  const checked = app.waitForResponse((response) => (response.request().postDataJSON() as { cmd?: string } | null)?.cmd === "diagnostics_run");
  await app.goto("/");
  await checked;
  const original = await backend.file(USER_SETTINGS);
  try {
    await writeOutside(backend, USER_SETTINGS, JSON.stringify({ ...(JSON.parse(original) as object), skipDangerousModePermissionPrompt: true }, null, 2));
    await openPage(app, "Diagnostics");
    await expect(app.getByRole("main").getByText('The warning before "Skip all questions" is turned off')).toBeVisible();
  } finally {
    await writeOutside(backend, USER_SETTINGS, original);
  }
});

test("Diagnostics does not show the answer to a check that was running before it was opened", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  // The Overview's check, answered from the files as they were, arrives only after the page is opened.
  let release = () => {};
  const released = new Promise<void>((resolve) => (release = resolve));
  let asked = false;
  let answered = false;
  // Nothing the first load still has on its way is to be taken for the check that is held.
  await app.goto("about:blank");
  await app.route("**/__cct/call", async (route) => {
    if (asked || (route.request().postDataJSON() as { cmd: string }).cmd !== "diagnostics_run") return route.fallback();
    asked = true;
    const response = await route.fetch();
    const body = await response.text();
    answered = true;
    await released;
    await route.fulfill({ response, body });
  });
  await app.goto("/");
  await expect.poll(() => answered).toBe(true);
  try {
    await writeOutside(backend, USER_SETTINGS, JSON.stringify({ ...(JSON.parse(original) as object), skipDangerousModePermissionPrompt: true }, null, 2));
    await openPage(app, "Diagnostics");
    release();
    await expect(app.getByRole("main").getByText('The warning before "Skip all questions" is turned off')).toBeVisible();
  } finally {
    release();
    await writeOutside(backend, USER_SETTINGS, original);
  }
});

test("fix a finding: it leads to the setting, and is gone afterwards", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  await writeOutside(backend, USER_SETTINGS, JSON.stringify({ ...(JSON.parse(original) as object), skipDangerousModePermissionPrompt: true }, null, 2));
  // Nothing read before the file changed may be left.
  await app.reload();

  await openPage(app, "Diagnostics");
  const main = app.getByRole("main");
  const finding = main.getByText('The warning before "Skip all questions" is turned off');
  await expect(finding).toBeVisible();
  // The link of this finding, not merely some finding's.
  await main.getByRole("link", { name: "Show the setting" }).and(main.locator('a[href*="key=skipDangerousModePermissionPrompt"]')).click();
  // It opens on what applies now, which is read only: the change is made in the file.
  const skip = main.locator('[data-setting="skipDangerousModePermissionPrompt"]');
  await expect(skip).toBeInViewport();
  await chooseLevel(app, "user");
  await skip.getByRole("button", { name: "Skip no-permissions warning", exact: true }).click();
  await skip.getByRole("button", { name: "Remove from your settings", exact: true }).click();
  await expect(async () => expect(await backend.file(USER_SETTINGS)).not.toContain("skipDangerous")).toPass();

  await openPage(app, "Diagnostics");
  await expect(main.getByRole("button", { name: "What was checked" })).toBeVisible();
  await expect(finding).toBeHidden();
  await writeOutside(backend, USER_SETTINGS, original);
});

test("reset one group of settings after seeing what goes", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  await openPage(app, "Claude settings");
  await openCategory(app, "Permissions");
  const group = await openRowMenu(app, "More for Permissions");
  await group.getByRole("menuitem", { name: "Reset Permissions" }).click();
  const review = reviewDialog(app);
  await expect(review).toContainText("defaultMode");
  await review.getByRole("button", { name: /^Reset|anyway/ }).click();
  await expect(async () => expect(await backend.file(USER_SETTINGS)).not.toContain("acceptEdits")).toPass();
  expect(await backend.file(USER_SETTINGS)).toContain("someFutureSetting");
  await writeOutside(backend, USER_SETTINGS, original);
});

test("compare what each settings file says, without showing credentials", async ({ app }) => {
  await openPage(app, "Claude settings");
  const file = await openRowMenu(app, "More for this file");
  await file.getByRole("menuitem", { name: "Compare files" }).click();
  await expect(app.getByRole("row", { name: /^Default model/ })).toContainText("Opus");
  await expect(app.getByRole("row", { name: /^Environment variables env / })).toContainText("••••");
  await expect(app.getByRole("main")).not.toContainText("ghp_sample");
});

test("find an environment variable by name and pick it", async ({ app }) => {
  await openPage(app, "Claude settings");
  const rows = app.locator("[data-setting]");
  await expect(rows.first()).toBeVisible();
  const all = await rows.count();
  await app.getByRole("searchbox", { name: "Filter settings" }).fill("ANTHROPIC_MODEL");
  // The filter waits for a pause, so the page is still moving until the list has narrowed.
  await expect.poll(() => rows.count()).toBeLessThan(all);
  await app.getByRole("button", { name: "2 variables" }).click();
  await app.getByRole("searchbox", { name: "Find a variable" }).fill("ANTHROPIC_MODEL");
  await app.getByRole("list", { name: "Matching variables" }).getByRole("button", { name: /^ANTHROPIC_MODEL/ }).click();
  await expect(app.getByRole("combobox", { name: "New name" })).toHaveValue("ANTHROPIC_MODEL");
});

test("sign-in and updates run only when asked, without account details", async ({ app }) => {
  await openPage(app, "Environments");
  const main = app.getByRole("main");
  await main.getByRole("button", { name: "Check sign-in" }).first().click();
  await expect(main.getByText("Signed in (claude.ai).")).toBeVisible();
  await expect(main).not.toContainText("sample@example.com");

  await main.getByRole("button", { name: "Update Claude Code…" }).first().click();
  await app.getByRole("alertdialog").getByRole("button", { name: "Update" }).click();
  await expect(app.getByRole("dialog", { name: /^Claude Code in .+ is up to date$/ })).toContainText("up to date");
});

test("a linked setting kept by Claude Code is scrolled to", async ({ app }) => {
  await openPage(app, "Claude settings");
  await app.evaluate(() => (location.hash = "#/settings?key=diffTool"));
  await expect(app.locator('[data-setting="diffTool"]')).toBeInViewport();
});

test("a search that matches nothing says so", async ({ app }) => {
  await openPage(app, "Claude settings");
  await app.getByRole("searchbox", { name: "Filter settings" }).fill("no such setting anywhere");
  await expect(app.getByText("No settings match")).toBeVisible();
});

test("update outdated settings after seeing what changes", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  const outdated = { ...(JSON.parse(original) as object), includeCoAuthoredBy: false, keybindingFlavor: "readline", attribution: undefined };
  await writeOutside(backend, USER_SETTINGS, JSON.stringify(outdated, null, 2));

  await openPage(app, "Claude settings");
  await app.getByRole("button", { name: "Review the update…" }).click();
  const review = reviewDialog(app);
  await expect(review).toContainText("attribution");
  await review.getByRole("button", { name: /^Update file|anyway/ }).click();
  await expect(async () => expect(await backend.file(USER_SETTINGS)).not.toContain("includeCoAuthoredBy")).toPass();
  const written = JSON.parse(await backend.file(USER_SETTINGS)) as Record<string, unknown>;
  expect(written.attribution).toEqual({ commit: "", pr: "" });
  expect(written.keybindingFlavor).toBeUndefined();
  await writeOutside(backend, USER_SETTINGS, original);
});
