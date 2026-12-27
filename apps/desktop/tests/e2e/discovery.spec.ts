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
