/** Small display helpers shared by features. */

const relative = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
const absolute = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

/** "5 minutes ago", "yesterday". Falls back to the raw text for bad input. */
export function relativeTime(rfc3339: string, now: Date = new Date()): string {
  const then = new Date(rfc3339);
  if (Number.isNaN(then.getTime())) return rfc3339;
  const seconds = Math.round((then.getTime() - now.getTime()) / 1000);
  const steps: [Intl.RelativeTimeFormatUnit, number][] = [
    ["year", 31_536_000],
    ["month", 2_592_000],
    ["week", 604_800],
    ["day", 86_400],
    ["hour", 3_600],
    ["minute", 60],
  ];
  for (const [unit, size] of steps) {
    if (Math.abs(seconds) >= size) return relative.format(Math.round(seconds / size), unit);
  }
  return "just now";
}

/** "an agent", "a skill": the noun with the article that suits its first letter. */
export function withArticle(noun: string): string {
  return `${/^[aeiou]/i.test(noun) ? "an" : "a"} ${noun}`;
}

/** "17 Nov 2026, 14:05" in the user's locale. */
export function dateTime(rfc3339: string): string {
  const date = new Date(rfc3339);
  return Number.isNaN(date.getTime()) ? rfc3339 : absolute.format(date);
}

/** "1,234" in the user's locale. */
export function count(value: number): string {
  return new Intl.NumberFormat().format(value);
}

/** Splits a dotted settings key into a readable title: `permissions.defaultMode` → "Default mode". */
export function titleFromKey(key: string): string {
  const last = key.split(".").pop() ?? key;
  const spaced = last
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    // An acronym running into a word: `MCPServers` is "MCP Servers".
    .replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2")
    .replace(/[_-]+/g, " ")
    .trim();
  if (!spaced) return key;
  const words = spaced.split(/\s+/).map((word, index) => {
    if (/^[A-Z0-9]{2,}$/.test(word)) return word; // acronyms stay as they are
    return index === 0 ? word.charAt(0).toUpperCase() + word.slice(1).toLowerCase() : word.toLowerCase();
  });
  return words.join(" ");
}

const compactFormat = new Intl.NumberFormat(undefined, { notation: "compact", maximumFractionDigits: 1 });

/** "1.2M" in the user's locale. Pair it with the full figure in a title. */
export function compact(value: number): string {
  return compactFormat.format(value);
}
