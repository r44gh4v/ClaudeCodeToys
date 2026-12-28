/**
 * Finding documents beyond the fixed folders, searching them, turning a
 * skill off, and taking one to a file and back.
 */
import type { Page } from "@playwright/test";
import { readFile } from "node:fs/promises";
import { type Backend, USER_SETTINGS, expect, openPage, test, writeOutside } from "./fixtures";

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

test("a document holding a credential is shown only when asked", async ({ app, backend }) => {
  const agent = "/home/me/.claude/agents/held.md";
  const text = "---\nname: held\ndescription: Calls the api with token=plain-value-2\nmcpServers:\n  - api:\n      headers:\n        X-Team: plain-value-1\n---\nAsk the server.\n";
  try {
    await create(backend, agent, text);
    await openPage(app, "Agents");
    await app.getByRole("navigation", { name: "Agents" }).getByRole("button", { name: /held Calls/ }).click();
    const main = app.getByRole("main");
    const editor = main.getByRole("textbox", { name: "The whole file" });
    const show = main.getByRole("button", { name: "Show it anyway" });
    await expect(main.getByRole("alert").filter({ hasText: "This file holds credentials" })).toBeVisible();
    await expect(editor).toHaveCount(0);
    await expect(app.locator("body")).not.toContainText("plain-value");

    await show.focus();
    await app.keyboard.press("Enter");
    await expect(editor).toHaveValue(text);
    await expect(editor).toBeFocused();

    // A copy starts from the same text, so it asks again.
    await app.getByRole("button", { name: "Duplicate this agent" }).click();
    await app.getByRole("dialog").getByRole("button", { name: "Continue" }).click();
    await expect(main.getByRole("heading", { level: 2, name: "New agent" })).toBeVisible();
    await expect(show).toBeVisible();
    await expect(editor).toHaveCount(0);
    await show.click();
    await app.getByRole("button", { name: "Create agent" }).click();
    // Just saved from the screen, so it stays there.
    await expect(main.getByRole("heading", { level: 2, name: "held-copy" })).toBeVisible();
    await expect(editor).toBeVisible();
    await expect(show).toHaveCount(0);
  } finally {
    await remove(backend, agent);
    await remove(backend, "/home/me/.claude/agents/held-copy.md");
  }
});
