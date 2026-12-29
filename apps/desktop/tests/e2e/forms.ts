/**
 * What is not a dialog of its own, or is one in a later state: forms, editors
 * and results that replace part of a page. A test that reads the code cannot
 * find these, so they are listed here by hand. The accessibility rules, the
 * small-window, keyboard and less-motion checks all work through this list.
 */
import type { Page } from "@playwright/test";
import {
  type Backend,
  USER_SETTINGS,
  deleteHistory,
  expect,
  openAsText,
  openPage,
  openRowMenu,
  writeOutside,
} from "./fixtures";

export interface Form {
  name: string;
  part: "dialog" | "main";
  /** Brings it up, with the mouse. */
  show: (app: Page, backend: Backend) => Promise<void>;
  /** Puts back what getting there changed. */
  restore?: (backend: Backend) => Promise<void>;
}

let settingsBefore = "";

export const forms: Form[] = [
  {
    name: "the editor of the sidebar entries, on the app's Settings",
    part: "main",
    show: async (app) => {
      await openPage(app, "Settings");
      await app.getByRole("button", { name: "Choose sidebar entries" }).click();
      await expect(app.getByRole("button", { name: "Done with Sidebar", expanded: true })).toBeVisible();
    },
  },
  {
    name: "the editor of the parts of the Overview, on the app's Settings",
    part: "main",
    show: async (app) => {
      await openPage(app, "Settings");
      await app.getByRole("button", { name: "Choose Overview parts" }).click();
      await expect(app.getByRole("button", { name: "Done with Overview", expanded: true })).toBeVisible();
    },
  },
  {
    name: "the editor of the keyboard shortcuts, on the app's Settings",
    part: "main",
    show: async (app) => {
      await openPage(app, "Settings");
      await app.getByRole("button", { name: "Change keyboard shortcuts" }).click();
      await expect(app.getByRole("button", { name: "Done with Keyboard shortcuts", expanded: true })).toBeVisible();
    },
  },
  {
    name: "the credentials notice before the JSON view",
    part: "main",
    show: async (app) => {
      await openPage(app, "Claude settings");
      await openAsText(app);
      await expect(app.getByRole("button", { name: "Show the file, including credentials" })).toBeVisible();
    },
  },
  {
    name: "a skill not saved yet",
    part: "main",
    show: async (app) => {
      await openPage(app, "Skills and commands");
      await app.getByRole("button", { name: "New skill" }).click();
      const dialog = app.getByRole("dialog");
      await dialog.getByRole("textbox", { name: "Name" }).fill("audit-sample");
      await dialog.getByRole("button", { name: "Continue" }).click();
      await expect(dialog).toHaveCount(0);
      await expect(app.getByRole("main").getByRole("heading", { level: 2, name: "New skill" })).toBeVisible();
    },
  },
  {
    name: "the box for naming a set of launch choices",
    part: "main",
    show: async (app) => {
      await openPage(app, "Launch options");
      await app.getByRole("button", { name: "Save these choices" }).click();
      await expect(app.getByRole("textbox", { name: "Name for these choices" })).toBeFocused();
    },
  },
  {
    name: "a new profile",
    part: "main",
    show: async (app) => {
      await openPage(app, "Profiles");
      await app.getByRole("button", { name: "New profile" }).click();
      await expect(app.getByRole("heading", { level: 2, name: "New profile" })).toBeVisible();
    },
  },
  {
    name: "a searched plugin catalogue, with an entry",
    part: "main",
    show: async (app) => {
      await openPage(app, "Plugins");
      await app.getByRole("searchbox", { name: "Search marketplace plugins" }).fill("release notes");
      await app.getByRole("button", { name: "release-helper", exact: true }).click();
      await expect(app.getByText("Also needs")).toBeVisible();
    },
  },
  {
    name: "a plugin catalogue with nothing that matches",
    part: "main",
    show: async (app) => {
      await openPage(app, "Plugins");
      await app.getByRole("searchbox", { name: "Search marketplace plugins" }).fill("no such plugin");
      await expect(app.getByText("Nothing matches that search.")).toBeVisible();
    },
  },
  {
    name: "the result of a connection check, with what was printed",
    part: "main",
    show: async (app) => {
      await openPage(app, "MCP servers");
      await app.getByRole("button", { name: "Check connections" }).click();
      const dialog = app.getByRole("dialog");
      await dialog.getByRole("button", { name: "Check now" }).click();
      await expect(dialog).toHaveCount(0);
      await app.getByRole("button", { name: "Show what Claude Code printed" }).click();
      await expect(app.getByRole("log", { name: "What Claude Code printed" })).toBeVisible();
    },
  },
  {
    name: "one change in History",
    part: "main",
    show: async (app, backend) => {
      settingsBefore = await backend.file(USER_SETTINGS);
      await writeOutside(backend, USER_SETTINGS, settingsBefore.replace('"opus"', '"sonnet"'));
      await openPage(app, "History");
      await app.getByRole("list", { name: "Changes, newest first" }).getByRole("link").first().click();
      await expect(app.getByRole("button", { name: "Restore the version before this" })).toBeVisible();
    },
    restore: async (backend) => writeOutside(backend, USER_SETTINGS, settingsBefore),
  },
  {
    name: "a change of several files in History",
    part: "main",
    show: async (app, backend) => {
      await backend.call("docs_rename", { environment: "host", kind: "skill", source: "/home/me/.claude/skills/release-notes/SKILL.md", name: "audit-notes" });
      await openPage(app, "History");
      await app.getByRole("list", { name: "Changes, newest first" }).getByRole("link").first().click();
      await expect(app.getByRole("button", { name: "Undo all" })).toBeEnabled();
    },
    restore: async (backend) => {
      await backend.call("docs_rename", { environment: "host", kind: "skill", source: "/home/me/.claude/skills/audit-notes/SKILL.md", name: "release-notes" });
    },
  },
  {
    name: "a recorded shortcut that is taken",
    part: "dialog",
    show: async (app) => {
      await openPage(app, "Settings");
      await app.getByRole("button", { name: "Change keyboard shortcuts" }).click();
      await app.getByRole("button", { name: "Change the shortcut for Go to Claude settings" }).click();
      await expect(app.getByRole("dialog")).toBeVisible();
      await app.keyboard.press("Control+Shift+H");
    },
  },
  {
    name: "a recorded shortcut that is free",
    part: "dialog",
    show: async (app) => {
      await openPage(app, "Settings");
      await app.getByRole("button", { name: "Change keyboard shortcuts" }).click();
      await app.getByRole("button", { name: "Change the shortcut for Go to Claude settings" }).click();
      await expect(app.getByRole("dialog")).toBeVisible();
      await app.keyboard.press("Control+Shift+P");
    },
  },
  {
    name: "the status line form with the warning a risky command gets",
    part: "dialog",
    show: async (app) => {
      await openPage(app, "Status line");
      await app.getByRole("button", { name: "Set up a status line" }).first().click();
      const dialog = app.getByRole("dialog");
      await dialog.getByRole("textbox", { name: "Command" }).fill("rm -rf ./cache; echo done");
      await expect(dialog.getByRole("alert")).toBeVisible();
    },
  },
  {
    name: "deleting all history",
    part: "dialog",
    show: async (app, backend) => {
      settingsBefore = await backend.file(USER_SETTINGS);
      await writeOutside(backend, USER_SETTINGS, settingsBefore.replace('"opus"', '"sonnet"'));
      await openPage(app, "History");
      await deleteHistory(app);
      const dialog = app.getByRole("dialog");
      await dialog.getByRole("radio", { name: "All of them" }).click();
      await expect(dialog).toContainText("can no longer be undone");
    },
    restore: async (backend) => writeOutside(backend, USER_SETTINGS, settingsBefore),
  },
  {
    name: "changing a rule into one that is there already",
    part: "dialog",
    show: async (app) => {
      await openPage(app, "Permissions");
      await app.getByRole("button", { name: "Change, move or remove Read(./.env)" }).click();
      await app.getByRole("menuitem", { name: "Change" }).click();
      const dialog = app.getByRole("dialog");
      await dialog.getByRole("textbox", { name: "Rule" }).fill("Read(./secrets/**)");
      await expect(dialog.getByText("That rule is already there")).toBeVisible();
    },
  },
  {
    name: "a profile being edited, with settings on offer",
    part: "main",
    show: async (app) => {
      await openPage(app, "Profiles");
      await app.getByRole("button", { name: "New profile" }).click();
      const addSetting = app.getByRole("searchbox", { name: "Add a setting" });
      await addSetting.fill("permissions.allow");
      await app.getByRole("list", { name: "Settings that can be added" }).getByRole("button").first().click();
      await addSetting.fill("sandbox");
      await expect(app.getByRole("list", { name: "Settings that can be added" })).toBeVisible();
    },
  },
  {
    name: "the notice before a document holding a credential",
    part: "main",
    show: async (app) => {
      await openPage(app, "Skills and commands");
      const chooser = app.waitForEvent("filechooser");
      await (await openRowMenu(app, "More for commands")).getByRole("menuitem", { name: "Import from a file" }).click();
      const text = "---\ndescription: Deploy\n---\nSend `Authorization: Bearer plain-value-1`\n";
      await (await chooser).setFiles({ name: "deploy-held.md", mimeType: "text/markdown", buffer: Buffer.from(text) });
      await app.getByRole("dialog", { name: "Import command" }).getByRole("button", { name: "Continue" }).click();
      await expect(app.getByRole("main").getByRole("button", { name: "Show and edit, including the credential" })).toBeVisible();
      await expect(app.getByRole("dialog")).toHaveCount(0);
    },
  },
  {
    name: "an agent with all its fields shown",
    part: "main",
    show: async (app) => {
      await openPage(app, "Agents");
      await app.getByRole("navigation", { name: "Agents" }).getByRole("button", { name: /test-writer/ }).click();
      await app.getByRole("button", { name: /^Show \d+ more fields$/ }).click();
      await expect(app.getByRole("main").getByLabel("Permission mode")).toBeVisible();
    },
  },
  {
    name: "the JSON view of the settings",
    part: "main",
    show: async (app) => {
      await openPage(app, "Claude settings");
      await openAsText(app);
      await app.getByRole("button", { name: "Show the file, including credentials" }).click();
      await expect(app.getByRole("textbox", { name: /^Contents of / })).toBeVisible();
    },
  },
];
