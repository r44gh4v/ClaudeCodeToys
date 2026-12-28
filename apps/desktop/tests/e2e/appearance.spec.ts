/**
 * The choices on the Appearance page that no other journey makes: light or
 * dark, density and motion.
 */
import { expect, openPage, test } from "./fixtures";

const system = { theme: "workshop", mode: "system", density: "comfortable", motion: "full" };

test("light or dark, density and motion apply at once and are remembered", async ({ app, backend }) => {
  await app.emulateMedia({ colorScheme: "light" });
  await openPage(app, "Appearance");
  const page = app.locator("html");
  const choose = (group: string, choice: string) => app.getByRole("radiogroup", { name: group }).getByRole("radio", { name: choice }).click();
  try {
    await expect(page).toHaveAttribute("data-mode", "light");
    // "Match system" follows the system while the app is open.
    await app.emulateMedia({ colorScheme: "dark" });
    await expect(page).toHaveAttribute("data-mode", "dark");

    await choose("Light or dark", "Light");
    await expect(page).toHaveAttribute("data-mode", "light");
    await choose("Density", "Compact");
    await expect(page).toHaveAttribute("data-density", "compact");
    await choose("Animation", "Reduced");
    await expect(page).toHaveAttribute("data-motion", "reduced");

    await app.reload();
    await expect(page).toHaveAttribute("data-mode", "light");
    await expect(page).toHaveAttribute("data-density", "compact");
    await expect(page).toHaveAttribute("data-motion", "reduced");

    await app.keyboard.press("Control+Shift+L");
    await expect(page).toHaveAttribute("data-mode", "dark");
  } finally {
    await backend.call("prefs_set", { key: "appearance", value: system });
  }
});

test("reduced animation stops what would repeat for ever, such as a loading spinner", async ({ app, backend }) => {
  await openPage(app, "Appearance");
  try {
    await app.getByRole("radiogroup", { name: "Animation" }).getByRole("radio", { name: "Reduced" }).click();
    await expect(app.locator("html")).toHaveAttribute("data-motion", "reduced");
    const animation = await app.evaluate(() => {
      const spinner = document.body.appendChild(document.createElement("div"));
      spinner.style.animation = "turn 1s linear infinite";
      const style = getComputedStyle(spinner);
      const seen = { duration: style.animationDuration, times: style.animationIterationCount };
      spinner.remove();
      return seen;
    });
    // Cut short but still repeating, it would flicker instead of standing still.
    expect(animation).toEqual({ duration: "1e-05s", times: "1" });
  } finally {
    await backend.call("prefs_set", { key: "appearance", value: system });
  }
});

test("the arrow keys move through the themes and choose one, from a single Tab stop", async ({ app, backend }) => {
  await openPage(app, "Appearance");
  const themes = app.getByRole("radiogroup", { name: "Theme" }).getByRole("radio");
  const chosen = app.getByRole("radiogroup", { name: "Theme" }).getByRole("radio", { checked: true });
  try {
    await expect(themes.first()).toHaveAttribute("aria-checked", "true");
    await expect(themes.and(app.locator('[tabindex="0"]'))).toHaveCount(1);
    await chosen.focus();
    await app.keyboard.press("ArrowRight");
    await expect(themes.nth(1)).toHaveAttribute("aria-checked", "true");
    await expect(themes.nth(1)).toBeFocused();
    await expect(app.locator("html")).toHaveAttribute("data-theme", "toybox");
    // Round the ends, both ways.
    await app.keyboard.press("ArrowLeft");
    await app.keyboard.press("ArrowUp");
    await expect(themes.last()).toHaveAttribute("aria-checked", "true");
    await expect(themes.last()).toBeFocused();
    await app.keyboard.press("ArrowDown");
    await expect(themes.first()).toBeFocused();
    await app.keyboard.press("Tab");
    expect(await app.getByRole("radiogroup", { name: "Theme" }).evaluate((group) => group.contains(document.activeElement))).toBe(false);
  } finally {
    await backend.call("prefs_set", { key: "appearance", value: system });
  }
});
