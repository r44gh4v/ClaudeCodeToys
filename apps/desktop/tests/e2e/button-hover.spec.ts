/**
 * A button under the pointer must stay as readable as at rest.
 *
 * Buttons of every variant are built exactly as the design system builds
 * them, put on the app's three background levels, hovered with the real
 * pointer and measured: the label against what is really behind it, every
 * layer composited. This runs in every theme the stylesheets define and in
 * both modes, so a theme added later is checked without changing this file.
 * axe sees only resting colours, which is why this is a separate test.
 *
 * The buttons of a confirm dialog are vendored components of their own, so
 * a real dialog is opened and its two buttons are measured the same way.
 */
import type { Locator, Page } from "@playwright/test";
import { expect, openPage, test } from "./fixtures";

const VARIANTS = ["default", "secondary", "outline", "ghost", "destructive", "link"];
const BACKDROPS = ["--bg-app", "--bg-sheet", "--bg-surface", "--bg-raised"];
const MINIMUM = 4.5;

/** Hovers a button with the real pointer and measures its label against what is painted behind it. */
async function measureHovered(button: Locator) {
  await button.hover();
  return button.evaluate((button) => {
    const canvas = document.createElement("canvas");
    canvas.width = 1;
    canvas.height = 1;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) return { error: "no canvas" };
    const paint = (color: string): string | null => {
      context.fillStyle = "#010203";
      context.fillStyle = color;
      if (context.fillStyle === "#010203" && color !== "#010203") return `the canvas could not read ${color}`;
      context.fillRect(0, 0, 1, 1);
      return null;
    };
    const pixel = () => Array.from(context.getImageData(0, 0, 1, 1).data.slice(0, 3));

    // What is behind the label: every background from the page down to the button.
    const chain: Element[] = [];
    for (let element: Element | null = button; element; element = element.parentElement) chain.unshift(element);
    // A background image is understood when it is one flat colour (a tint laid over the fill).
    const flatImage = (image: string): string | null | undefined => {
      if (image === "none") return null;
      const inner = /^linear-gradient\((.*)\)$/.exec(image)?.[1];
      if (!inner) return undefined;
      const stops: string[] = [];
      let depth = 0;
      let start = 0;
      for (let index = 0; index < inner.length; index += 1) {
        if (inner[index] === "(") depth += 1;
        if (inner[index] === ")") depth -= 1;
        if (inner[index] === "," && depth === 0) {
          stops.push(inner.slice(start, index).trim());
          start = index + 1;
        }
      }
      stops.push(inner.slice(start).trim());
      return stops.every((stop) => stop === stops[0]) ? stops[0] : undefined;
    };
    paint("#ffffff");
    for (const element of chain) {
      const style = getComputedStyle(element);
      const problem = paint(style.backgroundColor);
      if (problem) return { error: problem };
      const image = flatImage(style.backgroundImage);
      if (image === undefined) return { error: `cannot measure the background ${style.backgroundImage}` };
      if (image !== null) {
        const imageProblem = paint(image);
        if (imageProblem) return { error: imageProblem };
      }
    }
    const back = pixel();
    const problem = paint(getComputedStyle(button).color);
    if (problem) return { error: problem };
    const front = pixel();

    const luminance = (rgb: number[]) => {
      const [r = 0, g = 0, b = 0] = rgb.map((channel) => {
        const value = channel / 255;
        return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const light = Math.max(luminance(back), luminance(front));
    const dark = Math.min(luminance(back), luminance(front));
    return { hovered: button.matches(":hover"), ratio: (light + 0.05) / (dark + 0.05), back, front };
  });
}

/** Switches the look and waits until it is painted. */
async function setLook(app: Page, theme: string | undefined, mode: string | undefined): Promise<void> {
  await app.evaluate(
    async ({ theme, mode }) => {
      document.documentElement.dataset.theme = theme;
      document.documentElement.dataset.mode = mode;
      await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    },
    { theme, mode },
  );
}

test("button labels keep 4.5:1 contrast under the pointer in every theme and mode", async ({ app }) => {
  test.setTimeout(3 * 60_000);

  // Probes on each background level, built from the design system's own variants.
  const themes = await app.evaluate(
    async ({ variants, backdrops }) => {
      const url = "/src/design-system/index.ts";
      const system = (await import(/* @vite-ignore */ url)) as { buttonVariants: (options: { variant: string }) => string };
      const host = document.createElement("div");
      host.id = "hover-probes";
      for (const backdrop of backdrops) {
        const row = document.createElement("div");
        row.style.cssText = `display:flex;gap:12px;padding:12px;background:var(${backdrop})`;
        for (const variant of variants) {
          const button = document.createElement("button");
          button.type = "button";
          button.dataset.slot = "button";
          button.dataset.probe = `${variant} on ${backdrop}`;
          button.className = system.buttonVariants({ variant });
          button.textContent = `Sample ${variant}`;
          row.append(button);
        }
        host.append(row);
      }
      const body = document.querySelector("[data-page-body]") ?? document.querySelector("main");
      body?.prepend(host);

      // A colour caught half-way through a transition is not one a reader sees for long.
      const still = document.createElement("style");
      still.textContent = "*, *::before, *::after { transition: none !important; animation: none !important; }";
      document.head.append(still);

      // Every theme a stylesheet defines.
      const found = new Set<string>();
      const visit = (rules: CSSRuleList) => {
        for (const rule of Array.from(rules)) {
          if (rule instanceof CSSStyleRule) for (const match of rule.selectorText.matchAll(/\[data-theme="([^"]+)"\]/g)) if (match[1]) found.add(match[1]);
          if ("cssRules" in rule) visit((rule as CSSGroupingRule).cssRules);
        }
      };
      for (const sheet of Array.from(document.styleSheets)) {
        try {
          visit(sheet.cssRules);
        } catch {
          // A sheet from another origin cannot be read; the app has none.
        }
      }
      return [...found].sort();
    },
    { variants: VARIANTS, backdrops: BACKDROPS },
  );
  expect(themes.length, "no theme found in the stylesheets").toBeGreaterThan(0);

  const before = await app.evaluate(() => ({ theme: document.documentElement.dataset.theme, mode: document.documentElement.dataset.mode }));
  const probes = app.locator("#hover-probes [data-probe]");
  await expect(probes).toHaveCount(VARIANTS.length * BACKDROPS.length);
  const failures: string[] = [];
  let measured = 0;

  /** Every button of `buttons`, hovered in every theme and both modes. */
  const measureEveryLook = async (buttons: Locator) => {
    const count = await buttons.count();
    for (const theme of themes) {
      for (const mode of ["light", "dark"]) {
        await setLook(app, theme, mode);
        for (let index = 0; index < count; index += 1) {
          const button = buttons.nth(index);
          // The theme can change sizes, so the pointer moves after the theme is set.
          const result = await measureHovered(button);
          const label = (await button.getAttribute("data-probe")) ?? `dialog button "${(await button.innerText()).trim()}"`;
          const name = `${theme}/${mode}: ${label}`;
          if ("error" in result) {
            failures.push(`${name}: ${result.error}`);
          } else if (!result.hovered) {
            failures.push(`${name}: the pointer did not reach the button`);
          } else {
            measured += 1;
            if (result.ratio < MINIMUM) failures.push(`${name}: ${result.ratio.toFixed(2)}:1 (text rgb ${result.front.join(",")} on ${result.back.join(",")})`);
          }
        }
      }
    }
  };

  await measureEveryLook(probes);
  await app.evaluate(() => document.getElementById("hover-probes")?.remove());

  // A real confirm dialog. Its filled and outline buttons are not the Button component.
  await setLook(app, before.theme, before.mode);
  await openPage(app, "Projects");
  await app.getByRole("button", { name: /^More for / }).first().click();
  await app.getByRole("menuitem", { name: "Remove from the list" }).click();
  const dialogButtons = app.getByRole("alertdialog").getByRole("button");
  await expect(dialogButtons).toHaveCount(2);
  await measureEveryLook(dialogButtons);
  await setLook(app, before.theme, before.mode);
  await app.getByRole("alertdialog").getByRole("button", { name: "Keep it" }).click();

  expect(failures, failures.join("\n")).toEqual([]);
  expect(measured).toBe(themes.length * 2 * (VARIANTS.length * BACKDROPS.length + 2));
});

test("the filled button steps to its own hover colour, and a link button stays a link", async ({ app }) => {
  await app.addStyleTag({ content: "*, *::before, *::after { transition: none !important; animation: none !important; }" });
  await app.evaluate(async () => {
    const url = "/src/design-system/index.ts";
    const system = (await import(/* @vite-ignore */ url)) as { buttonVariants: (options: { variant: string }) => string };
    for (const variant of ["default", "link"]) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = system.buttonVariants({ variant });
      button.textContent = `Sample ${variant}`;
      document.querySelector("[data-page-body]")?.prepend(button);
    }
  });
  /** A token as the browser writes a computed colour. */
  const token = (name: string) =>
    app.evaluate((name) => {
      const sample = document.createElement("span");
      sample.style.color = `var(${name})`;
      document.body.append(sample);
      const value = getComputedStyle(sample).color;
      sample.remove();
      return value;
    }, name);

  const filled = app.getByRole("button", { name: "Sample default" });
  await expect(filled).toHaveCSS("background-color", await token("--primary"));
  await filled.hover();
  await expect(filled).toHaveCSS("background-color", await token("--primary-hover"));
  await expect(app.getByRole("button", { name: "Sample link" })).toHaveCSS("color", await token("--brand-fg"));
});
