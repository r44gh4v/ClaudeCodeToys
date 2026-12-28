/**
 * The page audit (accessibility.spec.ts) sees each page as it first appears.
 * This one opens what appears later (dialogs, menus, and forms that replace
 * part of a page) and checks each with the same rules, in every theme and
 * mode. Only the opened part is checked: the page behind it is covered by
 * the other test.
 */
import type { Page } from "@playwright/test";
import { expect, openPage, test } from "./fixtures";

type Part = "dialog" | "alertdialog" | "menu" | "listbox" | "main";

interface AxeNode {
  target: unknown[];
  failureSummary?: string;
  any: { message?: string }[];
}
interface AxeLike {
  run(context: Element, options: unknown): Promise<{ violations: { id: string; nodes: AxeNode[] }[] }>;
}

/** Runs the rules on the part that is open now, once per theme and mode. */
async function audit(page: Page, label: string, part: Part): Promise<string[]> {
  // Resting colours are what is checked: the pointer is moved off whatever was just pressed.
  await page.mouse.move(0, 0);
  const found = await page.evaluate(async (part) => {
    const host = window as unknown as { axe?: AxeLike };
    if (!host.axe) {
      await new Promise<void>((resolve, reject) => {
        const script = document.createElement("script");
        script.src = "/node_modules/axe-core/axe.min.js";
        script.onload = () => resolve();
        script.onerror = () => reject(new Error("axe did not load"));
        document.head.appendChild(script);
      });
    }
    const axe = host.axe;
    const selector = part === "main" ? "main" : `[role="${part}"]`;
    const targets = document.querySelectorAll(selector);
    // The one on top, when a review opens over a form.
    const target = targets[targets.length - 1];
    if (!axe || !target) return [`nothing matching ${selector} is open`];

    const root = document.documentElement;
    const before = { theme: root.dataset.theme, mode: root.dataset.mode };
    const problems: string[] = [];
    // A colour caught half-way through a transition is not one a reader sees for long.
    const still = document.createElement("style");
    still.textContent = "*, *::before, *::after { transition: none !important; animation: none !important; }";
    document.head.appendChild(still);
    for (const theme of ["workshop", "toybox", "terminal", "contrast"]) {
      for (const mode of ["light", "dark"]) {
        root.dataset.theme = theme;
        root.dataset.mode = mode;
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
        const result = await axe.run(target, { runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] } });
        for (const violation of result.violations) {
          const node = violation.nodes[0];
          const why = (node?.any[0]?.message ?? node?.failureSummary ?? "").slice(0, 160);
          problems.push(`${theme}/${mode}: ${violation.id} at ${String(node?.target[0] ?? "").slice(-90)} (${why})`);
        }
      }
    }
    root.dataset.theme = before.theme;
    root.dataset.mode = before.mode;
    still.remove();
    return problems;
  }, part);
  return found.map((problem) => `${label}: ${problem}`);
}

test("dialogs, menus and forms that open later pass the accessibility rules in every theme", async ({ app, backend }) => {
  test.setTimeout(6 * 60_000);
  const problems: string[] = [];
  const check = async (label: string, part: Part) => {
    problems.push(...(await audit(app, label, part)));
  };
  const dialog = app.getByRole("dialog");
  const escape = async () => {
    await app.keyboard.press("Escape");
    await expect(app.locator('[role="dialog"], [role="alertdialog"], [role="menu"]')).toHaveCount(0);
  };

  // The first-run welcome.
  await openPage(app, "Appearance");
  await app.getByRole("button", { name: "Show it again" }).click();
  await expect(dialog).toBeVisible();
  await check("welcome", "dialog");
  await escape();

  // Themes: new, rename, delete, and the editor (with its further settings open).
  await app.getByRole("button", { name: "New theme" }).click();
  await expect(dialog).toBeVisible();
  await check("new theme", "dialog");
  await escape();
  await app.getByRole("button", { name: "Rename Harbour" }).click();
  await expect(dialog).toBeVisible();
  await check("rename a theme", "dialog");
  await escape();
  await app.getByRole("button", { name: "Delete Harbour" }).click();
  await expect(app.getByRole("alertdialog")).toBeVisible();
  await check("delete a theme", "alertdialog");
  await app.getByRole("alertdialog").getByRole("button", { name: "Keep it" }).click();
  await expect(app.getByRole("alertdialog")).toHaveCount(0);
  await app.getByRole("button", { name: "Edit", exact: true }).click();
  await expect(app.getByRole("heading", { level: 1, name: "Harbour" })).toBeVisible();
  await app.getByRole("button", { name: "Shape, shadows, type and motion" }).click();
  await check("theme editor", "main");
  await app.getByRole("button", { name: "Back to Appearance" }).click();
  await expect(app.getByRole("heading", { level: 1, name: "Appearance" })).toBeVisible();

  // Search.
  await app.keyboard.press("Control+k");
  await expect(dialog).toBeVisible();
  await check("search", "dialog");
  await escape();

  // Preferences: recording a shortcut, refused and accepted, and the look at a file before it is imported.
  await openPage(app, "Preferences");
  await app.getByRole("button", { name: "Change the shortcut for Go to Settings" }).click();
  await expect(dialog).toBeVisible();
  await app.keyboard.press("Control+Shift+H");
  await check("record a shortcut that is taken", "dialog");
  await app.keyboard.press("Control+Shift+P");
  await check("record a free shortcut", "dialog");
  await escape();
  await app.locator('input[type="file"]').setInputFiles({
    name: "preferences.json",
    mimeType: "application/json",
    buffer: Buffer.from(
      JSON.stringify({ kind: "claudecodetoys.preferences", formatVersion: 2, preferences: { shortcuts: { search: "Mod+J" }, sidebar: { hidden: ["usage"] }, dashboard: null }, colour: "teal" }),
    ),
  });
  await expect(dialog).toBeVisible();
  await check("import preferences", "dialog");
  await escape();

  // The two menus in the top bar.
  for (const name of ["Environment", "Project"]) {
    await app.getByRole("button", { name: new RegExp(`^${name}:`) }).click();
    await expect(app.getByRole("menu")).toBeVisible();
    await check(`${name.toLowerCase()} menu`, "menu");
    await escape();
  }

  // The menu on a setting.
  await openPage(app, "Settings");
  await app.getByRole("searchbox", { name: "Filter settings" }).fill("model");
  await app.getByRole("button", { name: "More actions for Default model", exact: true }).click();
  await expect(app.getByRole("menu")).toBeVisible();
  await check("setting menu", "menu");
  await escape();

  // The question the JSON view asks before it shows a file holding credentials.
  await app.getByRole("radio", { name: "JSON", exact: true }).click();
  await expect(app.getByRole("button", { name: "Show the file, including credentials" })).toBeVisible();
  await check("credentials notice before the JSON view", "main");
  await app.getByRole("radio", { name: "Form", exact: true }).click();

  // The review of a change that weakens protection, with its tick box.
  await openPage(app, "Permissions");
  await app.getByRole("radio", { name: "Allow", exact: true }).click();
  await app.getByRole("textbox", { name: "Rule" }).fill("Bash");
  await app.getByRole("button", { name: "Add rule" }).click();
  await expect(dialog).toBeVisible();
  await check("review of a risky change", "dialog");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toHaveCount(0);
  // The rule is still in its box, and leaving with it would ask first.
  await app.getByRole("textbox", { name: "Rule" }).fill("");

  // Changing a rule, with what it would say and the notice about a rule that is there already.
  await app.getByRole("button", { name: "Change the rule Read(./.env)" }).click();
  await dialog.getByRole("textbox", { name: "Rule" }).fill("Read(./secrets/**)");
  await expect(dialog.getByText("That rule is already there")).toBeVisible();
  await check("change a rule", "dialog");
  await dialog.getByRole("button", { name: "Cancel" }).click();
  await expect(dialog).toHaveCount(0);

  // Skills: new, duplicate, rename, delete, and the form of a skill not saved yet.
  await openPage(app, "Skills and commands");
  await app.getByRole("button", { name: "New skill" }).click();
  await expect(dialog).toBeVisible();
  await check("new skill", "dialog");
  await escape();
  await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /review-pr/ }).click();
  for (const action of ["Duplicate", "Rename"]) {
    await app.getByRole("button", { name: `${action} this skill` }).click();
    await expect(dialog).toBeVisible();
    await check(`${action.toLowerCase()} a skill`, "dialog");
    await escape();
  }
  await app.getByRole("button", { name: "Delete this skill" }).click();
  await expect(app.getByRole("alertdialog")).toBeVisible();
  await check("delete a skill", "alertdialog");
  await app.getByRole("alertdialog").getByRole("button", { name: "Keep it" }).click();
  await expect(app.getByRole("alertdialog")).toHaveCount(0);

  // Templates: keep a skill as one, and the question before deleting one.
  await app.getByRole("button", { name: "Save this skill as a template" }).click();
  await expect(dialog).toBeVisible();
  await check("save a skill as a template", "dialog");
  await escape();
  await app.getByRole("button", { name: "New skill" }).click();
  await dialog.getByRole("button", { name: "Delete the template fix-issue" }).click();
  await expect(app.getByRole("alertdialog")).toBeVisible();
  await check("delete a template", "alertdialog");
  await app.getByRole("alertdialog").getByRole("button", { name: "Keep it" }).click();
  await expect(app.getByRole("alertdialog")).toHaveCount(0);
  await escape();

  await app.getByRole("button", { name: "New skill" }).click();
  await dialog.getByRole("textbox", { name: "Name" }).fill("audit-sample");
  await dialog.getByRole("button", { name: "Continue" }).click();
  // Scoped to the page: the dialog of the same name is still there while it closes.
  await expect(app.getByRole("main").getByRole("heading", { level: 2, name: "New skill" })).toBeVisible();
  await check("unsaved skill", "main");

  // The question asked before leaving unsaved text, then hooks: add and change.
  await app.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Hooks", exact: true }).click();
  await expect(app.getByRole("alertdialog")).toBeVisible();
  await check("discard unsaved changes", "alertdialog");
  await app.getByRole("alertdialog").getByRole("button", { name: "Discard changes" }).click();
  await expect(app.getByRole("heading", { level: 1, name: "Hooks" })).toBeVisible();
  await app.getByRole("button", { name: "Add hook" }).first().click();
  await expect(dialog).toBeVisible();
  await check("add a hook", "dialog");
  await escape();
  await app.getByRole("button", { name: "Change this PostToolUse hook" }).click();
  await expect(dialog).toBeVisible();
  await check("change a hook", "dialog");
  await escape();

  // MCP servers: add.
  await openPage(app, "MCP servers");
  await app.getByRole("button", { name: "Add server" }).first().click();
  await expect(dialog).toBeVisible();
  await check("add a server", "dialog");
  await escape();

  // MCP servers: the question before a connection check, then the result with its output open.
  await app.getByRole("button", { name: "Check connections" }).click();
  await expect(dialog).toBeVisible();
  await check("check connections", "dialog");
  await dialog.getByRole("button", { name: "Check now" }).click();
  await expect(dialog).toHaveCount(0);
  await app.getByRole("button", { name: "Show what Claude Code printed" }).click();
  await expect(app.getByRole("log", { name: "What Claude Code printed" })).toBeVisible();
  await check("connection check result", "main");

  // Status line: the form, with the warning a risky command gets.
  await openPage(app, "Status line");
  await app.getByRole("button", { name: "Set up a status line" }).first().click();
  await expect(dialog).toBeVisible();
  await dialog.getByRole("textbox", { name: "Command" }).fill("rm -rf ./cache; echo done");
  await expect(dialog.getByRole("alert")).toBeVisible();
  await check("status line form", "dialog");
  // The form is filled in, so closing it asks first.
  await app.keyboard.press("Escape");
  await app.getByRole("alertdialog").getByRole("button", { name: "Discard changes" }).click();
  await expect(dialog).toHaveCount(0);

  // Plugins and projects: the questions asked before installing or removing something.
  await openPage(app, "Plugins");
  await app.getByRole("textbox", { name: "Plugin to install" }).fill("release-helper@claude-plugins-official");
  await app.getByRole("textbox", { name: "Plugin to install" }).press("Enter");
  await expect(app.getByRole("alertdialog")).toBeVisible();
  await check("install a plugin", "alertdialog");
  await escape();
  await app.getByRole("button", { name: /^Uninstall / }).first().click();
  await expect(dialog).toBeVisible();
  await check("uninstall a plugin", "dialog");
  await escape();

  await openPage(app, "Projects");
  await app.getByRole("button", { name: /^Remove .+ from the list$/ }).first().click();
  await expect(app.getByRole("alertdialog")).toBeVisible();
  await check("forget a project", "alertdialog");
  await escape();
  await app.getByRole("button", { name: /^Rename / }).first().click();
  await expect(dialog).toBeVisible();
  await check("rename a project", "dialog");
  await escape();

  // Profiles: the form of a new profile.
  await openPage(app, "Profiles");
  await app.getByRole("button", { name: "New profile" }).click();
  await expect(app.getByRole("heading", { level: 2, name: "New profile" })).toBeVisible();
  await check("new profile", "main");
  // A form with a setting in it, what a search offers, and the question before a delete.
  const addSetting = app.getByRole("searchbox", { name: "Add a setting" });
  await addSetting.fill("permissions.allow");
  await app.getByRole("list", { name: "Settings that can be added" }).getByRole("button").first().click();
  await addSetting.fill("sandbox");
  await check("a profile being edited", "main");
  await app.getByRole("textbox", { name: "Name", exact: true }).fill("To delete");
  await app.getByRole("button", { name: "Save profile" }).click();
  await app.getByRole("button", { name: "Delete the profile To delete" }).click();
  await check("delete a profile", "alertdialog");
  await app.getByRole("alertdialog").getByRole("button", { name: "Delete", exact: true }).click();
  await expect(app.getByRole("alertdialog")).toBeHidden();

  // History: a change of several files with its steps, how long history is
  // kept, and the dialog that deletes it, with something to delete.
  await backend.call("docs_rename", { environment: "host", kind: "skill", source: "/home/me/.claude/skills/release-notes/SKILL.md", name: "audit-notes" });
  await openPage(app, "History");
  await app.getByRole("list", { name: "Changes, newest first" }).getByRole("link").first().click();
  const undoAll = app.getByRole("button", { name: "Undo all" });
  await expect(undoAll).toBeEnabled();
  await check("a change of several files", "main");
  await undoAll.click();
  await expect(undoAll).toBeDisabled();
  await app.getByLabel("Keep changes").click();
  await expect(app.getByRole("listbox")).toBeVisible();
  await check("how long history is kept", "listbox");
  await app.keyboard.press("Escape");
  await expect(app.getByRole("listbox")).toHaveCount(0);
  await app.getByRole("button", { name: "Delete history…" }).click();
  await dialog.getByRole("radio", { name: "All of them" }).click();
  await expect(dialog).toContainText("can no longer be undone");
  await check("delete history", "dialog");
  await escape();

  expect(problems, problems.join("\n")).toEqual([]);
});

test("the notice before a document holding a credential passes the accessibility rules in every theme", async ({ app }) => {
  await openPage(app, "Skills and commands");
  const chooser = app.waitForEvent("filechooser");
  await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: "Import command from a file" }).click();
  const text = "---\ndescription: Deploy\n---\nSend `Authorization: Bearer plain-value-1`\n";
  await (await chooser).setFiles({ name: "deploy-held.md", mimeType: "text/markdown", buffer: Buffer.from(text) });
  await app.getByRole("dialog", { name: "Import command" }).getByRole("button", { name: "Continue" }).click();
  await expect(app.getByRole("main").getByRole("button", { name: "Show and edit, including the credential" })).toBeVisible();
  await expect(app.getByRole("dialog")).toHaveCount(0);
  expect(await audit(app, "credentials notice before a document", "main")).toEqual([]);
});
