/**
 * The sidebar: groups that fold, and the drawer that takes its place in a
 * window too narrow for it.
 */
import { expect, test } from "./fixtures";

test("groups fold, and the group of the open page stays open", async ({ app }) => {
  const nav = app.getByRole("navigation", { name: "Main" });
  const group = (name: string) => nav.getByRole("button", { name, exact: true });
  for (const name of ["Configure", "Extend"]) await expect(group(name)).toHaveAttribute("aria-expanded", "true");
  for (const name of ["Workspace", "Insight"]) await expect(group(name)).toHaveAttribute("aria-expanded", "false");
  await expect(nav.getByRole("link", { name: "Projects", exact: true })).toBeHidden();

  await app.evaluate(() => {
    window.location.hash = "#/projects";
  });
  await expect(nav.getByRole("link", { name: "Projects", exact: true })).toBeVisible();
  await expect(group("Workspace")).toHaveAttribute("aria-disabled", "true");
  // Pressing it does not fold it away. It says that it cannot, so the click is forced.
  await group("Workspace").click({ force: true });
  await expect(group("Workspace")).toHaveAttribute("aria-expanded", "true");

  // Another group is folded by hand, and is still folded after a reload.
  await group("Configure").click();
  await expect(group("Configure")).toHaveAttribute("aria-expanded", "false");
  await app.reload();
  await expect(group("Configure")).toHaveAttribute("aria-expanded", "false");
  await expect(group("Workspace")).toHaveAttribute("aria-expanded", "true");
});

test("in a narrow window the pages are a drawer that keeps the focus and gives it back", async ({ app }) => {
  await app.setViewportSize({ width: 960, height: 720 });
  const menu = app.getByRole("button", { name: "Menu", exact: true });
  const drawer = app.getByRole("dialog", { name: "Menu" });
  await expect(app.getByRole("navigation", { name: "Main" })).toHaveCount(0);

  await menu.focus();
  await app.keyboard.press("Enter");
  await expect(drawer).toBeVisible();
  await expect(drawer.getByRole("link", { name: "Overview", exact: true })).toBeFocused();

  // More presses than it has entries: the focus goes round and never leaves.
  const entries = await drawer.locator("a[href], button").count();
  for (let press = 0; press <= entries; press++) {
    await app.keyboard.press("Tab");
    expect(await app.evaluate(() => document.activeElement?.closest('[role="dialog"]') !== null)).toBe(true);
  }

  await app.keyboard.press("Escape");
  await expect(drawer).toHaveCount(0);
  await expect(menu).toBeFocused();

  // Choosing a page closes it.
  await menu.click();
  await drawer.getByRole("link", { name: "Permissions", exact: true }).click();
  await expect(drawer).toHaveCount(0);
  await expect(app.getByRole("heading", { level: 1, name: "Permissions" })).toBeVisible();
});

test("a drawer opened before the saved layout is known gives the focus to the open page when it is", async ({ app }) => {
  let arrive = () => {};
  const arrived = new Promise<void>((resolve) => (arrive = resolve));
  await app.route("**/__cct/call", async (route) => {
    if ((route.request().postDataJSON() as { cmd: string }).cmd === "prefs_all") await arrived;
    await route.fallback();
  });
  await app.setViewportSize({ width: 960, height: 720 });
  await app.reload();
  const menu = app.getByRole("button", { name: "Menu", exact: true });
  await menu.focus();
  await app.keyboard.press("Enter");
  const drawer = app.getByRole("dialog", { name: "Menu" });
  await expect(drawer).toBeFocused();
  arrive();
  await expect(drawer.getByRole("link", { name: "Overview", exact: true })).toBeFocused();
});

test("the drawer of a narrow window offers every page the sidebar does", async ({ app }) => {
  const nav = app.getByRole("navigation", { name: "Main" });
  /** Every entry, with the folded groups opened. */
  const entries = async () => {
    await expect(nav.getByRole("link").first()).toBeVisible();
    const folded = nav.getByRole("button", { expanded: false });
    while ((await folded.count()) > 0) await folded.first().click();
    return nav.getByRole("link").allTextContents();
  };
  const wide = await entries();
  expect(wide.length).toBeGreaterThan(15);

  await app.setViewportSize({ width: 960, height: 720 });
  await app.getByRole("button", { name: "Menu", exact: true }).click();
  await expect(app.getByRole("dialog", { name: "Menu" })).toBeVisible();
  expect(await entries()).toEqual(wide);
});

test("actions with no room beside the title go below the sentence", async ({ app }) => {
  await app.evaluate(() => {
    window.location.hash = "#/mcp";
  });
  const main = app.getByRole("main");
  const action = main.getByRole("button", { name: "Add server" }).first();
  const sentence = main.locator("[data-page-body] header p");
  /** How far the top of the button is below the foot of the sentence. */
  const below = async () => {
    const [button, text] = [await action.boundingBox(), await sentence.boundingBox()];
    return button!.y - (text!.y + text!.height);
  };

  await app.setViewportSize({ width: 480, height: 900 });
  await expect.poll(below).toBeGreaterThan(0);
  await app.setViewportSize({ width: 1440, height: 900 });
  await expect.poll(below).toBeLessThan(0);
});

// The same check as the desktop trial at 200% zoom, which only runs on Windows.
test("at 640 by 410, a window at 200% zoom, every control of three pages can be reached", async ({ app }) => {
  await app.setViewportSize({ width: 640, height: 410 });
  for (const title of ["Claude settings", "Permissions", "MCP servers"]) {
    await app.getByRole("button", { name: "Menu", exact: true }).click();
    await app.getByRole("dialog", { name: "Menu" }).getByRole("link", { name: title, exact: true }).click();
    await expect(app.getByRole("dialog")).toHaveCount(0);
    await expect(app.getByRole("heading", { level: 1, name: title, exact: true })).toBeVisible();
    await expect(app.locator('main [role="status"][aria-label^="Loading"]')).toHaveCount(0);
    const hidden = await app.evaluate(() => {
      const controls = document.querySelectorAll("main :is(a[href], button, input:not([type=hidden], [type=file]), textarea, select, [role=switch], [role=radio])");
      return [...controls]
        .filter((control): control is HTMLElement => control.getClientRects().length > 0 && !(control as HTMLButtonElement).disabled)
        .filter((control) => {
          control.scrollIntoView({ block: "center", inline: "center" });
          const box = control.getBoundingClientRect();
          const at = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
          return !(at && (control.contains(at) || at.contains(control) || at.closest("label")?.control === control));
        })
        .map((control) => (control.getAttribute("aria-label") ?? control.textContent ?? control.tagName).trim().slice(0, 60));
    });
    expect(hidden, `out of reach on ${title}`).toEqual([]);
  }
});
