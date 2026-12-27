/**
 * Key combinations: how they are written, read from a key press, shown and
 * spoken on each platform, and which ones may become shortcuts.
 *
 * A combination is stored as text such as `Mod+Shift+K`: modifiers in the
 * order Mod, Ctrl, Alt, Shift, then one key, joined by `+`. `Mod` is the
 * platform's command key, Cmd on macOS and Ctrl on Windows and Linux, so one
 * stored value means the natural thing on every platform. On macOS `Ctrl`
 * is the Control key, a separate modifier. The backend checks the same form
 * (`cct_domain::preferences::is_combination`).
 */

export type Os = "windows" | "macos" | "linux";

export interface Combo {
  /** Cmd on macOS, Ctrl elsewhere. */
  mod: boolean;
  /** The Control key on macOS. Not produced on Windows or Linux, where Ctrl is `mod`. */
  ctrl: boolean;
  /** Alt, or Option on macOS. */
  alt: boolean;
  shift: boolean;
  /** A capital letter, a digit, or a name such as `F2`, `Comma` or `ArrowUp`. */
  key: string;
}

/** The parts of a key press the reader needs. A `KeyboardEvent` has them all. */
export interface KeyPress {
  key: string;
  code: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  getModifierState?(key: string): boolean;
}

/** What a key press amounts to. */
export type Pressed =
  | { kind: "combo"; combo: Combo; text: string }
  /** Only modifiers are held so far. */
  | { kind: "modifiers"; held: Omit<Combo, "key"> }
  /** The Windows or Super key, which the system keeps. */
  | { kind: "system-key" }
  /** AltGr, which types characters on many keyboards. */
  | { kind: "typing" }
  /** A key that cannot be part of a shortcut. */
  | { kind: "unsupported" };

const MODIFIERS = ["Mod", "Ctrl", "Alt", "Shift"] as const;
type Modifier = (typeof MODIFIERS)[number];
const FLAGS: Record<Modifier, "mod" | "ctrl" | "alt" | "shift"> = { Mod: "mod", Ctrl: "ctrl", Alt: "alt", Shift: "shift" };

const FUNCTION_KEY = /^F([1-9]|1[0-9]|2[0-4])$/;

/** Keys with a name: how each is shown, on macOS where that differs, and how it is spoken. */
const NAMED: Record<string, { label: string; mac?: string; spoken: string }> = {
  Enter: { label: "Enter", mac: "↩", spoken: "Enter" },
  Escape: { label: "Esc", mac: "⎋", spoken: "Escape" },
  Tab: { label: "Tab", mac: "⇥", spoken: "Tab" },
  Space: { label: "Space", spoken: "Space" },
  Backspace: { label: "Backspace", mac: "⌫", spoken: "Backspace" },
  Delete: { label: "Delete", mac: "⌦", spoken: "Delete" },
  Insert: { label: "Insert", spoken: "Insert" },
  Home: { label: "Home", spoken: "Home" },
  End: { label: "End", spoken: "End" },
  PageUp: { label: "Page Up", spoken: "Page Up" },
  PageDown: { label: "Page Down", spoken: "Page Down" },
  ArrowUp: { label: "↑", spoken: "Up arrow" },
  ArrowDown: { label: "↓", spoken: "Down arrow" },
  ArrowLeft: { label: "←", spoken: "Left arrow" },
  ArrowRight: { label: "→", spoken: "Right arrow" },
  Comma: { label: ",", spoken: "Comma" },
  Period: { label: ".", spoken: "Period" },
  Slash: { label: "/", spoken: "Slash" },
  Backslash: { label: "\\", spoken: "Backslash" },
  Semicolon: { label: ";", spoken: "Semicolon" },
  Quote: { label: "'", spoken: "Quote" },
  BracketLeft: { label: "[", spoken: "Left bracket" },
  BracketRight: { label: "]", spoken: "Right bracket" },
  Minus: { label: "-", spoken: "Minus" },
  Equal: { label: "=", spoken: "Equals" },
  Backquote: { label: "`", spoken: "Backquote" },
};

/** Characters that name a key themselves, wherever a keyboard layout puts them. */
const CHARACTER_KEYS: Record<string, string> = {
  ",": "Comma",
  ".": "Period",
  "/": "Slash",
  "\\": "Backslash",
  ";": "Semicolon",
  "'": "Quote",
  "[": "BracketLeft",
  "]": "BracketRight",
  "-": "Minus",
  "=": "Equal",
  "`": "Backquote",
};

/** Values of `KeyboardEvent.key` that are modifiers on their own. */
const MODIFIER_KEYS = new Set(["Shift", "Control", "Alt", "AltGraph", "Meta", "OS", "Super", "Hyper", "Fn", "CapsLock"]);

function isKeyName(key: string): boolean {
  if (key.length === 1) return /^[A-Z0-9]$/.test(key);
  return /^[A-Z][A-Za-z0-9]{1,15}$/.test(key) && !(MODIFIERS as readonly string[]).includes(key) && key !== "Meta";
}

/** Reads a stored combination. Null when it is not in the stored form. */
export function parseCombo(text: unknown): Combo | null {
  if (typeof text !== "string" || text.length === 0 || text.length > 48) return null;
  const parts = text.split("+");
  const key = parts.pop() ?? "";
  const combo: Combo = { mod: false, ctrl: false, alt: false, shift: false, key };
  let next = 0;
  for (const part of parts) {
    const at = (MODIFIERS as readonly string[]).indexOf(part, next);
    if (at < 0) return null;
    next = at + 1;
    combo[FLAGS[MODIFIERS[at]!]] = true;
  }
  return isKeyName(key) ? combo : null;
}

/** The stored form of a combination. */
export function formatCombo(combo: Combo): string {
  const parts: string[] = [];
  if (combo.mod) parts.push("Mod");
  if (combo.ctrl) parts.push("Ctrl");
  if (combo.alt) parts.push("Alt");
  if (combo.shift) parts.push("Shift");
  parts.push(combo.key);
  return parts.join("+");
}

/**
 * The key of a press, in the stored form. The typed character is preferred,
 * so a letter is the one printed on the key whatever the layout. Where the
 * character says nothing useful (Shift or Option changed it, or the layout
 * is not Latin) the key's position is used instead.
 */
function keyName(key: string, code: string): string | null {
  if (/^[a-zA-Z]$/.test(key)) return key.toUpperCase();
  if (/^[0-9]$/.test(key)) return key;
  const character = CHARACTER_KEYS[key];
  if (character) return character;
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) return letter[1]!;
  const digit = /^Digit([0-9])$/.exec(code);
  if (digit) return digit[1]!;
  if (FUNCTION_KEY.test(key)) return key;
  if (key === " " || key === "Spacebar" || code === "Space") return "Space";
  if (key in NAMED && !(key in CHARACTER_KEYS)) return key;
  if (code in NAMED) return code;
  return null;
}

/** What a key press amounts to on `os`. */
export function readKeyPress(press: KeyPress, os: Os): Pressed {
  const mac = os === "macos";
  // AltGr types characters (it is reported as Ctrl and Alt on Windows).
  // macOS has no AltGr; Option is Alt there.
  if (!mac && press.getModifierState?.("AltGraph")) return { kind: "typing" };
  if (!mac && (press.metaKey || press.key === "Meta" || press.key === "OS")) return { kind: "system-key" };
  const held = { mod: mac ? press.metaKey : press.ctrlKey, ctrl: mac && press.ctrlKey, alt: press.altKey, shift: press.shiftKey };
  if (MODIFIER_KEYS.has(press.key)) return { kind: "modifiers", held };
  const key = keyName(press.key, press.code);
  if (!key) return { kind: "unsupported" };
  const combo = { ...held, key };
  return { kind: "combo", combo, text: formatCombo(combo) };
}

/** The stored form of a press, or null when it is not a whole combination. */
export function comboOf(press: KeyPress, os: Os): string | null {
  const pressed = readKeyPress(press, os);
  return pressed.kind === "combo" ? pressed.text : null;
}

const MODIFIER_LABELS: Record<"mac" | "other", Record<"mod" | "ctrl" | "alt" | "shift", { label: string; spoken: string }>> = {
  mac: {
    ctrl: { label: "⌃", spoken: "Control" },
    alt: { label: "⌥", spoken: "Option" },
    shift: { label: "⇧", spoken: "Shift" },
    mod: { label: "⌘", spoken: "Command" },
  },
  other: {
    mod: { label: "Ctrl", spoken: "Control" },
    ctrl: { label: "Ctrl", spoken: "Control" },
    alt: { label: "Alt", spoken: "Alt" },
    shift: { label: "Shift", spoken: "Shift" },
  },
};

/** Modifiers in the order each platform shows them: ⌃⌥⇧⌘ on macOS, Ctrl Alt Shift elsewhere. */
function modifierOrder(os: Os): ("mod" | "ctrl" | "alt" | "shift")[] {
  return os === "macos" ? ["ctrl", "alt", "shift", "mod"] : ["mod", "ctrl", "alt", "shift"];
}

function parts(combo: Omit<Combo, "key"> & { key?: string }, os: Os): { label: string; spoken: string }[] {
  const table = MODIFIER_LABELS[os === "macos" ? "mac" : "other"];
  const result = modifierOrder(os)
    .filter((flag) => combo[flag])
    .map((flag) => table[flag]);
  if (combo.key) {
    const named = NAMED[combo.key];
    const label = named ? (os === "macos" && named.mac ? named.mac : named.label) : combo.key;
    result.push({ label, spoken: named?.spoken ?? combo.key });
  }
  // Ctrl is listed once even if a stored value names both Mod and Ctrl off macOS.
  return result.filter((part, index) => result.findIndex((other) => other.label === part.label) === index);
}

/** The keys of a combination as shown on `os`, one per key cap. */
export function comboLabels(text: string, os: Os): string[] {
  const combo = parseCombo(text);
  return combo ? parts(combo, os).map((part) => part.label) : [text];
}

/** A combination as text: `Ctrl+Shift+K`, or `⇧⌘K` on macOS. */
export function comboText(text: string, os: Os): string {
  return comboLabels(text, os).join(os === "macos" ? "" : "+");
}

/** A combination in words, for screen readers: "Control Shift K". */
export function comboSpoken(text: string, os: Os): string {
  const combo = parseCombo(text);
  return combo ? parts(combo, os).map((part) => part.spoken).join(" ") : text;
}

/** Modifiers being held, as text with a trailing `+` (`Ctrl+Shift+`), for the recorder. */
export function heldText(held: Omit<Combo, "key">, os: Os): string {
  const labels = parts(held, os).map((part) => part.label);
  if (labels.length === 0) return "";
  return os === "macos" ? labels.join("") : `${labels.join("+")}+`;
}

/** Combinations the system, the web view or text editing already use, and what for. */
const RESERVED_EVERYWHERE: Record<string, string> = {
  "Mod+A": "selecting all text",
  "Mod+C": "copying",
  "Mod+V": "pasting",
  "Mod+X": "cutting",
  "Mod+Z": "undoing",
  "Mod+Shift+Z": "redoing",
  "Mod+Shift+V": "pasting",
  "Mod+F": "finding text",
  "Mod+G": "finding text",
  "Mod+Shift+G": "finding text",
  "Mod+P": "printing",
  "Mod+R": "reloading the window",
  "Mod+Shift+R": "reloading the window",
  "Mod+W": "closing the window",
  "Mod+Equal": "zooming",
  "Mod+Shift+Equal": "zooming",
  "Mod+Minus": "zooming",
  "Mod+0": "zooming",
  "Mod+Backspace": "deleting a word",
  "Mod+Delete": "deleting a word",
  "Alt+Backspace": "deleting a word",
  "Mod+Home": "moving the cursor",
  "Mod+End": "moving the cursor",
  "Mod+Shift+Home": "selecting text",
  "Mod+Shift+End": "selecting text",
  "Mod+ArrowLeft": "moving the cursor",
  "Mod+ArrowRight": "moving the cursor",
  "Mod+ArrowUp": "moving the cursor",
  "Mod+ArrowDown": "moving the cursor",
  "Mod+Shift+ArrowLeft": "selecting text",
  "Mod+Shift+ArrowRight": "selecting text",
  "Mod+Shift+ArrowUp": "selecting text",
  "Mod+Shift+ArrowDown": "selecting text",
  "Alt+ArrowLeft": "moving the cursor",
  "Alt+ArrowRight": "moving the cursor",
  "Alt+Shift+ArrowLeft": "selecting text",
  "Alt+Shift+ArrowRight": "selecting text",
  "Mod+Tab": "switching",
  "Mod+Shift+Tab": "switching",
  "Alt+Tab": "switching windows",
  "Mod+Space": "switching the input language",
  // The app's messages take this one to move to their list.
  "Alt+T": "moving to messages",
  F3: "finding text",
  "Shift+F3": "finding text",
  F5: "reloading the window",
  "Mod+F5": "reloading the window",
  F7: "caret browsing",
  F12: "developer tools",
  "Mod+Shift+I": "developer tools",
  "Mod+Shift+J": "developer tools",
  "Mod+Shift+C": "developer tools",
};

const RESERVED_BY_OS: Record<Os, Record<string, string>> = {
  macos: {
    "Mod+Q": "quitting the app",
    "Mod+H": "hiding the app",
    "Mod+Alt+H": "hiding other apps",
    "Mod+M": "minimising the window",
    "Mod+Ctrl+F": "full screen",
    "Mod+Shift+3": "screenshots",
    "Mod+Shift+4": "screenshots",
    "Mod+Shift+5": "screenshots",
    "Mod+Alt+Escape": "force quitting apps",
    "Mod+Backquote": "switching windows",
    "Mod+Ctrl+Q": "locking the screen",
    "Mod+Shift+Q": "logging out",
  },
  windows: {
    "Mod+Y": "redoing",
    "Alt+F4": "closing the window",
    "Alt+Space": "the window menu",
    "Mod+Escape": "the Start menu",
    "Mod+Shift+Escape": "the Task Manager",
    "Mod+Alt+Delete": "the security screen",
  },
  linux: {
    "Mod+Y": "redoing",
    "Alt+F4": "closing the window",
    "Alt+Space": "the window menu",
    "Mod+Shift+U": "typing special characters",
    "Mod+Alt+T": "opening a terminal",
    "Mod+Alt+Delete": "logging out",
    "Mod+Alt+ArrowLeft": "switching workspaces",
    "Mod+Alt+ArrowRight": "switching workspaces",
    "Mod+Alt+ArrowUp": "switching workspaces",
    "Mod+Alt+ArrowDown": "switching workspaces",
  },
};

/**
 * Why a combination cannot be a shortcut on `os`, as a sentence, or null
 * when it can. Conflicts with other shortcuts are checked separately.
 */
export function refusal(text: string, os: Os): string | null {
  const combo = parseCombo(text);
  if (!combo) return "That is not a key combination.";
  if (!combo.mod && !combo.ctrl && !combo.alt && !FUNCTION_KEY.test(combo.key)) {
    return os === "macos"
      ? "Add ⌘, ⌃ or ⌥ to the key, so that typing it never sets off a shortcut."
      : "Add Ctrl or Alt to the key, so that typing it never sets off a shortcut.";
  }
  const purpose = RESERVED_BY_OS[os][text] ?? RESERVED_EVERYWHERE[text];
  return purpose ? `${comboText(text, os)} is used for ${purpose}, so it can't be a shortcut here.` : null;
}

/**
 * Whether a shortcut may run while the user is typing in a box. Only one
 * with the command key (or a function key) may: Alt and Option combinations
 * type characters on many keyboards, and plain keys are text.
 */
export function worksWhileTyping(text: string): boolean {
  const combo = parseCombo(text);
  return combo !== null && (combo.mod || FUNCTION_KEY.test(combo.key));
}

const TEXT_INPUT_EXCLUDED = new Set(["checkbox", "radio", "button", "submit", "reset", "range", "color", "file", "image"]);

/** Whether a key press aimed at `target` would be typing. */
export function isTypingTarget(target: EventTarget | null): boolean {
  if (typeof Element === "undefined" || !(target instanceof Element)) return false;
  if (target instanceof HTMLInputElement) return !TEXT_INPUT_EXCLUDED.has(target.type);
  return (
    target.closest(
      'textarea, select, [contenteditable=""], [contenteditable="true"], [contenteditable="plaintext-only"], [role="textbox"], [role="combobox"], [role="searchbox"], [role="spinbutton"]',
    ) !== null
  );
}
