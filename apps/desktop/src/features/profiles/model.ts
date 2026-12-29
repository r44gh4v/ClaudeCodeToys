/**
 * The form for a profile's settings: which rows a profile has, what a
 * setting starts as, and how one is changed. Pure functions, so that the form
 * and the JSON view are two ways of looking at one value.
 */
import { type SettingItem, buildItems, matchesSearch, rowWords } from "@/components/settings/model";
import { type EditorKind, editorKind, isPlainObject, valueAt } from "@/components/value/describe";
import { scopeSentence } from "@/design-system";
import { titleFromKey } from "@/lib/format";
import type { CapabilityEntry, ConfigScope, JsonValue, ProfileFinding, SettingsOverview } from "@/lib/ipc";

export type Settings = Record<string, JsonValue>;

/** The profile being edited or created: a copy that is saved explicitly. */
export interface Draft {
  /** Tells one opened draft from the next. */
  serial: number;
  id: string | null;
  name: string;
  description: string;
  json: string;
  /** What the reader should know about a draft that came from a file. */
  notes: string[];
}

/** The settings a JSON text holds, or why it holds none. */
export function parseSettings(text: string): { settings: Settings; error: null } | { settings: null; error: string } {
  try {
    const parsed = JSON.parse(text) as JsonValue;
    if (isPlainObject(parsed)) return { settings: parsed, error: null };
    return { settings: null, error: "A profile must be a JSON object, written between { and }." };
  } catch (error) {
    return { settings: null, error: `Not valid JSON: ${error instanceof Error ? error.message : "it cannot be read"}` };
  }
}

export interface Catalogue {
  /** The settings that have a row of their own on the Settings page, by name. */
  listed: ReadonlyMap<string, SettingItem>;
  /** Every setting the registry knows, groups and Claude Code's own keys included. */
  entries: ReadonlyMap<string, CapabilityEntry>;
}

const NOTHING_SET: SettingsOverview = {
  environment: "host",
  layers: [],
  effective: { merged: {}, resolutions: [] },
  effectiveSecretKeys: [],
  globalValues: {},
};

/** What the registry knows, arranged the way the Settings page arranges it. */
export function catalogue(entries: readonly CapabilityEntry[]): Catalogue {
  const variables = entries.filter((entry) => entry.kind === "env-var");
  const listed = buildItems([...entries], NOTHING_SET, "user").map((item) =>
    item.key === "env" ? { ...item, alsoFoundBy: variables.flatMap((variable) => [variable.name, variable.description]) } : item,
  );
  return {
    listed: new Map(listed.map((item) => [item.key, item])),
    entries: new Map(entries.filter((entry) => entry.kind === "setting").map((entry) => [entry.name, entry])),
  };
}

export interface ProfileRow {
  /** Tells rows apart: a name can itself hold a dot and read like a nested one. */
  id: string;
  /** The dotted name, as Settings writes it. */
  key: string;
  path: string[];
  /** Null for a key nothing describes. */
  entry: CapabilityEntry | null;
  title: string;
  description: string;
  /** The long description, where the row shows the sentence in its place. */
  longDescription: string | null;
  value: JsonValue;
}

const UNKNOWN = "This setting is not described by Claude Code's help, documentation or schema. It is kept exactly as it is written.";

/**
 * One row for each setting a profile holds, in the order they are written. A
 * group such as `permissions` is shown through its members; a key nothing
 * describes is a row of its own, so that nothing in a profile is ever unseen.
 */
export function profileRows(settings: Settings, known: Catalogue): ProfileRow[] {
  const groups = new Set([...known.listed.keys()].flatMap((name) => name.split(".").slice(0, -1).map((_, index, parts) => parts.slice(0, index + 1).join("."))));
  const rows: ProfileRow[] = [];
  const walk = (value: Settings, above: string[]) => {
    for (const [name, child] of Object.entries(value)) {
      const path = [...above, name];
      const key = path.join(".");
      // "a.b" written as one name is not the setting b inside a.
      const plain = !name.includes(".");
      if (plain && !known.listed.has(key) && groups.has(key) && isPlainObject(child) && Object.keys(child).length > 0) {
        walk(child, path);
        continue;
      }
      const item = plain ? known.listed.get(key) : undefined;
      const entry = item?.entry ?? (plain ? (known.entries.get(key) ?? null) : null);
      rows.push({
        id: JSON.stringify(path),
        key,
        path,
        entry,
        title: item?.title ?? entry?.title ?? titleFromKey(key),
        description: item?.description ?? ((entry && rowWords(entry).description) || UNKNOWN),
        longDescription: item?.longDescription ?? (entry ? rowWords(entry).longDescription : null),
        value: child,
      });
    }
  };
  walk(settings, []);
  return rows;
}

/** Claude Code honours this only in the files an organisation manages. */
export function organisationOnly(entry: CapabilityEntry | null): boolean {
  return !!entry && entry.scopes.length > 0 && entry.scopes.every((scope) => scope === "managed");
}

/** Whether a profile already holds something where this setting would go. */
function holds(settings: Settings, path: readonly string[]): boolean {
  let current: JsonValue = settings;
  for (const name of path) {
    // Something that is not a group stands where one would be needed.
    if (!isPlainObject(current)) return true;
    if (!Object.hasOwn(current, name)) return false;
    current = current[name]!;
  }
  return true;
}

/** The settings that can still be added, those the words name first. */
export function findSettings(known: Catalogue, settings: Settings, query: string): SettingItem[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [];
  const named = (item: SettingItem) => (item.key.toLowerCase().includes(needle) || item.title.toLowerCase().includes(needle) ? 0 : 1);
  return [...known.listed.values()]
    .filter((item) => item.key !== "$schema" && !organisationOnly(item.entry) && !holds(settings, item.path))
    .filter((item) => matchesSearch(item, needle) || item.category.toLowerCase().includes(needle))
    .sort((a, b) => named(a) - named(b) || a.title.localeCompare(b.title));
}

const isText = (value: unknown) => typeof value === "string";

/**
 * The editor for a value in a profile: the one Settings would use, unless the
 * value has another shape, which only the JSON editor shows as it is.
 */
export function editorFor(entry: CapabilityEntry | null, value: JsonValue): EditorKind {
  const kind = editorKind(entry?.value, entry?.understood ?? false);
  const fits: Record<EditorKind, boolean> = {
    switch: typeof value === "boolean",
    choice: isText(value),
    text: isText(value),
    number: typeof value === "number",
    "string-list": Array.isArray(value) && value.every(isText),
    "string-map": isPlainObject(value) && Object.values(value).every(isText),
    // Its switches change entries but cannot add one, so an empty map is written as JSON.
    "boolean-map": isPlainObject(value) && Object.keys(value).length > 0 && Object.values(value).every((member) => typeof member === "boolean"),
    json: true,
  };
  return fits[kind] ? kind : "json";
}

/** What a setting starts as when it is put into a profile. */
export function firstValue(entry: CapabilityEntry | null): JsonValue {
  const spec = entry?.value;
  const usual = spec?.default ?? undefined;
  const type = spec?.valueType.type;
  // A list or a map starts empty: a profile adds to what a file has.
  if (type === "list") return [];
  if (type === "map") return {};
  switch (editorKind(spec, entry?.understood ?? false)) {
    case "switch":
      return typeof usual === "boolean" ? usual : false;
    case "number": {
      if (typeof usual === "number") return usual;
      return Math.min(Math.max(0, spec?.minimum ?? 0), spec?.maximum ?? Number.MAX_SAFE_INTEGER);
    }
    case "choice":
      return typeof usual === "string" ? usual : (spec?.accepted[0]?.value ?? "");
    case "text":
      // The usual values of a box that takes any text are offers, not a choice anyone made.
      return typeof usual === "string" ? usual : "";
    default:
      return usual ?? {};
  }
}

/** Applying a profile adds to a list in the file, wherever the list is. */
export function holdsList(value: JsonValue): boolean {
  return Array.isArray(value) || (isPlainObject(value) && Object.values(value).some(holdsList));
}

/** A value of a closed list in words: "acceptEdits" reads "Accept edits". */
export function choiceWord(value: string): string {
  const words = value
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .replace(/[-_]+/g, " ")
    .toLowerCase()
    .replace(/\bdont\b/g, "don't");
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** A settings file by whose it is, in the words of the level sentence. */
export function settingsOfWords(scope: ConfigScope, project: string | null): string {
  const who = scopeSentence(scope, project);
  return who.startsWith("you, ") ? `Your settings, ${who.slice("you, ".length)}` : `Settings for ${who}`;
}

/** The plain title of a setting named by a comparison, or of the group it is in. */
export function settingTitle(known: Catalogue, key: string): string {
  const parts = key.split(".");
  for (let length = parts.length; length > 0; length--) {
    const name = parts.slice(0, length).join(".");
    const title = known.listed.get(name)?.title ?? known.entries.get(name)?.title;
    if (title) return title;
  }
  return titleFromKey(key);
}

/** A compared value, written as JSON, as lines to read: a list has one line per entry. */
export function comparedLines(json: string | null | undefined): string[] {
  if (json === null || json === undefined) return ["not set"];
  let value: JsonValue;
  try {
    value = JSON.parse(json) as JsonValue;
  } catch {
    return [json];
  }
  const line = (item: JsonValue) => (typeof item === "string" && item !== "" ? item : JSON.stringify(item));
  if (!Array.isArray(value)) return [line(value)];
  return value.length === 0 ? ["empty list"] : value.map(line);
}

/** Nothing in it, so applying the profile changes nothing there. */
export function isEmptyGroup(value: JsonValue): boolean {
  return (Array.isArray(value) && value.length === 0) || (isPlainObject(value) && Object.keys(value).length === 0);
}

/**
 * Which of the text settings the form holds open, waiting for a value, still
 * have none. One that has been given a value, or taken out, in either view is
 * no longer among them.
 */
export function stillEmpty(settings: Settings | null, keys: Iterable<string>): string[] {
  return settings === null ? [] : [...keys].filter((key) => valueAt(settings, key.split(".")) === "");
}

/**
 * The settings with one value set, or taken out when it is undefined. Order is
 * kept, and a group left empty by taking something out goes with it.
 */
export function withValue(settings: Settings, path: readonly string[], value: JsonValue | undefined): Settings {
  const [name, ...rest] = path;
  if (name === undefined) return settings;
  const members = Object.entries(settings);
  const at = members.findIndex(([member]) => member === name);
  let next = value;
  if (rest.length > 0) {
    const child = valueAt(settings, [name]);
    const inner = withValue(isPlainObject(child) ? child : {}, rest, value);
    next = value === undefined && Object.keys(inner).length === 0 ? undefined : inner;
  }
  if (next === undefined) {
    if (at !== -1) members.splice(at, 1);
  } else if (at === -1) members.push([name, next]);
  else members[at] = [name, next];
  return Object.fromEntries(members);
}

/** What the check says about the value at `path`, or inside it. */
export function findingsAt(findings: readonly ProfileFinding[], path: readonly string[]): ProfileFinding[] {
  return findings.filter((finding) => path.every((name, index) => finding.path[index] === name));
}

/** The findings with each thing said once: two credentials in one setting read the same. */
export function onceEach(findings: readonly ProfileFinding[]): ProfileFinding[] {
  const said = (finding: ProfileFinding) => `${finding.code} ${finding.message}`;
  return findings.filter((finding, index) => findings.findIndex((other) => said(other) === said(finding)) === index);
}

/** Where a row holds credentials, as the editors want it: "" for the value itself. */
export function credentialsAt(findings: readonly ProfileFinding[], path: readonly string[]): string[] {
  return findingsAt(findings, path)
    .filter((finding) => finding.code === "profile.credential")
    .map((finding) => finding.path.slice(path.length).join("."));
}
