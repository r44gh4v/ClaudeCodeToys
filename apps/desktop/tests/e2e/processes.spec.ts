/** A running command can be stopped, and is not left by accident. */
import { expect, openPage, test } from "./fixtures";

test("cancel a command that does not finish", async ({ app }) => {
  await openPage(app, "Plugins");
  const source = app.getByRole("textbox", { name: "Marketplace to add" });
  await source.fill("example/never-answers");
  await app.getByRole("button", { name: "Add marketplace" }).click();

  const dialog = app.getByRole("dialog", { name: "Adding the marketplace example/never-answers" });
  await expect(dialog.getByRole("log", { name: "Command output" })).toContainText("Fetching the marketplace");

  // While it runs, neither Escape nor a click beside it closes the dialog.
  await app.keyboard.press("Escape");
  await app.mouse.click(5, 5);
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Close" })).toHaveCount(0);

  await dialog.getByRole("button", { name: "Cancel command" }).click();
  await expect(dialog.getByRole("alert")).toContainText("You stopped this command");
  await dialog.getByRole("button", { name: "Close" }).first().click();
  await expect(dialog).toBeHidden();
  // Nothing was added, so what was typed is still there to try again.
  await expect(source).toHaveValue("example/never-answers");
});
