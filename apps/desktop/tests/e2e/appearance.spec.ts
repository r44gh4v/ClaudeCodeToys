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
