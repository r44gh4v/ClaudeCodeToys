/**
 * The logic behind the app's Settings page that does not need a screen: where
 * an address points, how its rows sum things up, what the shortcut recorder
 * makes of a key press, and what an imported preferences file would change.
 */
import type { JsonValue, PrefEntry } from "@/lib/ipc";
import { type KeyPress, type Os, comboText, heldText, readKeyPress, refusal } from "@/lib/keys";
import { mergeOrder, sameOrder } from "@/lib/ordering";
import { PREF_KEYS, readLayout, readShortcuts } from "@/lib/preferences";
import { overviewSections } from "@/navigation/overview";
import { pageId, pages } from "@/navigation/pages";
import { type Binding, holderOf, resolveBindings, shortcutActions } from "@/navigation/shortcuts";

/** The long editors, each behind a row of General. */
export type Editor = "shortcuts" | "sidebar" | "overview";

/** A part of the page, and the editor to open there, if any. */
export interface Place {
  /** The id of the element to go to. */
  id: string;
  editor?: Editor;
}

const places: Readonly<Record<string, Place>> = {
  appearance: { id: "settings-appearance" },
  general: { id: "settings-general" },
  data: { id: "settings-data" },
  about: { id: "settings-about" },
  shortcuts: { id: "choose-shortcuts", editor: "shortcuts" },
  sidebar: { id: "choose-sidebar", editor: "sidebar" },
  overview: { id: "choose-overview", editor: "overview" },
  // Names that addresses of the earlier pages used.
  transfer: { id: "settings-data" },
  reference: { id: "settings-general" },
};

/** Where `?section=` points. Nothing for a name the page does not have. */
export function placeOf(section: string | undefined): Place | null {
  return section !== undefined && Object.hasOwn(places, section) ? places[section]! : null;
}

/** How much of a list is shown, such as "All 5 parts shown". */
export function shownSummary(ids: readonly string[], hidden: ReadonlySet<string>, one: string, many: string): string {
  const shown = ids.filter((id) => !hidden.has(id)).length;
  return shown === ids.length ? `All ${plural(ids.length, one, many)} shown` : `${shown} of ${plural(ids.length, one, many)} shown`;
}

/** The look as it ships, which "Restore defaults" brings back. */
export const DEFAULT_LOOK = { mode: "system", density: "comfortable", face: "geist", motion: "full" } as const;

/** Where problems are reported: beside the privacy page, `<project>/blob/main/PRIVACY.md`, in the same project. */
export function issuesUrl(privacyUrl: string): string {
  return new URL("../../issues", privacyUrl).href;
}

export type Tone = "neutral" | "success" | "danger";

/** What the shortcut recorder shows after a key press. */
export interface Recording {
  /** The keys, as the box shows them. */
  display: string;
  /** The combination Save would store. Null while there is nothing to save. */
  candidate: string | null;
  message: string;
  tone: Tone;
  /** Only modifiers are held: the key is still to come. */
  partial: boolean;
}

/** The recorder before a key is pressed. */
export function startRecording(binding: Binding, os: Os): Recording {
  const message = binding.combo ? `Now ${comboText(binding.combo, os)}. Press the keys you want instead.` : "Press the keys you want to use.";
  return { display: "", candidate: null, tone: "neutral", message, partial: false };
}

const refused = (display: string, message: string): Recording => ({ display, candidate: null, tone: "danger", message, partial: false });

/**
 * What a key press in the recorder means for `actionId`. Null when the key
 * should do its usual job instead: Tab and Shift+Tab move on, Escape closes,
 * Enter saves.
 */
export function recordPress(press: KeyPress, os: Os, bindings: readonly Binding[], actionId: string): Recording | null {
  const plain = !press.ctrlKey && !press.metaKey && !press.altKey;
  if (plain && (press.key === "Tab" || press.key === "Escape" || (press.key === "Enter" && !press.shiftKey))) return null;

  const pressed = readKeyPress(press, os);
  switch (pressed.kind) {
    case "modifiers":
      return { display: heldText(pressed.held, os), candidate: null, tone: "neutral", message: "Now press the key to go with it.", partial: true };
    case "system-key":
      return refused("", os === "linux" ? "Shortcuts can't use the Super key: the desktop keeps it." : "Shortcuts can't use the Windows key: the system keeps it.");
    case "typing":
      return refused("", "AltGr types characters, so it can't be part of a shortcut.");
    case "unsupported":
      return refused("", "That key can't be part of a shortcut.");
    case "combo": {
      const text = comboText(pressed.text, os);
      const reason = refusal(pressed.text, os);
      if (reason) return refused(text, reason);
      if (bindings.find((binding) => binding.action.id === actionId)?.combo === pressed.text) {
        return { display: text, candidate: null, tone: "neutral", message: "That is already its shortcut.", partial: false };
      }
      const holder = holderOf(bindings, pressed.text, actionId);
      if (holder) return refused(text, `${text} is already used by “${holder.title}”. Change that one first, or choose other keys.`);
      return { display: text, candidate: pressed.text, tone: "success", message: `${text} is free. Save to use it.`, partial: false };
    }
  }
}

/** One line on the shortcut of an action that is not as shipped. */
export function bindingNote(binding: Binding, os: Os): string | undefined {
  const shipped = binding.action.defaultCombo;
  switch (binding.state) {
    case "custom":
      return shipped ? `Changed from ${comboText(shipped, os)}.` : undefined;
    case "off":
      return shipped ? `Turned off. It was ${comboText(shipped, os)}.` : undefined;
    case "displaced": {
      if (!binding.clash) return undefined;
      const keys = comboText(binding.clash.combo, os);
      const holder = binding.heldBy?.title ?? "another action";
      return binding.clash.chosen ? `None. ${keys} was chosen for this and for “${holder}”, which keeps it.` : `None, because ${keys} is used by “${holder}”.`;
    }
    case "refused":
      return binding.refused ? `None. ${binding.refused.reason}` : undefined;
    default:
      return undefined;
  }
}

/** What importing a preferences file would do to one area. */
export interface AreaChange {
  key: string;
  title: string;
  change: string;
}

const AREAS = [
  { key: PREF_KEYS.shortcuts, title: "Keyboard shortcuts" },
  { key: PREF_KEYS.sidebar, title: "Sidebar" },
  { key: PREF_KEYS.dashboard, title: "Overview" },
] as const;

function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

function describeLayout(value: JsonValue, defaults: readonly string[], noun: [string, string]): string {
  const layout = readLayout(value);
  if (!layout) return "Not readable, so yours stay as they are";
  const hidden = layout.hidden.filter((id) => defaults.includes(id)).length;
  const moved = !sameOrder(mergeOrder(defaults, layout.order), defaults);
  const parts = [moved ? "a different order" : "", hidden > 0 ? `${plural(hidden, ...noun)} hidden` : ""].filter(Boolean);
  if (parts.length === 0) return "The defaults";
  const sentence = parts.join(", ");
  return sentence[0]!.toUpperCase() + sentence.slice(1);
}

/** What applying `entries` would change on a computer running `os`, area by area, in words. */
export function describeImport(entries: readonly PrefEntry[], os: Os): AreaChange[] {
  return AREAS.map(({ key, title }) => {
    const entry = entries.find((candidate) => candidate.key === key);
    if (!entry) return { key, title, change: "Not in this file, so yours stay as they are" };
    if (entry.value === null) return { key, title, change: "The defaults" };
    if (key === PREF_KEYS.shortcuts) {
      const overrides = readShortcuts(entry.value);
      if (!overrides) return { key, title, change: "Not readable, so yours stay as they are" };
      // Resolved as they would be once applied, so the preview counts what the page will then show.
      const result = resolveBindings(shortcutActions, overrides, (combo) => refusal(combo, os));
      const used = result.filter((binding) => binding.state === "custom" || binding.state === "off").length;
      const kept = result.filter((binding) => binding.state === "refused").length;
      const doubled = result.filter((binding) => binding.clash?.chosen).length;
      const leftOut = (count: number, one: string, many: string) =>
        count > 0 ? `${plural(count, "is", "are")} left out, because ${count === 1 ? one : many}` : "";
      const parts = [
        used > 0 ? `${plural(used, "shortcut differs", "shortcuts differ")} from the defaults` : "",
        leftOut(kept, "this computer keeps its keys for itself", "this computer keeps their keys for itself"),
        leftOut(doubled, "another action in the file has its keys", "other actions in the file have their keys"),
      ].filter(Boolean);
      return { key, title, change: parts.length === 0 ? "The defaults" : parts.join(", and ") };
    }
    if (key === PREF_KEYS.sidebar) return { key, title, change: describeLayout(entry.value, pages.map(pageId), ["page", "pages"]) };
    return { key, title, change: describeLayout(entry.value, overviewSections.map((section) => section.id), ["section", "sections"]) };
  });
}
