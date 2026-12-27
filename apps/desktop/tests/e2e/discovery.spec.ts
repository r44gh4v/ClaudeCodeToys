/** Building commands, saved setups, and reference information. */
import { expect, openPage, test } from "./fixtures";

test("compose a command that takes values by position", async ({ app }) => {
  await openPage(app, "Launch options");
  await app.getByRole("navigation", { name: "Commands" }).getByRole("link", { name: /^claude mcp add \d/ }).click();
  await expect(app.getByText("Still needed before the command will run: name, commandOrUrl.")).toBeVisible();

  await app.getByRole("textbox", { name: "name", exact: true }).fill("files");
  await app.getByRole("textbox", { name: "commandOrUrl" }).fill("npx");
  const args = app.getByPlaceholder("args (optional)");
  await args.fill("-y");
  await args.press("Enter");
  await expect(app.locator("pre")).toContainText("claude mcp add files npx -- -y");
  await expect(app.getByText("Still needed")).toHaveCount(0);
});

test("save a command, bring it back, and keep passwords out", async ({ app, backend }) => {
  await openPage(app, "Launch options");
  await app.getByRole("textbox", { name: "Prompt", exact: true }).fill("review the change");
  const name = app.getByRole("textbox", { name: "Name for these choices" });
  await name.fill("Review");
  await name.press("Enter");
  await expect(app.getByRole("button", { name: "Use Review" })).toBeVisible();

  await app.getByRole("button", { name: "Clear" }).click();
  await app.getByRole("navigation", { name: "Commands" }).getByRole("link", { name: /^claude mcp add \d/ }).click();
  await app.getByRole("button", { name: "Use Review" }).click();
  await expect(app.getByRole("textbox", { name: "Prompt", exact: true })).toHaveValue("review the change");

  await app.getByRole("textbox", { name: "Prompt", exact: true }).fill("use ghp_0123456789abcdefghij0123");
  await name.fill("Leaky");
  await name.press("Enter");
  await expect(app.getByText("looks like a password or key")).toBeVisible();
  await expect(app.getByRole("button", { name: "Use Leaky" })).toHaveCount(0);

  await app.getByRole("button", { name: "Delete Review" }).click();
  await expect(app.getByRole("button", { name: "Use Review" })).toHaveCount(0);
  await backend.call("prefs_set", { key: "launch.setups", value: null });
});
