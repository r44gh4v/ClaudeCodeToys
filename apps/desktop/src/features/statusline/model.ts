/**
 * The status line form, built from what the registry says the `statusLine`
 * setting holds. Nothing about its fields is written here: a field the
 * registry adds later appears in the form, and one the form cannot show is
 * left in the file as it is.
 */
import type { CapabilityEntry, JsonEdit, JsonValue } from "@/lib/ipc";
import { titleFromKey } from "@/lib/format";

/** The setting this page edits. */
export const SETTING = "statusLine";
/** The field that holds what Claude Code runs. It is shown first and must be filled in. */
export const COMMAND = "command";

export type FieldKind = "text" | "number" | "integer" | "boolean";

export interface Field {
  /** The key inside the setting, such as `padding`. */
  key: string;
  kind: FieldKind;
  label: string;
  description: string;
  minimum: number | null;
}

export interface Shape {
  fields: Field[];
  /** Keys whose value is fixed by the schema (such as `type`), with that value. */
  fixed: Record<string, string>;
}

export type Draft = Record<string, string | boolean>;

type Settings = Record<string, JsonValue>;

export function isRecord(value: JsonValue | undefined): value is Settings {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function kindOf(entry: CapabilityEntry): FieldKind | null {
  switch (entry.value?.valueType.type) {
    case "string":
    case "optional-string":
      return "text";
    case "number":
      return "number";
    case "integer":
      return "integer";
    case "boolean":
      return "boolean";
    default:
      return null;
  }
}

/** Reads the fields of the setting from the registry's entries. */
export function shapeFrom(entries: readonly CapabilityEntry[]): Shape {
  const prefix = `${SETTING}.`;
  const fields: Field[] = [];
  const fixed: Record<string, string> = {};
  for (const entry of entries) {
    if (entry.kind !== "setting" || !entry.name.startsWith(prefix)) continue;
    const key = entry.name.slice(prefix.length);
    // Only the setting's own fields; anything deeper is kept as it is.
    if (key === "" || key.includes(".")) continue;
    const accepted = entry.value?.accepted ?? [];
    if (entry.value?.acceptedIsExhaustive && accepted.length === 1 && accepted[0]) {
      fixed[key] = accepted[0].value;
      continue;
    }
    const kind = kindOf(entry);
    if (!kind) continue;
    // The same title and sentence as on the Settings page. A field a later version adds has
    // neither yet: its key in words and the source's text stand in, without a trailing
    // "See <address>", which points at a page the form cannot open.
    const description = entry.summary ?? entry.description.replace(/\s*See https?:\/\/\S+\s*$/, "").trim();
    fields.push({ key, kind, label: entry.title ?? titleFromKey(key), description, minimum: entry.value?.minimum ?? null });
  }
  // The command first, switches last, the rest as the registry lists them.
  const rank = (field: Field) => (field.key === COMMAND ? 0 : field.kind === "boolean" ? 2 : 1);
  fields.sort((a, b) => rank(a) - rank(b));
  return { fields, fixed };
}

/** The form's starting values for what a settings file holds now. */
export function draftFrom(value: JsonValue | undefined, shape: Shape): Draft {
  const current = isRecord(value) ? value : {};
  const draft: Draft = {};
  for (const field of shape.fields) {
    const stored = current[field.key];
    if (field.kind === "boolean") draft[field.key] = stored === true;
    else draft[field.key] = typeof stored === "string" || typeof stored === "number" ? String(stored) : "";
  }
  return draft;
}

/** What a field of the form holds, as it would be stored. `undefined` leaves the key out. */
function valueOf(field: Field, draft: Draft): JsonValue | undefined {
  const raw = draft[field.key];
  if (field.kind === "boolean") return raw === true ? true : undefined;
  const text = typeof raw === "string" ? raw.trim() : "";
  if (text === "") return undefined;
  return field.kind === "text" ? text : Number(text);
}

/** Why the form cannot be saved yet, or null when it can. */
export function problemWith(draft: Draft, shape: Shape): string | null {
  // Without a command field the form would write a setting Claude Code cannot use.
  if (!shape.fields.some((field) => field.key === COMMAND)) return "The command field is not available, so the status line cannot be saved.";
  for (const field of shape.fields) {
    const raw = draft[field.key];
    if (field.key === COMMAND && (typeof raw !== "string" || raw.trim() === "")) return "Type the command Claude Code should run.";
    if (field.kind !== "number" && field.kind !== "integer") continue;
    const text = typeof raw === "string" ? raw.trim() : "";
    if (text === "") continue;
    const number = Number(text);
    if (!Number.isFinite(number)) return `${field.label} must be a number.`;
    if (field.kind === "integer" && !Number.isInteger(number)) return `${field.label} must be a whole number.`;
    if (field.minimum !== null && number < field.minimum) return `${field.label} must be at least ${field.minimum}.`;
  }
  return null;
}

/**
 * The edits that make a settings file hold what the form says. Each field
 * is set or removed on its own, so a key the form does not show stays as
 * it is. Nothing is returned when nothing would change.
 */
export function editsFor(current: JsonValue | undefined, draft: Draft, shape: Shape): JsonEdit[] {
  const wanted: Settings = { ...shape.fixed };
  for (const field of shape.fields) {
    const value = valueOf(field, draft);
    if (value !== undefined) wanted[field.key] = value;
  }
  if (!isRecord(current)) return [{ op: "set", path: [SETTING], value: wanted }];

  const edits: JsonEdit[] = [];
  for (const [key, value] of Object.entries(wanted)) {
    if (JSON.stringify(current[key]) !== JSON.stringify(value)) edits.push({ op: "set", path: [SETTING, key], value });
  }
  for (const field of shape.fields) {
    if (field.key in current && !(field.key in wanted)) edits.push({ op: "remove", path: [SETTING, field.key] });
  }
  return edits;
}

/** The command a settings value runs, if it has one. */
export function commandOf(value: JsonValue | undefined): string | null {
  return isRecord(value) && typeof value[COMMAND] === "string" && value[COMMAND] !== "" ? value[COMMAND] : null;
}
