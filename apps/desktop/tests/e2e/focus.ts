/**
 * Whether a person can see where the keyboard is. The style of the focused
 * control, and of what closely surrounds it, is read with focus and again
 * after focus has moved on, in light and in dark mode.
 */
import type { Page } from "@playwright/test";

/** Colours in transition are neither one thing nor the other: state changes are made at once while checking. */
export async function holdStill(page: Page): Promise<void> {
  await page.addStyleTag({ content: "*, *::before, *::after { transition: none !important; animation: none !important; }" });
}

type Mode = "light" | "dark";

/** What a control and its surroundings look like, one entry to an element, in each mode that was read. */
export type Look = Partial<Record<Mode, string[]>>;

export interface Focused {
  id: string;
  name: string;
  /** Why it cannot be seen although its style changes: it, or the ring around it, is cut off, covered or see-through. */
  hidden: string | null;
}

/**
 * Asks the page, in one go, where the focus is and what the named controls and
 * the focused one look like: in light and dark, or only as the page is now,
 * which is far quicker on a large page than switching for every control.
 */
export async function read(page: Page, ids: string[] = [], modes: "both" | "as it is" = "both"): Promise<{ now: Focused | null; looks: Record<string, Look> }> {
  return page.evaluate(
    async ({ ids, modes }) => {
      // Focusing may have scrolled the page, which the slim title bar answers a frame later.
      if (document.querySelector('[data-slim-bar="shown"]')) await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      const transparent = (colour: string) => /(?:\/\s*0|,\s*0)\)$/.test(colour) || colour === "transparent";
      const seen = (node: Element) => {
        const style = getComputedStyle(node);
        const outline = style.outlineStyle === "none" || style.outlineWidth === "0px" || transparent(style.outlineColor) ? "" : `${style.outlineStyle} ${style.outlineWidth} ${style.outlineColor}`;
        // A shadow that is there but clear shows nothing.
        const shadow = style.boxShadow
          .split(/,(?![^(]*\))/)
          .map((layer) => layer.trim())
          .filter((layer) => layer !== "none" && !/(?:\/\s*0\)|rgba\([^)]*,\s*0\))/.test(layer) && /[1-9]\d*(?:\.\d+)?px/.test(layer))
          .join(",");
        return [outline, shadow, style.borderTopWidth === "0px" ? "" : style.borderTopColor, style.borderBottomWidth === "0px" ? "" : style.borderBottomColor, style.backgroundColor, style.textDecorationLine].join("|");
      };
      // What surrounds the control, and what it is drawn with: a ring can be on either.
      const around = (element: Element) => {
        const found: Element[] = [];
        for (let node: Element | null = element; node && found.length < 3; node = node.parentElement) found.push(node);
        // The title of a row that opens has its ring on the row.
        const row = element.matches("button[data-row-title]") ? element.closest("[data-row]") : null;
        if (row) found.push(row);
        return [...found, ...[...element.querySelectorAll("*")].slice(0, 8)];
      };
      const hidden = (element: HTMLElement) => {
        let opacity = 1;
        for (let node: Element | null = element; node; node = node.parentElement) opacity *= Number(getComputedStyle(node).opacity);
        if (opacity < 0.1) return "it is see-through";
        const box = element.getBoundingClientRect();
        if (box.width < 1 || box.height < 1) return "it has no size";
        if (box.bottom <= 0 || box.right <= 0 || box.top >= innerHeight || box.left >= innerWidth) return `it is outside the window, at ${Math.round(box.left)},${Math.round(box.top)} and ${Math.round(box.width)} by ${Math.round(box.height)}`;
        const at = document.elementFromPoint(Math.min(Math.max(box.left + box.width / 2, 0), innerWidth - 1), Math.min(Math.max(box.top + box.height / 2, 0), innerHeight - 1));
        if (at && !element.contains(at) && !at.contains(element) && !at.closest("label")?.contains(element)) return `it is covered by ${at.tagName.toLowerCase()}.${at.className}`.slice(0, 120);
        const style = getComputedStyle(element);
        if (style.outlineStyle === "none" || style.outlineWidth === "0px") return null;
        // How far outside the control its outline reaches. A frame that cuts off what is inside it,
        // and leaves no room on any side, shows none of it.
        const reach = parseFloat(style.outlineOffset) + parseFloat(style.outlineWidth);
        if (reach <= 0) return null;
        for (let node = element.parentElement; node; node = node.parentElement) {
          if (getComputedStyle(node).overflow === "visible") continue;
          const frame = node.getBoundingClientRect();
          const room = [box.left - frame.left, box.top - frame.top, frame.right - box.right, frame.bottom - box.bottom];
          if (room.every((space) => space < 1)) return `its outline is cut off by ${node.tagName.toLowerCase()}.${node.className}`.slice(0, 120);
        }
        return null;
      };

      const host = window as unknown as { kbNext?: number };
      const element = document.activeElement;
      let now: { id: string; name: string; hidden: string | null } | null = null;
      if (element instanceof HTMLElement && element !== document.body) {
        element.dataset.kb ??= String((host.kbNext = (host.kbNext ?? 0) + 1));
        const text = element.getAttribute("aria-label") ?? element.textContent ?? "";
        const name = `${element.tagName.toLowerCase()}${element.getAttribute("role") ? `[${element.getAttribute("role")}]` : ""} "${(text || element.getAttribute("placeholder") || element.id).replace(/\s+/g, " ").trim().slice(0, 60)}"`;
        now = { id: element.dataset.kb, name, hidden: hidden(element) };
      }

      const asked = now ? [...ids, now.id] : ids;
      const looks: Record<string, { light?: string[]; dark?: string[] }> = {};
      const root = document.documentElement;
      const before = root.dataset.mode;
      for (const mode of modes === "both" ? (["light", "dark"] as const) : [before === "dark" ? "dark" : "light"] as const) {
        if (modes === "both") root.dataset.mode = mode;
        for (const id of asked) {
          const control = document.querySelector(`[data-kb="${id}"]`);
          if (control) (looks[id] ??= {})[mode] = around(control).map(seen);
        }
      }
      if (modes === "both") root.dataset.mode = before;
      return { now, looks };
    },
    { ids, modes },
  );
}

/** Marks the focused element so that it can be looked at again, and says what it is. */
export async function focused(page: Page): Promise<Focused | null> {
  return (await read(page)).now;
}

export async function look(page: Page, id: string): Promise<Look | null> {
  return (await read(page, [id])).looks[id] ?? null;
}

/** The modes in which focus made no difference to anything. */
export function unseen(withFocus: Look, without: Look): string[] {
  return (["light", "dark"] as const).filter((mode) => withFocus[mode]?.every((style, index) => style === without[mode]?.[index]));
}
