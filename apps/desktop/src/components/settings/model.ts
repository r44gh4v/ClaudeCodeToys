/**
 * Turns the registry and the settings layers into the rows the settings
 * page shows. Pure functions: everything here is derived from backend data.
 */
import { isPlainObject, valueAt } from "@/components/value/describe";
import { titleFromKey } from "@/lib/format";
import type { CapabilityEntry, ConfigScope, JsonEdit, JsonValue, Resolution, SettingsLayerInfo, SettingsOverview } from "@/lib/ipc";

export type ScopeView = ConfigScope | "effective";

export type RowState = "default" | "set-here" | "inherited" | "overridden" | "ignored" | "combined";

/**
 * Shown for a setting no source the app may quote describes. Anthropic's
 * documentation does describe it; the row's menu opens that page.
 */
export const UNDESCRIBED = "Explained in Claude Code's documentation. Open it from the menu on this row.";

export interface SettingItem {
  key: string;
  path: string[];
  /** Registry metadata; null for a key found in a file that nothing describes. */
  entry: CapabilityEntry | null;
  title: string;
  description: string;
  category: string;
  resolution: Resolution | undefined;
  /** The value in the scope being viewed. */
  here: JsonValue | undefined;
  /** The value Claude Code ends up using. */
  effective: JsonValue | undefined;
  state: RowState;
  /** Why the value is not honoured where it is set. */
  ignoredReason: string | null;
  /** Other words that should find the row, such as the variables it can hold. */
  alsoFoundBy?: readonly string[];
}

const OTHER = "Other";
const UNRECOGNISED = "Unrecognised keys";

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

export function compareCategories(a: string, b: string): number {
  const rank = (name: string) => {
    if (name === UNRECOGNISED) return 1000;
    if (name === OTHER) return 999;
    const index = CATEGORY_ORDER.indexOf(name);
    return index === -1 ? 500 : index;
  };
  return rank(a) - rank(b) || a.localeCompare(b);
}

/** The layer edited in a scope view. Managed has no editable layer. */
export function layerFor(overview: SettingsOverview, scope: ScopeView): SettingsLayerInfo | undefined {
  if (scope === "effective") return undefined;
  return overview.layers.find((layer) => layer.scope === scope);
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

export function buildItems(entries: readonly CapabilityEntry[], overview: SettingsOverview, scope: ScopeView): SettingItem[] {
  const settings = entries.filter((entry) => entry.kind === "setting" && !entry.globalConfig);
  const names = new Set(settings.map((entry) => entry.name));
  const resolutions = new Map(overview.effective.resolutions.map((resolution) => [resolution.key, resolution]));

  const items: SettingItem[] = [];
  for (const entry of settings) {
    // A group such as `permissions` is shown through its members.
    const hasMembers = entry.value?.valueType.type === "object" && settings.some((other) => other.name.startsWith(`${entry.name}.`));
    if (hasMembers) continue;
    const path = entry.name.split(".");
    const resolution = resolutions.get(entry.name);
    const here = valueInScope(overview, scope, path, resolution);
    const effective = valueAt(overview.effective.merged, path);
    items.push({
      key: entry.name,
      path,
      entry,
      title: entry.title ?? titleFromKey(entry.name),
      description: entry.description || (entry.docUrl ? UNDESCRIBED : ""),
      category: entry.category ?? OTHER,
      resolution,
      here,
      effective,
      state: stateOf(scope, here, effective, resolution),
      ignoredReason: resolution?.ignored.find((ignored) => scope === "effective" || ignored.scope === scope)?.reason ?? null,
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
        description: "This key is in your file but is not described by Claude Code's help, documentation or schema. It is kept exactly as it is.",
        category: UNRECOGNISED,
        resolution,
        here,
        effective,
        state: stateOf(scope, here, effective, resolution),
        ignoredReason: null,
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

export function matchesSearch(item: SettingItem, query: string): boolean {
  const needle = query.trim().toLowerCase();
  if (!needle) return true;
  return (
    item.key.toLowerCase().includes(needle) ||
    item.title.toLowerCase().includes(needle) ||
    item.description.toLowerCase().includes(needle) ||
    (item.entry?.envVar?.toLowerCase().includes(needle) ?? false) ||
    (item.alsoFoundBy?.some((word) => word.toLowerCase().includes(needle)) ?? false)
  );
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
    return !needle || `${entry.name} ${entry.title ?? ""} ${entry.description}`.toLowerCase().includes(needle);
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

/** Whether the installed version is one that no longer has it. An unknown version proves nothing. */
function goneBy(removedIn: string, installed: string | null): boolean {
  const [removed, current] = [versionNumbers(removedIn), installed === null ? null : versionNumbers(installed)];
  if (!removed || !current) return false;
  const differs = current.findIndex((part, index) => part !== removed[index]);
  return differs === -1 || current[differs]! > removed[differs]!;
}

/**
 * Settings in this file that the installed Claude Code no longer reads. A
 * deprecated setting still works, so it is left alone: removing it could change
 * what happens, and no source says what would replace it value for value.
 */
export function outdatedSettings(items: readonly SettingItem[], installed: string | null): SettingItem[] {
  return items.filter((item) => item.here !== undefined && !!item.entry?.removedIn && goneBy(item.entry.removedIn, installed));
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
      const secretKeys = overview.layers.filter((layer) => layer.scope === scope).flatMap((layer) => layer.secretKeys);
      const hidden = secretKeys.some((secret) => secret === item.key || secret.startsWith(`${item.key}.`) || secret.startsWith(`${item.key}[`));
      const row = rows.get(item.key) ?? { key: item.key, cells: {}, differs: false };
      row.cells[scope] = { value: item.here, hidden };
      rows.set(item.key, row);
    }
  }
  return [...rows.values()]
    .map((row) => ({ ...row, differs: new Set(Object.values(row.cells).map((cell) => JSON.stringify(cell.value))).size > 1 }))
    .sort((a, b) => a.key.localeCompare(b.key));
}
