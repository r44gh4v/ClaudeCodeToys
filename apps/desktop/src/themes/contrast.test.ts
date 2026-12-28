import { readFileSync } from "node:fs";
import path from "node:path";
import { BOUNDARY_PAIRS, CONTRAST_PAIRS, MINIMUM_BOUNDARY_CONTRAST, contrastWarnings } from "./contrast";
import { themes } from "./registry";

// Read from disk: the test runner hands style sheets to tests empty.
const themeCss = (id: string) => readFileSync(path.join(import.meta.dirname, id, "theme.css"), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");

/** A style sheet split into what always applies and what sits inside `@media (prefers-contrast: more)`. */
function split(css: string): { always: string; moreContrast: string } {
  let always = "";
  let moreContrast = "";
  let rest = css;
  for (;;) {
    const at = rest.indexOf("@media");
    if (at < 0) return { always: always + rest, moreContrast };
    always += rest.slice(0, at);
    let depth = 0;
    let end = rest.indexOf("{", at);
    for (; end < rest.length; end++) {
      if (rest[end] === "{") depth++;
      if (rest[end] === "}" && --depth === 0) break;
    }
    const inner = rest.slice(rest.indexOf("{", at) + 1, end);
    if (rest.slice(at, end).includes("prefers-contrast: more")) moreContrast += inner;
    rest = rest.slice(end + 1);
  }
}

const blocksOf = (css: string) => [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((match) => ({ selector: match[1]!.trim(), body: match[2]! }));

function assign(tokens: Record<string, string>, body: string) {
  for (const declaration of body.split(";")) {
    const at = declaration.indexOf(":");
    const name = declaration.slice(0, at).trim();
    if (at > 0 && name.startsWith("--")) tokens[name] = declaration.slice(at + 1).trim();
  }
}

/** The tokens a theme sets in one mode: its first block, then the mode's own, then those for more contrast if asked. */
function tokensOf(id: string, mode: "light" | "dark", moreContrast = false): Record<string, string> {
  const css = split(themeCss(id));
  const [base, ...rest] = blocksOf(css.always);
  const tokens: Record<string, string> = {};
  assign(tokens, base!.body);
  for (const block of rest) if (block.selector.endsWith(`[data-mode="${mode}"]`)) assign(tokens, block.body);
  if (moreContrast) for (const block of blocksOf(css.moreContrast)) if (block.selector.endsWith(`[data-mode="${mode}"]`)) assign(tokens, block.body);
  return tokens;
}

const looks = themes.flatMap((theme) => theme.modes.flatMap((mode) => [false, true].map((more) => ({ theme: theme.id, mode, more }))));
const lookName = (look: (typeof looks)[number]) => `${look.theme} ${look.mode}${look.more ? ", more contrast" : ""}`;

describe("contrast", () => {
  it("holds for every theme, in both modes, with and without more contrast", () => {
    const found: string[] = [];
    for (const look of looks) {
      const tokens = tokensOf(look.theme, look.mode, look.more);
      expect(Object.keys(tokens).length, lookName(look)).toBeGreaterThan(60);
      for (const warning of contrastWarnings(tokens, look.mode)) found.push(`${lookName(look)}: ${warning.label} ${warning.ratio}`);
      for (const warning of contrastWarnings(tokens, look.mode, BOUNDARY_PAIRS, MINIMUM_BOUNDARY_CONTRAST)) {
        found.push(`${lookName(look)}: ${warning.label} ${warning.ratio}`);
      }
    }
    expect(found).toEqual([]);
  });

  it("is stronger for people who ask for more", () => {
    for (const mode of ["light", "dark"] as const) {
      const usual = tokensOf("standard", mode);
      const more = tokensOf("standard", mode, true);
      for (const name of ["--fg-muted", "--fg-subtle", "--focus", "--line", "--line-strong", "--field-line", "--control-line"]) {
        expect(more[name], `${mode} ${name}`).not.toBe(usual[name]);
        const ratio = (tokens: Record<string, string>) => {
          const found = contrastWarnings(tokens, mode, [{ text: name, background: "--bg-surface", label: name }], 22);
          return found[0]!.ratio;
        };
        expect(ratio(more), `${mode} ${name}`).toBeGreaterThan(ratio(usual));
      }
    }
  });

  it("names the pair that is hard to read, with its ratio", () => {
    const tokens = { ...tokensOf("standard", "light"), "--on-primary": "#666666" };
    const warnings = contrastWarnings(tokens, "light");
    expect(warnings.map((warning) => warning.label)).toEqual(["Text on the filled button", "Text on the filled button under the pointer"]);
    // 2.67 to 1, rounded down so a ratio is never overstated.
    expect(warnings[0]!.ratio).toBeLessThan(3);
  });

  it("sees translucent backgrounds over what they sit on, and skips what cannot be read", () => {
    const light = tokensOf("standard", "light");
    // A nearly see-through hover keeps quieter text readable; a strong dark one does not.
    expect(contrastWarnings({ ...light, "--bg-hover": "rgb(0 0 0 / 0.05)" }, "light")).toEqual([]);
    expect(contrastWarnings({ ...light, "--bg-hover": "rgb(0 0 0 / 0.6)" }, "light").map((w) => w.text)).toContain("--fg-muted");
    expect(contrastWarnings({ ...light, "--fg": "currentcolor" }, "light")).toEqual([]);
    expect(contrastWarnings({}, "dark")).toEqual([]);
  });

  it("only names tokens a theme sets", () => {
    const names = new Set(Object.keys(tokensOf("standard", "light")));
    for (const pair of [...CONTRAST_PAIRS, ...BOUNDARY_PAIRS]) {
      expect(names.has(pair.text), pair.text).toBe(true);
      expect(names.has(pair.background), pair.background).toBe(true);
    }
  });
});
