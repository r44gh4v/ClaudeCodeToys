/**
 * The page audit (accessibility.spec.ts) sees each page as it first appears.
 * This one opens what appears later (dialogs, menus and lists, from
 * overlays.ts, and forms that replace part of a page, from forms.ts) and
 * checks each with the same rules, in light and dark. Only the opened part is checked:
 * the page behind it is covered by the other test.
 */
import fs from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures";
import { forms } from "./forms";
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

/** Runs the rules on the part that is open now, once in light and once in dark. */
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
    for (const theme of ["standard"]) {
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
    // The vendored primitives and the "..." menu are what these are made of, not places they are used.
    if (!file.endsWith(".svelte") || file.startsWith("design-system/vendor/") || file === "design-system/components/RowMenu.svelte") continue;
    const text = fs.readFileSync(path.join(src, entry), "utf8").replaceAll(/<!--[\s\S]*?-->/g, "");
    const counts = new Map<string, number>();
    for (const [, component] of text.matchAll(/<(Dialog|AlertDialog|CommandDialog|Sheet|Drawer|DropdownMenu|RowMenu|ContextMenu|Popover|Select|dialog)(?=[\s/>])/g)) {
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
  test(`${overlay.name} passes the accessibility rules in light and dark`, async ({ app, backend }) => {
    try {
      await open(app, backend, overlay, "mouse");
      await audit(app, overlay.part);
    } finally {
      await overlay.restore?.(app, backend);
    }
  });
}

for (const form of forms) {
  test(`${form.name} passes the accessibility rules in light and dark`, async ({ app, backend }) => {
    try {
      await form.show(app, backend);
      await audit(app, form.part);
    } finally {
      await form.restore?.(backend);
    }
  });
}
