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

export interface Look {
  /** For each mode: what the control and its surroundings look like, one entry to an element. */
  light: string[];
  dark: string[];
}

/** Marks the focused element so that it can be looked at again, and says what it is. */
export async function focused(page: Page): Promise<{ id: string; name: string } | null> {
  return page.evaluate(() => {
    const element = document.activeElement;
    if (!(element instanceof HTMLElement) || element === document.body) return null;
    const host = window as unknown as { kbNext?: number };
    element.dataset.kb ??= String((host.kbNext = (host.kbNext ?? 0) + 1));
    const text = element.getAttribute("aria-label") ?? element.textContent ?? "";
    const name = `${element.tagName.toLowerCase()}${element.getAttribute("role") ? `[${element.getAttribute("role")}]` : ""} "${(text || element.getAttribute("placeholder") || element.id).replace(/\s+/g, " ").trim().slice(0, 60)}"`;
    return { id: element.dataset.kb, name };
  });
}

export async function look(page: Page, id: string): Promise<Look | null> {
  return page.evaluate((id) => {
    const element = document.querySelector(`[data-kb="${id}"]`);
    if (!element) return null;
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
    const around: Element[] = [];
    for (let node: Element | null = element; node && around.length < 3; node = node.parentElement) around.push(node);
    around.push(...[...element.querySelectorAll("*")].slice(0, 8));
    const root = document.documentElement;
    const before = root.dataset.mode;
    const result = { light: [] as string[], dark: [] as string[] };
    for (const mode of ["light", "dark"] as const) {
      root.dataset.mode = mode;
      result[mode] = around.map(seen);
    }
    root.dataset.mode = before;
    return result;
  }, id);
}

/** The modes in which focus made no difference to anything. */
export function unseen(withFocus: Look, without: Look): string[] {
  return (["light", "dark"] as const).filter((mode) => withFocus[mode].every((style, index) => style === without[mode][index]));
}

/**
 * Why the focused control cannot be seen although its style changes: it, or
 * the ring around it, is cut off, covered or see-through.
 */
export async function hidden(page: Page): Promise<string | null> {
  return page.evaluate(() => {
    const element = document.activeElement;
    if (!(element instanceof HTMLElement)) return null;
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
  });
}
