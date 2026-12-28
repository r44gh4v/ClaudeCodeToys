/**
 * Fixing a finding, resetting part of a file, finding a variable, comparing
 * files, and the two buttons that run Claude Code.
 */
import { USER_SETTINGS, expect, openPage, reviewDialog, test, writeOutside } from "./fixtures";

test("Diagnostics checks again when it is opened, whatever the Overview found before", async ({ app, backend }) => {
  const checked = app.waitForResponse((response) => (response.request().postDataJSON() as { cmd?: string } | null)?.cmd === "diagnostics_run");
  await openPage(app, "Overview");
  await checked;
  const original = await backend.file(USER_SETTINGS);
  try {
    await writeOutside(backend, USER_SETTINGS, JSON.stringify({ ...(JSON.parse(original) as object), skipDangerousModePermissionPrompt: true }, null, 2));
    await openPage(app, "Diagnostics");
    await expect(app.getByRole("main").getByText("The warning before bypass mode is turned off")).toBeVisible();
  } finally {
    await writeOutside(backend, USER_SETTINGS, original);
  }
});

test("fix a finding: it leads to the setting, and is gone afterwards", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  await writeOutside(backend, USER_SETTINGS, JSON.stringify({ ...(JSON.parse(original) as object), skipDangerousModePermissionPrompt: true }, null, 2));

  await openPage(app, "Diagnostics");
  const main = app.getByRole("main");
  const finding = main.getByText("The warning before bypass mode is turned off");
  await expect(finding).toBeVisible();
  await main.locator("div").filter({ has: app.getByText("The warning before bypass mode is turned off") }).getByRole("link", { name: "Show the setting" }).last().click();
  await main.getByRole("button", { name: "More actions for Skip no-permissions warning" }).click();
  await app.getByRole("menuitem", { name: /^Remove from/ }).click();
  await expect(async () => expect(await backend.file(USER_SETTINGS)).not.toContain("skipDangerous")).toPass();

  await openPage(app, "Diagnostics");
  await expect(main.getByRole("heading", { name: "What was checked" })).toBeVisible();
  await expect(finding).toBeHidden();
  await writeOutside(backend, USER_SETTINGS, original);
});

test("reset one group of settings after seeing what goes", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  await openPage(app, "Claude settings");
  await app.getByRole("button", { name: "Reset Permission settings" }).click();
  const review = reviewDialog(app);
  await expect(review).toContainText("defaultMode");
  await review.getByRole("button", { name: /^Reset|anyway/ }).click();
  await expect(async () => expect(await backend.file(USER_SETTINGS)).not.toContain("acceptEdits")).toPass();
  expect(await backend.file(USER_SETTINGS)).toContain("someFutureSetting");
  await writeOutside(backend, USER_SETTINGS, original);
});

test("compare what each settings file says, without showing credentials", async ({ app }) => {
  await openPage(app, "Claude settings");
  await app.getByRole("button", { name: "Compare files" }).click();
  await expect(app.getByRole("row", { name: /^model/ })).toContainText("opus");
  await expect(app.getByRole("row", { name: /^env / })).toContainText("••••");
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
  await app.getByRole("button", { name: "2 entries" }).click();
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
  await expect(app.getByRole("dialog", { name: /^Updating Claude Code/ })).toContainText("up to date");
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
