/**
 * The page audit (accessibility.spec.ts) sees each page as it first appears.
 * This one opens what appears later (dialogs, menus and lists, from
 * overlays.ts, and forms that replace part of a page) and checks each with
 * the same rules, in every theme and mode. Only the opened part is checked:
 * the page behind it is covered by the other test.
 */
import fs from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { type Backend, expect, openPage, test, USER_SETTINGS, writeOutside } from "./fixtures";
import { open, type Overlay, overlays } from "./overlays";

type Part = Overlay["part"] | "main";

interface AxeNode {
  target: unknown[];
  failureSummary?: string;
  any: { message?: string }[];
}
interface AxeLike {
  run(context: Element, options: unknown): Promise<{ violations: { id: string; nodes: AxeNode[] }[] }>;
}

/** Runs the rules on the part that is open now, once per theme and mode. */
async function audit(page: Page, part: Part): Promise<void> {
  // Resting colours are what is checked: the pointer is moved off whatever was just pressed.
  await page.mouse.move(0, 0);
  // A long list scrolls as the arrow keys move through it, while focus stays on the control that
  // opened it (aria-activedescendant), so the list itself need not be focusable. That it does
  // scroll is checked in keyboard-dialogs.spec.ts.
  const rules = part === "listbox" ? { "scrollable-region-focusable": { enabled: false } } : {};
  const problems = await page.evaluate(async ({ part, rules }) => {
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
    const found: string[] = [];
    // A colour caught half-way through a transition is not one a reader sees for long.
    const still = document.createElement("style");
    still.textContent = "*, *::before, *::after { transition: none !important; animation: none !important; }";
    document.head.appendChild(still);
    for (const theme of ["workshop", "toybox", "terminal", "contrast"]) {
      for (const mode of ["light", "dark"]) {
        root.dataset.theme = theme;
        root.dataset.mode = mode;
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
        const result = await axe.run(target, { runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] }, rules });
        for (const violation of result.violations) {
          const node = violation.nodes[0];
          const why = (node?.any[0]?.message ?? node?.failureSummary ?? "").slice(0, 160);
          found.push(`${theme}/${mode}: ${violation.id} at ${String(node?.target[0] ?? "").slice(-90)} (${why})`);
        }
      }
    }
    root.dataset.theme = before.theme;
    root.dataset.mode = before.mode;
    still.remove();
    return found;
  }, { part, rules });
  expect(problems, problems.join("\n")).toEqual([]);
}

/** Every component in the code that opens over the page, as `file Component number`. */
function openingParts(): string[] {
  const src = path.resolve(import.meta.dirname, "../../src");
  const found: string[] = [];
  for (const entry of fs.readdirSync(src, { recursive: true, encoding: "utf8" })) {
    const file = entry.replaceAll("\\", "/");
    // The vendored primitives are what these are made of, not places they are used.
    if (!file.endsWith(".svelte") || file.startsWith("design-system/vendor/")) continue;
    const text = fs.readFileSync(path.join(src, entry), "utf8").replaceAll(/<!--[\s\S]*?-->/g, "");
    const counts = new Map<string, number>();
    for (const [, component] of text.matchAll(/<(Dialog|AlertDialog|CommandDialog|Sheet|Drawer|DropdownMenu|ContextMenu|Popover|Select|dialog)(?=[\s/>])/g)) {
      const count = (counts.get(component!) ?? 0) + 1;
      counts.set(component!, count);
      found.push(`${file} ${component} ${count}`);
    }
    for (const [, how] of text.matchAll(/[\s<](popover(?==)|role="(?:dialog|alertdialog|menu|listbox)")/g)) found.push(`${file} ${how}`);
  }
  return found.sort();
}

test("every dialog, menu and list in the code is checked here", () => {
  // A new one needs an entry in overlays.ts; a removed one must lose its entry.
  expect([...new Set(overlays.map((overlay) => overlay.source))].sort()).toEqual(openingParts());
});

for (const overlay of overlays) {
  test(`${overlay.name} passes the accessibility rules in every theme`, async ({ app, backend }) => {
    try {
      await open(app, backend, overlay, "mouse");
      await audit(app, overlay.part);
    } finally {
      await overlay.restore?.(app, backend);
    }
  });
}

interface Form {
  name: string;
  part: "dialog" | "main";
  show: (app: Page, backend: Backend) => Promise<void>;
  restore?: (backend: Backend) => Promise<void>;
}

let settingsBefore = "";

// What is not a dialog of its own, or is one in a later state: forms and results that replace part of a page.
const forms: Form[] = [
  {
    name: "the theme editor, with its further settings open",
    part: "main",
    show: async (app) => {
      await openPage(app, "Appearance");
      await app.getByRole("button", { name: "Edit", exact: true }).click();
      await expect(app.getByRole("heading", { level: 1, name: "Harbour" })).toBeVisible();
      await app.getByRole("button", { name: "Shape, shadows, type and motion" }).click();
    },
  },
  {
    name: "the credentials notice before the JSON view",
    part: "main",
    show: async (app) => {
      await openPage(app, "Settings");
      await app.getByRole("radio", { name: "JSON", exact: true }).click();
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
      await expect(app.getByText("Also needs: formatter")).toBeVisible();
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
      await openPage(app, "Preferences");
      await app.getByRole("button", { name: "Change the shortcut for Go to Settings" }).click();
      await expect(app.getByRole("dialog")).toBeVisible();
      await app.keyboard.press("Control+Shift+H");
    },
  },
  {
    name: "a recorded shortcut that is free",
    part: "dialog",
    show: async (app) => {
      await openPage(app, "Preferences");
      await app.getByRole("button", { name: "Change the shortcut for Go to Settings" }).click();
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
      await app.getByRole("button", { name: "Delete history…" }).click();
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
      await app.getByRole("button", { name: "Change the rule Read(./.env)" }).click();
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
      await app.getByRole("navigation", { name: "Skills and commands" }).getByRole("button", { name: "Import command from a file" }).click();
      const text = "---\ndescription: Deploy\n---\nSend `Authorization: Bearer plain-value-1`\n";
      await (await chooser).setFiles({ name: "deploy-held.md", mimeType: "text/markdown", buffer: Buffer.from(text) });
      await app.getByRole("dialog", { name: "Import command" }).getByRole("button", { name: "Continue" }).click();
      await expect(app.getByRole("main").getByRole("button", { name: "Show and edit, including the credential" })).toBeVisible();
      await expect(app.getByRole("dialog")).toHaveCount(0);
    },
  },
];

for (const form of forms) {
  test(`${form.name} passes the accessibility rules in every theme`, async ({ app, backend }) => {
    try {
      await form.show(app, backend);
      await audit(app, form.part);
    } finally {
      await form.restore?.(backend);
    }
  });
}
