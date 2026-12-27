/**
 * Colours as numbers: reading the CSS colour forms the themes use, mixing a
 * translucent colour over another, and the contrast ratio between two.
 *
 * Pure functions. The ratio is the one WCAG 2 defines: (L1 + 0.05) / (L2 + 0.05)
 * over relative luminance. Colours outside sRGB (possible with oklch) are
 * clipped to it, as a screen would show them, before measuring.
 */

/** A colour in sRGB, each channel and alpha from 0 to 1. */
export interface Rgba {
  r: number;
  g: number;
  b: number;
  a: number;
}

const clamp = (value: number, low = 0, high = 1) => Math.min(high, Math.max(low, value));

/** Linear light to the sRGB curve. */
function encode(linear: number): number {
  const c = clamp(linear);
  return c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055;
}

/** The sRGB curve to linear light. */
function decode(channel: number): number {
  return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
}

/** A number, a percentage of `full`, an angle in degrees, or `none` (zero). */
function amount(part: string, full = 1): number | null {
  if (part === "none") return 0;
  const match = /^([+-]?(?:\d+\.?\d*|\.\d+))(%|deg|rad|grad|turn)?$/.exec(part);
  if (!match) return null;
  const value = Number(match[1]);
  switch (match[2]) {
    case "%":
      return (value / 100) * full;
    case "rad":
      return (value * 180) / Math.PI;
    case "grad":
      return value * 0.9;
    case "turn":
      return value * 360;
    default:
      return value;
  }
}

function fromLinear(r: number, g: number, b: number, a: number): Rgba {
  return { r: encode(r), g: encode(g), b: encode(b), a: clamp(a) };
}

function oklabToRgba(l: number, a: number, b: number, alpha: number): Rgba {
  const l_ = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m_ = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s_ = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return fromLinear(
    4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
    -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
    -0.0041960863 * l_ - 0.7034186147 * m_ + 1.707614701 * s_,
    alpha,
  );
}

/** CIE Lab (D50, as CSS defines lab()) to sRGB, through XYZ and a Bradford adaptation to D65. */
function labToRgba(l: number, a: number, b: number, alpha: number): Rgba {
  const kappa = 24389 / 27;
  const epsilon = 216 / 24389;
  const fy = (l + 16) / 116;
  const fx = fy + a / 500;
  const fz = fy - b / 200;
  const x = (fx ** 3 > epsilon ? fx ** 3 : (116 * fx - 16) / kappa) * 0.3457 / 0.3585;
  const y = l > kappa * epsilon ? fy ** 3 : l / kappa;
  const z = (fz ** 3 > epsilon ? fz ** 3 : (116 * fz - 16) / kappa) * (1 - 0.3457 - 0.3585) / 0.3585;
  const x65 = 0.955473421488075 * x - 0.02309845494876471 * y + 0.06325924320057072 * z;
  const y65 = -0.0283697093338637 * x + 1.0099953980813041 * y + 0.021041441191917323 * z;
  const z65 = 0.012314014864481998 * x - 0.020507649298898964 * y + 1.330365926242124 * z;
  return fromLinear(
    3.2409699419045226 * x65 - 1.537383177570094 * y65 - 0.4986107602930034 * z65,
    -0.9692436362808796 * x65 + 1.8759675015077202 * y65 + 0.04155505740717559 * z65,
    0.05563007969699366 * x65 - 0.20397695888897652 * y65 + 1.0569715142428786 * z65,
    alpha,
  );
}

function hslToRgba(h: number, s: number, l: number, alpha: number): Rgba {
  const hue = (((h % 360) + 360) % 360) / 30;
  const k = (n: number) => (n + hue) % 12;
  const chroma = clamp(s) * Math.min(clamp(l), 1 - clamp(l));
  const f = (n: number) => clamp(l) - chroma * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1));
  return { r: f(0), g: f(8), b: f(4), a: clamp(alpha) };
}

function hwbToRgba(h: number, w: number, black: number, alpha: number): Rgba {
  if (w + black >= 1) {
    const grey = w / (w + black);
    return { r: grey, g: grey, b: grey, a: clamp(alpha) };
  }
  const pure = hslToRgba(h, 1, 0.5, alpha);
  const mix = (c: number) => c * (1 - w - black) + w;
  return { r: mix(pure.r), g: mix(pure.g), b: mix(pure.b), a: clamp(alpha) };
}

/**
 * Reads a CSS colour: `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `hsl()`,
 * `hwb()`, `lab()`, `lch()`, `oklab()`, `oklch()`, and `transparent`, `black`,
 * `white`. Anything else, including `currentcolor`, is `null`.
 */
export function parseColour(text: string): Rgba | null {
  const value = text.trim().toLowerCase();
  if (value === "transparent") return { r: 0, g: 0, b: 0, a: 0 };
  if (value === "black") return { r: 0, g: 0, b: 0, a: 1 };
  if (value === "white") return { r: 1, g: 1, b: 1, a: 1 };

  const hex = /^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/.exec(value)?.[1];
  if (hex) {
    const full = hex.length <= 4 ? [...hex].map((digit) => digit + digit).join("") : hex;
    const byte = (index: number) => parseInt(full.slice(index * 2, index * 2 + 2), 16) / 255;
    return { r: byte(0), g: byte(1), b: byte(2), a: full.length === 8 ? byte(3) : 1 };
  }

  const call = /^([a-z]+)\(([^()]*)\)$/.exec(value);
  if (!call) return null;
  const [, name, inner = ""] = call;
  const [main = "", alphaPart] = inner.split("/").map((part) => part.trim());
  let parts = main.split(/[\s,]+/).filter(Boolean);
  let alphaText = alphaPart;
  // The comma form puts alpha fourth: rgba(10, 20, 30, 0.5).
  if (alphaText === undefined && parts.length === 4) {
    alphaText = parts[3];
    parts = parts.slice(0, 3);
  }
  if (parts.length !== 3 || inner.split("/").length > 2) return null;
  const alpha = alphaText === undefined ? 1 : amount(alphaText);
  if (alpha === null) return null;

  switch (name) {
    case "rgb":
    case "rgba": {
      const channels = parts.map((part) => amount(part, 255));
      if (channels.some((channel) => channel === null)) return null;
      const [r, g, b] = channels as number[];
      return { r: clamp(r! / 255), g: clamp(g! / 255), b: clamp(b! / 255), a: clamp(alpha) };
    }
    case "hsl":
    case "hsla":
    case "hwb": {
      const h = amount(parts[0]!);
      const second = amount(parts[1]!, 100);
      const third = amount(parts[2]!, 100);
      if (h === null || second === null || third === null) return null;
      return name === "hwb" ? hwbToRgba(h, second / 100, third / 100, alpha) : hslToRgba(h, second / 100, third / 100, alpha);
    }
    case "lab":
    case "lch": {
      const l = amount(parts[0]!, 100);
      const second = amount(parts[1]!, name === "lab" ? 125 : 150);
      const third = amount(parts[2]!, 125);
      if (l === null || second === null || third === null) return null;
      if (name === "lab") return labToRgba(l, second, third, alpha);
      const hue = (third * Math.PI) / 180;
      return labToRgba(l, second * Math.cos(hue), second * Math.sin(hue), alpha);
    }
    case "oklab":
    case "oklch": {
      const l = amount(parts[0]!, 1);
      const second = amount(parts[1]!, 0.4);
      const third = amount(parts[2]!, 0.4);
      if (l === null || second === null || third === null) return null;
      if (name === "oklab") return oklabToRgba(l, second, third, alpha);
      const hue = (third * Math.PI) / 180;
      return oklabToRgba(l, second * Math.cos(hue), second * Math.sin(hue), alpha);
    }
    default:
      return null;
  }
}

/** A translucent colour over another, as the screen shows it. */
export function over(top: Rgba, bottom: Rgba): Rgba {
  const a = top.a + bottom.a * (1 - top.a);
  if (a === 0) return { r: 0, g: 0, b: 0, a: 0 };
  const mix = (t: number, b: number) => (t * top.a + b * bottom.a * (1 - top.a)) / a;
  return { r: mix(top.r, bottom.r), g: mix(top.g, bottom.g), b: mix(top.b, bottom.b), a };
}

/** Relative luminance, from 0 for black to 1 for white. Alpha is ignored. */
export function luminance(colour: Rgba): number {
  return 0.2126 * decode(colour.r) + 0.7152 * decode(colour.g) + 0.0722 * decode(colour.b);
}

/** The contrast ratio of two opaque colours, from 1 to 21. */
export function contrastRatio(first: Rgba, second: Rgba): number {
  const [light, dark] = [luminance(first), luminance(second)].sort((a, b) => b - a) as [number, number];
  return (light + 0.05) / (dark + 0.05);
}

/** `#rrggbb`, for a colour picker, which knows no transparency. */
export function toHex(colour: Rgba): string {
  const byte = (channel: number) => Math.round(clamp(channel) * 255).toString(16).padStart(2, "0");
  return `#${byte(colour.r)}${byte(colour.g)}${byte(colour.b)}`;
}

/** What a colour picker shows for a value: the colour without transparency, or black when it cannot be read. */
export function pickerValue(text: string): string {
  return toHex(parseColour(text) ?? { r: 0, g: 0, b: 0, a: 1 });
}

/** A picked `#rrggbb` that keeps the transparency of the colour it replaces. */
export function withAlphaOf(picked: string, previous: Rgba | null): string {
  if (!previous || previous.a >= 1) return picked;
  return `${picked}${Math.round(clamp(previous.a) * 255).toString(16).padStart(2, "0")}`;
}
