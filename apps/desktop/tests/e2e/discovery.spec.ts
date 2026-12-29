/** Building commands, saved setups, and reference information. */
import { expect, openPage, openRowMenu, test } from "./fixtures";

test("compose a command that takes values by position", async ({ app }) => {
  await openPage(app, "Launch options");
  await app.getByRole("button", { name: /^Command claude/ }).click();
  await app.getByRole("option", { name: /^claude mcp add \d/ }).click();
  await expect(app.getByText("Still needed before the command will run: Name, Command or web address.")).toBeVisible();

  await app.getByRole("textbox", { name: "Name", exact: true }).fill("files");
  await app.getByRole("textbox", { name: "Command or web address" }).fill("npx");
  const args = app.getByRole("textbox", { name: "Add to Extra arguments" });
  await args.fill("-y");
  await args.press("Enter");
  await expect(app.locator("pre")).toContainText("claude mcp add files npx -- -y");
  await expect(app.getByText("Still needed")).toHaveCount(0);
});

test("save a command, bring it back, and keep passwords out", async ({ app, backend }) => {
  await openPage(app, "Launch options");
  await app.getByRole("textbox", { name: "Prompt", exact: true }).fill("review the change");
  const name = app.getByRole("textbox", { name: "Name for these choices" });
  const saveChoices = app.getByRole("button", { name: "Save these choices" });
  await saveChoices.click();
  await name.fill("Review");
  await name.press("Enter");
  await expect(app.getByRole("button", { name: "Use Review" })).toBeVisible();

  await app.getByRole("button", { name: "Clear" }).click();
  await app.getByRole("button", { name: /^Command claude/ }).click();
  await app.getByRole("option", { name: /^claude mcp add \d/ }).click();
  await app.getByRole("button", { name: "Use Review" }).click();
  await expect(app.getByRole("textbox", { name: "Prompt", exact: true })).toHaveValue("review the change");

  await app.getByRole("textbox", { name: "Prompt", exact: true }).fill("use ghp_0123456789abcdefghij0123");
  await saveChoices.click();
  await name.fill("Leaky");
  await name.press("Enter");
  await expect(app.getByText("looks like a password or key")).toBeVisible();
  await expect(app.getByRole("button", { name: "Use Leaky" })).toHaveCount(0);

  await (await openRowMenu(app, "More for Review")).getByRole("menuitem", { name: "Delete" }).click();
  await expect(app.getByRole("button", { name: "Use Review" })).toHaveCount(0);
  await backend.call("prefs_set", { key: "launch.setups", value: null });
});

test("allow downloading, update, and see what changed", async ({ app, backend }) => {
  // The first look has to have happened for there to be something to compare with.
  await backend.call("registry_get", { environment: "host", kinds: [] });
  await openPage(app, "Settings");
  const update = app.getByRole("button", { name: "Update", exact: true });
  await expect(update).toBeDisabled();
  const allow = app.getByRole("switch", { name: "Allow downloading newer information" });
  await allow.click();
  await update.click();
  await expect(app.getByText("Using a downloaded copy")).toBeVisible();

  await openPage(app, "Overview");
  await app.getByRole("button", { name: "See what changed" }).click();
  const dialog = app.getByRole("dialog", { name: "What changed" });
  await expect(dialog.getByRole("heading", { name: "Removed" })).toBeVisible();
  await dialog.getByRole("button", { name: "Mark as read" }).click();
  await expect(dialog).toBeHidden();

  await openPage(app, "Settings");
  await allow.click();
  await expect(app.getByText("Using the copy that came with the app")).toBeVisible();

  // Leave the sample as it was for the tests after this one.
  await backend.call("registry_get", { environment: "host", kinds: [] });
  for (const notice of await backend.call<{ id: string }[]>("registry_changes", { environment: "host", refresh: false })) {
    await backend.call("registry_acknowledge", { id: notice.id });
  }
});
