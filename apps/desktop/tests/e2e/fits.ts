/**
 * What does not fit in a small window: text and controls that are cut off,
 * that lie over one another, that need scrolling sideways or cannot be
 * reached. Each problem names the element at fault.
 */
import type { Page } from "@playwright/test";

/**
 * The faults in the last element matching `scope`. Left as they are: code, a
 * diff and a command's output, which may scroll sideways because their lines
 * are not to be broken (WCAG 1.4.10).
 */
export async function faults(page: Page, scope: string): Promise<string[]> {
  return page.evaluate(async (scope) => {
    const root = [...document.querySelectorAll<HTMLElement>(scope)].at(-1);
    if (!root) return [`nothing matches ${scope}`];
    const problems = new Set<string>();
    const wide = "pre, [role='table'], [role='log']";
    const controls = "a[href], button, input:not([type='hidden']), select, textarea, summary, [role='switch'], [role='checkbox'], [role='radio'], [role='combobox'], [role='menuitem']";
    const name = (element: Element) => {
      const text = (element.getAttribute("aria-label") ?? element.textContent ?? "").replace(/\s+/g, " ").trim() || element.getAttribute("placeholder") || element.className.toString();
      return `${element.tagName.toLowerCase()} "${text.slice(0, 50)}"`;
    };
    const all = [root, ...root.querySelectorAll<HTMLElement>("*")];
    const shown = (element: Element) => {
      const style = getComputedStyle(element);
      const box = element.getBoundingClientRect();
      // One pixel is what text for screen readers takes up.
      return style.visibility !== "hidden" && box.width > 1 && box.height > 1 && !element.closest(".sr-only, [aria-hidden='true'], [data-sonner-toaster]");
    };

    // Sideways scrolling: of the window, and of every part of it.
    const sideways = [document.documentElement, ...all.filter((element) => /auto|scroll/.test(getComputedStyle(element).overflowX))];
    for (const element of sideways) {
      if (element.scrollWidth - element.clientWidth <= 1 || element.closest(wide)) continue;
      const edge = element === document.documentElement ? element.clientWidth : element.getBoundingClientRect().left + element.clientWidth;
      // The innermost that reaches past the edge is the one at fault.
      const past = [...element.querySelectorAll<HTMLElement>("*")].filter((child) => shown(child) && child.getBoundingClientRect().right > edge + 1 && !child.closest(wide));
      const culprit = past.find((child) => !past.some((other) => other !== child && child.contains(other)));
      problems.add(`scrolls sideways: ${name(element)}${culprit ? `, pushed by ${name(culprit)}` : ""}`);
    }

    /** What can be seen of a box: what the boxes around it, which cut off what leaves them, let through. */
    const seen = (element: Element, box: DOMRect) => {
      let [left, top, right, bottom] = [box.left, box.top, box.right, box.bottom];
      for (let node: Element | null = element; node && node !== document.documentElement; node = node.parentElement) {
        const style = getComputedStyle(node);
        const frame = node.getBoundingClientRect();
        if (style.overflowX !== "visible") [left, right] = [Math.max(left, frame.left), Math.min(right, frame.right)];
        if (style.overflowY !== "visible") [top, bottom] = [Math.max(top, frame.top), Math.min(bottom, frame.bottom)];
        // A fixed box is placed in the window, whatever surrounds it.
        if (style.position === "fixed") break;
      }
      return { left, top, right: Math.max(left, right), bottom: Math.max(top, bottom) };
    };

    // Text, line by line, and controls: each with the element it belongs to.
    const things: { owner: Element; left: number; top: number; right: number; bottom: number; what: string }[] = [];
    for (const element of all) {
      if (!shown(element)) continue;
      const boxes: DOMRect[] = [];
      for (const node of element.childNodes) {
        if (node.nodeType !== Node.TEXT_NODE || !node.textContent?.trim()) continue;
        const range = document.createRange();
        range.selectNodeContents(node);
        boxes.push(...range.getClientRects());
      }
      const text = boxes.length > 0;
      if (element.matches(controls)) boxes.push(element.getBoundingClientRect());
      if (boxes.length === 0) continue;

      // Cut off: by a box that hides what leaves it, or by the side of the window.
      let cutter: Element | null = null;
      let lines = boxes.map(({ left, top, right, bottom }) => ({ left, top, right, bottom }));
      for (let node: Element | null = element; node && !cutter; node = node.parentElement) {
        const style = getComputedStyle(node);
        const frame = node.getBoundingClientRect();
        const across = /hidden|clip/.test(style.overflowX) && lines.some((box) => box.right > frame.right + 1 || box.left < frame.left - 1);
        const down = /hidden|clip/.test(style.overflowY) && lines.some((box) => box.bottom > frame.bottom + 2 || box.top < frame.top - 2);
        const dots = style.textOverflow === "ellipsis";
        if (down || (across && !dots)) cutter = node;
        else if (across) {
          // Text shortened with dots is whole where it says so on hover. Past the dots nothing is drawn.
          if (node.closest("[title]") === null) problems.add(`shortened: ${name(element)}`);
          lines = lines.map((box) => ({ ...box, left: Math.max(box.left, frame.left), right: Math.min(box.right, frame.right) }));
        }
        if (/auto|scroll/.test(style.overflowX + style.overflowY) || style.position === "fixed") break;
      }
      if (cutter && !element.closest(wide)) problems.add(`cut off: ${name(element)} by ${name(cutter)}`);
      else if (text && !element.closest(wide) && lines.some((box) => box.right > window.innerWidth + 1 || box.left < -1)) problems.add(`cut off by the side of the window: ${name(element)}`);

      for (const box of boxes) things.push({ owner: element, ...seen(element, box), what: name(element) });
    }

    // Lying over one another.
    for (let first = 0; first < things.length; first++) {
      for (let second = first + 1; second < things.length; second++) {
        const [a, b] = [things[first]!, things[second]!];
        if (a.owner.contains(b.owner) || b.owner.contains(a.owner)) continue;
        if (Math.min(a.right, b.right) - Math.max(a.left, b.left) <= 3 || Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) <= 3) continue;
        // What stays in place while the rest scrolls under it covers nothing for good.
        const stays = (element: Element) => element.closest(".sticky");
        if (stays(a.owner) !== stays(b.owner)) continue;
        problems.add(`overlap: ${a.what} and ${b.what}`);
      }
    }

    // Reachable: scrolled to, each control is in the window with nothing over it.
    const scrolled = all.map((element) => [element, element.scrollTop, element.scrollLeft] as const).filter(([element]) => element.scrollHeight > element.clientHeight);
    for (const element of root.querySelectorAll<HTMLElement>(controls)) {
      if (!shown(element) || element.matches(":disabled")) continue;
      element.scrollIntoView({ block: "center", inline: "nearest" });
      const box = element.getBoundingClientRect();
      const under = () => document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
      let at = under();
      // The slim title bar answers a scroll a frame later and then fades: it is given that time to get out of the way.
      const bar = at?.closest("[data-slim-bar]");
      if (bar) {
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
        await Promise.all(bar.getAnimations().map((animation) => animation.finished.catch(() => undefined)));
        at = under();
      }
      // A box of text taller than the window is read by scrolling, so only its width has to fit,
      // and its middle, which is where it was just scrolled to.
      const tall = element.matches("textarea") && box.height > window.innerHeight;
      const inWindow = box.left >= -1 && box.right <= window.innerWidth + 1 && (tall || (box.top >= -1 && box.bottom <= window.innerHeight + 1));
      // A box drawn on its own in place of the real one has a label around both.
      const hit = at && (element.contains(at) || at.contains(element) || element.closest("label")?.contains(at));
      if (!inWindow || !hit) problems.add(`cannot be reached: ${name(element)}${inWindow && at ? `, under ${name(at)}` : ""}`);
    }
    for (const [element, top, left] of scrolled) Object.assign(element, { scrollTop: top, scrollLeft: left });
    return [...problems];
  }, scope);
}

/**
 * The names of the controls that are on screen or can be scrolled to, to find what a smaller window drops.
 * The sidebar beside a page is left out: a narrow window moves it into a drawer, and narrow.spec.ts
 * checks that the drawer offers all of it.
 */
export async function offered(page: Page, scope: string): Promise<string[]> {
  return page.evaluate((scope) => {
    const root = [...document.querySelectorAll<HTMLElement>(scope)].at(-1);
    return [...(root?.querySelectorAll<HTMLElement>("a[href], button, input, select, textarea, [role='switch'], [role='checkbox'], [role='radio']") ?? [])]
      .filter((element) => !element.closest('nav[aria-label="Main"]') || element.closest("[role='dialog']"))
      .filter((element) => element.getClientRects().length > 0 && getComputedStyle(element).visibility !== "hidden")
      .map((element) => `${element.tagName.toLowerCase()} "${(element.getAttribute("aria-label") ?? element.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 50) || (element.getAttribute("placeholder") ?? element.getAttribute("type") ?? "")}"`);
  }, scope);
}
