/**
 * Every page without a mouse: Tab reaches each control a mouse can use, the
 * focused control can be seen in light and dark, the order follows the page,
 * nothing holds on to the focus, and Shift+Tab goes back the same way. Light
 * and dark are walked in a test each, so that a large page stays well inside
 * the time a test has.
 */
import type { Page } from "@playwright/test";
import { comeBack, expect, openPage, test } from "./fixtures";
import { focused, holdStill, type Look, read, unseen } from "./focus";
import { declared, goTo, settled } from "./pages";

test("every page of the registry is walked through here", async ({ app }) => {
  const offered = await app.evaluate(async () => {
    const module = (await import(/* @vite-ignore */ `${location.origin}/src/navigation/pages.ts`)) as { pages: { path: string; title: string }[] };
    return module.pages.map(({ path, title }) => ({ path, title }));
  });
  expect(declared).toEqual(offered);
});

interface Control {
  id: string;
  name: string;
  /** One of a set in which the arrow keys move and Tab does not. */
  group: string | null;
  /** The boxes that scroll around it, outermost first, and then its own. */
  boxes: Box[];
}

interface Box {
  id: string;
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** Every control on screen that a mouse can use, in the order of the page, marked for later. */
async function controls(page: Page): Promise<Control[]> {
  return page.evaluate(() => {
    const host = window as unknown as { kbNext?: number };
    const selector =
      "a[href], button, input, select, textarea, summary, [tabindex], [contenteditable='true'], [role='button'], [role='switch'], [role='checkbox'], [role='radio'], [role='tab'], [role='combobox'], [role='link']";
    const usable = (element: HTMLElement) => {
      // `main` takes focus from the skip link only, and the toasts come and go by themselves.
      if (element.id === "main" || element.closest("[inert], [aria-hidden='true'], [data-sonner-toaster]")) return false;
      // A set as a whole takes the arrow keys; what is pressed is what is in it.
      if (element.matches("[role='radiogroup'], [role='tablist'], [role='toolbar'], [role='group']")) return false;
      // Something that only holds focus when the app puts it there, such as a section scrolled to.
      if (element.matches("[tabindex='-1']:not(a, button, input, select, textarea, summary, [role])")) return false;
      if (element.matches(":disabled, [aria-disabled='true']")) return false;
      const box = element.getBoundingClientRect();
      const style = getComputedStyle(element);
      // The skip link shows itself only when it has focus.
      return style.visibility !== "hidden" && box.width > 0 && box.height > 0;
    };
    const found = [...document.querySelectorAll<HTMLElement>(selector)].filter(usable);
    // What a pointing hand says can be clicked, but is not made of any of the above.
    for (const element of document.querySelectorAll<HTMLElement>("body *")) {
      if (getComputedStyle(element).cursor !== "pointer" || (element.parentElement && getComputedStyle(element.parentElement).cursor === "pointer")) continue;
      // A label works the control it names.
      if (element.closest(selector) || element.closest("label") || element.querySelector(selector) || element instanceof SVGElement) continue;
      if (usable(element)) found.push(element);
    }
    found.sort((a, b) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1));
    return found.map((element) => {
      element.dataset.kb ??= String((host.kbNext = (host.kbNext ?? 0) + 1));
      const group = element.closest<HTMLElement>("[role='radiogroup'], [role='tablist'], [role='toolbar'], [data-slot='toggle-group']");
      if (group) group.dataset.kbGroup ??= element.dataset.kb;
      const boxes: { id: string; left: number; top: number; right: number; bottom: number }[] = [];
      for (let node: HTMLElement | null = element; node && node !== document.body; node = node.parentElement) {
        if (node !== element && !(/auto|scroll/.test(getComputedStyle(node).overflowY) && node.scrollHeight > node.clientHeight)) continue;
        node.dataset.kbBox ??= String((host.kbNext = (host.kbNext ?? 0) + 1));
        const { left, top, right, bottom } = node.getBoundingClientRect();
        boxes.unshift({ id: node.dataset.kbBox, left, top, right, bottom });
      }
      const text = element.getAttribute("aria-label") ?? element.textContent ?? "";
      return {
        id: element.dataset.kb,
        name: `${element.tagName.toLowerCase()} "${(text || element.getAttribute("placeholder") || element.id).replace(/\s+/g, " ").trim().slice(0, 60)}"`,
        group: group?.dataset.kbGroup ?? null,
        boxes,
      };
    });
  });
}

/**
 * Whether going from one control to the next goes back up or back left on the page. What is
 * scrolled out of sight has no place of its own to compare: the box that scrolls it stands for it,
 * unless both are in that box.
 */
function backwards(first: Control, second: Control): boolean {
  let shared = 0;
  while (shared < first.boxes.length - 1 && shared < second.boxes.length - 1 && first.boxes[shared]!.id === second.boxes[shared]!.id) shared++;
  const [from, to] = [first.boxes[shared]!, second.boxes[shared]!];
  const sideBySide = to.top < from.bottom - 1 && to.bottom > from.top + 1;
  const aboveOneAnother = to.left < from.right - 1 && to.right > from.left + 1;
  return (to.bottom <= from.top + 1 && aboveOneAnother) || (to.right <= from.left + 1 && sideBySide);
}

/** Makes a page that was just shown ready for a walk from its first control, in light or dark. */
async function start(app: Page, mode: "light" | "dark") {
  await holdStill(app);
  await app.evaluate((mode) => (document.documentElement.dataset.mode = mode), mode);
  await app.mouse.move(0, 0);
  // Focus is where the last click left it; a new document would start at the top.
  await app.evaluate(() => {
    (document.activeElement as HTMLElement | null)?.blur();
    document.body.tabIndex = -1;
    document.body.focus();
    document.body.removeAttribute("tabindex");
  });
}

/** Tabs from the top until focus comes round: what was stopped at, in that order, and what was wrong on the way. */
async function walk(app: Page, mode: "light" | "dark", limit: number) {
  const problems: string[] = [];
  const order: { id: string; name: string }[] = [];
  let last = null as { id: string; name: string; seen: Look | undefined } | null;
  for (let presses = 0; ; presses++) {
    expect(presses, `Tab never came back to the first control: ${order.slice(-5).map((stop) => stop.name).join(", ")}`).toBeLessThan(limit);
    await app.keyboard.press("Tab");
    const { now, looks } = await read(app, last ? [last.id] : [], "as it is");
    if (now && now.id === last?.id) {
      problems.push(`Tab does not leave ${now.name}`);
      break;
    }
    // What was left a press ago now looks as it does without focus.
    const without = last && looks[last.id];
    if (last?.seen && without && unseen(last.seen, without).length > 0) problems.push(`focus cannot be seen in ${mode} mode on ${last.name}`);
    // Past the last control the browser takes focus for itself, and then starts again.
    if (!now) {
      last = null;
      if (order.length > 0) break;
      continue;
    }
    if (order.some((stop) => stop.id === now.id)) {
      if (now.id !== order[0]!.id) problems.push(`Tab goes round in a circle from ${last?.name} to ${now.name}`);
      break;
    }
    order.push(now);
    if (now.hidden) problems.push(`focus cannot be seen on ${now.name}: ${now.hidden}`);
    last = { ...now, seen: looks[now.id] };
  }
  return { order, problems };
}

for (const { path: route, title } of declared) {
  test(`the ${title} page can be used with the keyboard alone`, async ({ app, backend }) => {
    await goTo(app, backend, route, title);
    await start(app, "light");

    const all = await controls(app);
    const byId = new Map(all.map((control) => [control.id, control]));
    const { order, problems } = await walk(app, "light", all.length + 30);

    // The order is the order of the page, as written and as drawn.
    const stops = order.map((stop) => stop.id);
    const walked = stops.map((id) => byId.get(id)).filter((control) => control !== undefined);
    const written = all.filter((control) => stops.includes(control.id)).map((control) => control.id);
    expect(walked.map((control) => control.id), "Tab follows the order the page is written in").toEqual(written);
    for (let index = 1; index < walked.length; index++) {
      const [from, to] = [walked[index - 1]!, walked[index]!];
      if (backwards(from, to)) problems.push(`Tab jumps back from ${from.name} to ${to.name}`);
    }

    // Within a set, the arrow keys reach what Tab passes by.
    const reached = new Set(stops);
    for (const group of new Set(all.filter((control) => !reached.has(control.id) && control.group).map((control) => control.group))) {
      const members = all.filter((other) => other.group === group);
      const entry = members.find((other) => stops.includes(other.id));
      if (!entry) continue;
      // Choosing with the arrows redraws parts of the page, so each set is tried on a fresh one.
      await app.reload();
      await expect(app.getByRole("heading", { level: 1, name: title, exact: true })).toBeVisible();
      await settled(app);
      await controls(app);
      await app.locator(`[data-kb="${entry.id}"]`).focus();
      for (let presses = 0; presses < members.length; presses++) {
        await app.keyboard.press("ArrowRight");
        // The choice and the focus follow in the next moment.
        await app.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
        const now = await focused(app);
        if (now) reached.add(now.id);
      }
    }
    for (const control of all) {
      if (!reached.has(control.id)) problems.push(`not reached with the keyboard: ${control.name}`);
    }

    expect(problems, problems.join("\n")).toEqual([]);
  });

  test(`the ${title} page shows the keyboard in dark mode, and Shift+Tab goes back`, async ({ app, backend }) => {
    await goTo(app, backend, route, title);
    await start(app, "dark");

    const all = await controls(app);
    const { order, problems } = await walk(app, "dark", all.length + 30);

    // And back again, the same way, from the last stop.
    await app.locator(`[data-kb="${order.at(-1)!.id}"]`).focus();
    const back = [order.at(-1)!.name];
    for (let presses = 1; presses < order.length; presses++) {
      await app.keyboard.press("Shift+Tab");
      back.push((await focused(app))?.name ?? "the window");
    }
    expect(back, "Shift+Tab goes back the way Tab came").toEqual(order.map((stop) => stop.name).reverse());

    expect(problems, problems.join("\n")).toEqual([]);
  });
}

test("the first stop on a page skips the sidebar", async ({ app }) => {
  await openPage(app, "Settings");
  await app.reload();
  await expect(app.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
  await app.keyboard.press("Tab");
  const skip = app.getByRole("link", { name: "Skip to content" });
  await expect(skip).toBeFocused();
  await expect(skip).toBeInViewport();
  await app.keyboard.press("Enter");
  await expect(app.getByRole("main")).toBeFocused();
  await app.keyboard.press("Tab");
  expect(await app.evaluate(() => document.querySelector("main")!.contains(document.activeElement))).toBe(true);
  // The page is still the one that was skipped into.
  await expect(app.getByRole("heading", { level: 1, name: "Settings" })).toBeVisible();
});

test("a check that starts by itself does not take the keyboard off Check again", async ({ app }) => {
  await openPage(app, "Diagnostics");
  await settled(app);
  const button = app.getByRole("button", { name: "Check again" });
  // The page's own check is over: coming back would otherwise join it and ask nothing new.
  await expect(button.locator("svg")).not.toHaveClass(/animate-spin/);
  let asked = false;
  let release = () => {};
  const released = new Promise<void>((resolve) => (release = resolve));
  await app.route("**/__cct/call", async (route) => {
    if ((route.request().postDataJSON() as { cmd: string }).cmd !== "diagnostics_run") return route.fallback();
    asked = true;
    await released;
    await route.fallback();
  });
  try {
    await button.focus();
    // Returning to the window reads the files again, while the keyboard is on the button.
    await comeBack(app);
    await expect.poll(() => asked).toBe(true);
    // The spinner shows that the check is under way, and so that the button has seen it.
    await expect(button.locator("svg")).toHaveClass(/animate-spin/);
    await expect(button).toBeFocused();
    await app.keyboard.press("Enter");
    await expect(button).toBeFocused();
  } finally {
    release();
  }
});
