/**
 * Every page, and every form that replaces part of one, without a mouse: Tab reaches each control a mouse can use, the
 * focused control can be seen in light and dark, the order follows the page,
 * nothing holds on to the focus, and Shift+Tab goes back the same way. Light
 * and dark are walked in a test each, so that a large page stays well inside
 * the time a test has.
 */
import type { Page } from "@playwright/test";
import { type Backend, comeBack, expect, openPage, test } from "./fixtures";
import { type Form, forms } from "./forms";
import { goesBack, usableByKeyboard } from "./keyboard";
import { declared, goTo, settled } from "./pages";

test("every page of the registry is walked through here", async ({ app }) => {
  const offered = await app.evaluate(async () => {
    const module = (await import(/* @vite-ignore */ `${location.origin}/src/navigation/pages.ts`)) as { pages: { path: string; title: string }[] };
    return module.pages.map(({ path, title }) => ({ path, title }));
  });
  expect(declared).toEqual(offered);
});

for (const { path: route, title } of declared) {
  test(`the ${title} page can be used with the keyboard alone`, async ({ app, backend }) => {
    await goTo(app, backend, route, title);
    await usableByKeyboard(app, async () => {
      await app.reload();
      await expect(app.getByRole("heading", { level: 1, name: title, exact: true })).toBeVisible();
      await settled(app);
    });
  });

  test(`the ${title} page shows the keyboard in dark mode, and Shift+Tab goes back`, async ({ app, backend }) => {
    await goTo(app, backend, route, title);
    await goesBack(app);
  });
}

/** Loads the app anew and shows a form on it, whatever was left unsaved before. */
async function showAgain(app: Page, backend: Backend, form: Form) {
  await form.restore?.(backend);
  app.once("dialog", (dialog) => void dialog.accept());
  await app.goto("about:blank");
  await app.goto("/");
  await expect(app.getByRole("heading", { level: 1, name: "Overview" })).toBeVisible();
  await form.show(app, backend);
}

// The dialogs among the forms are walked through in keyboard-dialogs.spec.ts.
for (const form of forms.filter((form) => form.part === "main")) {
  test(`${form.name} can be used with the keyboard alone`, async ({ app, backend }) => {
    try {
      await form.show(app, backend);
      await settled(app);
      await usableByKeyboard(app, async () => {
        await showAgain(app, backend, form);
        await settled(app);
      });
    } finally {
      await form.restore?.(backend);
    }
  });

  test(`${form.name} shows the keyboard in dark mode, and Shift+Tab goes back`, async ({ app, backend }) => {
    try {
      await form.show(app, backend);
      await settled(app);
      await goesBack(app);
    } finally {
      await form.restore?.(backend);
    }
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
