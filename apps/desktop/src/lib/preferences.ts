/**
 * Reading the preferences the user arranges by hand, as they come back from
 * the backend. The backend refuses a value with the wrong shape when it is
 * saved (`cct_domain::preferences`), so a value that fails here was written
 * by something else: a newer version, or damage. The caller then uses the
 * defaults for that key and keeps what was stored.
 */
import { parseCombo } from "./keys";
import { mergeOrder, sameOrder } from "./ordering";

/** Preference keys, as the backend knows them. */
export const PREF_KEYS = {
  shortcuts: "shortcuts",
  sidebar: "sidebar",
  dashboard: "dashboard",
  projectOrder: "projects.order",
} as const;

export type PrefKey = (typeof PREF_KEYS)[keyof typeof PREF_KEYS];

/** Action id to combination; `null` turns the action's shortcut off. An action not named keeps its default. */
export type ShortcutOverrides = Record<string, string | null>;

/** The order of a list and which of its ids are hidden. Empty means the defaults. */
export interface Layout {
  order: string[];
  hidden: string[];
}

/** Environment id to the project ids in the order the user chose. */
export type ProjectOrder = Record<string, string[]>;

export const defaultLayout: Layout = Object.freeze({ order: [], hidden: [] }) as Layout;

const NAME = /^[A-Za-z0-9._:-]{1,128}$/;

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** A list of names with repeats removed, or null when it is not one. */
function readNames(value: unknown): string[] | null {
  if (!Array.isArray(value)) return null;
  if (!value.every((item): item is string => typeof item === "string" && NAME.test(item))) return null;
  return [...new Set(value)];
}

/** Stored shortcuts, or null when the value cannot be read. */
export function readShortcuts(value: unknown): ShortcutOverrides | null {
  if (!isRecord(value)) return null;
  const overrides: ShortcutOverrides = {};
  for (const [id, combo] of Object.entries(value)) {
    if (!NAME.test(id)) return null;
    if (combo === null) overrides[id] = null;
    else if (typeof combo === "string" && parseCombo(combo)) overrides[id] = combo;
    else return null;
  }
  return overrides;
}

/** A stored layout, or null when the value cannot be read. Fields it does not know are ignored. */
export function readLayout(value: unknown): Layout | null {
  if (!isRecord(value)) return null;
  const order = value.order === undefined ? [] : readNames(value.order);
  const hidden = value.hidden === undefined ? [] : readNames(value.hidden);
  return order && hidden ? { order, hidden } : null;
}

/** A stored project order, or null when the value cannot be read. */
export function readProjectOrder(value: unknown): ProjectOrder | null {
  if (!isRecord(value)) return null;
  const order: ProjectOrder = {};
  for (const [environment, ids] of Object.entries(value)) {
    const names = NAME.test(environment) ? readNames(ids) : null;
    if (!names) return null;
    order[environment] = names;
  }
  return order;
}

/** Whether a layout shows the same as having none: every id shown, in the default order. */
export function isDefaultLayout(layout: Layout, defaults: readonly string[]): boolean {
  return !layout.hidden.some((id) => defaults.includes(id)) && sameOrder(mergeOrder(defaults, layout.order), defaults);
}

/** What each area is called in messages. */
export const PREF_LABELS: Record<PrefKey, string> = {
  shortcuts: "keyboard shortcuts",
  sidebar: "sidebar layout",
  dashboard: "Overview layout",
  "projects.order": "project order",
};

/** One sentence naming the areas whose saved value could not be read. */
export function unreadableMessage(keys: readonly PrefKey[]): string {
  const names = keys.map((key) => PREF_LABELS[key]);
  const list = names.length <= 1 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`;
  return `Your saved ${list} could not be read, so the defaults are in use. What was saved is kept until you change it.`;
}
