/** Each kind of control in a document's form changes its line of the file. */
import { expect, openPage, test } from "./fixtures";

test("every kind of field in an agent's form writes its own line", async ({ app }) => {
  await openPage(app, "Agents");
  await app.getByRole("main").getByText("test-writer", { exact: true }).first().click();
  const main = app.getByRole("main");
  const file = main.getByRole("textbox", { name: "The whole file" });
  await expect(file).toHaveValue(/name: test-writer/);
  await main.getByRole("button", { name: /Show \d+ more fields/ }).click();

  const fill = async (label: string, value: string) => {
    const box = main.getByRole("textbox", { name: label, exact: true }).or(main.getByRole("spinbutton", { name: label, exact: true })).or(main.getByRole("combobox", { name: label, exact: true }));
    await box.fill(value);
    await box.blur();
  };
  await fill("Description", "Writes tests");
  await expect(file).toHaveValue(/description: Writes tests/);
  await fill("Tools", "Read, Grep");
  await expect(file).toHaveValue(/tools: Read, Grep/);
  await fill("Model", "opus");
  await expect(file).toHaveValue(/model: opus/);
  await fill("Maximum turns", "12");
  await expect(file).toHaveValue(/maxTurns: 12/);
  await main.getByLabel("Run in background", { exact: true }).click();
  await expect(file).toHaveValue(/background: true/);
  await main.getByLabel("Permission mode", { exact: true }).click();
  // A mode reads in its plain name, with the value the file holds beside it.
  const option = app.getByRole("option", { name: "Accept edits acceptEdits" });
  await option.click();
  await expect(main.getByLabel("Permission mode", { exact: true })).toContainText("Accept edits");
  await expect(file).toHaveValue(/permissionMode: acceptEdits/);
  // The body below the fields is left as it was.
  await expect(file).toHaveValue(/You write small, readable unit tests/);
});
