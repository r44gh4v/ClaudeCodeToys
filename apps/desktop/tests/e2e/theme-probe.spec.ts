/**
 * A different look must stay a matter of themes/ only.
 *
 * probe/theme.css assigns every token a value of its own: loud colours,
 * square corners, a serif typeface, other sizes. With it applied, nothing on
 * any page may still show a colour, corner radius, typeface or shadow of the
 * standard theme. What does took its value from somewhere other than a token.
 */
import fs from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";
import { expect, test } from "./fixtures";

const probe = fs.readFileSync(path.resolve(import.meta.dirname, "probe/theme.css"), "utf8");

/** What the standard theme paints with, as the browser writes computed values. */
interface Signature {
  colours: string[];
  radii: string[];
  fonts: string[];
  shadows: string[];
}

/** Reads the standard theme's values, both modes and both typefaces, off the running app. */
function signatureOf(page: Page): Promise<Signature> {
  return page.evaluate(async () => {
    const root = document.documentElement;
    const before = { mode: root.dataset.mode, face: root.dataset.face };
    const names = new Set<string>();
    const visit = (rules: CSSRuleList) => {
      for (const rule of Array.from(rules)) {
        if (rule instanceof CSSStyleRule && rule.selectorText.includes('[data-theme="standard"]')) {
          for (const name of Array.from(rule.style)) if (name.startsWith("--")) names.add(name);
        }
        if ("cssRules" in rule) visit((rule as CSSGroupingRule).cssRules);
      }
    };
    for (const sheet of Array.from(document.styleSheets)) visit(sheet.cssRules);

    const sample = document.createElement("div");
    document.body.append(sample);
    const read = (property: "color" | "boxShadow" | "borderTopLeftRadius", value: string) => {
      sample.style[property] = "";
      sample.style[property] = value;
      return sample.style[property] ? getComputedStyle(sample)[property] : null;
    };
    const colours = new Set<string>();
    const radii = new Set<string>();
    const fonts = new Set<string>();
    const shadows = new Set<string>();
    for (const mode of ["light", "dark"]) {
      for (const face of ["geist", "system"]) {
        root.dataset.mode = mode;
        root.dataset.face = face;
        for (const name of names) {
          const value = getComputedStyle(root).getPropertyValue(name).trim();
          if (name.startsWith("--font-")) fonts.add(value.split(",")[0]!.replace(/["']/g, "").trim());
          else if (name.startsWith("--shape-")) {
            // The radius scale is made of these: half and three quarters for small parts, 1.4 times for large ones.
            for (const factor of [0.5, 0.75, 1, 1.4]) radii.add(read("borderTopLeftRadius", `calc(${value} * ${factor})`)!);
          } else if (CSS.supports("color", value)) colours.add(read("color", value)!);
          else if (CSS.supports("box-shadow", value)) shadows.add(read("boxShadow", value)!);
        }
      }
    }
    sample.remove();
    root.dataset.mode = before.mode;
    root.dataset.face = before.face;
    return { colours: [...colours], radii: [...radii], fonts: [...fonts], shadows: [...shadows] };
  });
}

/** Every visible part of the window that shows something of the signature, described once each. */
function standardPartsOf(page: Page, signature: Signature): Promise<string[]> {
  return page.evaluate((signature) => {
    const colours = new Set(signature.colours);
    const radii = new Set(signature.radii);
    /** The layers of a box-shadow list: commas outside brackets. */
    const layers = (value: string) => value.split(/,(?![^(]*\))/).map((layer) => layer.trim());
    const shadows = new Set(signature.shadows.flatMap(layers));
    const found = new Set<string>();

    const describe = (element: Element, pseudo: string) => {
      const slot = element.getAttribute("data-slot");
      const classes = (element.getAttribute("class") ?? "").split(/\s+/).slice(0, 4).join(".");
      return `${element.tagName.toLowerCase()}${slot ? `[${slot}]` : ""}${classes ? `.${classes}` : ""}${pseudo}`;
    };

    const shown = (element: Element) => {
      const box = element.getBoundingClientRect();
      // What only a screen reader meets is a single clipped pixel.
      if (box.width <= 1 || box.height <= 1) return false;
      for (let at: Element | null = element; at; at = at.parentElement) {
        const style = getComputedStyle(at);
        if (style.visibility === "hidden" || style.display === "none" || style.opacity === "0") return false;
      }
      return true;
    };

    for (const element of [document.documentElement, ...Array.from(document.querySelectorAll("body, body *"))]) {
      if (element !== document.documentElement && !shown(element)) continue;
      for (const pseudo of ["", "::before", "::after"]) {
        const style = getComputedStyle(element, pseudo || null);
        if (pseudo && (style.content === "none" || style.content === "normal")) continue;
        const report = (what: string, value: string) => found.add(`${describe(element, pseudo)}: ${what} ${value}`);
        const colour = (what: string, value: string) => {
          if (colours.has(value)) report(what, value);
        };

        const writes = pseudo !== "" || element.matches("input, textarea, svg") || Array.from(element.childNodes).some((node) => node.nodeType === Node.TEXT_NODE && node.textContent!.trim() !== "");
        if (writes) {
          colour("text colour", style.color);
          const family = style.fontFamily.split(",")[0]!.replace(/["']/g, "").trim();
          if (signature.fonts.includes(family)) report("typeface", family);
        }
        colour("background", style.backgroundColor);
        for (const value of colours) if (style.backgroundImage.includes(value)) report("background image", value);
        for (const side of ["Top", "Right", "Bottom", "Left"] as const) {
          if (style[`border${side}Width`] !== "0px" && style[`border${side}Style`] !== "none") colour(`border colour`, style[`border${side}Color`]);
        }
        if (style.outlineStyle !== "none" && style.outlineWidth !== "0px") colour("outline colour", style.outlineColor);
        if (element instanceof SVGElement) {
          colour("fill", style.fill);
          colour("stroke", style.stroke);
        }
        for (const corner of ["TopLeft", "TopRight", "BottomRight", "BottomLeft"] as const) {
          const radius = style[`border${corner}Radius`];
          if (radius !== "0px" && radii.has(radius)) report("corner radius", radius);
        }
        if (style.boxShadow !== "none") {
          for (const layer of layers(style.boxShadow)) if (shadows.has(layer)) report("shadow", layer);
        }
      }
    }
    return [...found];
  }, signature);
}

test("a look with its own value for every token leaves nothing of the standard theme on any page", async ({ app, backend }) => {
  test.setTimeout(3 * 60_000);

  // With a project chosen, so that the project's own parts are on the pages too.
  const projects = await backend.call<{ id: string }[]>("projects_list", { environment: "host" });
  await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: projects[0]?.id }, advanced: false } });
  await app.reload();
  await expect(app.getByRole("heading", { level: 1, name: "Overview" })).toBeVisible();

  const pages = await app.evaluate(async () => {
    const url = "/src/navigation/pages.ts";
    const registry = (await import(/* @vite-ignore */ url)) as { pages: { path: string }[] };
    return registry.pages.map((page) => page.path);
  });
  expect(pages.length).toBeGreaterThanOrEqual(17);

  const signature = await signatureOf(app);
  expect(signature.colours.length).toBeGreaterThan(40);
  expect(signature.fonts).toContain("Geist Variable");

  // The check has to be able to see the standard theme, or passing would mean nothing.
  expect((await standardPartsOf(app, signature)).length).toBeGreaterThan(20);

  await app.addStyleTag({ content: `${probe}\n*, *::before, *::after { transition: none !important; animation: none !important; }` });
  await app.evaluate(() => {
    document.documentElement.dataset.theme = "probe";
  });
  await expect(app.locator("body")).toHaveCSS("background-color", "rgb(255, 0, 255)");

  const found = new Map<string, string[]>();
  for (const route of pages) {
    await app.evaluate((route) => {
      window.location.hash = `#/${route}`;
    }, route);
    await expect(app.getByRole("main").getByRole("heading", { level: 1 })).toBeVisible();
    await app.waitForLoadState("networkidle");
    await app.mouse.move(0, 0);
    for (const part of await standardPartsOf(app, signature)) found.set(part, [...(found.get(part) ?? []), route || "overview"]);
  }

  const report = [...found].map(([part, routes]) => `${part} (${routes.slice(0, 3).join(", ")})`);
  expect(report, report.join("\n")).toEqual([]);
});
