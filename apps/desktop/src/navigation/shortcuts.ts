/**
 * The shortcut registry: every action a key combination can start, each
 * declared once with an id, a title and its default combination. The shell
 * runs them, the command palette and the top bar show their keys, and the
 * Settings page changes them. The user's changes are stored as the
 * preference `shortcuts` (action id to combination, `null` for none); an
 * action it does not name keeps its default.
 *
 * Every page gets a "Go to" action, so a new page can be given a shortcut
 * without any change here. Only a few have one by default.
 */
import type { ShortcutOverrides } from "@/lib/preferences";
import { pageId, pages } from "./pages";

/** Actions that are not "go to a page". The shell has a handler for each. */
export type CommandId = "search" | "theme.mode";

export interface ShortcutAction {
  id: string;
  title: string;
  /** Its combination until the user changes it. Null for none. */
  defaultCombo: string | null;
  /** The page a "Go to" action opens. */
  page?: string;
  /** What the action does, when it is not "go to a page". */
  command?: CommandId;
}

const commands: readonly ShortcutAction[] = [
  { id: "search", title: "Search", defaultCombo: "Mod+K", command: "search" },
  { id: "theme.mode", title: "Switch between light and dark", defaultCombo: "Mod+Shift+L", command: "theme.mode" },
];

/** The pages that have a shortcut out of the box. */
const pageDefaults: Readonly<Record<string, string>> = {
  overview: "Mod+Shift+O",
  settings: "Mod+Shift+S",
  history: "Mod+Shift+H",
  app: "Mod+Comma",
};

/** Pages that are now part of the Settings page, the one whose key counts first. */
const REPLACED = ["go.preferences", "go.appearance"] as const;

/**
 * Saved and imported choices can still name a page that is gone. The choice
 * made for it moves to the page that took its place, so that keys the user
 * turned off or changed do not come back as they were shipped.
 */
function currentOverrides(overrides: ShortcutOverrides): ShortcutOverrides {
  const next = { ...overrides };
  const from = REPLACED.find((id) => Object.hasOwn(next, id));
  if (from && !Object.hasOwn(next, "go.app")) next["go.app"] = next[from] ?? null;
  for (const id of REPLACED) delete next[id];
  return next;
}

export const shortcutActions: readonly ShortcutAction[] = [
  ...commands,
  ...pages.map((page) => ({
    id: `go.${pageId(page)}`,
    title: `Go to ${page.title}`,
    defaultCombo: pageDefaults[pageId(page)] ?? null,
    page: page.path,
  })),
];

export function findShortcutAction(id: string): ShortcutAction | undefined {
  return shortcutActions.find((action) => action.id === id);
}

/** The shortcut of an action as it stands. */
export interface Binding {
  action: ShortcutAction;
  /** The combination in effect. Null for none. */
  combo: string | null;
  /**
   * `default`: as shipped. `custom`: chosen by the user. `off`: turned off by
   * the user. `displaced`: another action has the keys it wants, either its
   * default (taken by a shortcut the user chose, for instance before an
   * update added this default) or keys chosen for both (in an imported file,
   * or by hand).
   * `refused`: the user's choice is not allowed on this computer (it
   * arrived in an imported file, or was written by hand), so it is left out.
   */
  state: "default" | "custom" | "off" | "displaced" | "refused";
  /** For `displaced`: the action that has the combination. */
  heldBy?: ShortcutAction;
  /** For `displaced`: the combination, and whether it was chosen for this action or is its default. */
  clash?: { combo: string; chosen: boolean };
  /** For `refused`: the combination that was left out, and why. */
  refused?: { combo: string; reason: string };
}

/**
 * Every action's combination, from the defaults and the user's changes.
 * The user's choices are placed first, so one of them always wins over a
 * default that wants the same keys; that default's action is left without
 * a shortcut and says why. Two actions never share a combination.
 *
 * `refuse` says why a combination cannot be used on this computer, or
 * returns null. A choice it refuses is left out, so keys the system or the
 * text boxes keep for themselves are never taken, whichever way the choice
 * arrived (recorded here, imported from another computer, edited by hand).
 */
export function resolveBindings(
  actions: readonly ShortcutAction[],
  saved: ShortcutOverrides,
  refuse: (combo: string) => string | null = () => null,
): Binding[] {
  const overrides = currentOverrides(saved);
  const taken = new Map<string, ShortcutAction>();
  const result = new Map<string, Binding>();
  for (const action of actions) {
    if (!Object.hasOwn(overrides, action.id)) continue;
    const combo = overrides[action.id] ?? null;
    const holder = combo === null ? undefined : taken.get(combo);
    const reason = combo === null ? null : refuse(combo);
    if (combo === null) result.set(action.id, { action, combo: null, state: "off" });
    else if (reason !== null) result.set(action.id, { action, combo: null, state: "refused", refused: { combo, reason } });
    else if (holder) result.set(action.id, { action, combo: null, state: "displaced", heldBy: holder, clash: { combo, chosen: true } });
    else {
      taken.set(combo, action);
      result.set(action.id, { action, combo, state: combo === action.defaultCombo ? "default" : "custom" });
    }
  }
  for (const action of actions) {
    if (result.has(action.id)) continue;
    const combo = action.defaultCombo;
    const holder = combo === null ? undefined : taken.get(combo);
    if (combo !== null && holder) {
      result.set(action.id, { action, combo: null, state: "displaced", heldBy: holder, clash: { combo, chosen: false } });
      continue;
    }
    if (combo !== null) taken.set(combo, action);
    result.set(action.id, { action, combo, state: "default" });
  }
  return actions.map((action) => result.get(action.id)!);
}

/** The action a combination runs, if any. */
export function actionFor(bindings: readonly Binding[], combo: string): ShortcutAction | undefined {
  return bindings.find((binding) => binding.combo === combo)?.action;
}

/** The action other than `actionId` that already has `combo`, if any. */
export function holderOf(bindings: readonly Binding[], combo: string, actionId: string): ShortcutAction | undefined {
  return bindings.find((binding) => binding.combo === combo && binding.action.id !== actionId)?.action;
}

/**
 * The overrides after giving `actionId` the combination `combo`: `null`
 * turns it off, `undefined` brings back its default. A choice equal to the
 * default is not stored, so a later change of default reaches the user.
 */
export function withShortcut(overrides: ShortcutOverrides, actionId: string, combo: string | null | undefined): ShortcutOverrides {
  const next = currentOverrides(overrides);
  const action = findShortcutAction(actionId);
  if (combo === undefined || (action && combo === action.defaultCombo)) delete next[actionId];
  else next[actionId] = combo;
  return next;
}
