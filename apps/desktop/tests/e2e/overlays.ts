/**
 * Every dialog, menu and list the app can open, and how a user gets there.
 * The accessibility rules (accessibility-dialogs.spec.ts) and the keyboard
 * checks (keyboard-dialogs.spec.ts) both work through this list, and a test
 * that reads the code fails when something that opens is missing from it.
 */
import type { Locator, Page } from "@playwright/test";
import {
  type Backend,
  USER_SETTINGS,
  createFile,
  expect,
  filterSettings,
  modelControl,
  openCategory,
  openPage,
  openRowMenu,
  removeFile,
  writeOutside,
} from "./fixtures";

export interface Overlay {
  name: string;
  /** Where it is written: the file under src, the component, and which one of that kind in the file. */
  source: string;
  part: "dialog" | "alertdialog" | "menu" | "listbox";
  /** The title of a dialog, so that a check cannot pass on another one. */
  title?: string | RegExp;
  /** Goes to where it is opened from, and returns the control that opens it. */
  opener: (app: Page, backend: Backend) => Promise<Locator>;
  /** The file the opener asks for, when it opens the system's file chooser first. */
  file?: (backend: Backend) => Promise<{ name: string; mimeType: string; buffer: Buffer }>;
  /** Brings what is open to the state that is checked. */
  then?: (app: Page) => Promise<void>;
  /** The opener is a "..." button, and what opens comes from this entry of its menu. */
  entry?: string;
  /** Where focus goes when it closes, when the opener is gone by then. */
  returnsTo?: (app: Page) => Locator;
  /** It exists only in a narrow window, so a check at the usual size is made in one of `NARROW` size. */
  narrow?: boolean;
  /** Escape leaves it open, as for a command that is still running. `restore` ends what holds it. */
  stays?: boolean;
  /** Puts back what getting there changed. */
  restore?: (app: Page, backend: Backend) => Promise<void>;
}

/** A window too narrow for the sidebar. */
export const NARROW = { width: 960, height: 820 };

/** The settings file as it was before an entry gave it a status line. */
let statusLineBefore = "";

const button = (app: Page, name: string | RegExp) => app.getByRole("button", { name, exact: typeof name === "string" });
const inDialog = (app: Page, name: string | RegExp) => app.getByRole("dialog").getByRole("button", { name, exact: typeof name === "string" });
const json = (name: string, text: string) => ({ name, mimeType: "application/json", buffer: Buffer.from(text) });

/** Opens a page and presses the control that opens a dialog, to get at what opens from inside it. */
async function within(app: Page, page: string, first: string | RegExp): Promise<Locator> {
  await openPage(app, page);
  await button(app, first).first().click();
  const dialog = app.getByRole("dialog");
  await expect(dialog).toBeVisible();
  return dialog;
}

/** The "..." menu of the first project, opened. */
async function projectMenu(app: Page): Promise<Locator> {
  await openPage(app, "Projects");
  await button(app, /^More for /).first().click();
  const menu = app.getByRole("menu");
  await expect(menu).toBeVisible();
  return menu;
}

/** The button of the "..." menu of the skill or other document that is open. */
const moreForSkill = (app: Page) => button(app, "More for this skill");

/** Opens a "..." menu and returns one of its entries, which opens something further. */
async function menuEntry(app: Page, label: string, entry: string): Promise<Locator> {
  await button(app, label).click();
  return app.getByRole("menuitem", { name: entry });
}

/** A skill open in the editor, and an entry of its "..." menu. */
async function skill(app: Page, entry: string): Promise<Locator> {
  await openPage(app, "Skills and commands");
  await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /review-pr/ }).click();
  return menuEntry(app, "More for this skill", entry);
}

async function mcp(app: Page, control: string | RegExp): Promise<Locator> {
  await openPage(app, "MCP servers");
  return button(app, control).first();
}

/** A control in the details of one server, which are opened first. */
async function server(app: Page, control: string | RegExp, name = "notion"): Promise<Locator> {
  await openPage(app, "MCP servers");
  await button(app, name).click();
  return button(app, control).first();
}

/** The "..." button of a row or of a page head; the entry of its menu is the overlay's `entry`. */
async function menuOf(app: Page, page: string, menu: string | RegExp): Promise<Locator> {
  await openPage(app, page);
  return button(app, menu).first();
}

/** Chooses an entry of a "..." menu, for what opens from inside a dialog that comes out of one. */
async function fromMenu(app: Page, menu: string, entry: string): Promise<void> {
  await (await openRowMenu(app, menu)).getByRole("menuitem", { name: entry, exact: true }).click();
}

/** A change to your settings, so that History has something, and the way to take it back. */
function changedSettings() {
  let before: string | null = null;
  return {
    async make(backend: Backend) {
      before = await backend.file(USER_SETTINGS);
      await writeOutside(backend, USER_SETTINGS, before.replace('"opus"', '"sonnet"'));
    },
    async restore(_app: Page, backend: Backend) {
      if (before !== null) await writeOutside(backend, USER_SETTINGS, before);
      before = null;
    },
  };
}

async function runningCommand(app: Page): Promise<Locator> {
  await openPage(app, "Plugins");
  await app.getByRole("textbox", { name: "Marketplace to add" }).fill("example/never-answers");
  return button(app, "Add marketplace");
}

/** Ends a command that would otherwise run for as long as the sample backend does. */
async function stopCommand(app: Page): Promise<void> {
  const cancel = button(app, "Cancel command");
  if (await cancel.isVisible()) {
    await cancel.click();
    await expect(cancel).toBeHidden();
  }
}

/** The hooks of the sample settings as an export would hold them, with a command that is not there yet. */
async function hookFile(backend: Backend) {
  const exported = await backend.call<{ text: string }>("hooks_export", { environment: "host", projectRoot: null, scope: "user" });
  return json("hooks.json", exported.text.replace("prettier --write", "echo imported"));
}

/** A skill with a second file, so that a copy of it is written at once, and one that may run any command. */
const RUNNER = "/home/me/.claude/skills/runs-anything";
const RUNNER_FILES = {
  "SKILL.md": "---\nname: runs-anything\ndescription: Runs things\nallowed-tools: Bash\n---\n\nSee notes.md.\n",
  "notes.md": "Notes.\n",
};

const forDeleting = changedSettings();
const forCopying = changedSettings();
const forMenu = changedSettings();
let comparedProfile: string | null = null;
const AGENT_FILE = "/home/me/.claude/agents/test-writer.md";
let setAsideAgent = "";

export const overlays: Overlay[] = [
  {
    name: "the welcome",
    source: "layouts/Welcome.svelte Dialog 1",
    part: "dialog",
    title: "Welcome to ClaudeCodeToys",
    opener: async (app) => (await openPage(app, "Settings"), button(app, "Show it again")),
  },
  {
    name: "search",
    source: "layouts/CommandPalette.svelte CommandDialog 1",
    part: "dialog",
    title: "Search",
    opener: async (app) => app.getByRole("banner").getByRole("button", { name: /^Search/ }),
    // What it offers arrives after it opens, in no fixed order: the settings and the profiles.
    then: async (app) => {
      for (const offered of ["advisorModel", "Plan first"]) await expect(app.getByRole("dialog").getByText(offered, { exact: true })).toBeAttached();
    },
  },
  {
    name: "the environment menu",
    source: "layouts/TopBar.svelte DropdownMenu 1",
    part: "menu",
    opener: async (app) => button(app, /^Environment:/),
  },
  {
    name: "the project menu",
    source: "layouts/TopBar.svelte DropdownMenu 2",
    part: "menu",
    opener: async (app) => button(app, /^Project:/),
  },
  {
    name: "the levels of the level sentence",
    source: "components/LevelSentence.svelte DropdownMenu 1",
    part: "menu",
    opener: async (app) => (await openPage(app, "Permissions"), button(app, /^Settings for:/)),
  },
  {
    name: "the computers of the level sentence",
    source: "components/LevelSentence.svelte DropdownMenu 2",
    part: "menu",
    opener: async (app) => (await openPage(app, "Permissions"), button(app, /^On computer:/)),
  },
  {
    // Only a narrow window has it: the sidebar takes its place in a wider one.
    name: "the pages as a drawer",
    source: "layouts/AppShell.svelte Dialog 1",
    part: "dialog",
    title: "Menu",
    narrow: true,
    opener: async (app) => {
      if (app.viewportSize()!.width >= NARROW.width) await app.setViewportSize(NARROW);
      return button(app, "Menu");
    },
  },
  {
    name: "the question before leaving unsaved text",
    source: "layouts/DraftDialog.svelte AlertDialog 1",
    part: "alertdialog",
    title: "Discard unsaved changes?",
    opener: async (app) => {
      await openPage(app, "Permissions");
      await app.getByRole("textbox", { name: "Rule" }).fill("Bash(ls)");
      // A link that a window of any width has: the app's name leads to the Overview.
      return app.getByRole("banner").getByRole("link", { name: "ClaudeCodeToys" });
    },
  },
  {
    name: "the review of a risky change",
    source: "layouts/ReviewDialog.svelte Dialog 1",
    part: "dialog",
    title: "Allow this without asking?",
    opener: async (app) => {
      await openPage(app, "Permissions");
      await app.getByRole("radio", { name: "Allow", exact: true }).click();
      await app.getByRole("textbox", { name: "Rule" }).fill("Bash");
      return button(app, "Add rule");
    },
  },
  {
    name: "starting a new database",
    source: "layouts/DatabaseNotice.svelte Dialog 1",
    part: "dialog",
    title: "Start with an empty database?",
    opener: async (app) => {
      await app.route("**/__cct/call", (route) =>
        (route.request().postDataJSON() as { cmd: string }).cmd === "database_status"
          ? route.fulfill({ json: { ok: { problem: "damaged", path: "/data/cct.db", detail: "The file is not a database." } } })
          : route.fallback(),
      );
      await app.reload();
      return button(app, "Start fresh");
    },
  },
  {
    name: "a command that is running",
    source: "layouts/RunDialog.svelte Dialog 1",
    part: "dialog",
    title: "Adding the marketplace example/never-answers",
    opener: runningCommand,
    then: async (app) => expect(app.getByRole("log", { name: "Command output" })).toContainText("Fetching the marketplace"),
    stays: true,
    restore: stopCommand,
  },
  {
    name: "a command that failed",
    source: "layouts/RunDialog.svelte Dialog 1",
    part: "dialog",
    title: "Adding the marketplace example/never-answers",
    opener: runningCommand,
    then: async (app) => {
      await stopCommand(app);
      await expect(app.getByRole("dialog").getByRole("alert")).toBeVisible();
    },
  },
  {
    name: "a command that worked",
    source: "layouts/RunDialog.svelte Dialog 1",
    part: "dialog",
    // The title says that it is running, then that it is done.
    title: /^(Updating Claude Code in |Claude Code in .+ is up to date$)/,
    opener: async (app) => {
      await openPage(app, "Environments");
      await button(app, "Update Claude Code…").first().click();
      return app.getByRole("alertdialog").getByRole("button", { name: "Update", exact: true });
    },
    then: async (app) => expect(app.getByRole("log", { name: "Command output" })).toContainText("up to date"),
    returnsTo: (app) => button(app, "Update Claude Code…").first(),
  },
  {
    name: "what changed in Claude Code",
    source: "features/dashboard/ChangesDialog.svelte Dialog 1",
    part: "dialog",
    title: "What changed",
    opener: async (app) => {
      const change = { id: "setting:model", kind: "setting", name: "model", change: "added", detail: null };
      const notice = { id: "n1", environment: "host", createdAt: "2026-01-01T00:00:00Z", acknowledged: false, diff: { fromVersion: "1.0.0", toVersion: "1.1.0", changes: [change] } };
      await app.route("**/__cct/call", (route) =>
        (route.request().postDataJSON() as { cmd: string }).cmd === "registry_changes" ? route.fulfill({ json: { ok: [notice] } }) : route.fallback(),
      );
      await app.reload();
      return button(app, "See what changed");
    },
  },
  {
    name: "the menu of the Claude settings page",
    source: "features/settings/SettingsPage.svelte RowMenu 2",
    part: "menu",
    opener: async (app) => (await openPage(app, "Claude settings"), button(app, "More for this file")),
  },
  {
    name: "the menu of a category of settings",
    source: "features/settings/SettingsPage.svelte RowMenu 1",
    part: "menu",
    opener: async (app) => {
      await openPage(app, "Claude settings");
      await openCategory(app, "Permissions");
      return button(app, "More for Permissions");
    },
  },
  {
    name: "the list of values of a setting",
    source: "components/value/InlineValue.svelte Select 1",
    part: "listbox",
    opener: async (app) => {
      await openPage(app, "Claude settings");
      await filterSettings(app, "effortLevel");
      return app.getByRole("main").locator('[data-slot="select-trigger"]').first();
    },
  },
  {
    name: "the list of usual values of a setting",
    source: "components/value/SuggestSelect.svelte Select 1",
    part: "listbox",
    opener: async (app) => {
      await openPage(app, "Claude settings");
      return modelControl(app);
    },
  },
  {
    // With something listed the menu stands on the group; with nothing, in the page's head.
    name: "the menu of the agents page with nothing listed",
    source: "features/documents/DocumentsView.svelte RowMenu 1",
    part: "menu",
    opener: async (app, backend) => {
      setAsideAgent = await backend.file(AGENT_FILE);
      await removeFile(backend, AGENT_FILE);
      await openPage(app, "Agents");
      return button(app, "More for agents");
    },
    restore: async (_app, backend) => createFile(backend, AGENT_FILE, setAsideAgent),
  },
  {
    name: "the menu of a group of documents",
    source: "features/documents/DocumentsView.svelte RowMenu 2",
    part: "menu",
    opener: async (app) => (await openPage(app, "Skills and commands"), button(app, "More for commands")),
  },
  {
    name: "the menu of a document",
    source: "features/documents/DocumentEditor.svelte RowMenu 1",
    part: "menu",
    opener: async (app) => {
      await openPage(app, "Skills and commands");
      await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /review-pr/ }).click();
      return moreForSkill(app);
    },
  },
  {
    name: "the menu of the profiles page",
    source: "features/profiles/ProfilesPage.svelte RowMenu 1",
    part: "menu",
    opener: async (app) => (await openPage(app, "Profiles"), button(app, "More for profiles")),
  },
  {
    name: "the menu of a profile",
    source: "features/profiles/ProfilesPage.svelte RowMenu 2",
    part: "menu",
    opener: async (app, backend) => {
      await backend.call("profiles_save", { id: null, name: "With a menu", description: "", settings: { model: "sonnet" } });
      await openPage(app, "Profiles");
      await app.getByRole("navigation", { name: "Profiles" }).getByRole("link", { name: /^With a menu/ }).click();
      return button(app, "More for With a menu");
    },
    restore: async (_app, backend) => {
      const profiles = await backend.call<{ id: string; name: string }[]>("profiles_list");
      for (const profile of profiles) if (profile.name === "With a menu") await backend.call("profiles_delete", { id: profile.id });
    },
  },
  {
    name: "the menu of a setting in a profile",
    source: "features/profiles/ProfileSettingRow.svelte RowMenu 1",
    part: "menu",
    opener: async (app) => {
      await openPage(app, "Profiles");
      await button(app, "New profile").click();
      await app.getByRole("searchbox", { name: "Add a setting" }).fill("cleanupPeriodDays");
      await app
        .getByRole("list", { name: "Settings that can be added" })
        .getByRole("button")
        .filter({ has: app.getByText("cleanupPeriodDays", { exact: true }) })
        .click();
      return app.getByRole("main").locator('[data-setting="cleanupPeriodDays"]').getByRole("button", { name: /^More for / });
    },
  },
  {
    name: "the commands to choose options for",
    source: "features/cli/CliPage.svelte Popover 1",
    part: "dialog",
    title: "Commands",
    opener: async (app) => (await openPage(app, "Launch options"), button(app, /^Command claude/)),
  },
  {
    name: "the menu of a saved command",
    source: "features/cli/SavedSetups.svelte RowMenu 1",
    part: "menu",
    opener: async (app) => {
      await openPage(app, "Launch options");
      await app.getByRole("button", { name: "Save these choices" }).click();
      await app.getByRole("textbox", { name: "Name for these choices" }).fill("Kept");
      await app.getByRole("button", { name: "Save", exact: true }).click();
      return button(app, "More for Kept");
    },
    restore: async (_app, backend) => {
      await backend.call("prefs_set", { key: "launch.setups", value: [] });
    },
  },
  {
    name: "a new skill",
    source: "features/documents/DocumentsView.svelte Dialog 1",
    part: "dialog",
    title: "New skill",
    opener: async (app) => (await openPage(app, "Skills and commands"), button(app, "New skill")),
  },
  {
    name: "duplicating a skill",
    source: "features/documents/DocumentsView.svelte Dialog 2",
    part: "dialog",
    title: /^Duplicate the skill/,
    opener: (app) => skill(app, "Duplicate"),
    returnsTo: moreForSkill,
  },
  {
    name: "renaming a skill",
    source: "features/documents/DocumentsView.svelte Dialog 2",
    part: "dialog",
    title: /^Rename the skill/,
    opener: (app) => skill(app, "Rename"),
    returnsTo: moreForSkill,
  },
  {
    name: "deleting a skill",
    source: "features/documents/DocumentEditor.svelte AlertDialog 1",
    part: "alertdialog",
    title: /^Delete the skill/,
    opener: (app) => skill(app, "Delete"),
    returnsTo: moreForSkill,
  },
  {
    name: "the list of values of an agent's field",
    source: "features/documents/DocumentEditor.svelte Select 1",
    part: "listbox",
    opener: async (app) => {
      await openPage(app, "Agents");
      await app.getByRole("navigation", { name: "Agents" }).getByRole("button", { name: /test-writer/ }).click();
      await button(app, /^Show \d+ more fields$/).click();
      return app.getByRole("main").getByLabel("Permission mode");
    },
  },
  {
    name: "the list of when a skill is used",
    source: "features/documents/SkillVisibility.svelte Select 1",
    part: "listbox",
    opener: async (app) => {
      await openPage(app, "Skills and commands");
      await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /review-pr/ }).click();
      return app.getByRole("main").getByLabel("Who can use this skill");
    },
  },
  {
    name: "the question before copying a skill that may run any command",
    source: "features/documents/DocumentsView.svelte AlertDialog 1",
    part: "alertdialog",
    title: 'Copy the skill "shared-runner"?',
    opener: async (app, backend) => {
      for (const [file, text] of Object.entries(RUNNER_FILES)) await createFile(backend, `${RUNNER}/${file}`, text);
      // With a project chosen, so that the copy has somewhere to widen what Claude may do.
      const projects = await backend.call<{ id: string; path: string }[]>("projects_list", { environment: "host" });
      const project = projects.find((item) => item.path === "/work/app")!;
      await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project.id }, advanced: false } });
      await app.reload();
      await expect(button(app, /^Project:/)).not.toContainText("No project");
      await openPage(app, "Skills and commands");
      await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: /runs-anything/ }).click();
      await (await menuEntry(app, "More for this skill", "Duplicate")).click();
      const dialog = app.getByRole("dialog");
      await dialog.getByRole("radio", { name: /^Everyone on / }).click();
      await dialog.getByRole("textbox", { name: "Name of the copy" }).fill("shared-runner");
      return inDialog(app, "Continue");
    },
    returnsTo: moreForSkill,
    restore: async (_app, backend) => {
      for (const file of Object.keys(RUNNER_FILES)) await removeFile(backend, `${RUNNER}/${file}`);
    },
  },
  {
    name: "saving a skill as a template",
    source: "features/documents/SaveTemplateDialog.svelte Dialog 1",
    part: "dialog",
    title: "Save as a template",
    opener: (app) => skill(app, "Save as a template"),
    returnsTo: moreForSkill,
  },
  {
    name: "deleting a template",
    source: "features/documents/TemplatePicker.svelte AlertDialog 1",
    part: "alertdialog",
    title: /^Delete the template/,
    opener: async (app) => (await within(app, "Skills and commands", "New skill"), inDialog(app, "Delete the template fix-issue")),
  },
  {
    name: "the list of typefaces",
    source: "features/preferences/AppearanceSection.svelte Select 1",
    part: "listbox",
    opener: async (app) => (await openPage(app, "Settings"), app.getByRole("main").getByRole("combobox", { name: "Typeface" })),
  },
  {
    name: "the licences",
    source: "features/preferences/AboutSection.svelte Dialog 1",
    part: "dialog",
    title: "Licences",
    opener: async (app) => (await openPage(app, "Settings"), button(app, "Show licences")),
  },
  {
    name: "restoring the app's defaults",
    source: "features/preferences/DataSection.svelte AlertDialog 1",
    part: "alertdialog",
    title: "Restore defaults?",
    opener: async (app) => (await openPage(app, "Settings"), button(app, "Restore defaults")),
  },
  {
    name: "removing the app's data",
    source: "features/preferences/DataSection.svelte AlertDialog 2",
    part: "alertdialog",
    title: /^Remove all of/,
    opener: async (app) => (await openPage(app, "Settings"), button(app, "Remove app data")),
  },
  {
    name: "updating Claude Code",
    source: "features/environments/AccountAndUpdates.svelte AlertDialog 1",
    part: "alertdialog",
    title: /^Update Claude Code in/,
    opener: async (app) => (await openPage(app, "Environments"), button(app, "Update Claude Code…").first()),
  },
  {
    name: "ready-made hooks",
    source: "features/hooks/HookExtras.svelte Dialog 1",
    part: "dialog",
    title: "Ready-made hooks",
    opener: (app) => menuOf(app, "Hooks", "More for hooks"),
    entry: "Ready-made hooks",
  },
  {
    name: "a ready-made hook before it is added",
    source: "layouts/ReviewDialog.svelte Dialog 1",
    part: "dialog",
    title: "Let this hook run by itself?",
    opener: async (app) => {
      await openPage(app, "Hooks");
      await fromMenu(app, "More for hooks", "Ready-made hooks");
      return app.getByRole("dialog").getByRole("button", { name: /^Add: / }).first();
    },
  },
  {
    name: "importing hooks",
    source: "features/hooks/HookExtras.svelte Dialog 2",
    part: "dialog",
    title: "Import hooks",
    opener: (app) => menuOf(app, "Hooks", "More for hooks"),
    entry: "Import hooks",
    file: hookFile,
  },
  {
    name: "imported hooks before they are added",
    source: "layouts/ReviewDialog.svelte Dialog 1",
    part: "dialog",
    title: "Let the imported hooks run by themselves?",
    opener: async (app, backend) => {
      await openPage(app, "Hooks");
      const chooser = app.waitForEvent("filechooser");
      await fromMenu(app, "More for hooks", "Import hooks");
      await (await chooser).setFiles(await hookFile(backend));
      return inDialog(app, "Review and add");
    },
  },
  {
    name: "adding a hook",
    source: "features/hooks/HooksPage.svelte Dialog 1",
    part: "dialog",
    title: "Add a hook",
    opener: async (app) => (await openPage(app, "Hooks"), button(app, "Add hook").first()),
  },
  {
    name: "changing a hook",
    source: "features/hooks/HooksPage.svelte Dialog 1",
    part: "dialog",
    title: "Change a hook",
    opener: (app) => menuOf(app, "Hooks", "Change, duplicate or remove this PostToolUse hook"),
    entry: "Change",
  },
  {
    name: "the list of moments a hook can run at",
    source: "features/hooks/HooksPage.svelte Select 1",
    part: "listbox",
    opener: async (app) => (await within(app, "Hooks", "Add hook")).getByLabel("When"),
  },
  {
    name: "the menu of a permission rule",
    source: "features/permissions/PermissionsPage.svelte RowMenu 1",
    part: "menu",
    opener: async (app) => (await openPage(app, "Permissions"), button(app, /^Change, move or remove /).first()),
  },
  {
    name: "the menu of the MCP servers page",
    source: "features/mcp/McpTransfer.svelte RowMenu 1",
    part: "menu",
    opener: (app) => mcp(app, "More for MCP servers"),
  },
  {
    name: "the menu of the hooks page",
    source: "features/hooks/HookExtras.svelte RowMenu 1",
    part: "menu",
    opener: async (app) => (await openPage(app, "Hooks"), button(app, "More for hooks")),
  },
  {
    name: "the menu of a hook",
    source: "features/hooks/HooksPage.svelte RowMenu 1",
    part: "menu",
    opener: async (app) => (await openPage(app, "Hooks"), button(app, "Change, duplicate or remove this PostToolUse hook")),
  },
  {
    name: "the menu of a marketplace",
    source: "features/plugins/PluginsPage.svelte RowMenu 1",
    part: "menu",
    opener: async (app) => (await openPage(app, "Plugins"), button(app, "More for the marketplace claude-plugins-official")),
  },
  {
    name: "the menu of an installed plugin",
    source: "features/plugins/PluginsPage.svelte RowMenu 2",
    part: "menu",
    opener: async (app) => (await openPage(app, "Plugins"), button(app, "More for formatter")),
  },
  {
    name: "adding a server",
    source: "features/mcp/McpPage.svelte Dialog 1",
    part: "dialog",
    title: "Add an MCP server",
    opener: (app) => mcp(app, "Add server"),
  },
  {
    name: "changing a server",
    source: "features/mcp/McpPage.svelte Dialog 2",
    part: "dialog",
    title: 'Change the server "notion"',
    opener: (app) => server(app, "Change notion"),
  },
  {
    name: "removing a server",
    source: "features/mcp/McpPage.svelte Dialog 3",
    part: "dialog",
    title: 'Remove the server "notion"?',
    opener: (app) => server(app, "Remove notion"),
  },
  {
    name: "the question before checking connections",
    source: "features/mcp/McpPage.svelte Dialog 4",
    part: "dialog",
    title: "Check connections?",
    opener: (app) => mcp(app, "Check connections"),
  },
  {
    name: "copying a server",
    source: "features/mcp/CopyServerDialog.svelte Dialog 1",
    part: "dialog",
    title: 'Copy the server "notion"',
    opener: (app) => server(app, "Copy or move notion"),
  },
  {
    name: "the list of projects to copy a server to",
    source: "features/mcp/CopyServerDialog.svelte Select 1",
    part: "listbox",
    opener: async (app) => {
      await (await server(app, "Copy or move notion")).click();
      const dialog = app.getByRole("dialog");
      await dialog.getByRole("radio", { name: /^Everyone on / }).click();
      return dialog.getByRole("combobox", { name: "Project" });
    },
  },
  {
    name: "exporting servers",
    source: "features/mcp/McpTransfer.svelte Dialog 1",
    part: "dialog",
    title: "Export servers",
    opener: (app) => menuOf(app, "MCP servers", "More for MCP servers"),
    entry: "Export",
  },
  {
    name: "importing servers",
    source: "features/mcp/McpTransfer.svelte Dialog 2",
    part: "dialog",
    title: "Import servers",
    opener: (app) => menuOf(app, "MCP servers", "More for MCP servers"),
    entry: "Import",
    file: async (backend) => {
      const exported = await backend.call<{ text: string }>("mcp_export", { environment: "host", projectRoot: null, scope: "user" });
      return json("servers.json", exported.text);
    },
  },
  {
    name: "the menu of the status line",
    source: "features/statusline/StatusLinePage.svelte RowMenu 1",
    part: "menu",
    opener: async (app, backend) => {
      statusLineBefore = await backend.file(USER_SETTINGS);
      await writeOutside(backend, USER_SETTINGS, JSON.stringify({ ...JSON.parse(statusLineBefore), statusLine: { type: "command", command: "~/.claude/statusline.sh" } }, null, 2));
      await openPage(app, "Status line");
      return button(app, "More for the status line");
    },
    restore: async (_, backend) => writeOutside(backend, USER_SETTINGS, statusLineBefore),
  },
  {
    name: "setting up a status line",
    source: "features/statusline/StatusLinePage.svelte Dialog 1",
    part: "dialog",
    title: "Set up a status line",
    opener: async (app) => (await openPage(app, "Status line"), button(app, "Set up a status line").first()),
  },
  {
    name: "installing a plugin",
    source: "features/plugins/InstallQuestion.svelte AlertDialog 1",
    part: "alertdialog",
    title: /^Install "release-helper"/,
    opener: async (app) => {
      await openPage(app, "Plugins");
      await button(app, "Install by name").click();
      await app.getByRole("textbox", { name: "Plugin to install" }).fill("release-helper@claude-plugins-official");
      return button(app, "Install");
    },
  },
  {
    name: "uninstalling a plugin",
    source: "features/plugins/PluginsPage.svelte Dialog 1",
    part: "dialog",
    title: /^Uninstall/,
    opener: (app) => menuOf(app, "Plugins", "More for formatter"),
    entry: "Uninstall",
  },
  {
    name: "removing a marketplace",
    source: "features/plugins/PluginsPage.svelte Dialog 2",
    part: "dialog",
    title: /^Remove the marketplace/,
    opener: (app) => menuOf(app, "Plugins", "More for the marketplace claude-plugins-official"),
    entry: "Remove",
  },
  {
    name: "renaming a project",
    source: "features/projects/ProjectsPage.svelte Dialog 1",
    part: "dialog",
    title: /^Rename the project/,
    opener: async (app) => {
      const menu = await projectMenu(app);
      return menu.getByRole("menuitem", { name: "Rename" });
    },
    returnsTo: (app) => button(app, /^More for /).first(),
  },
  {
    name: "removing a project from the list",
    source: "features/projects/ProjectsPage.svelte AlertDialog 1",
    part: "alertdialog",
    title: /from the list\?$/,
    opener: async (app) => {
      const menu = await projectMenu(app);
      return menu.getByRole("menuitem", { name: "Remove from the list" });
    },
    returnsTo: (app) => button(app, /^More for /).first(),
  },
  {
    name: "the menu of a project",
    source: "features/projects/ProjectsPage.svelte RowMenu 1",
    part: "menu",
    opener: async (app) => (await openPage(app, "Projects"), button(app, /^More for /).first()),
  },
  {
    name: "the menu of the Overview",
    source: "features/dashboard/DashboardPage.svelte RowMenu 1",
    part: "menu",
    opener: async (app) => (await openPage(app, "Overview"), button(app, "More for the Overview")),
  },
  {
    name: "the list of what a profile can be compared with",
    source: "features/profiles/CompareProfile.svelte Select 1",
    part: "listbox",
    opener: async (app, backend) => {
      comparedProfile = (await backend.call<{ id: string }>("profiles_save", { id: null, name: "Compared", description: "", settings: { model: "haiku" } })).id;
      await openPage(app, "Profiles");
      await app.getByRole("navigation", { name: "Profiles" }).getByRole("link", { name: /Compared/ }).click();
      await button(app, "Compare").click();
      return app.getByRole("main").getByLabel("Compare with");
    },
    restore: async (_app, backend) => {
      if (comparedProfile) await backend.call("profiles_delete", { id: comparedProfile });
      comparedProfile = null;
    },
  },
  {
    name: "how long history is kept",
    source: "features/history/HistoryPage.svelte Select 1",
    part: "listbox",
    opener: async (app) => (await openPage(app, "History"), app.getByRole("main").getByLabel("Keep history for")),
  },
  {
    name: "deleting history",
    source: "features/history/DeleteHistoryDialog.svelte Dialog 1",
    part: "dialog",
    title: "Delete history",
    opener: async (app, backend) => {
      await forDeleting.make(backend);
      await openPage(app, "History");
      await button(app, "More for History").click();
      return app.getByRole("menuitem", { name: "Delete history…" });
    },
    returnsTo: (app) => button(app, "More for History"),
    restore: forDeleting.restore,
  },
  {
    name: "the menu of History",
    source: "features/history/HistoryPage.svelte RowMenu 1",
    part: "menu",
    opener: async (app) => (await openPage(app, "History"), button(app, "More for History")),
  },
  {
    name: "saving a copy of a version that holds a secret",
    source: "features/history/EntryView.svelte AlertDialog 1",
    part: "alertdialog",
    title: "Save a copy that holds a secret?",
    opener: async (app, backend) => {
      await forCopying.make(backend);
      await openPage(app, "History");
      await app.getByRole("list", { name: "Changes, newest first" }).getByRole("link").first().click();
      await button(app, "More for this change").click();
      return app.getByRole("menuitem", { name: "Save a copy of the earlier version" });
    },
    returnsTo: (app) => button(app, "More for this change"),
    restore: forCopying.restore,
  },
  {
    name: "the menu of a recorded change",
    source: "features/history/EntryView.svelte RowMenu 1",
    part: "menu",
    opener: async (app, backend) => {
      await forMenu.make(backend);
      await openPage(app, "History");
      await app.getByRole("list", { name: "Changes, newest first" }).getByRole("link").first().click();
      return button(app, "More for this change");
    },
    restore: forMenu.restore,
  },
  {
    name: "recording a shortcut",
    source: "features/preferences/ShortcutDialog.svelte Dialog 1",
    part: "dialog",
    title: /^Shortcut for/,
    opener: async (app) => {
      await openPage(app, "Settings");
      await button(app, "Change keyboard shortcuts").click();
      return button(app, "Change the shortcut for Go to Claude settings");
    },
  },
  {
    name: "signing out of a server",
    source: "features/mcp/SignOut.svelte Dialog 1",
    part: "dialog",
    title: /^Sign out of/,
    opener: (app) => server(app, /^Sign out of /),
  },
  {
    name: "changing a rule",
    source: "features/permissions/ChangeRuleDialog.svelte Dialog 1",
    part: "dialog",
    title: "Change a rule",
    opener: (app) => menuOf(app, "Permissions", /^Change, move or remove /),
    entry: "Change",
  },
  {
    name: "deleting a profile",
    source: "features/profiles/ProfilesPage.svelte AlertDialog 1",
    part: "alertdialog",
    title: /^Delete the profile/,
    opener: async (app, backend) => {
      await backend.call("profiles_save", { id: null, name: "To delete", description: "", settings: { model: "sonnet" } });
      await openPage(app, "Profiles");
      await app.getByRole("navigation", { name: "Profiles" }).getByRole("link", { name: /^To delete/ }).click();
      return menuEntry(app, "More for To delete", "Delete");
    },
    returnsTo: (app) => button(app, "More for To delete"),
    restore: async (_app, backend) => {
      const profiles = await backend.call<{ id: string; name: string }[]>("profiles_list");
      for (const profile of profiles) if (profile.name === "To delete") await backend.call("profiles_delete", { id: profile.id });
    },
  },
  {
    name: "importing preferences",
    source: "features/preferences/DataSection.svelte Dialog 1",
    part: "dialog",
    title: /^Import preferences from/,
    opener: async (app) => (await openPage(app, "Settings"), button(app, "Import")),
    file: async () =>
      json(
        "preferences.json",
        JSON.stringify({ kind: "claudecodetoys.preferences", formatVersion: 2, preferences: { shortcuts: { search: "Mod+J" }, sidebar: { hidden: ["usage"] }, dashboard: null }, colour: "teal" }),
      ),
  },
];

/**
 * Uses the opener and waits for what it opens. With the keyboard, the way a
 * user without a mouse would. `ready` runs once the opener is on screen, just
 * before it is used.
 */
export async function open(app: Page, backend: Backend, overlay: Overlay, how: "mouse" | "keyboard", ready?: (opener: Locator) => Promise<void>): Promise<{ opener: Locator; opened: Locator }> {
  const opener = await overlay.opener(app, backend);
  await expect(opener).toBeEnabled();
  await ready?.(opener);
  const chooser = overlay.file ? app.waitForEvent("filechooser") : null;
  const use = async (control: Locator) => {
    if (how === "mouse") return control.click();
    await control.focus();
    await app.keyboard.press("Enter");
  };
  await use(opener);
  if (overlay.entry) await use(app.getByRole("menuitem", { name: overlay.entry, exact: true }));
  if (chooser && overlay.file) await (await chooser).setFiles(await overlay.file(backend));
  const opened = app.getByRole(overlay.part, overlay.title === undefined ? {} : { name: overlay.title, exact: true });
  await expect(opened).toBeVisible();
  await overlay.then?.(app);
  return { opener, opened };
}
