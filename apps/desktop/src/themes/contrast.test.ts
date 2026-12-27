import { readFileSync } from "node:fs";
import path from "node:path";
import { CONTRAST_PAIRS, contrastWarnings } from "./contrast";

// Read from disk: the test runner hands style sheets to tests empty.
const themeCss = (id: string) => readFileSync(path.join(import.meta.dirname, id, "theme.css"), "utf8");
const workshopCss = themeCss("workshop");
const toyboxCss = themeCss("toybox");
const terminalCss = themeCss("terminal");
const contrastCss = themeCss("contrast");

/** The tokens a built-in theme sets in one mode: its first block, then the mode's own. */
function tokensOf(css: string, mode: "light" | "dark"): Record<string, string> {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const blocks = [...text.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((match) => ({ selector: match[1]!.trim(), body: match[2]! }));
  const tokens: Record<string, string> = {};
  const apply = (body: string) => {
    for (const declaration of body.split(";")) {
      const at = declaration.indexOf(":");
      const name = declaration.slice(0, at).trim();
      if (at > 0 && name.startsWith("--")) tokens[name] = declaration.slice(at + 1).trim();
    }
  };
  apply(blocks[0]!.body);
  for (const block of blocks.slice(1)) if (block.selector.endsWith(`[data-mode="${mode}"]`)) apply(block.body);
  return tokens;
}

describe("contrast warnings", () => {
  it("are silent for every built-in theme in both modes", () => {
    const found: string[] = [];
    for (const [name, css] of Object.entries({ workshop: workshopCss, toybox: toyboxCss, terminal: terminalCss, contrast: contrastCss })) {
      for (const mode of ["light", "dark"] as const) {
        const tokens = tokensOf(css, mode);
        expect(Object.keys(tokens).length, `${name} ${mode}`).toBeGreaterThan(40);
        for (const warning of contrastWarnings(tokens, mode)) found.push(`${name} ${mode}: ${warning.label} ${warning.ratio}`);
      }
    }
    expect(found).toEqual([]);
  });

  it("name the pair that is hard to read, with its ratio", () => {
    const tokens = { ...tokensOf(workshopCss, "light"), "--fg-muted": "#aaaaaa" };
    const warnings = contrastWarnings(tokens, "light");
    expect(warnings.map((warning) => warning.label)).toEqual([
      "Quieter text on the page background",
      "Quieter text on panels",
      "Quieter text under the pointer",
      "Quieter text on a selected row",
    ]);
    // 2.28 to 1, rounded down so a ratio is never overstated.
    expect(warnings[1]!.ratio).toBe(2.2);
  });

  it("see translucent backgrounds over the panels, and skip what cannot be read", () => {
    const light = tokensOf(workshopCss, "light");
    // A nearly see-through hover keeps quieter text readable; a strong dark one does not.
    expect(contrastWarnings({ ...light, "--bg-hover": "rgb(0 0 0 / 0.05)" }, "light")).toEqual([]);
    expect(contrastWarnings({ ...light, "--bg-hover": "rgb(0 0 0 / 0.6)" }, "light").map((w) => w.text)).toContain("--fg-muted");
    expect(contrastWarnings({ ...light, "--fg": "currentcolor" }, "light")).toEqual([]);
    expect(contrastWarnings({}, "dark")).toEqual([]);
  });

  it("only name tokens a theme sets", () => {
    const names = new Set(Object.keys(tokensOf(workshopCss, "light")));
    for (const pair of CONTRAST_PAIRS) {
      expect(names.has(pair.text), pair.text).toBe(true);
      expect(names.has(pair.background), pair.background).toBe(true);
    }
  });
});
