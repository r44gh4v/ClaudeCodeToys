/**
 * The choices under Appearance on the Settings page that no other journey makes:
 * light or dark, spacing and movement.
 */
import { expect, openPage, test } from "./fixtures";

const system = { theme: "standard", mode: "system", density: "comfortable", face: "geist", motion: "full" };

test("light or dark, spacing and movement apply at once and are remembered", async ({ app, backend }) => {
  await app.emulateMedia({ colorScheme: "light" });
  await openPage(app, "Settings");
  const page = app.locator("html");
  const choose = (group: string, choice: string) => app.getByRole("radiogroup", { name: group }).getByRole("radio", { name: choice }).click();
  try {
    await expect(page).toHaveAttribute("data-mode", "light");
    // "Match system" follows the system while the app is open.
    await app.emulateMedia({ colorScheme: "dark" });
    await expect(page).toHaveAttribute("data-mode", "dark");

    await choose("Light or dark", "Light");
    await expect(page).toHaveAttribute("data-mode", "light");
    await choose("Spacing", "Compact");
    await expect(page).toHaveAttribute("data-density", "compact");
    await app.getByRole("switch", { name: "Less movement" }).click();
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

test("less movement stops what would repeat for ever, such as a loading spinner", async ({ app, backend }) => {
  await openPage(app, "Settings");
  try {
    await app.getByRole("switch", { name: "Less movement" }).click();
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

test("the arrow keys move through a set of choices and choose one, from a single Tab stop", async ({ app, backend }) => {
  await openPage(app, "Settings");
  const group = app.getByRole("radiogroup", { name: "Light or dark" });
  const choices = group.getByRole("radio");
  try {
    await expect(choices.and(app.locator('[tabindex="0"]'))).toHaveCount(1);
    await group.getByRole("radio", { checked: true }).focus();
    await expect(choices.first()).toBeFocused();
    await app.keyboard.press("ArrowRight");
    await expect(choices.nth(1)).toHaveAttribute("aria-checked", "true");
    await expect(choices.nth(1)).toBeFocused();
    await expect(app.locator("html")).toHaveAttribute("data-mode", "light");
    // Round the ends, both ways.
    await app.keyboard.press("ArrowLeft");
    await app.keyboard.press("ArrowUp");
    await expect(choices.last()).toHaveAttribute("aria-checked", "true");
    await expect(choices.last()).toBeFocused();
    await app.keyboard.press("ArrowDown");
    await expect(choices.first()).toBeFocused();
    await app.keyboard.press("Tab");
    expect(await group.evaluate((element) => element.contains(document.activeElement))).toBe(false);
  } finally {
    await backend.call("prefs_set", { key: "appearance", value: system });
  }
});
