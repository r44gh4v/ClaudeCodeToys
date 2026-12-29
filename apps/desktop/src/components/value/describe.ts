/**
 * How registry value types map to editors. The registry says what shape a
 * value has; this decides which control shows it. A type nobody recognises
 * falls back to the JSON editor, so nothing is ever uneditable.
 */
import type { AcceptedValue, JsonValue, ValueSpec, ValueType } from "@/lib/ipc";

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

/**
 * How sessions start, in the same words wherever a mode is chosen or shown. A
 * mode this app does not know keeps its own name.
 */
const MODE_WORDS: Record<string, string> = {
  default: "Ask first",
  manual: "Ask first (manual)",
  acceptEdits: "Accept edits",
  plan: "Plan only",
  auto: "Auto mode",
  dontAsk: "Refuse instead of asking",
  bypassPermissions: "Skip all questions",
};

export const modeWord = (mode: string) => (Object.hasOwn(MODE_WORDS, mode) ? MODE_WORDS[mode]! : mode);

/**
 * Values whose words cannot be made from the way they are written. Claude
 * Code's own spelling is still what is written to the file.
 */
const WORDS: Record<string, string> = {
  default: "Standard",
  xhigh: "Extra high",
  dontAsk: "Don't ask",
  powershell: "PowerShell",
  iterm2: "iTerm2",
  iterm2_with_bell: "iTerm2 with bell",
  tmux: "tmux",
  claudeai: "Claude account",
  "dark-ansi": "Dark, terminal colours",
  "light-ansi": "Light, terminal colours",
  "dark-daltonized": "Dark, colour-blind friendly",
  "light-daltonized": "Light, colour-blind friendly",
  "12-hour": "12-hour",
  "24-hour": "24-hour",
  "24-hour-utc": "24-hour, UTC",
};

/**
 * A listed value in plain words: "acceptEdits" reads "Accept edits". Anything
 * that is not a word stays as written. `among` is the list it is chosen from,
 * which tells a starting mode from another setting's "default" or "auto".
 */
export function valueWords(value: string, among: readonly AcceptedValue[] = []): string {
  if (isModeList(among) && Object.hasOwn(MODE_WORDS, value)) return MODE_WORDS[value]!;
  // A setting whose one value is "disable" blocks something. "Disable" beside "Block ..." would read as the block turned off.
  if (value === "disable" && among.length === 1) return "Blocked";
  if (Object.hasOwn(WORDS, value)) return WORDS[value]!;
  // A list that holds a proper name is a list of names: each is shown as written.
  if (among.some((other) => /^[A-Z]/.test(other.value))) return value;
  if (!/^[a-z]+([A-Z][a-z]+)*([-_][a-z]+)*$/.test(value)) return value;
  const words = value.replace(/([A-Z])/g, " $1").replace(/[-_]/g, " ").toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/**
 * The usual values of a box, followed by the names found on this computer,
 * each once.
 */
export function withFound(spec: ValueSpec, found: readonly { name: string; description: string }[]): ValueSpec {
  const usual = spec.accepted.map((option) => option.value);
  const others = found
    .filter((one, at) => !usual.includes(one.name) && found.findIndex((other) => other.name === one.name) === at)
    .map((one) => ({ value: one.name, description: one.description }));
  return { ...spec, accepted: [...spec.accepted, ...others] };
}

/** Whether these are the ways a session can start, which have names of their own. */
export const isModeList = (options: readonly { value: string }[]) => options.some((option) => option.value === "bypassPermissions");

/** What one member of a list or a map is called, judged from the setting's name. */
export function memberNoun(key: string): readonly [string, string] {
  if (/^permissions\.(allow|ask|deny)$|^autoMode\./.test(key)) return ["rule", "rules"];
  if (/(^|\.)env$/.test(key)) return ["variable", "variables"];
  if (/Plugins$/i.test(key)) return ["plugin", "plugins"];
  if (/(Servers|McpServers)$/i.test(key)) return ["server", "servers"];
  if (/Models$/i.test(key)) return ["model", "models"];
  if (/(Directories|Folders)$/i.test(key)) return ["folder", "folders"];
  if (key === "hooks") return ["event", "events"];
  return ["item", "items"];
}

/** A short, human description of a value for read-only display. `key` names what its members are. */
export function summarise(value: JsonValue | undefined, key = ""): string {
  if (value === undefined) return "Not set";
  if (value === null) return "null";
  if (typeof value === "boolean") return value ? "On" : "Off";
  if (typeof value === "string") return value === "" ? "(empty)" : value;
  if (typeof value === "number") return String(value);
  const count = Array.isArray(value) ? value.length : Object.keys(value).length;
  if (count === 0) return "None";
  const [one, many] = memberNoun(key);
  return `${count} ${count === 1 ? one : many}`;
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
