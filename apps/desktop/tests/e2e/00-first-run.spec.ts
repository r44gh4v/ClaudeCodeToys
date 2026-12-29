/**
 * Journey 1: first run. The sample data has never recorded that the welcome
 * was seen; the `app` fixture of the other journeys does that.
 */
import { expect, test } from "./fixtures";

test("a newcomer is welcomed once, told what was found, and offered a first step", async ({ page, backend }) => {
  await backend.call("app_info");
  await page.goto("/");

  const welcome = page.getByRole("dialog", { name: "Welcome to ClaudeCodeToys" });
  await expect(welcome).toBeVisible();
  await expect(welcome).toContainText("is installed on this computer");
  await expect(welcome).toContainText("Risky changes are shown first");
  await expect(welcome).toContainText("Changes can be undone");
  await expect(welcome).toContainText("Nothing leaves this computer");
  await expect(welcome).toContainText("not made, endorsed or supported by Anthropic");

  // Enter does the helpful thing: focus starts on the main button.
  const first = welcome.getByRole("button", { name: "Check my setup" });
  await expect(first).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(welcome).toBeHidden();
  await expect(page.getByRole("heading", { level: 1, name: "Diagnostics" })).toBeVisible();

  // It does not come back.
  await page.reload();
  await expect(page.getByRole("heading", { level: 1, name: "Diagnostics" })).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("the welcome can be opened again from Settings and closed with Escape", async ({ app }) => {
  await app.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Settings", exact: true }).click();
  await app.getByRole("button", { name: "Show it again" }).click();
  const welcome = app.getByRole("dialog", { name: "Welcome to ClaudeCodeToys" });
  await expect(welcome).toBeVisible();
  await app.keyboard.press("Escape");
  await expect(welcome).toBeHidden();
});
