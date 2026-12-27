import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@/lib/ipc", () => ({ backend: { call: vi.fn() } }));

const { builtInTokens, cssOf, definitionOf, isSafeValue, isUserThemeId } = await import("./user.svelte");

/** A style sheet in the shape a production build gives the theme files: quotes dropped, numbers shortened, and colour fallbacks before an @supports block. */
const BUILT = `
:root{--type-sm:.8125rem;--density:1}
[data-theme=workshop]{--fg:#3b3e45;--brand:#1f6f68;--font-ui:"Geist Variable", system-ui, sans-serif}
@supports (color:lab(0% 0 0)){[data-theme=workshop]{--fg:lab(26.1% -.2 -4.1);--brand:lab(42% -24 -3)}}
[data-theme=workshop][data-mode=dark]{--fg:#eae7e2}
@media (forced-colors:active){:root{--type-sm:2rem}}
[data-theme="toybox"]{--fg:#000;--type-sm:1rem}
[data-theme=toybox] [data-slot=button]:active{--brand:red}
`;

describe("user themes at run time", () => {
  let sheet: HTMLStyleElement | null = null;
  afterEach(() => sheet?.remove());

  it("copies a built-in theme from the loaded style sheets, as the browser applies them", () => {
    sheet = document.createElement("style");
    sheet.textContent = BUILT;
    document.head.append(sheet);
    const names = ["--fg", "--brand", "--font-ui", "--type-sm"];
    expect(builtInTokens("workshop", "light", names)).toEqual({
      "--type-sm": ".8125rem",
      "--fg": "lab(26.1% -.2 -4.1)",
      "--brand": "lab(42% -24 -3)",
      "--font-ui": '"Geist Variable", system-ui, sans-serif',
    });
    // The mode's own block wins; a theme's rule for elements inside it and the
    // forced-colours default are not part of the theme.
    expect(builtInTokens("workshop", "dark", names)["--fg"]).toBe("#eae7e2");
    expect(builtInTokens("toybox", "light", names)).toEqual({ "--type-sm": "1rem", "--fg": "#000" });
  });

  it("writes only values that look checked, under the theme's own selector", () => {
    const css = cssOf({
      id: "harbour",
      tokens: [
        { mode: "light", tokens: { "--fg": "#000", "--brand": "red; } body { background: url(x)", "--font-ui": '"Geist", sans-serif', "body{": "#fff" } },
        { mode: "dark", tokens: { "--fg": "oklch(0.9 0 0 / 0.5)", "--line": "#fff /* } */" } },
      ],
    });
    expect(css).toBe(
      '[data-theme="user:harbour"][data-mode="light"] {\n  --fg: #000;\n  --font-ui: "Geist", sans-serif;\n}\n\n[data-theme="user:harbour"][data-mode="dark"] {\n  --fg: oklch(0.9 0 0 / 0.5);\n}',
    );
    expect(cssOf({ id: '"] body {', tokens: [{ mode: "light", tokens: { "--fg": "#000" } }] })).toBe("");
    for (const bad of ["a;b", "x{", "x}", "@import", "\\75", "a<b", "a!important", "url(x):y", "/* x */"]) expect(isSafeValue(bad), bad).toBe(false);
  });

  it("knows its own ids and describes a theme for the picker", () => {
    expect(isUserThemeId("user:night-shift")).toBe(true);
    for (const id of ["workshop", "user:", "user:Night", "user:../x", 'user:a"]']) expect(isUserThemeId(id), id).toBe(false);
    expect(definitionOf({ id: "dim", name: "Dim", description: "", modes: ["dark"] })).toEqual({
      id: "user:dim",
      name: "Dim",
      description: "A theme of your own.",
      modes: ["dark"],
      defaultMode: "dark",
    });
  });
});
