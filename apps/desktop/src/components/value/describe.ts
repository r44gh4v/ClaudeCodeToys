/**
 * How registry value types map to editors. The registry says what shape a
 * value has; this decides which control shows it. A type nobody recognises
 * falls back to the JSON editor, so nothing is ever uneditable.
 */
import type { JsonValue, ValueSpec, ValueType } from "@/lib/ipc";

export type EditorKind = "switch" | "choice" | "text" | "number" | "string-list" | "string-map" | "boolean-map" | "json";

export function editorKind(spec: ValueSpec | null | undefined, understood: boolean): EditorKind {
  const type: ValueType | undefined = spec?.valueType;
  if (!type) return "json";
  if (isSimple(type)) {
    const kind = simpleKind(type, spec);
    // A shape that is only guessed never becomes a closed list of choices.
    return !understood && kind === "choice" ? "text" : kind;
  }
  if (!understood) return "json";
  if (type.type === "list") return type.item.type === "string" || type.item.type === "enum" ? "string-list" : "json";
  if (type.type === "map") {
    if (type.value.type === "string") return "string-map";
    if (type.value.type === "boolean") return "boolean-map";
  }
  return "json";
}

function isSimple(type: ValueType): boolean {
  return ["boolean", "string", "number", "integer", "enum", "optional-string"].includes(type.type);
}

function simpleKind(type: ValueType, spec: ValueSpec | null | undefined): EditorKind {
  switch (type.type) {
    case "boolean":
      return "switch";
    case "enum":
      return "choice";
    case "number":
    case "integer":
      return "number";
    default:
      // A string with a closed list of values is a choice too.
      return spec?.acceptedIsExhaustive && spec.accepted.length > 0 ? "choice" : "text";
  }
}

/** True when the editor fits on the row itself. */
export function isInline(kind: EditorKind): boolean {
  return kind === "switch" || kind === "choice" || kind === "text" || kind === "number";
}

/** A short, human description of a value for read-only display. */
export function summarise(value: JsonValue | undefined): string {
  if (value === undefined) return "Not set";
  if (value === null) return "null";
  if (typeof value === "boolean") return value ? "On" : "Off";
  if (typeof value === "string") return value === "" ? "(empty)" : value;
  if (typeof value === "number") return String(value);
  if (Array.isArray(value)) return value.length === 1 ? "1 entry" : `${value.length} entries`;
  const keys = Object.keys(value).length;
  return keys === 1 ? "1 entry" : `${keys} entries`;
}

export function isPlainObject(value: unknown): value is Record<string, JsonValue> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** Reads the value at a path of object keys. */
export function valueAt(root: JsonValue | undefined, path: readonly (string | number)[]): JsonValue | undefined {
  let current: JsonValue | undefined = root;
  for (const segment of path) {
    if (Array.isArray(current) && typeof segment === "number") current = current[segment];
    else if (isPlainObject(current) && typeof segment === "string") current = current[segment];
    else return undefined;
  }
  return current;
}
