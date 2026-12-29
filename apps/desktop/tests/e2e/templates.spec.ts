/**
 * New documents that start from a template of one's own. Checked against
 * what the sample backend holds afterwards.
 */
import { expect, openPage, openRowMenu, test } from "./fixtures";

test("start a skill from a template of your own, then delete the template", async ({ app, backend }) => {
  const skills = "/home/me/.claude/skills";
  const original = await backend.file(`${skills}/review-pr/SKILL.md`);
  const templates = async () => (await backend.call<{ name: string; owner: string }[]>("templates_list", { kinds: ["skill"] })).map((t) => `${t.owner}:${t.name}`);

  await openPage(app, "Skills and commands");
  await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /review-pr/ }).click();

  // Keep the open skill as a template.
  await (await openRowMenu(app, "More for this skill")).getByRole("menuitem", { name: "Save as a template" }).click();
  const saving = app.getByRole("dialog", { name: "Save as a template" });
  await expect(saving.getByRole("textbox", { name: "Template name" })).toHaveValue("review-pr");
  await saving.getByRole("textbox", { name: "Template name" }).fill("careful-review");
  await saving.getByRole("button", { name: "Save template" }).click();
  await expect(saving).toHaveCount(0);
  expect(await templates()).toEqual(["builtIn:starter", "user:careful-review", "user:fix-issue"]);

  // A new skill lists the templates with their owners; the one that ships with the app is chosen first.
  await app.getByRole("button", { name: "New skill" }).click();
  const dialog = app.getByRole("dialog", { name: "New skill" });
  await expect(dialog.getByRole("radio", { name: /Starter outline\s*Built in/ })).toBeChecked();
  await expect(dialog.getByRole("radio", { name: /fix-issue\s*Yours/ })).toBeVisible();
  await dialog.getByRole("radio", { name: /careful-review/ }).click();
  await dialog.getByRole("textbox", { name: "Name" }).fill("from-template");
  await dialog.getByRole("button", { name: "Continue" }).click();

  // It opens unsaved, holding the template's text under the new name, and is written only when created.
  await expect(app.getByRole("main").getByRole("heading", { level: 2, name: "New skill" })).toBeVisible();
  const expected = original.replace("name: review-pr", "name: from-template");
  await expect(app.getByRole("textbox", { name: "The whole file" })).toHaveValue(expected);
  expect(await backend.file(`${skills}/from-template/SKILL.md`)).toBe("");
  await app.getByRole("button", { name: "Create skill" }).click();
  await expect.poll(() => backend.file(`${skills}/from-template/SKILL.md`)).toBe(expected);

  // Deleting the template, after being asked, leaves the skill made from it alone.
  await app.getByRole("button", { name: "New skill" }).click();
  await dialog.getByRole("button", { name: "Delete the template careful-review" }).click();
  await app.getByRole("alertdialog").getByRole("button", { name: "Delete", exact: true }).click();
  await expect(dialog.getByRole("radio", { name: /careful-review/ })).toHaveCount(0);
  expect(await templates()).toEqual(["builtIn:starter", "user:fix-issue"]);
  await dialog.getByRole("button", { name: "Cancel" }).click();
  expect(await backend.file(`${skills}/from-template/SKILL.md`)).toBe(expected);

  // Leave the sample data as it was found.
  const state = await backend.call<{ revision: string }>("config_read", { environment: "host", path: `${skills}/from-template/SKILL.md` });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path: `${skills}/from-template/SKILL.md` }, baseRevision: state.revision, change: { kind: "delete" } },
    confirmed: false,
    feature: "tests",
    summary: null,
  });
});
