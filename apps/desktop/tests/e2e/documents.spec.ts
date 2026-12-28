/**
 * Finding documents beyond the fixed folders, searching them, turning a
 * skill off, and taking one to a file and back.
 */
import type { Page } from "@playwright/test";
import { readFile } from "node:fs/promises";
import { type Backend, SAMPLE_SECRET, USER_SETTINGS, expect, openPage, test, writeOutside } from "./fixtures";

async function create(backend: Backend, path: string, text: string) {
  await backend.call("config_commit", {
    request: { file: { environment: "host", path }, baseRevision: null, change: { kind: "replaceText", text } },
    confirmed: true,
    feature: "tests",
    summary: null,
  });
}

async function remove(backend: Backend, path: string) {
  const state = await backend.call<{ exists: boolean; revision: string }>("config_read", { environment: "host", path });
  if (!state.exists) return;
  await backend.call("config_commit", {
    request: { file: { environment: "host", path }, baseRevision: state.revision, change: { kind: "delete" } },
    confirmed: true,
    feature: "tests",
    summary: null,
  });
}

async function chooseProject(page: Page, backend: Backend) {
  const projects = await backend.call<{ id: string; path: string }[]>("projects_list", { environment: "host" });
  const project = projects.find((item) => item.path === "/work/app")!;
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project.id }, advanced: false } });
  await page.reload();
  await expect(page.getByRole("button", { name: /^Project:/ })).not.toContainText("No project");
}

test("open a subfolder's instruction file, and a file that one imports", async ({ app, backend }) => {
  const nested = "/work/app/packages/api/CLAUDE.md";
  const notes = "/home/me/.claude/notes/style.md";
  const memory = "/home/me/.claude/CLAUDE.md";
  const original = await backend.file(memory);
  try {
    await create(backend, nested, "# API rules\n");
    await create(backend, notes, "# Style notes\n");
    await writeOutside(backend, memory, `${original}\n@notes/style.md\n`);
    await chooseProject(app, backend);
    await openPage(app, "Instructions");
    const list = app.getByRole("navigation", { name: "Instructions" });
    await list.getByRole("button", { name: /packages\/api\/CLAUDE\.md/ }).click();
    await expect(app.getByRole("textbox", { name: "Contents" })).toHaveValue("# API rules\n");

    await list.getByRole("button", { name: /CLAUDE\.md My rules/ }).click();
    await app.getByRole("button", { name: "Open notes/style.md" }).click();
    await expect(app.getByRole("textbox", { name: "Contents" })).toHaveValue("# Style notes\n");
  } finally {
    await writeOutside(backend, memory, original);
    await remove(backend, nested);
    await remove(backend, notes);
  }
});

test("search the skills, turn one off, and see what else is in its folder", async ({ app, backend }) => {
  const original = await backend.file(USER_SETTINGS);
  try {
    await openPage(app, "Skills and commands");
    const list = app.getByRole("navigation", { name: "Skills and commands" });
    await list.getByRole("searchbox", { name: "Search this list" }).fill("release-notes");
    await expect(list.getByRole("button", { name: /review-pr/ })).toBeHidden();
    await list.getByRole("button", { name: /release-notes/ }).click();
    await expect(app.getByRole("list", { name: "Other files in this skill" })).toContainText("scripts/collect.sh");

    await app.getByRole("combobox", { name: "Use of this skill" }).click();
    await app.getByRole("option", { name: "Off", exact: true }).click();
    await expect.poll(async () => (JSON.parse(await backend.file(USER_SETTINGS)) as { skillOverrides?: unknown }).skillOverrides).toEqual({ "release-notes": "off" });
  } finally {
    await writeOutside(backend, USER_SETTINGS, original);
  }
});

test("export a command, then import it under another name", async ({ app, backend }) => {
  const copy = "/home/me/.claude/commands/standup-again.md";
  try {
    await openPage(app, "Skills and commands");
    const list = app.getByRole("navigation", { name: "Skills and commands" });
    await list.getByRole("button", { name: /standup/ }).click();
    const download = app.waitForEvent("download");
    await app.getByRole("button", { name: "Export this command" }).click();
    const file = await download;
    expect(file.suggestedFilename()).toBe("standup.md");
    const text = await readFile(await file.path(), "utf8");

    const chooser = app.waitForEvent("filechooser");
    await list.getByRole("button", { name: "Import command from a file" }).click();
    await (await chooser).setFiles({ name: "standup.md", mimeType: "text/markdown", buffer: Buffer.from(text) });
    const dialog = app.getByRole("dialog", { name: "Import command" });
    await dialog.getByRole("textbox", { name: "Name" }).fill("standup-again");
    await dialog.getByRole("button", { name: "Continue" }).click();
    await expect(app.getByRole("main").getByRole("heading", { level: 2, name: "New command" })).toBeVisible();
    expect((await backend.call<{ exists: boolean }>("config_read", { environment: "host", path: copy })).exists).toBe(false);
    await app.getByRole("button", { name: "Create command" }).click();
    // What a file from elsewhere would write is shown before it is written.
    const review = app.getByRole("dialog", { name: "Review before saving" });
    await expect(review).toContainText("standup-again.md");
    expect((await backend.call<{ exists: boolean }>("config_read", { environment: "host", path: copy })).exists).toBe(false);
    await review.getByRole("button", { name: "Save change" }).click();
    await expect.poll(() => backend.file(copy)).toBe(text);
  } finally {
    await remove(backend, copy);
  }
});

test("an imported file with a credential left out says so before it is created", async ({ app, backend }) => {
  await openPage(app, "Skills and commands");
  const chooser = app.waitForEvent("filechooser");
  await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: "Import command from a file" }).click();
  const text = "---\ndescription: Deploy\n---\nSend `Authorization: Bearer ••••••••`\n";
  await (await chooser).setFiles({ name: "deploy-copy.md", mimeType: "text/markdown", buffer: Buffer.from(text) });
  await app.getByRole("dialog", { name: "Import command" }).getByRole("button", { name: "Continue" }).click();
  await expect(app.getByRole("main")).toContainText("a password or key was left out of an export");
  expect((await backend.call<{ exists: boolean }>("config_read", { environment: "host", path: "/home/me/.claude/commands/deploy-copy.md" })).exists).toBe(false);
});

test("a plugin's skill is listed and cannot be changed", async ({ app }) => {
  await openPage(app, "Skills and commands");
  await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /formatter:format/ }).click();
  await expect(app.getByRole("main")).toContainText("Read-only");
  await expect(app.getByRole("button", { name: "Save", exact: true })).toHaveCount(0);
  await expect(app.getByRole("button", { name: "Duplicate this skill" })).toHaveCount(0);
});

test("say which of two skills of one name is used, and warn before making another", async ({ app, backend }) => {
  const theirs = "/work/app/.claude/skills/review-pr/SKILL.md";
  try {
    await create(backend, theirs, "---\ndescription: The team's way to review\n---\n");
    await chooseProject(app, backend);
    await openPage(app, "Skills and commands");
    const list = app.getByRole("navigation", { name: "Skills and commands" });
    await expect(list.getByText('Replaced by "User"')).toBeVisible();
    await list.getByRole("button", { name: "Open review-pr, used instead of this skill" }).click();
    await expect(app.getByRole("textbox", { name: "The whole file" })).not.toHaveValue(/The team's way/);

    await list.getByRole("button", { name: "New skill" }).click();
    const dialog = app.getByRole("dialog");
    await dialog.getByRole("radio", { name: "Project" }).click();
    await dialog.getByRole("textbox", { name: "Name" }).fill("release-notes");
    await expect(dialog.getByText(/^Claude Code would not use it\./)).toBeVisible();
  } finally {
    await remove(backend, theirs);
  }
});

test("warn when a copy at another level keeps its name", async ({ app, backend }) => {
  const theirs = "/work/app/.claude/agents/release-checker.md";
  try {
    await create(backend, theirs, "---\nname: release-checker\ndescription: Checks a release\n---\nCheck it.\n");
    await chooseProject(app, backend);
    await openPage(app, "Agents");
    await app.getByRole("main").getByRole("button", { name: /release-checker/ }).click();
    await app.getByRole("button", { name: "Duplicate this agent" }).click();
    const dialog = app.getByRole("dialog");
    await dialog.getByRole("radio", { name: "User" }).click();
    await dialog.getByRole("textbox", { name: "Name of the copy" }).fill("release-checker");
    // A project's agent comes before yours, so this copy would be passed over.
    await expect(dialog.getByText(/^Claude Code would not use it\./)).toBeVisible();
  } finally {
    await remove(backend, theirs);
  }
});

test("a credential in a document is shown only when asked for, and a copy keeps it", async ({ app, backend }) => {
  const source = "/home/me/.claude/commands/publish.md";
  const copy = "/home/me/.claude/commands/publish-copy.md";
  // A header's value is a credential whatever its name says.
  const text = `---\ndescription: Publish\nheaders:\n  X-Team: plain-value-1\n---\n\nexport GITHUB_TOKEN=${SAMPLE_SECRET}0123456789abcdefghij\n`;
  try {
    await create(backend, source, text);
    await openPage(app, "Skills and commands");
    const list = app.getByRole("navigation", { name: "Skills and commands" });
    await list.getByRole("button", { name: /publish Publish$/ }).click();
    await expect(app.getByTestId("hidden-credential")).toBeVisible();
    await expect(app.locator("body")).not.toContainText(SAMPLE_SECRET);
    await expect(app.locator("body")).not.toContainText("plain-value-1");

    // Agreeing moves to the text that was asked for.
    const editor = app.getByRole("textbox", { name: "The whole file" });
    await app.getByRole("button", { name: "Show and edit, including the credential" }).focus();
    await app.keyboard.press("Enter");
    await expect(editor).toHaveValue(text);
    await expect(editor).toBeFocused();

    await app.getByRole("button", { name: "Duplicate this command" }).click();
    await app.getByRole("dialog").getByRole("button", { name: "Continue" }).click();
    await expect(app.getByRole("heading", { name: "New command" })).toBeVisible();
    await expect(app.getByTestId("hidden-credential")).toBeVisible();
    await expect(app.locator("body")).not.toContainText(SAMPLE_SECRET);
    await expect(app.locator("body")).not.toContainText("plain-value-1");
    await app.getByRole("button", { name: "Create command" }).click();
    await expect.poll(() => backend.file(copy).catch(() => "")).toBe(text);
  } finally {
    await remove(backend, source);
    await remove(backend, copy);
  }
});

test("a link from Diagnostics opens the right file, whatever characters its name has", async ({ app, backend }) => {
  // Each of these means something in an address.
  const agent = "/home/me/.claude/agents/R&D +1 100% #2 café.md";
  try {
    await create(backend, agent, "---\nname: odd-name\ndescription: A test\nskills: no-such-skill\n---\nThe odd one.\n");
    await openPage(app, "Diagnostics");
    const main = app.getByRole("main");
    const finding = 'The agent "odd-name" asks for the skill "no-such-skill", which was not found';
    await main.locator("div").filter({ has: app.getByText(finding) }).getByRole("link", { name: "Open it" }).last().click();
    await expect(app.getByRole("heading", { level: 1, name: "Agents", exact: true })).toBeVisible();
    await expect(app.getByRole("textbox", { name: "The whole file" })).toHaveValue(/The odd one\./);
  } finally {
    await remove(backend, agent);
  }
});

test("copying a skill that may run any command into a project is asked about first", async ({ app, backend }) => {
  const folder = "/home/me/.claude/skills/runs-anything";
  const copy = "/work/app/.claude/skills/shared-runner";
  const files = ["SKILL.md", "notes.md"];
  const exists = async (path: string) => (await backend.call<{ exists: boolean }>("config_read", { environment: "host", path })).exists;
  try {
    // A block with two equal lines: the warning about it runs over several.
    const block = "```!\necho one\n\n\necho one\n```";
    await create(backend, `${folder}/SKILL.md`, `---\nname: runs-anything\ndescription: Runs things\nallowed-tools: Bash\n---\n\nSee notes.md.\n\n${block}\n`);
    await create(backend, `${folder}/notes.md`, "Notes.\n");
    await chooseProject(app, backend);
    await openPage(app, "Skills and commands");
    await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /runs-anything/ }).click();
    await app.getByRole("button", { name: "Duplicate this skill" }).click();
    const dialog = app.getByRole("dialog");
    await dialog.getByRole("radio", { name: "Project" }).click();
    // The folder cannot be copied the first time: what was typed stays.
    let fail = true;
    await app.route("**/__cct/call", async (route) => {
      if (!fail || route.request().postDataJSON()?.cmd !== "docs_copy_folder") return route.fallback();
      fail = false;
      await route.fulfill({ json: { error: { code: "UNSUPPORTED", message: "A file in this folder cannot be copied." } } });
    });
    await dialog.getByRole("textbox", { name: "Name of the copy" }).fill("shared-runner");
    await dialog.getByRole("button", { name: "Continue" }).click();
    await expect(app.getByText("A file in this folder cannot be copied.")).toBeVisible();
    await expect(dialog.getByRole("textbox", { name: "Name of the copy" })).toHaveValue("shared-runner");
    await dialog.getByRole("button", { name: "Continue" }).click();

    const question = app.getByRole("alertdialog", { name: 'Copy the skill "shared-runner"?' });
    await expect(question).toContainText("without asking");
    await expect(question).toContainText("echo one");
    expect(await exists(`${copy}/SKILL.md`)).toBe(false);
    await question.getByRole("button", { name: "Copy anyway" }).click();
    await expect(app.getByRole("heading", { level: 2, name: "shared-runner" })).toBeVisible();
    expect(await exists(`${copy}/notes.md`)).toBe(true);
  } finally {
    for (const file of files) {
      await remove(backend, `${copy}/${file}`);
      await remove(backend, `${folder}/${file}`);
    }
  }
});
