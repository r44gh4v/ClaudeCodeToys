/**
 * The user journeys, driven through the
 * interface and checked against what the backend actually holds afterwards.
 */
import fs from "node:fs";
import {
  type Backend,
  SAMPLE_SECRET,
  USER_SETTINGS,
  allChanges,
  chooseLevel,
  chooseModel,
  closeText,
  deleteHistory,
  expect,
  filterSettings,
  modelControl,
  openAsText,
  openNewestChange,
  openPage,
  openRowMenu,
  reviewDialog,
  test,
  writeOutside,
} from "./fixtures";

test("understand a setting: search, see its value, and find its documentation", async ({ app }) => {
  await openPage(app, "Claude settings");
  await filterSettings(app, "model");

  await expect(modelControl(app)).toHaveText("Opus");

  // One plain sentence on the row, with the longer description, the key and the documentation in its details.
  const row = app.locator('[data-setting="model"]');
  await expect(row).toContainText("The model Claude Code uses unless you choose another.");
  const paragraphs = await row.getByRole("paragraph").count();

  await row.getByRole("button", { name: "Default model", exact: true }).click();
  await expect(row.getByRole("button", { name: "Documentation" })).toBeVisible();
  await expect(row.getByRole("button", { name: "Copy the key" })).toBeVisible();
  await expect(row.getByRole("paragraph")).toHaveCount(paragraphs + 1);
});

test("an answer style of your own is offered beside the built-in ones", async ({ app }) => {
  await openPage(app, "Claude settings");
  await filterSettings(app, "answer style");
  await app.locator('[data-setting="outputStyle"]').getByRole("combobox", { name: "Answer style", exact: true }).click();
  await expect(app.getByRole("option", { name: "Explanatory", exact: true })).toBeVisible();
  // The sample has this one as a file of its own, and it is written as its file names it.
  await expect(app.getByRole("option", { name: "Terse", exact: true })).toBeVisible();
});

test("a model of your own can be typed, and another level says whose value it shows", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  // "From everyone on App" needs the sample project to be the chosen one.
  const projects = await backend.call<{ id: string }[]>("projects_list", { environment: "host" });
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: projects[0]?.id }, advanced: false } });
  await app.reload();
  await openPage(app, "Claude settings");
  const row = app.locator('[data-setting="model"]');

  await chooseModel(app, "Other value…");
  const box = row.getByRole("textbox", { name: "Default model", exact: true });
  await expect(box).toBeFocused();
  // Leaving with Escape changes nothing and gives the focus back to the list.
  await box.fill("not-this-one");
  await box.press("Escape");
  await expect(modelControl(app)).toBeFocused();
  expect(await backend.file(USER_SETTINGS)).toBe(before);

  await chooseModel(app, "Other value…");
  await box.fill("claude-opus-5-5");
  await box.press("Enter");
  await expect(modelControl(app)).toHaveText("claude-opus-5-5");
  await expect.poll(() => backend.file(USER_SETTINGS)).toContain('"model": "claude-opus-5-5"');

  // The organisation's view shows what the organisation sets, and nothing from other files.
  await chooseLevel(app, "managed");
  await expect(row).toContainText("Not set");
  await expect(row).not.toContainText("claude-opus-5-5");
  // A level that does not set the value says whose it shows.
  await chooseLevel(app, "local");
  await expect(row).toContainText("From everyone on App");
  await writeOutside(backend, USER_SETTINGS, before);
});

test("change a setting, then undo it from History, leaving the file exactly as it was", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  expect(before).toContain('"someFutureSetting": { "keep": ["me", "exactly"] }');

  await openPage(app, "Claude settings");
  const fastMode = app.getByRole("switch", { name: "Fast mode", exact: true });
  await expect(fastMode).not.toBeChecked();
  await fastMode.click();
  await expect(fastMode).toBeChecked();

  // Only the one key was added; a key the app has never heard of is untouched.
  await expect.poll(() => backend.file(USER_SETTINGS)).toContain('"fastMode": true');
  const changed = await backend.file(USER_SETTINGS);
  expect(changed).toContain('"someFutureSetting": { "keep": ["me", "exactly"] }');
  expect(changed.replace(/,?\s*"fastMode": true/, "")).toBe(before);

  await openPage(app, "History");
  const changes = app.getByRole("list", { name: "Changes, newest first" });
  await expect(changes.getByRole("link").first()).toContainText("Fast mode");
  await openNewestChange(app);
  await app.getByRole("button", { name: "Restore the version before this" }).click();

  await expect.poll(() => backend.file(USER_SETTINGS)).toBe(before);
  await allChanges(app);
  await expect(changes.getByRole("link").first()).toContainText("Undid");
});

test("a change that weakens protection is shown first and can be refused", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);

  await openPage(app, "Permissions");
  await app.getByRole("radio", { name: "Allow", exact: true }).click();
  await app.getByRole("textbox", { name: "Rule" }).fill("Bash");
  await expect(app.getByText("very broad", { exact: false }).or(app.getByText("without asking", { exact: false })).first()).toBeVisible();
  await app.getByRole("button", { name: "Add rule" }).click();

  const dialog = reviewDialog(app);
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText(USER_SETTINGS);
  // The save button stays off until the reader says they understand.
  const acknowledge = dialog.getByRole("checkbox");
  const save = dialog.getByRole("button", { name: "Allow without asking" });
  await expect(save).toBeDisabled();
  await acknowledge.click();
  await expect(save).toBeEnabled();

  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toBeHidden();
  expect(await backend.file(USER_SETTINGS)).toBe(before);
});

test("lock down permissions: a blocking rule is added without ceremony", async ({ app, backend }) => {
  await openPage(app, "Permissions");
  await app.getByRole("radio", { name: "Block", exact: true }).click();
  await app.getByRole("textbox", { name: "Rule" }).fill("Read(./private/**)");
  await app.getByRole("button", { name: "Add rule" }).click();

  await expect.poll(() => backend.file(USER_SETTINGS)).toContain('"Read(./private/**)"');
  const settings = JSON.parse(await backend.file(USER_SETTINGS)) as { permissions: { deny: string[]; allow: string[] } };
  expect(settings.permissions.deny).toContain("Read(./private/**)");
  expect(settings.permissions.deny).toContain("Read(./.env)");
  await expect(app.getByText("Read(./private/**)").first()).toBeVisible();
});

test("build a launch command from the options the installed version offers", async ({ app }) => {
  await openPage(app, "Launch options");
  const command = app.locator("pre").first();
  await expect(command).toHaveText(/^claude/);

  await app.getByRole("searchbox", { name: "Filter options" }).fill("verbose");
  await app.getByRole("switch", { name: "--verbose", exact: true }).click();
  await expect(command).toContainText("--verbose");

  await app.getByRole("button", { name: "Clear" }).click();
  await expect(command).not.toContainText("--verbose");
});

test("launch options name a starting mode plainly and write its value", async ({ app }) => {
  await openPage(app, "Launch options");
  await app.getByRole("searchbox", { name: "Filter options" }).fill("permission-mode");
  await app.getByRole("main").getByRole("combobox", { name: "--permission-mode", exact: true }).click();
  await app.getByRole("option", { name: "Accept edits", exact: true }).click();
  await expect(app.locator("pre").first()).toContainText("--permission-mode acceptEdits");
});

test("diagnose: findings are explained and lead to the page that fixes them", async ({ app }) => {
  await openPage(app, "Diagnostics");
  await expect(app.getByRole("button", { name: "What was checked" })).toBeVisible();
  await expect(app.getByRole("heading", { level: 2 }).first()).toContainText(/Fix these|Needs a look|looks right|Nothing is wrong/);

  const action = app.getByRole("main").getByRole("link").first();
  await expect(action).toBeVisible();
  await action.click();
  await expect(app).not.toHaveURL(/#\/diagnostics/);
});

test("work across environments: switching shows that environment's own settings", async ({ app }) => {
  await openPage(app, "Claude settings");
  await app.getByRole("searchbox", { name: "Filter settings" }).fill("model");
  await expect(modelControl(app)).toHaveText("Opus");

  await app.getByRole("button", { name: /^Environment:/ }).click();
  await app.getByRole("menuitem", { name: /Ubuntu/ }).click();

  await expect(app.getByRole("button", { name: /^Environment:.*Ubuntu/ })).toBeVisible();
  await app.getByRole("searchbox", { name: "Filter settings" }).fill("model");
  await expect(modelControl(app)).toHaveText("Haiku");
});

test("apply a profile: only what it names changes, after a review", async ({ app, backend }) => {
  const before = JSON.parse(await backend.file(USER_SETTINGS)) as { permissions: { allow: string[] }; model: string };

  await openPage(app, "Profiles");
  await app.getByRole("navigation", { name: "Profiles" }).getByRole("link", { name: /Fewer prompts for edits/ }).click();
  await app.getByRole("button", { name: "Review and apply" }).click();

  const dialog = reviewDialog(app);
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "Apply profile" }).click();
  await expect(dialog).toBeHidden();

  await expect.poll(async () => (JSON.parse(await backend.file(USER_SETTINGS)) as { permissions: { allow: string[] } }).permissions.allow.length).toBeGreaterThan(before.permissions.allow.length);
  const after = JSON.parse(await backend.file(USER_SETTINGS)) as { permissions: { allow: string[] }; model: string; someFutureSetting: unknown };
  // What was already there is kept, and nothing the profile does not name is touched.
  for (const rule of before.permissions.allow) expect(after.permissions.allow).toContain(rule);
  expect(after.model).toBe(before.model);
  expect(after.someFutureSetting).toEqual({ keep: ["me", "exactly"] });
});

test("manage a skill: duplicate it, rename the copy, delete it, and get it back from History", async ({ app, backend }) => {
  const skills = "/home/me/.claude/skills";
  const exists = async (path: string) => (await backend.call<{ exists: boolean }>("config_read", { environment: "host", path })).exists;
  const original = await backend.file(`${skills}/review-pr/SKILL.md`);

  await openPage(app, "Skills and commands");
  const list = app.getByRole("navigation", { name: "Skills and commands" });
  await list.getByRole("button", { name: /review-pr/ }).click();

  // Duplicate: the copy opens unsaved, and nothing exists until it is created.
  await (await openRowMenu(app, "More for this skill")).getByRole("menuitem", { name: "Duplicate" }).click();
  const dialog = app.getByRole("dialog");
  await expect(dialog.getByRole("textbox", { name: "Name of the copy" })).toHaveValue("review-pr-copy");
  await dialog.getByRole("button", { name: "Continue" }).click();
  await expect(app.getByRole("main").getByRole("heading", { level: 2, name: "New skill" })).toBeVisible();
  expect(await exists(`${skills}/review-pr-copy/SKILL.md`)).toBe(false);
  await app.getByRole("button", { name: "Create skill" }).click();
  await expect.poll(() => exists(`${skills}/review-pr-copy/SKILL.md`)).toBe(true);
  expect(await backend.file(`${skills}/review-pr-copy/SKILL.md`)).toBe(original.replace("name: review-pr", "name: review-pr-copy"));

  // Rename the copy: the list follows, and the old name is gone from disk.
  await expect(app.getByRole("heading", { level: 2, name: "review-pr-copy" })).toBeVisible();
  await (await openRowMenu(app, "More for this skill")).getByRole("menuitem", { name: "Rename" }).click();
  await dialog.getByRole("textbox", { name: "New name" }).fill("pr-check");
  await dialog.getByRole("button", { name: "Rename", exact: true }).click();
  await expect(app.getByRole("heading", { level: 2, name: "pr-check" })).toBeVisible();
  await expect(list.getByRole("button", { name: /review-pr-copy/ })).toHaveCount(0);
  expect(await exists(`${skills}/review-pr-copy/SKILL.md`)).toBe(false);
  const renamed = await backend.file(`${skills}/pr-check/SKILL.md`);
  expect(renamed).toBe(original.replace("name: review-pr", "name: pr-check"));

  // A name that is taken is refused, and says so.
  await (await openRowMenu(app, "More for this skill")).getByRole("menuitem", { name: "Rename" }).click();
  await dialog.getByRole("textbox", { name: "New name" }).fill("review-pr");
  await dialog.getByRole("button", { name: "Rename", exact: true }).click();
  await expect(app.getByText('"review-pr" already exists there', { exact: false })).toBeVisible();
  await dialog.getByRole("button", { name: "Cancel" }).click();

  // Delete, after being asked.
  await (await openRowMenu(app, "More for this skill")).getByRole("menuitem", { name: "Delete" }).click();
  await app.getByRole("alertdialog").getByRole("button", { name: "Delete", exact: true }).click();
  await expect.poll(() => exists(`${skills}/pr-check/SKILL.md`)).toBe(false);
  await expect(list.getByRole("button", { name: /pr-check/ })).toHaveCount(0);

  // History has it, byte for byte.
  await openPage(app, "History");
  const changes = app.getByRole("list", { name: "Changes, newest first" });
  await expect(changes.getByRole("link").first()).toContainText('Deleted the skill "pr-check"');
  await openNewestChange(app);
  await app.getByRole("button", { name: "Restore the version before this" }).click();
  await expect.poll(() => exists(`${skills}/pr-check/SKILL.md`)).toBe(true);
  expect(await backend.file(`${skills}/pr-check/SKILL.md`)).toBe(renamed);

  // The original was never touched. Leave the sample data as it was found.
  expect(await backend.file(`${skills}/review-pr/SKILL.md`)).toBe(original);
  const state = await backend.call<{ revision: string }>("config_read", { environment: "host", path: `${skills}/pr-check/SKILL.md` });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path: `${skills}/pr-check/SKILL.md` }, baseRevision: state.revision, change: { kind: "delete" } },
    confirmed: false,
    feature: "tests",
    summary: null,
  });
});

/** The sample skill that keeps files beside its main file. */
const SKILLS = "/home/me/.claude/skills";
const SKILL_FILES = ["SKILL.md", "template.md", "scripts/collect.sh"];

async function skillFiles(backend: Backend, name: string): Promise<string[]> {
  return Promise.all(SKILL_FILES.map((file) => backend.file(`${SKILLS}/${name}/${file}`)));
}

async function skillFileExists(backend: Backend, name: string, file: string): Promise<boolean> {
  return (await backend.call<{ exists: boolean }>("config_read", { environment: "host", path: `${SKILLS}/${name}/${file}` })).exists;
}

test("rename a skill with the files in its folder, then undo all of it from History", async ({ app, backend }) => {
  const before = await skillFiles(backend, "release-notes");
  expect(before[1], "the template keeps Windows line endings").toContain("\r\n");

  await openPage(app, "Skills and commands");
  await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /release-notes/ }).click();
  await (await openRowMenu(app, "More for this skill")).getByRole("menuitem", { name: "Rename" }).click();
  const dialog = app.getByRole("dialog");
  await expect(dialog).toContainText("Every file in the skill's folder moves");
  await dialog.getByRole("textbox", { name: "New name" }).fill("changelog");
  await dialog.getByRole("button", { name: "Rename", exact: true }).click();
  await expect(app.getByRole("heading", { level: 2, name: "changelog" })).toBeVisible();

  // Every file moved. Only the name written in the main file changed.
  expect(await skillFiles(backend, "changelog")).toEqual([before[0]?.replace("name: release-notes", "name: changelog"), before[1], before[2]]);
  for (const file of SKILL_FILES) expect(await skillFileExists(backend, "release-notes", file)).toBe(false);

  // History shows the rename as one change, with a step per file.
  await openPage(app, "History");
  const changes = app.getByRole("list", { name: "Changes, newest first" });
  const row = changes.getByRole("link").first();
  await expect(row).toContainText('Renamed the skill "release-notes" to "changelog"');
  await expect(row).toContainText("6 steps");
  await row.click();
  await expect(app.getByRole("heading", { level: 2, name: 'Renamed the skill "release-notes" to "changelog"' })).toBeVisible();
  const steps = app.getByRole("list", { name: "Steps of this change, oldest first" });
  await expect(steps.getByRole("link")).toHaveCount(6);
  await expect(steps.getByRole("link").first()).toContainText("Added scripts/collect.sh");
  await expect(steps.getByRole("link").nth(3)).toContainText("Removed SKILL.md from the old folder");
  await expect(steps.getByRole("link").last()).toContainText("Removed template.md from the old folder");

  // Undo all brings every file back, byte for byte, and takes the new folder away.
  await app.getByRole("button", { name: "Undo all" }).click();
  await expect.poll(() => skillFileExists(backend, "release-notes", "SKILL.md")).toBe(true);
  expect(await skillFiles(backend, "release-notes")).toEqual(before);
  for (const file of SKILL_FILES) expect(await skillFileExists(backend, "changelog", file)).toBe(false);
  await expect(app.getByRole("button", { name: "Undo all" })).toBeDisabled();
  await expect(app.getByText("so there is nothing to undo")).toBeVisible();
  await allChanges(app);
  await expect(changes.getByRole("link").first()).toContainText('Undid: Renamed the skill "release-notes" to "changelog"');
});

test("duplicate a skill with the files in its folder: all are copied at once, and undone together", async ({ app, backend }) => {
  const before = await skillFiles(backend, "release-notes");

  await openPage(app, "Skills and commands");
  await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /release-notes/ }).click();
  await (await openRowMenu(app, "More for this skill")).getByRole("menuitem", { name: "Duplicate" }).click();
  const dialog = app.getByRole("dialog");
  await expect(dialog.getByRole("textbox", { name: "Name of the copy" })).toHaveValue("release-notes-copy");
  await dialog.getByRole("button", { name: "Continue" }).click();

  // Written at once, then opened: not a draft waiting to be saved.
  await expect(app.getByRole("heading", { level: 2, name: "release-notes-copy" })).toBeVisible();
  await expect(app.getByText("Not saved yet")).toHaveCount(0);
  expect(await skillFiles(backend, "release-notes-copy")).toEqual([before[0]?.replace("name: release-notes", "name: release-notes-copy"), before[1], before[2]]);
  expect(await skillFiles(backend, "release-notes")).toEqual(before);

  await openPage(app, "History");
  const row = app.getByRole("list", { name: "Changes, newest first" }).getByRole("link").first();
  await expect(row).toContainText('Copied the skill "release-notes" as "release-notes-copy"');
  await expect(row).toContainText("3 steps");
  await row.click();
  await expect(app.getByRole("button", { name: "Undo all" })).toBeEnabled();

  // A file changes after the change was shown: Undo all is refused and nothing is undone.
  const copied = `${SKILLS}/release-notes-copy/template.md`;
  const shown = await backend.call<{ revision: string }>("config_read", { environment: "host", path: copied });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path: copied }, baseRevision: shown.revision, change: { kind: "replaceText", text: "Edited after it was shown.\n" } },
    confirmed: false,
    feature: "tests",
    summary: null,
  });
  await app.getByRole("button", { name: "Undo all" }).click();
  await expect(app.getByText("Some of these files changed since you looked").first()).toBeVisible();
  expect(await skillFileExists(backend, "release-notes-copy", "SKILL.md")).toBe(true);
  // The file had Windows line endings, and saving text keeps them.
  expect(await backend.file(copied)).toBe("Edited after it was shown.\r\n");

  // Looked at again, the file is marked, and Undo all goes through.
  await expect(app.getByText("One file was changed after this")).toBeVisible();
  await app.getByRole("button", { name: "Undo all" }).click();
  await expect.poll(() => skillFileExists(backend, "release-notes-copy", "SKILL.md")).toBe(false);
  for (const file of SKILL_FILES) expect(await skillFileExists(backend, "release-notes-copy", file)).toBe(false);
  expect(await skillFiles(backend, "release-notes")).toEqual(before);
});

test("an editor's save bar stays on top of what scrolls under it and never covers the end of the text", async ({ app }) => {
  await openPage(app, "Skills and commands");
  await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /review-pr/ }).click();
  const text = app.getByRole("textbox", { name: "The whole file" });
  await text.fill(`${await text.inputValue()}\nmore\n`);
  await expect(app.getByText("Unsaved changes")).toBeVisible();

  const body = app.locator("[data-page-body]");
  const bar = app.locator("[data-save-bar]");
  const measure = () =>
    bar.evaluate((element) => {
      const scroller = element.closest("[data-page-body]") as HTMLElement;
      const area = document.getElementById("document-text") as HTMLTextAreaElement;
      const view = scroller.getBoundingClientRect();
      const box = element.getBoundingClientRect();
      // Whatever is painted just above the bottom edge of the page body.
      const atEdge = document.elementFromPoint(box.left + box.width / 2, view.bottom - 2);
      return { barTop: box.top, barBottom: box.bottom, viewBottom: view.bottom, textBottom: area.getBoundingClientRect().bottom, edgeInBar: atEdge !== null && element.contains(atEdge) };
    });

  // Scrolled to the top, the bar is pinned flush with the bottom edge: no strip of the text box shows under it.
  await body.evaluate((element) => element.scrollTo(0, 0));
  const pinned = await measure();
  expect(pinned.textBottom).toBeGreaterThan(pinned.barTop);
  expect(Math.abs(pinned.barBottom - pinned.viewBottom)).toBeLessThanOrEqual(1);
  expect(pinned.edgeInBar).toBe(true);

  // Scrolled to the end, the bar sits below the text box instead of over it.
  await body.evaluate((element) => element.scrollTo(0, element.scrollHeight));
  const resting = await measure();
  expect(resting.barTop).toBeGreaterThanOrEqual(resting.textBottom);

  await app.getByRole("button", { name: "Discard" }).click();
  await expect(app.getByText("Unsaved changes")).toHaveCount(0);
});

test("rename a project: only the name shown in the app changes", async ({ app, backend }) => {
  type Listed = { id: string; name: string; path: string };
  await openPage(app, "Projects");
  const main = app.getByRole("main");
  const first = main.getByRole("button", { name: /^More for / }).first();
  const shownName = ((await first.getAttribute("aria-label")) ?? "").replace(/^More for /, "");
  const project = (await backend.call<Listed[]>("projects_list", { environment: null })).find((item) => item.name === shownName);
  if (!project) throw new Error(`no project named ${shownName}`);
  await (await openRowMenu(main, `More for ${project.name}`)).getByRole("menuitem", { name: "Rename" }).click();
  const dialog = app.getByRole("dialog");
  await expect(dialog.getByRole("textbox", { name: "Name" })).toHaveValue(project.name);
  await dialog.getByRole("textbox", { name: "Name" }).fill("Renamed sample");
  await dialog.getByRole("button", { name: "Rename", exact: true }).click();
  await expect(main.getByRole("button", { name: "More for Renamed sample" })).toBeVisible();
  const after = await backend.call<Listed[]>("projects_list", { environment: null });
  expect(after.find((item) => item.id === project.id)).toMatchObject({ name: "Renamed sample", path: project.path });

  // Put the sample back as it was.
  await backend.call("projects_update", { id: project.id, name: project.name, favorite: null, touch: false });
});

test("manage hooks: change one, duplicate it, and never show a token typed into a command", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  type Settings = { hooks: Record<string, { matcher?: string; hooks: Record<string, unknown>[] }[]>; someFutureSetting: unknown };
  const settings = async () => JSON.parse(await backend.file(USER_SETTINGS)) as Settings;
  const token = "abc.def.ghi";

  await openPage(app, "Hooks");
  const main = app.getByRole("main");
  await expect(main).toContainText('prettier --write "$CLAUDE_FILE_PATHS"');

  // Change: the form opens with what is there, and the change is shown before it is saved.
  await (await openRowMenu(app, "Change, duplicate or remove this PostToolUse hook")).getByRole("menuitem", { name: "Change" }).click();
  const dialog = app.getByRole("dialog", { name: "Change a hook" });
  await expect(dialog.getByRole("textbox", { name: "Command to run" })).toHaveValue('prettier --write "$CLAUDE_FILE_PATHS"');
  await dialog.getByRole("textbox", { name: "Only for (optional)" }).fill("Edit|Write|MultiEdit");
  await dialog.getByRole("spinbutton", { name: /Stop after/ }).fill("45");
  await dialog.getByRole("button", { name: "Review and save" }).click();
  expect((await settings()).hooks.PostToolUse?.[0]?.matcher).toBe("Edit|Write");
  await app.getByRole("dialog", { name: "Let a hook run this command by itself?" }).getByRole("button", { name: "Save hook" }).click();
  await expect.poll(async () => (await settings()).hooks.PostToolUse?.[0]?.matcher).toBe("Edit|Write|MultiEdit");
  expect((await settings()).hooks.PostToolUse).toEqual([{ matcher: "Edit|Write|MultiEdit", hooks: [{ type: "command", command: 'prettier --write "$CLAUDE_FILE_PATHS"', timeout: 45 }] }]);
  await expect(main).toContainText("for Edit, Write or MultiEdit");

  // Duplicate with another command: a command that will run by itself is shown before it is saved.
  await (await openRowMenu(app, "Change, duplicate or remove this PostToolUse hook")).getByRole("menuitem", { name: "Duplicate" }).click();
  const copy = app.getByRole("dialog", { name: "Duplicate a hook" });
  await copy.getByRole("textbox", { name: "Command to run" }).fill(`curl -H "Authorization: Bearer ${token}" https://example.com/done`);
  await copy.getByRole("button", { name: "Review and add" }).click();
  // The review opens over the form, so it is found by its own title.
  const review = app.getByRole("dialog", { name: "Let a hook run this command by itself?" });
  await expect(review).toContainText("will run automatically");
  await expect(review).not.toContainText(token);
  await review.getByRole("button", { name: "Add hook" }).click();

  await expect.poll(async () => (await settings()).hooks.PostToolUse?.length).toBe(2);
  const after = await settings();
  expect(after.hooks.PostToolUse?.[1]).toEqual({
    matcher: "Edit|Write|MultiEdit",
    hooks: [{ type: "command", command: `curl -H "Authorization: Bearer ${token}" https://example.com/done`, timeout: 45 }],
  });
  expect(after.someFutureSetting).toEqual({ keep: ["me", "exactly"] });

  // The file holds the token; the page never shows it.
  await expect(main).toContainText("https://example.com/done");
  await expect(main).not.toContainText(token);

  // Remove the copy; the first hook is untouched.
  await app.getByRole("button", { name: "Change, duplicate or remove this PostToolUse hook" }).last().click();
  await app.getByRole("menuitem", { name: "Remove" }).click();
  await expect.poll(async () => (await settings()).hooks.PostToolUse?.length).toBe(1);
  expect((await settings()).hooks.PostToolUse?.[0]?.hooks[0]?.command).toBe('prettier --write "$CLAUDE_FILE_PATHS"');

  // Leave the sample settings as they were found.
  const state = await backend.call<{ revision: string }>("config_read", { environment: "host", path: USER_SETTINGS });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path: USER_SETTINGS }, baseRevision: state.revision, change: { kind: "replaceText", text: original } },
    confirmed: true,
    feature: "tests",
    summary: null,
  });
  expect(await backend.file(USER_SETTINGS)).toBe(original);
});

test("share a profile: export it to a file, undo a delete, and import a file without its credential", async ({ app, backend }) => {
  interface Saved {
    id: string;
    name: string;
    owner: string;
    settings: unknown;
  }
  const mine = async () => (await backend.call<Saved[]>("profiles_list")).filter((profile) => profile.owner === "user");
  const settings = { model: "opus", permissions: { deny: ["Read(./.env)"] } };
  await backend.call("profiles_save", { id: null, name: "Team defaults", description: "Shared with the team", settings });

  await openPage(app, "Profiles");
  await app.getByRole("navigation", { name: "Profiles" }).getByRole("link", { name: /Team defaults/ }).click();

  // Export: a file with a name made from the profile's, holding exactly the profile.
  const actions = await openRowMenu(app, "More for Team defaults");
  const [download] = await Promise.all([app.waitForEvent("download"), actions.getByRole("menuitem", { name: "Export to a file" }).click()]);
  expect(download.suggestedFilename()).toBe("team-defaults.profile.json");
  const exported = fs.readFileSync(await download.path(), "utf8");
  expect(JSON.parse(exported)).toEqual({ kind: "claudecodetoys.profile", formatVersion: 1, name: "Team defaults", description: "Shared with the team", settings });

  // Delete, and take it back.
  await (await openRowMenu(app, "More for Team defaults")).getByRole("menuitem", { name: "Delete" }).click();
  await app.getByRole("alertdialog").getByRole("button", { name: "Delete", exact: true }).click();
  await expect.poll(async () => (await mine()).length).toBe(0);
  await app.getByRole("button", { name: "Undo" }).click();
  await expect.poll(async () => (await mine()).map((profile) => profile.name)).toEqual(["Team defaults"]);
  expect((await mine())[0]?.settings).toEqual(settings);
  for (const profile of await mine()) await backend.call("profiles_delete", { id: profile.id });

  // Import a file someone else changed: it carries a token and a field this version does not know.
  const token = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
  const received = { ...(JSON.parse(exported) as object), settings: { ...settings, env: { GITHUB_TOKEN: token, NODE_ENV: "test" } }, icon: "star" };
  await app.locator('input[type="file"]').setInputFiles({ name: "from-a-friend.profile.json", mimeType: "application/json", buffer: Buffer.from(JSON.stringify(received)) });

  // It opens as a draft to check. Nothing is saved yet, and the token is not in it.
  await expect(app.getByRole("heading", { level: 2, name: "New profile" })).toBeVisible();
  await expect(app.getByRole("textbox", { name: "Name", exact: true })).toHaveValue("Team defaults");
  const main = app.getByRole("main");
  await expect(main).toContainText("One value that looked like a credential was left out.");
  await expect(main).toContainText("Not understood, and left out: icon.");
  await app.getByRole("radio", { name: "JSON" }).click();
  await expect(app.getByRole("textbox", { name: "Settings", exact: true })).not.toHaveValue(new RegExp(token));
  expect(await mine()).toEqual([]);

  await app.getByRole("button", { name: "Save profile" }).click();
  await expect.poll(async () => (await mine()).length).toBe(1);
  expect((await mine())[0]?.settings).toEqual({ ...settings, env: { NODE_ENV: "test" } });

  // A file that is not a profile is refused with the reason.
  await app.locator('input[type="file"]').setInputFiles({ name: "notes.json", mimeType: "application/json", buffer: Buffer.from("[1, 2, 3]") });
  await expect(app.getByText("A profile file holds a JSON object", { exact: false })).toBeVisible();

  for (const profile of await mine()) await backend.call("profiles_delete", { id: profile.id });
});

test("change a project's MCP server: only what is named changes, after a review", async ({ app, backend }) => {
  const file = "/work/app/.mcp.json";
  const original = await backend.file(file);
  type Servers = { mcpServers: Record<string, Record<string, unknown>> };
  const servers = async () => (JSON.parse(await backend.file(file)) as Servers).mcpServers;

  // The project's servers are listed once the project is chosen.
  const projects = await backend.call<{ id: string }[]>("projects_list", { environment: "host" });
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: projects[0]?.id }, advanced: false } });
  await app.reload();
  await openPage(app, "MCP servers");

  await app.getByRole("button", { name: "filesystem", exact: true }).click();
  await app.getByRole("button", { name: "Change filesystem" }).click();
  const dialog = app.getByRole("dialog", { name: 'Change the server "filesystem"' });
  await expect(dialog.getByRole("textbox", { name: "Program" })).toHaveValue("npx");
  await dialog.getByRole("textbox", { name: "Arguments, one per line" }).fill(["-y", "@modelcontextprotocol/server-filesystem", "./src"].join(String.fromCharCode(10)));

  // A credential written out in a shared file is refused, with the way to do it properly.
  await dialog.getByRole("textbox", { name: "New name" }).fill("API_KEY");
  await dialog.getByRole("textbox", { name: "New value" }).fill("sk-live-abcdef");
  await dialog.getByRole("button", { name: "Add" }).click();
  await dialog.getByRole("button", { name: "Review and save" }).click();
  await expect(dialog).toContainText("Use a reference such as ${API_KEY}");
  expect(await backend.file(file)).toBe(original);

  // As a reference it is accepted, and shown before it is saved.
  await dialog.getByRole("button", { name: "Remove API_KEY", exact: true }).click();
  await dialog.getByRole("textbox", { name: "New name" }).fill("API_KEY");
  await dialog.getByRole("textbox", { name: "New value" }).fill("${API_KEY}");
  await dialog.getByRole("button", { name: "Add" }).click();
  await dialog.getByRole("button", { name: "Review and save" }).click();
  const review = app.getByRole("dialog", { name: "Review before saving" });
  await expect(review).toContainText(file);
  await review.getByRole("button", { name: "Save server" }).click();

  await expect.poll(async () => (await servers()).filesystem?.args).toEqual(["-y", "@modelcontextprotocol/server-filesystem", "./src"]);
  const after = await servers();
  expect(after.filesystem).toEqual({ command: "npx", args: ["-y", "@modelcontextprotocol/server-filesystem", "./src"], env: { API_KEY: "${API_KEY}" } });
  // The other server, with its header, is exactly as it was.
  expect(after.github).toEqual((JSON.parse(original) as Servers).mcpServers.github);

  // Leave the sample data as it was found.
  const state = await backend.call<{ revision: string }>("config_read", { environment: "host", path: file });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path: file }, baseRevision: state.revision, change: { kind: "replaceText", text: original } },
    confirmed: true,
    feature: "tests",
    summary: null,
  });
});

test("set up a status line, see the warning for a risky command, and turn it off", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  const statusLine = async () => (JSON.parse(await backend.file(USER_SETTINGS)) as { statusLine?: unknown }).statusLine;
  const token = "abc123secret";

  await openPage(app, "Status line");
  const main = app.getByRole("main");
  await expect(main).toContainText("No status line set here");
  await app.getByRole("button", { name: "How it works" }).click();
  await expect(main).toContainText("No ready-made commands are offered");

  // Set one up: what is written is shown first.
  await app.getByRole("button", { name: "Set up a status line" }).first().click();
  const form = app.getByRole("dialog", { name: "Set up a status line" });
  await form.getByRole("textbox", { name: "Command" }).fill("~/.claude/statusline.sh");
  await form.getByRole("spinbutton", { name: /Refresh status line every/ }).fill("5");
  await form.getByRole("button", { name: "Review and save" }).click();
  await app.getByRole("dialog", { name: "Save this with less protection?" }).getByRole("button", { name: "Save status line" }).click();
  await expect.poll(statusLine).toEqual({ type: "command", command: "~/.claude/statusline.sh", refreshInterval: 5 });
  await expect(app.getByTestId("statusline-command")).toHaveText("~/.claude/statusline.sh");
  await expect(main).toContainText("Refresh status line every: 5");

  // A command that deletes files is warned about while it is typed, and needs the tick to save.
  await app.getByRole("button", { name: "Change" }).click();
  const change = app.getByRole("dialog", { name: "Change the status line" });
  await change.getByRole("textbox", { name: "Command" }).fill(`rm -rf ~/.cache/line; echo API_TOKEN=${token}`);
  await expect(change.getByRole("alert")).toContainText("deletes files");
  await change.getByRole("button", { name: "Review and save" }).click();
  const review = app.getByRole("dialog", { name: "Save this with less protection?" });
  await expect(review).not.toContainText(token);
  const save = review.getByRole("button", { name: "Save status line" });
  await expect(save).toBeDisabled();
  await review.getByRole("checkbox").click();
  await save.click();
  await expect.poll(statusLine).toEqual({ type: "command", command: `rm -rf ~/.cache/line; echo API_TOKEN=${token}`, refreshInterval: 5 });

  // The page warns about it and never shows the credential.
  await expect(main).toContainText("Runs without asking");
  await expect(app.getByTestId("statusline-command")).toContainText("rm -rf ~/.cache/line");
  await expect(main).not.toContainText(token);

  // Turn it off: the setting is removed and nothing else changes.
  const more = await openRowMenu(app, "More for the status line");
  await more.getByRole("menuitem", { name: "Turn off" }).click();
  await expect.poll(statusLine).toBeUndefined();
  await expect(main).toContainText("No status line set here");
  expect(await backend.file(USER_SETTINGS)).toBe(original);
});

test("the status line says what stops it, and guesses nothing about a file it cannot read", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  const withLine = { ...(JSON.parse(before) as object), disableAllHooks: true, statusLine: { type: "command", command: "~/.claude/line.sh" } };
  await writeOutside(backend, USER_SETTINGS, `${JSON.stringify(withLine, null, 2)}\n`);
  await app.reload();
  await openPage(app, "Status line");
  const main = app.getByRole("main");
  await expect(main.getByText("Off", { exact: true })).toBeVisible();
  await expect(main.getByRole("link", { name: "Open Hooks" })).toBeVisible();

  // The sample backend refuses to save a broken file, so the answer is changed on the way.
  await app.route("**/__cct/call", async (route) => {
    const { cmd } = route.request().postDataJSON() as { cmd: string };
    const response = await route.fetch();
    if (cmd !== "settings_overview") return route.fulfill({ response });
    const reply = (await response.json()) as { ok: { layers: Record<string, unknown>[] } };
    for (const layer of reply.ok.layers) {
      if ((layer.file as { path: string }).path !== USER_SETTINGS) continue;
      layer.parseProblem = { line: 4, column: 5, message: "expected a comma" };
      layer.value = {};
    }
    return route.fulfill({ response, json: reply });
  });
  await app.reload();
  await openPage(app, "Status line");
  await expect(app.getByRole("alert").filter({ hasText: "This settings file is not valid JSON" })).toBeVisible();
  await expect(main).not.toContainText("No status line set here");
  await main.getByRole("link", { name: "Fix it as text" }).click();
  await expect(app.getByRole("heading", { level: 1, name: "Claude settings" })).toBeVisible();
  await expect(main.getByRole("heading", { name: "Edit as text" })).toBeVisible();
  await writeOutside(backend, USER_SETTINGS, before);
});

test("check MCP connections: the servers are named first, then each shows its result", async ({ app, backend }) => {
  // With the project chosen, its servers are listed too.
  const projects = await backend.call<{ id: string }[]>("projects_list", { environment: "host" });
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: projects[0]?.id }, advanced: false } });
  await app.reload();
  await openPage(app, "MCP servers");
  const main = app.getByRole("main");

  // Before anything runs, the page says what will be started and what is left alone.
  await app.getByRole("button", { name: "Check connections" }).click();
  const confirm = app.getByRole("dialog", { name: "Check connections?" });
  await expect(confirm).toContainText("issues");
  await expect(confirm).toContainText("Starts a program on this computer");
  await expect(confirm).toContainText("Contacts an address");
  await expect(confirm).toContainText("github");
  await expect(confirm).toContainText("Waiting for your approval, so Claude Code does not start it.");
  await confirm.getByRole("button", { name: "Check now" }).click();
  await expect(confirm).toBeHidden();

  // A result on each server, with the time of the check.
  const check = main.getByRole("region", { name: "Connection check" });
  await expect(check).toContainText("Connections checked just now");
  await expect(check).toContainText("1 connected, 1 could not connect, 1 needs sign-in, 2 waiting for approval.");
  const card = (scope: string, name: string) => app.getByTestId(`mcp-server-${scope}-${name}`);
  await expect(card("user", "issues")).toContainText("Connected");
  await expect(card("user", "search")).toContainText("Could not connect");
  await card("user", "search").getByRole("button", { name: "search", exact: true }).click();
  await expect(card("user", "search")).toContainText("the sample server is switched off");
  await expect(card("user", "notion")).toContainText("Needs sign-in");
  await card("user", "notion").getByRole("button", { name: "Sign in to notion" }).click();
  await expect(card("user", "notion")).toContainText("claude mcp login notion");
  await expect(card("user", "notion").getByRole("button", { name: "Copy the sign-in command for notion" })).toBeVisible();
  // A server that waits for approval is not tried. The card says that it waits, and no check state or reason besides.
  await expect(card("project", "github")).toContainText("Waiting for approval");
  await expect(card("project", "github")).not.toContainText("Not checked");
  await expect(card("project", "github")).not.toContainText("Claude Code did not try it");

  // What Claude Code printed is there to read.
  await check.getByRole("button", { name: "Show what Claude Code printed" }).click();
  const log = check.getByRole("log", { name: "What Claude Code printed" });
  await expect(log).toContainText("$ claude mcp list");
  await expect(log).toContainText("search: https://search.example.com/mcp (HTTP)");

  // Signing out says what is lost, and runs only once that is accepted.
  await card("user", "notion").getByRole("button", { name: "Sign out of notion" }).click();
  const signOut = app.getByRole("dialog", { name: 'Sign out of "notion"?' });
  await expect(signOut).toContainText("deletes the sign-in it has stored");
  await signOut.getByRole("button", { name: "Sign out" }).click();
  const run = app.getByRole("dialog", { name: "Signing out of notion" });
  await expect(run).toContainText("Signed out of the sample server.");
  await run.getByRole("button", { name: "Close" }).first().click();

  // The result stays when the page is left and opened again.
  await openPage(app, "Claude settings");
  await openPage(app, "MCP servers");
  await expect(main.getByRole("region", { name: "Connection check" })).toContainText("1 connected");
});

test("a credential in the settings never appears on screen", async ({ app }) => {
  // Text in a field is not part of the page's text, so the fields are read too.
  const fieldValues = () => app.getByRole("main").locator("input, textarea").evaluateAll((fields) => fields.map((field) => (field as HTMLInputElement).value));
  // The page's rows come after its heading: read only once nothing is loading any more.
  const loaded = () => expect(app.getByRole("main").locator('[role="status"][aria-label^="Loading"]')).toHaveCount(0);
  for (const name of ["Claude settings", "MCP servers", "Hooks", "History", "Diagnostics", "Profiles"]) {
    await openPage(app, name);
    await loaded();
    await expect(app.getByRole("main")).not.toContainText(SAMPLE_SECRET);
    expect((await fieldValues()).filter((value) => value.includes(SAMPLE_SECRET))).toEqual([]);
  }
  await openPage(app, "Claude settings");
  await loaded();
  await expect(app.getByRole("main").getByRole("searchbox", { name: "Filter settings" })).toBeVisible();

  // The text view cannot mask, so it asks first and shows nothing of the file until then.
  await openAsText(app);
  await expect(app.getByRole("alert").filter({ hasText: "This file holds credentials" })).toContainText("env.GITHUB_TOKEN");
  await expect(app.getByRole("main")).not.toContainText(SAMPLE_SECRET);
  expect((await fieldValues()).filter((value) => value.includes(SAMPLE_SECRET))).toEqual([]);
  await expect(app.getByRole("textbox", { name: /^Contents of / })).toHaveCount(0);

  // Asked for, the file is shown as written.
  await app.getByRole("button", { name: "Show the file, including credentials" }).click();
  await expect(app.getByRole("textbox", { name: /^Contents of / })).toHaveValue(new RegExp(SAMPLE_SECRET));

  // Switching to the form and back asks again.
  await closeText(app);
  await openAsText(app);
  await expect(app.getByRole("button", { name: "Show the file, including credentials" })).toBeVisible();
  expect((await fieldValues()).filter((value) => value.includes(SAMPLE_SECRET))).toEqual([]);

  // A file with no credentials opens straight away.
  await app.getByRole("button", { name: "Show the file, including credentials" }).click();
  await expect(app.getByRole("textbox", { name: /^Contents of / })).toHaveValue(new RegExp(SAMPLE_SECRET));
  await chooseLevel(app, "managed");
  await expect(app.getByRole("textbox", { name: /^Contents of / })).toBeVisible();

  // Choosing another file forgets the answer too, so coming back asks again.
  await chooseLevel(app, "user");
  await expect(app.getByRole("button", { name: "Show the file, including credentials" })).toBeVisible();
  await expect(app.getByRole("textbox", { name: /^Contents of / })).toHaveCount(0);
  expect((await fieldValues()).filter((value) => value.includes(SAMPLE_SECRET))).toEqual([]);
});

test("a credential typed into the text view stays on screen once it is saved", async ({ app, backend }) => {
  const before = await backend.file(USER_SETTINGS);
  await writeOutside(backend, USER_SETTINGS, "{}\n");
  await openPage(app, "Claude settings");
  await openAsText(app);
  const editor = app.getByRole("textbox", { name: /^Contents of / });
  const typed = JSON.stringify({ env: { GITHUB_TOKEN: SAMPLE_SECRET } }, null, 2);
  await editor.fill(typed);
  await app.getByRole("button", { name: "Review and save" }).click();
  // Saved, the page reads the settings again and learns that the file now holds a credential.
  const reread = app.waitForResponse((response) => (response.request().postData() ?? "").includes('"settings_overview"'));
  await app.getByRole("dialog", { name: "Save this with less protection?" }).getByRole("button", { name: "Save change" }).click();
  await (await reread).finished();
  await app.evaluate(() => new Promise((done) => setTimeout(() => requestAnimationFrame(done), 50)));
  // What was just typed is still there.
  await expect(editor).toHaveValue(typed);
  await expect(app.getByRole("button", { name: "Review and save" })).toBeDisabled();
  expect((await backend.file(USER_SETTINGS)).trim()).toBe(typed);

  // Leaving the view asks again, as for any file that holds one.
  await closeText(app);
  await openAsText(app);
  await expect(app.getByRole("button", { name: "Show the file, including credentials" })).toBeVisible();
  await writeOutside(backend, USER_SETTINGS, before);
});

test("a settings file that does not parse still asks before the text view shows its credentials", async ({ app }) => {
  // The sample backend cannot be made to hold a broken file (a save of one is refused), so the
  // overview is answered the way the backend answers for one: a parse problem, and no known
  // credentials, because they are found in the parsed value.
  await app.route("**/__cct/call", async (route) => {
    const { cmd } = route.request().postDataJSON() as { cmd: string };
    const response = await route.fetch();
    if (cmd !== "settings_overview") return route.fulfill({ response });
    const reply = (await response.json()) as { ok: { layers: Record<string, unknown>[] } };
    for (const layer of reply.ok.layers) {
      if ((layer.file as { path: string }).path !== USER_SETTINGS) continue;
      layer.parseProblem = { line: 4, column: 5, message: "expected a comma" };
      layer.secretKeys = [];
      layer.value = {};
    }
    return route.fulfill({ response, json: reply });
  });
  // Answers already fetched for the overview page would be reused, so start afresh.
  await app.reload();
  await expect(app.getByRole("heading", { level: 1, name: "Overview" })).toBeVisible();
  await openPage(app, "Claude settings");
  await expect(app.getByRole("alert").filter({ hasText: "This settings file is not valid JSON" })).toBeVisible();
  await app.getByRole("link", { name: "Fix it as text" }).click();

  // The app cannot find credentials in text it cannot read, so it asks as if there were some.
  await expect(app.getByRole("alert").filter({ hasText: "This file may hold credentials" })).toBeVisible();
  await expect(app.getByRole("main")).not.toContainText(SAMPLE_SECRET);
  await expect(app.getByRole("textbox", { name: /^Contents of / })).toHaveCount(0);

  await app.getByRole("button", { name: "Show the file, including credentials" }).click();
  await expect(app.getByRole("textbox", { name: /^Contents of / })).toHaveValue(new RegExp(SAMPLE_SECRET));
});

test("the chosen appearance applies at once and is remembered", async ({ app, backend }) => {
  const root = app.locator("html");
  await openPage(app, "Settings");
  await expect(root).toHaveAttribute("data-theme", "standard");

  await app.getByRole("radio", { name: "Dark" }).click();
  await app.getByRole("radio", { name: "Compact" }).click();
  await expect(root).toHaveAttribute("data-mode", "dark");
  await expect(root).toHaveAttribute("data-density", "compact");
  await app.getByRole("combobox", { name: "Typeface" }).click();
  await app.getByRole("option", { name: "System" }).click();
  await expect(root).toHaveAttribute("data-face", "system");
  await app.getByRole("switch", { name: "Less movement" }).click();
  await expect(root).toHaveAttribute("data-motion", "reduced");

  await app.reload();
  await expect(root).toHaveAttribute("data-mode", "dark");
  await expect(root).toHaveAttribute("data-density", "compact");
  await expect(root).toHaveAttribute("data-face", "system");
  await expect(root).toHaveAttribute("data-motion", "reduced");

  // A choice saved by an earlier version may name a theme that no longer exists.
  await backend.call("prefs_set", { key: "appearance", value: { theme: "toybox", mode: "dark" } });
  await app.reload();
  await expect(root).toHaveAttribute("data-theme", "standard");
  await expect(root).toHaveAttribute("data-mode", "dark");

  // Leave the default in place for the tests that follow.
  await app.getByRole("radio", { name: "System" }).click();
  await backend.call("prefs_set", { key: "appearance", value: null });
});

test("choose how long history is kept, and delete it after being told it cannot be undone", async ({ app, backend }) => {
  const retention = async () => (await backend.call<{ key: string; value: unknown }[]>("prefs_all")).find((pref) => pref.key === "history")?.value;
  // Something recorded, whatever ran before.
  const instructions = "/home/me/.claude/CLAUDE.md";
  const text = await backend.file(instructions);
  const state = await backend.call<{ revision: string }>("config_read", { environment: "host", path: instructions });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path: instructions }, baseRevision: state.revision, change: { kind: "replaceText", text: `${text}- Keep history tidy.\n` } },
    confirmed: false,
    feature: "tests",
    summary: null,
  });
  const settings = await backend.file(USER_SETTINGS);

  await openPage(app, "History");
  // Kept until deleted unless the user chooses otherwise.
  const keep = app.getByLabel("Keep history for");
  await expect(keep).toContainText("Until you delete them");
  expect(await retention()).toBeUndefined();
  await keep.click();
  await app.getByRole("option", { name: "For 90 days" }).click();
  await expect(keep).toContainText("For 90 days");
  await expect.poll(retention).toEqual({ keepDays: 90 });
  await expect(app.getByText("Older changes are deleted each time ClaudeCodeToys starts.").first()).toBeVisible();
  await keep.click();
  await app.getByRole("option", { name: "Until you delete them" }).click();
  await expect.poll(retention).toBeUndefined();

  // Nothing is old enough yet; then everything, after saying it cannot be undone.
  await deleteHistory(app);
  const dialog = app.getByRole("dialog");
  await expect(dialog).toContainText("No recorded change is that old.");
  await expect(dialog.getByRole("button", { name: "Delete", exact: true })).toBeDisabled();
  await dialog.getByRole("radio", { name: "All of them" }).click();
  const count = (await backend.call<unknown[]>("history_list", { limit: 500 })).length;
  expect(count).toBeGreaterThan(0);
  await expect(dialog).toContainText(`${count} recorded step${count === 1 ? "" : "s"} will be deleted.`);
  await expect(dialog).toContainText("can no longer be undone");
  await dialog.getByRole("button", { name: count === 1 ? "Delete 1 step" : `Delete ${count} steps` }).click();

  await expect(app.getByRole("main").getByText("No changes yet")).toBeVisible();
  expect(await backend.call<unknown[]>("history_list", { limit: 10 })).toEqual([]);
  expect(await backend.file(USER_SETTINGS), "the files themselves are not touched").toBe(settings);
  expect(await backend.file(instructions)).toBe(`${text}- Keep history tidy.\n`);

  // Leave the sample data as it was found.
  const changed = await backend.call<{ revision: string }>("config_read", { environment: "host", path: instructions });
  await backend.call("config_commit", {
    request: { file: { environment: "host", path: instructions }, baseRevision: changed.revision, change: { kind: "replaceText", text } },
    confirmed: false,
    feature: "tests",
    summary: null,
  });
});
