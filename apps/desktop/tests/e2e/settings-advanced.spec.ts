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
