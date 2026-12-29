/**
 * Turns the registry and the settings layers into the rows the settings
 * page shows. Pure functions: everything here is derived from backend data.
 */
import { isPlainObject, summarise, valueAt, valueWords } from "@/components/value/describe";
import { titleFromKey } from "@/lib/format";
import { type CapabilityEntry, type ConfigScope, type JsonEdit, type JsonValue, REMOVED_NOTE, type Resolution, type SettingsLayerInfo, type SettingsOverview } from "@/lib/ipc";

export type ScopeView = ConfigScope | "effective";

export type RowState = "default" | "set-here" | "inherited" | "overridden" | "ignored" | "combined";

/**
 * Shown for a setting no source the app may quote describes. Anthropic's
 * documentation does describe it; the row's menu opens that page.
 */
export const UNDESCRIBED = "Explained in Claude Code's documentation. The link is in this row's details.";

/** The sentence for a key that nothing describes. */
export const UNKNOWN_KEY = "Claude Code does not describe this setting. It is kept as it is.";

export interface SettingItem {
  key: string;
  path: string[];
  /** Registry metadata; null for a key found in a file that nothing describes. */
  entry: CapabilityEntry | null;
  title: string;
  /** The one sentence for the row, or the long description where there is none. */
  description: string;
  /** The long description, where the row shows the sentence in its place. */
  longDescription: string | null;
  category: string;
  resolution: Resolution | undefined;
  /** The value in the scope being viewed. */
  here: JsonValue | undefined;
  /** The value Claude Code ends up using. */
  effective: JsonValue | undefined;
  state: RowState;
  /**
   * Where `here` and `effective` hold a credential, as the backend found
   * them: "" for the value itself, otherwise the rest of the path below it.
   */
  credentials: { here: string[]; effective: string[] };
  /** Why the value is not honoured where it is set. */
  ignoredReason: string | null;
  /** Other words that should find the row, such as the variables it can hold. */
  alsoFoundBy?: readonly string[];
  /** The other setting that, as things stand, leaves this one without effect. */
  needs: UnmetNeed | null;
  /** What each file that sets it says, the one that takes precedence first. */
  levels: LevelValue[];
}

export interface LevelValue {
  scope: ConfigScope;
  value: JsonValue;
  /** The value holds a credential, so it is only marked. */
  hidden: boolean;
}

export interface UnmetNeed {
  setting: string;
  title: string;
  /** What is wrong with it, to follow the title: "is off". */
  condition: string;
}

const OTHER = "Other";
const UNRECOGNISED = "Unrecognised keys";

/** Highest precedence first. */
const LEVELS: readonly ConfigScope[] = ["managed", "local", "project", "user"];

/** The topics shown open. The rest wait, folded, under "More categories". */
const EVERYDAY = ["Model and responses", "Sandbox settings", UNRECOGNISED];

/** Topics in a deliberate order: everyday first, administrative last. */
const CATEGORY_ORDER = [
  "Model and responses",
  "Permission settings",
  "Interface and terminal",
  "Memory and context",
  "Git and attribution",
  "Tools",
  "Hooks and automation",
  "MCP",
  "Plugins and skills",
  "Agents, sessions, and worktrees",
  "Sandbox settings",
  "Authentication and providers",
  "Remote, desktop, and notifications",
  "Updates and versioning",
];

/** Category names as the sources write them, where plainer words exist. The address keeps the source's. */
const CATEGORY_TITLES: Record<string, string> = {
  "Sandbox settings": "Sandbox",
  "Permission settings": "Permissions",
  MCP: "MCP servers",
  "Git and attribution": "Git and credit",
  "Updates and versioning": "Updates",
};

export function categoryTitle(category: string): string {
  return CATEGORY_TITLES[category] ?? category;
}

/** The settings a person is likeliest to look for, first in their group. */
const FIRST_SETTINGS = ["model", "effortLevel", "alwaysThinkingEnabled", "fastMode", "language", "outputStyle"];

/**
 * The order of the rows in a group: the everyday ones first, the rest as they
 * came, deprecated ones last. While searching, a match in the title comes
 * before a match anywhere else.
 */
export function sortSettings(items: readonly SettingItem[], search: string): SettingItem[] {
  const needle = search.trim().toLowerCase();
  const rank = (item: SettingItem) => {
    const first = FIRST_SETTINGS.indexOf(item.key);
    return [item.entry?.deprecated ? 1 : 0, needle && !item.title.toLowerCase().includes(needle) ? 1 : 0, first === -1 ? FIRST_SETTINGS.length : first];
  };
  return items
    .map((item) => ({ item, at: rank(item) }))
    .sort((a, b) => a.at[0]! - b.at[0]! || a.at[1]! - b.at[1]! || a.at[2]! - b.at[2]!)
    .map((ranked) => ranked.item);
}

/** A value as a person reads it: a listed one in plain words, a list or a map by its count. */
export function valueText(value: JsonValue | undefined, entry: CapabilityEntry | null | undefined, key: string): string {
  if (typeof value === "string" && entry?.value?.accepted.some((accepted) => accepted.value === value)) return valueWords(value, entry.value.accepted);
  return summarise(value, key);
}

/** Only an organisation's file can set it. */
export function isOrganisationOnly(entry: CapabilityEntry | null): boolean {
  return entry?.scopes.length === 1 && entry.scopes[0] === "managed";
}

export function compareCategories(a: string, b: string): number {
  const rank = (name: string) => {
    if (name === UNRECOGNISED) return 1000;
    if (name === OTHER) return 999;
    const index = CATEGORY_ORDER.indexOf(name);
    return index === -1 ? 500 : index;
  };
  return rank(a) - rank(b) || a.localeCompare(b);
}

/** A category as a word of the address and as a part of an element's id. */
export function categorySlug(category: string): string {
  return category.toLowerCase().replace(/[^a-z0-9]+/g, "-");
}

/** A setting the app knows nothing about: its key is its only name. */
export function isUnknown(item: SettingItem): boolean {
  return item.entry === null || (item.entry.status === "undocumented" && !item.entry.title);
}

/**
 * Splits the categories on screen into the ones shown open and the folded
 * ones, both in their order. A key of the user's own that the app does not know
 * is never folded away. Where nothing is to be shown open, the first one is.
 */
export function splitCategories<T extends readonly SettingItem[]>(groups: readonly (readonly [string, T])[]) {
  const everyday = groups.filter(([category, items]) => EVERYDAY.includes(category) || items.some((item) => isUnknown(item) && item.levels.length > 0));
  const open = everyday.length > 0 ? everyday : groups.slice(0, 1);
  return { open, folded: groups.filter((group) => !open.includes(group)) };
}

/** The layer edited in a scope view. Managed has no editable layer. */
export function layerFor(overview: SettingsOverview, scope: ScopeView): SettingsLayerInfo | undefined {
  if (scope === "effective") return undefined;
  return overview.layers.find((layer) => layer.scope === scope);
}

/** The files of the level shown that cannot be read; for the combined view, all of them. */
export function brokenFiles(overview: SettingsOverview, scope: ScopeView): SettingsLayerInfo[] {
  return overview.layers.filter((layer) => layer.parseProblem && (scope === "effective" || layer.scope === scope));
}

/** Whether the organisation has a settings file here, whether or not it can be read. */
export function organisationHasFile(overview: SettingsOverview): boolean {
  return overview.layers.some((layer) => layer.scope === "managed" && layer.exists);
}

/** The value a scope holds for a path. Managed files are combined in order. */
function valueInScope(overview: SettingsOverview, scope: ScopeView, path: string[], resolution: Resolution | undefined): JsonValue | undefined {
  if (scope === "effective") return undefined;
  if (scope === "managed") {
    const fromManaged = resolution?.contributions.filter((contribution) => contribution.scope === "managed") ?? [];
    return fromManaged.at(-1)?.value;
  }
  return valueAt(layerFor(overview, scope)?.value, path);
}

function below(paths: readonly string[], key: string): string[] {
  return paths.flatMap((path) => {
    if (path === key) return [""];
    if (path.startsWith(`${key}.`)) return [path.slice(key.length + 1)];
    return path.startsWith(`${key}[`) ? [path.slice(key.length)] : [];
  });
}

function credentialsOf(overview: SettingsOverview, scope: ScopeView, key: string): SettingItem["credentials"] {
  // Managed settings can be several files.
  const here = overview.layers.filter((layer) => layer.scope === scope).flatMap((layer) => layer.secretKeys);
  return { here: below(here, key), effective: below(overview.effectiveSecretKeys, key) };
}

function levelsOf(overview: SettingsOverview, path: string[], key: string, resolution: Resolution | undefined): LevelValue[] {
  return LEVELS.flatMap((scope) => {
    const value = valueInScope(overview, scope, path, resolution);
    return value === undefined ? [] : [{ scope, value, hidden: credentialsOf(overview, scope, key).here.length > 0 }];
  });
}

function stateOf(scope: ScopeView, here: JsonValue | undefined, effective: JsonValue | undefined, resolution: Resolution | undefined): RowState {
  if (scope !== "effective" && resolution?.ignored.some((ignored) => ignored.scope === scope)) return "ignored";
  if (scope === "effective") {
    if (effective === undefined) return "default";
    return resolution?.merge === "concat" && resolution.contributions.length > 1 ? "combined" : "set-here";
  }
  if (here === undefined) return effective === undefined ? "default" : "inherited";
  if (resolution?.merge === "concat") return resolution.contributions.length > 1 ? "combined" : "set-here";
  return resolution?.winner && resolution.winner !== scope ? "overridden" : "set-here";
}

/**
 * The settings that have a row on the Settings page, which is also what search
 * offers. Settings kept outside the settings files have none, and a group such
 * as `permissions` is shown through its members.
 */
export function listedSettings(entries: readonly CapabilityEntry[]): CapabilityEntry[] {
  const settings = entries.filter((entry) => entry.kind === "setting" && !entry.globalConfig);
  return settings.filter((entry) => entry.value?.valueType.type !== "object" || !settings.some((other) => other.name.startsWith(`${entry.name}.`)));
}

/**
 * Judged from the value in effect, so it does not matter which file sets the
 * other setting. A launch option or variable can still change it, which is why
 * the row speaks of these settings files only.
 */
function unmetNeed(entry: CapabilityEntry, entries: readonly CapabilityEntry[], overview: SettingsOverview, scope: ScopeView, here: JsonValue | undefined): UnmetNeed | null {
  const required = entry.requires;
  if (!required) return null;
  const other = entries.find((candidate) => candidate.kind === "setting" && candidate.name === required.setting);
  if (!other) return null;
  const current = valueAt(overview.effective.merged, required.setting.split(".")) ?? other.value?.default ?? false;
  if (current === required.value) return null;

  if (required.sparesManaged) {
    const from = (key: string) => overview.effective.resolutions.find((resolution) => resolution.key === key);
    // What the organisation sets still runs unless it also turned this off.
    // A member of a group goes with the group: any part of the organisation's status line makes it run.
    const group = entry.name.split(".")[0] ?? entry.name;
    const organisations =
      scope === "managed" || ((scope === "effective" || here === undefined) && (from(group)?.contributions.some((each) => each.scope === "managed") ?? false));
    if (organisations && from(required.setting)?.winner !== "managed") return null;
  }

  const condition = required.value === true ? "is off" : required.value === false ? "is on" : `is not "${String(required.value)}"`;
  // Named with its group: a row title such as "Enabled" says nothing on its own.
  return { setting: required.setting, title: other.title ?? titleFromKey(other.name.replaceAll(".", " ")), condition };
}

/** What a settings row says: the plain sentence where there is one, with the long description kept at hand. */
export function rowWords(entry: CapabilityEntry): { description: string; longDescription: string | null } {
  if (entry.summary) return { description: entry.summary, longDescription: entry.description || null };
  return { description: entry.description || (entry.docUrl ? UNDESCRIBED : ""), longDescription: null };
}

export function buildItems(entries: readonly CapabilityEntry[], overview: SettingsOverview, scope: ScopeView): SettingItem[] {
  const settings = listedSettings(entries);
  const names = new Set(settings.map((entry) => entry.name));
  const resolutions = new Map(overview.effective.resolutions.map((resolution) => [resolution.key, resolution]));

  const items: SettingItem[] = [];
  for (const entry of settings) {
    const path = entry.name.split(".");
    const resolution = resolutions.get(entry.name);
    const here = valueInScope(overview, scope, path, resolution);
    const effective = valueAt(overview.effective.merged, path);
    const words = rowWords(entry);
    items.push({
      key: entry.name,
      path,
      entry,
      title: entry.title ?? titleFromKey(entry.name),
      ...words,
      description: words.description || (entry.status === "undocumented" && !entry.title ? UNKNOWN_KEY : ""),
      category: entry.category ?? OTHER,
      resolution,
      here,
      effective,
      state: stateOf(scope, here, effective, resolution),
      credentials: credentialsOf(overview, scope, entry.name),
      ignoredReason: resolution?.ignored.find((ignored) => scope === "effective" || ignored.scope === scope)?.reason ?? null,
      needs: unmetNeed(entry, entries, overview, scope, here),
      levels: levelsOf(overview, path, entry.name, resolution),
    });
  }

  // Keys present in a file that no source describes: kept and editable.
  const seen = new Set<string>();
  const layers = scope === "effective" ? overview.layers : overview.layers.filter((layer) => layer.scope === scope);
  for (const layer of layers) {
    if (!isPlainObject(layer.value)) continue;
    for (const key of Object.keys(layer.value)) {
      const described = names.has(key) || [...names].some((name) => name.startsWith(`${key}.`));
      if (described || seen.has(key) || key === "$schema") continue;
      seen.add(key);
      const resolution = resolutions.get(key);
      const here = valueInScope(overview, scope, [key], resolution);
      const effective = valueAt(overview.effective.merged, [key]);
      items.push({
        key,
        path: [key],
        entry: null,
        title: titleFromKey(key),
        description: UNKNOWN_KEY,
        longDescription: null,
        category: UNRECOGNISED,
        resolution,
        here,
        effective,
        state: stateOf(scope, here, effective, resolution),
        credentials: credentialsOf(overview, scope, key),
        ignoredReason: null,
        needs: null,
        levels: levelsOf(overview, [key], key, resolution),
      });
    }
  }
  return items;
}

/**
 * Says where a settings file holds credentials, for the notice shown before
 * its text is put on screen. Only the names of the settings are given; the
 * values never reach this function.
 */
export function credentialSummary(secretKeys: readonly string[]): string {
  const names = [...new Set(secretKeys)];
  if (names.length === 0) return "";
  const listed = names.length <= 3 ? names : [...names.slice(0, 2), `${names.length - 2} more`];
  const joined = listed.length === 1 ? listed[0] : `${listed.slice(0, -1).join(", ")} and ${listed[listed.length - 1]}`;
  return `${names.length === 1 ? "A credential is" : "Credentials are"} stored under ${joined}.`;
}

/**
 * Other names people may know a setting by: the one its row had before it had
 * a plain title, made from the key, and any other spellings.
 */
export function oldNames(entry: CapabilityEntry): string[] {
  return [titleFromKey(entry.name), ...entry.aliases];
}

export function matchesSearch(item: SettingItem, query: string): boolean {
  const needle = query.trim().toLowerCase();
  if (!needle) return true;
  const words = [item.key, item.title, item.description, item.longDescription, item.entry?.envVar, ...(item.entry ? oldNames(item.entry) : []), ...(item.alsoFoundBy ?? [])];
  return words.some((word) => word?.toLowerCase().includes(needle) ?? false);
}

/** Settings Claude Code keeps in its own file that the filters let through. The linked one always shows. */
export function globalRows(
  entries: readonly CapabilityEntry[],
  values: JsonValue,
  { search, onlySet, focusKey }: { search: string; onlySet: boolean; focusKey: string | null },
): CapabilityEntry[] {
  const needle = search.trim().toLowerCase();
  return entries.filter((entry) => {
    if (entry.kind !== "setting" || !entry.globalConfig) return false;
    if (entry.name === focusKey) return true;
    if (onlySet && valueAt(values, [entry.name]) === undefined) return false;
    return !needle || [entry.name, entry.title, entry.summary, entry.description, ...oldNames(entry)].some((word) => word?.toLowerCase().includes(needle) ?? false);
  });
}

/** Removes every setting these rows hold in the file, keeping keys the app does not know. */
export function resetEdits(items: readonly SettingItem[]): JsonEdit[] {
  return items.filter((item) => item.entry !== null && item.here !== undefined).map((item) => ({ op: "remove", path: item.path }));
}

/** The three numbers of a version, or null when it is not one. */
function versionNumbers(text: string): number[] | null {
  const parts = text.trim().replace(/^v/, "").split(/[.+-]/).slice(0, 3);
  return parts.length === 3 && parts.every((part) => /^\d+$/.test(part)) ? parts.map(Number) : null;
}

/** Whether the installed version is that one or later. An unknown version proves nothing. */
function atLeast(installed: string | null, since: string): boolean {
  const [wanted, current] = [versionNumbers(since), installed === null ? null : versionNumbers(installed)];
  if (!wanted || !current) return false;
  const differs = current.findIndex((part, index) => part !== wanted[index]);
  return differs === -1 || current[differs]! > wanted[differs]!;
}

/** One setting worth updating: what to tell the user, and the edits that do it. */
export interface Outdated {
  key: string;
  why: string;
  edits: JsonEdit[];
}

/*
 * Two facts the reference information does not carry in a form a program can
 * read. Both are presentation hints: nothing changes without a review.
 */
const NO_EFFECT_SINCE: Record<string, string> = { keybindingFlavor: "2.1.261" };
/** `includeCoAuthoredBy` was replaced by `attribution` in this version. */
const ATTRIBUTION_SINCE = "2.0.62";

/**
 * Moves `includeCoAuthoredBy` to `attribution`, only where that cannot change
 * what happens: another file saying otherwise would start or stop counting.
 */
function coAuthorUpdate(item: SettingItem, others: readonly SettingsLayerInfo[]): Outdated | null {
  const here = item.here;
  if (typeof here !== "boolean") return null;
  const disagrees = others.some((layer) => {
    const value = valueAt(layer.value, item.path);
    return value !== undefined && value !== here;
  });
  if (disagrees) return null;
  const remove: JsonEdit = { op: "remove", path: item.path };
  if (here) return { key: item.key, why: `${item.key} only repeats the default, and "attribution" has replaced it`, edits: [remove] };
  return {
    key: item.key,
    why: `${item.key} has been replaced by "attribution", which does the same job`,
    edits: [{ op: "set", path: ["attribution", "commit"], value: "" }, { op: "set", path: ["attribution", "pr"], value: "" }, remove],
  };
}

/**
 * Whether a setting no longer does anything. Where a version is given, the
 * installed one decides; a removal known only by its date has none.
 */
function isGone(item: SettingItem, installed: string | null): boolean {
  const since = item.entry?.removedIn ?? NO_EFFECT_SINCE[item.key];
  return since ? atLeast(installed, since) : item.entry?.deprecated === REMOVED_NOTE;
}

/**
 * Settings in this file that are worth updating for the installed Claude Code:
 * those it no longer reads, and one with a replacement that says the same.
 * Other deprecated settings still work and are left alone.
 */
export function outdatedSettings(items: readonly SettingItem[], overview: SettingsOverview, scope: ScopeView, installed: string | null): Outdated[] {
  const layer = layerFor(overview, scope);
  if (!layer) return [];
  const others = overview.layers.filter((other) => other !== layer);
  const attributionSet = overview.layers.some((each) => valueAt(each.value, ["attribution"]) !== undefined);

  return items.flatMap((item) => {
    if (item.here === undefined) return [];
    if (isGone(item, installed)) return [{ key: item.key, why: `${item.key} no longer does anything`, edits: [{ op: "remove" as const, path: item.path }] }];
    if (item.key !== "includeCoAuthoredBy" || !atLeast(installed, ATTRIBUTION_SINCE)) return [];
    // With `attribution` already written, what it says is what counts.
    if (item.here === false && attributionSet) return [];
    return coAuthorUpdate(item, others) ?? [];
  });
}

export interface CompareRow {
  key: string;
  /** What each level holds; a value with a credential in it is only marked. */
  cells: Partial<Record<ConfigScope, { value: JsonValue; hidden: boolean }>>;
  differs: boolean;
}

/** Every setting some file holds, with what each level says about it. */
export function compareRows(entries: readonly CapabilityEntry[], overview: SettingsOverview): CompareRow[] {
  const rows = new Map<string, CompareRow>();
  const scopes: ConfigScope[] = ["managed", "user", "project", "local"];
  for (const scope of scopes) {
    for (const item of buildItems(entries, overview, scope)) {
      if (item.here === undefined) continue;
      const row = rows.get(item.key) ?? { key: item.key, cells: {}, differs: false };
      row.cells[scope] = { value: item.here, hidden: item.credentials.here.length > 0 };
      rows.set(item.key, row);
    }
  }
  return [...rows.values()]
    .map((row) => ({ ...row, differs: new Set(Object.values(row.cells).map((cell) => JSON.stringify(cell.value))).size > 1 }))
    .sort((a, b) => a.key.localeCompare(b.key));
}
