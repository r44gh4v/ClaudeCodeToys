import { type Rgba, contrastRatio, over, parseColour } from "./colour";

/** `#rrggbb`, without transparency: the form the expected values are written in. */
const toHex = ({ r, g, b }: Rgba) => `#${[r, g, b].map((channel) => Math.round(channel * 255).toString(16).padStart(2, "0")).join("")}`;
const close = (actual: number, expected: number, digits = 2) => expect(actual).toBeCloseTo(expected, digits);

describe("reading colours", () => {
  it("reads hex in every length", () => {
    expect(parseColour("#fff")).toEqual({ r: 1, g: 1, b: 1, a: 1 });
    expect(parseColour("#000000")).toEqual({ r: 0, g: 0, b: 0, a: 1 });
    expect(toHex(parseColour("#1F6F68")!)).toBe("#1f6f68");
    close(parseColour("#00000080")!.a, 128 / 255);
    close(parseColour("#0008")!.a, 136 / 255);
  });

  it("reads rgb and hsl in the space and comma forms", () => {
    expect(toHex(parseColour("rgb(255 0 0)")!)).toBe("#ff0000");
    expect(toHex(parseColour("rgba(0, 128, 255, 0.5)")!)).toBe("#0080ff");
    close(parseColour("rgb(0 0 0 / 0.7)")!.a, 0.7);
    close(parseColour("rgb(0 0 0 / 40%)")!.a, 0.4);
    expect(toHex(parseColour("hsl(120deg 100% 25%)")!)).toBe("#008000");
    expect(toHex(parseColour("hsla(0, 0%, 50%, 1)")!)).toBe("#808080");
    expect(toHex(parseColour("hwb(0 0% 0%)")!)).toBe("#ff0000");
  });

  it("reads oklch, oklab, lab and lch close to what a browser shows", () => {
    // Reference values from the CSS Color 4 conversion code.
    expect(toHex(parseColour("oklch(0.628 0.2577 29.23)")!)).toBe("#ff0000");
    expect(toHex(parseColour("oklch(1 0 0)")!)).toBe("#ffffff");
    expect(toHex(parseColour("oklch(0 0 0)")!)).toBe("#000000");
    expect(toHex(parseColour("oklab(0.5 0 0)")!)).toBe("#636363");
    expect(toHex(parseColour("lab(50% 0 0)")!)).toBe("#777777");
    expect(toHex(parseColour("lch(54.29 106.84 40.85)")!)).toBe("#ff0000");
    close(parseColour("oklch(0.24 0.012 260 / 0.32)")!.a, 0.32);
    expect(parseColour("oklch(48% 0.09 185)")).toEqual(parseColour("oklch(0.48 0.09 185)"));
  });

  it("does not guess at what it cannot read", () => {
    for (const text of ["currentcolor", "red", "#12345", "rgb(1 2)", "oklch(var(--x) 0 0)", "url(x)", "", "rgb(0 0 0 / 1 / 2)"]) {
      expect(parseColour(text), text).toBeNull();
    }
  });
});

describe("contrast", () => {
  it("measures the WCAG ratio", () => {
    close(contrastRatio(parseColour("#000")!, parseColour("#fff")!), 21);
    close(contrastRatio(parseColour("#fff")!, parseColour("#fff")!), 1);
    // The grey that sits just under the 4.5 line on white.
    close(contrastRatio(parseColour("#777777")!, parseColour("#ffffff")!), 4.48);
    close(contrastRatio(parseColour("#767676")!, parseColour("#ffffff")!), 4.54);
  });

  it("sees a translucent colour as it appears over what is under it", () => {
    const veil = over(parseColour("rgb(0 0 0 / 0.5)")!, parseColour("#ffffff")!);
    expect(veil.a).toBe(1);
    expect(toHex(veil)).toBe("#808080");
    expect(over(parseColour("transparent")!, parseColour("#123456")!)).toEqual(parseColour("#123456"));
  });
});
