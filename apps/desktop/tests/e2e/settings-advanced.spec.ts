/** Advanced settings stay out of the way until asked for. */
import { expect, openPage, test } from "./fixtures";

test("advanced settings are hidden until asked for", async ({ app }) => {
  await openPage(app, "Claude settings");
  const note = app.getByText(/advanced settings? (is|are) hidden/);
  await expect(note).toBeVisible();
  const hidden = Number(/(\d+) advanced/.exec(await note.innerText())?.[1]);
  const rows = app.locator("[data-setting]");
  const before = await rows.count();

  await app.getByRole("button", { name: "Show them" }).click();
  await expect(note).toHaveCount(0);
  await expect(rows).toHaveCount(before + hidden);
});

test("a setting that needs another one says so and leads to it", async ({ app }) => {
  await openPage(app, "Claude settings");
  await app.getByRole("searchbox").first().fill("vimInsertModeRemaps");
  const row = app.locator('[data-setting="vimInsertModeRemaps"]');
  await expect(row).toContainText('Has no effect while Typing style is not "vim" in these settings files.');
  await row.getByRole("link", { name: "Typing style" }).click();
  await expect(app).toHaveURL(/#\/settings\?key=editorMode/);
  await expect(app.locator('[data-setting="editorMode"]')).toBeInViewport();
});
