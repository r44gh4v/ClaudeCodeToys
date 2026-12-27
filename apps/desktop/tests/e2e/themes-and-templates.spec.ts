/**
 * Making the app one's own: a theme of one's own, and new documents that
 * start from a template of one's own. Checked against what the sample
 * backend holds afterwards.
 */
import fs from "node:fs";
import { expect, openPage, test } from "./fixtures";

interface ListedTheme {
  id: string;
  name: string;
  problem?: string | null;
  tokens: { mode: string; tokens: Record<string, string> }[];
}

test("make a theme of your own: copy one, change a colour, keep it across a reload, export, delete and import it back", async ({ app, backend }) => {
  const rootValue = (name: string) => app.evaluate((token) => getComputedStyle(document.documentElement).getPropertyValue(token).trim(), name);
  const themes = async () => (await backend.call<{ themes: ListedTheme[] }>("themes_list")).themes;
  const fileInput = app.locator('input[type="file"][aria-label="Theme file to import"]');

  await openPage(app, "Appearance");

  // Folders copied into the data folder by hand: one that only sets tokens can be chosen,
  // one that tries to load a style sheet from the web is listed with the reason and cannot.
  await expect(app.getByRole("radio", { name: /Harbour/ })).toBeVisible();
  await expect(app.getByRole("radio", { name: /Neon/ })).toHaveCount(0);
  await expect(app.getByRole("main")).toContainText("This theme cannot be used");
  await expect(app.getByRole("main")).toContainText("@-rules such as @import");

  // A new theme starts as a copy of the one in use.
  await app.getByRole("button", { name: "New theme" }).click();
  const dialog = app.getByRole("dialog", { name: "New theme" });
  await expect(dialog.getByRole("combobox", { name: "Start from" })).toHaveText(/Workshop/);
  await dialog.getByRole("textbox", { name: "Name" }).fill("Night shift");
  await dialog.getByRole("button", { name: "Create theme" }).click();

  // The editor opens, and the copy is in use with Workshop's values.
  await expect(app.getByRole("heading", { level: 1, name: "Night shift" })).toBeVisible();
  await expect(app.locator("html")).toHaveAttribute("data-theme", "user:night-shift");
  await expect(app.locator("html")).toHaveAttribute("data-mode", "light");
  expect(await rootValue("--brand")).toBe("oklch(0.48 0.09 185)");
  const accent = app.getByRole("textbox", { name: "Accent, light mode", exact: true });
  await expect(accent).toHaveValue("oklch(0.48 0.09 185)");

  // Change the accent colour. It applies to the app once saved.
  await accent.fill("#2f5fb3");
  await expect(app.getByText("Unsaved changes")).toBeVisible();
  await app.getByRole("button", { name: "Save theme" }).click();
  await expect.poll(() => rootValue("--brand")).toBe("#2f5fb3");
  await expect(app.getByText("Unsaved changes")).toHaveCount(0);

  // A colour that makes text hard to read is pointed out before it is saved, and the
  // window itself never scrolls when a field far down the list takes the focus.
  await app.getByRole("textbox", { name: "Quieter text, light mode", exact: true }).fill("#c8c8c8");
  await expect(app.getByRole("alert").filter({ hasText: "pairs may be hard to read" })).toContainText("Quieter text on panels");
  expect(await app.evaluate(() => document.documentElement.scrollTop)).toBe(0);
  await app.getByRole("textbox", { name: "Quieter text, light mode", exact: true }).fill("oklch(0.42 0.012 260)");
  await expect(app.getByText(/may be hard to read/)).toHaveCount(0);

  // Still in use after a reload.
  await app.reload();
  await expect(app.locator("html")).toHaveAttribute("data-theme", "user:night-shift");
  expect(await rootValue("--brand")).toBe("#2f5fb3");
  await app.getByRole("button", { name: "Back to Appearance" }).click();
  await expect(app.getByRole("heading", { level: 1, name: "Appearance" })).toBeVisible();
  await expect(app.getByRole("radio", { name: /Night shift/ })).toHaveAttribute("aria-checked", "true");

  // Export: one file with the theme's values.
  const [download] = await Promise.all([app.waitForEvent("download"), app.getByRole("button", { name: "Export Night shift" }).click()]);
  expect(download.suggestedFilename()).toBe("night-shift.theme.json");
  const exported = JSON.parse(fs.readFileSync(await download.path(), "utf8")) as { kind: string; modes: string[]; tokens: Record<string, Record<string, string>> };
  expect(exported).toMatchObject({ kind: "claudecodetoys.theme", formatVersion: 1, name: "Night shift", modes: ["light", "dark"] });
  expect(exported.tokens.light?.["--brand"]).toBe("#2f5fb3");
  expect(exported.tokens.dark?.["--brand"]).toBe("oklch(0.74 0.1 185)");

  // Delete, after being asked: the app goes back to the default theme.
  await app.getByRole("button", { name: "Delete Night shift" }).click();
  await app.getByRole("alertdialog").getByRole("button", { name: "Delete", exact: true }).click();
  await expect(app.getByRole("radio", { name: /Night shift/ })).toHaveCount(0);
  await expect(app.locator("html")).toHaveAttribute("data-theme", "workshop");
  expect((await themes()).map((theme) => theme.id)).not.toContain("night-shift");

  // Import it back: the same theme, under the same folder name.
  await fileInput.setInputFiles({ name: "night-shift.theme.json", mimeType: "application/json", buffer: Buffer.from(JSON.stringify(exported)) });
  await expect(app.getByRole("radio", { name: /Night shift/ })).toBeVisible();
  const imported = (await themes()).find((theme) => theme.id === "night-shift");
  expect(imported?.tokens.find((set) => set.mode === "light")?.tokens["--brand"]).toBe("#2f5fb3");

  // A file of another kind is refused with the reason.
  await fileInput.setInputFiles({ name: "team.profile.json", mimeType: "application/json", buffer: Buffer.from(JSON.stringify({ kind: "claudecodetoys.profile", settings: {} })) });
  await expect(app.getByText("This is a ClaudeCodeToys file of another kind", { exact: false })).toBeVisible();

  // Leave the sample data as it was found.
  await backend.call("themes_delete", { id: "night-shift" });
});

test("start a skill from a template of your own, then delete the template", async ({ app, backend }) => {
  const skills = "/home/me/.claude/skills";
  const original = await backend.file(`${skills}/review-pr/SKILL.md`);
  const templates = async () => (await backend.call<{ name: string; owner: string }[]>("templates_list", { kinds: ["skill"] })).map((t) => `${t.owner}:${t.name}`);

  await openPage(app, "Skills and commands");
  await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /review-pr/ }).click();

  // Keep the open skill as a template.
  await app.getByRole("button", { name: "Save this skill as a template" }).click();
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
