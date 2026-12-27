/**
 * The About section's rows for the app's own data and licences. The sample backend stands in for
 * the desktop app: it names a data folder to remove and removes nothing.
 */
import { expect, openPage, test } from "./fixtures";

test("removing the app's data is listed, can be backed out of, and is asked for once confirmed", async ({ app }) => {
  await openPage(app, "Appearance");
  const about = app.locator("section").filter({ has: app.getByRole("heading", { name: "About", exact: true }) });
  await expect(about).toContainText("Your data");
  await expect(about.getByRole("button", { name: "Open the data folder" })).toBeVisible();

  const removals: string[] = [];
  app.on("request", (request) => {
    if (request.url().endsWith("/__cct/call") && request.postDataJSON()?.cmd === "app_data_remove") removals.push(request.url());
  });
  await about.getByRole("button", { name: "Remove app data…" }).click();
  const dialog = app.getByRole("alertdialog");
  await expect(dialog.getByRole("list", { name: "What is deleted" })).toContainText("io.github.r44gh4v.claudecodetoys");
  await expect(dialog).toContainText("Claude Code's settings and files stay");
  await dialog.getByRole("button", { name: "Keep my data" }).click();
  await expect(dialog).toBeHidden();
  expect(removals).toHaveLength(0);

  await about.getByRole("button", { name: "Remove app data…" }).click();
  await dialog.getByRole("button", { name: "Remove and close" }).click();
  await expect(app.getByText("will remove its data")).toBeVisible();
  expect(removals).toHaveLength(1);
});

test("the licences can be read inside the app, and the privacy page opened", async ({ app }) => {
  await openPage(app, "Appearance");
  await app.getByRole("button", { name: "View licences" }).click();
  const dialog = app.getByRole("dialog");
  await expect(dialog.getByLabel("Licence texts")).toContainText("Apache License");
  await app.keyboard.press("Escape");

  const opened = app.waitForRequest((request) => request.url().endsWith("/__cct/call") && request.postDataJSON()?.cmd === "open_external");
  await app.getByRole("button", { name: "Privacy" }).click();
  expect((await opened).postDataJSON().args.url).toMatch(/\/PRIVACY\.md$/);
});
