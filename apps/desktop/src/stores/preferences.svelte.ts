/**
 * The preferences the user arranges by hand: keyboard shortcuts, the
 * sidebar, the Overview's sections and the project order.
 *
 * They are read once when the app starts and saved through the backend's
 * preferences (`prefs_set`), which checks their shape. A change applies at
 * once and is saved in the background, one save after another, so the last
 * change is always the one kept. A stored value that cannot be read leaves
 * the defaults in use for that key and is reported once (`unreadable`);
 * what was stored stays as it is until the user changes that part.
 */
import { toast } from "svelte-sonner";
import { BackendError, type JsonValue, type PrefEntry, backend } from "@/lib/ipc";
import { refusal } from "@/lib/keys";
import {
  type Layout,
  PREF_KEYS,
  PREF_LABELS,
  type PrefKey,
  type ProjectOrder,
  type ShortcutOverrides,
  defaultLayout,
  isRecord,
  readLayout,
  readProjectOrder,
  readShortcuts,
} from "@/lib/preferences";
import { type Binding, resolveBindings, shortcutActions, withShortcut } from "@/navigation/shortcuts";
import { platform } from "./platform.svelte";

const KEYS: readonly PrefKey[] = Object.values(PREF_KEYS);

function isPrefKey(key: string): key is PrefKey {
  return (KEYS as readonly string[]).includes(key);
}

class Preferences {
  /** True once the stored preferences were read, or reading them failed. */
  loaded = $state(false);
  shortcuts = $state<ShortcutOverrides>({});
  sidebar = $state<Layout>(defaultLayout);
  dashboard = $state<Layout>(defaultLayout);
  projectOrder = $state<ProjectOrder>({});
  /** Keys whose stored value could not be read. Their defaults are in use. */
  unreadable = $state<PrefKey[]>([]);
  /** True while a new shortcut is being recorded: no shortcut runs then. */
  recording = $state(false);

  /** Every action's shortcut as it stands. */
  readonly bindings: Binding[] = $derived(
    resolveBindings(shortcutActions, this.shortcuts, (combo) => refusal(combo, platform.os)),
  );

  /** What the backend holds, as read, so fields this version does not know are written back. */
  #stored = new Map<PrefKey, unknown>();
  #saving: Promise<void> = Promise.resolve();
  /** Saves queued or running, per key, and the keys one of them failed for. */
  #pending = new Map<PrefKey, number>();
  #failed = new Set<PrefKey>();

  /**
   * Reads the stored preferences. Returns the keys that could not be read,
   * so the caller can say so once.
   */
  async restore(): Promise<PrefKey[]> {
    let entries: PrefEntry[];
    try {
      entries = await backend.call("prefs_all");
    } catch {
      // Keep the defaults; nothing was read, so nothing is reported as unreadable.
      this.loaded = true;
      return [];
    }
    this.#stored.clear();
    const unreadable: PrefKey[] = [];
    for (const key of KEYS) {
      const entry = entries.find((candidate) => candidate.key === key);
      if (entry) this.#stored.set(key, entry.value);
      if (!this.#adopt(key, entry?.value ?? null)) unreadable.push(key);
    }
    this.unreadable = unreadable;
    this.loaded = true;
    return unreadable;
  }

  /** Puts a stored value into effect. False when it cannot be read; the defaults apply then. */
  #adopt(key: PrefKey, value: unknown): boolean {
    const absent = value === null || value === undefined;
    switch (key) {
      case "shortcuts": {
        const read = absent ? {} : readShortcuts(value);
        this.shortcuts = read ?? {};
        return read !== null;
      }
      case "sidebar":
      case "dashboard": {
        const read = absent ? defaultLayout : readLayout(value);
        this[key] = read ?? defaultLayout;
        return read !== null;
      }
      case "projects.order": {
        const read = absent ? {} : readProjectOrder(value);
        this.projectOrder = read ?? {};
        return read !== null;
      }
    }
  }

  /** Gives an action a combination; `null` turns it off, `undefined` brings back its default. */
  setShortcut(actionId: string, combo: string | null | undefined): void {
    this.shortcuts = withShortcut(this.shortcuts, actionId, combo);
    void this.#save("shortcuts", Object.keys(this.shortcuts).length > 0 ? $state.snapshot(this.shortcuts) : null);
  }

  resetShortcuts(): void {
    this.shortcuts = {};
    void this.#save("shortcuts", null);
  }

  /** Stores a layout of the sidebar or the Overview, keeping fields a newer version added. */
  setLayout(key: "sidebar" | "dashboard", layout: Layout): void {
    this[key] = { order: [...layout.order], hidden: [...layout.hidden] };
    const stored = this.#stored.get(key);
    const base = isRecord(stored) && readLayout(stored) ? stored : {};
    void this.#save(key, { ...(base as Record<string, JsonValue>), order: [...layout.order], hidden: [...layout.hidden] });
  }

  resetLayout(key: "sidebar" | "dashboard"): void {
    this[key] = defaultLayout;
    void this.#save(key, null);
  }

  /** Stores the order of one environment's projects. An empty list brings back the automatic order. */
  setProjectOrder(environment: string, ids: readonly string[]): void {
    const next: ProjectOrder = { ...$state.snapshot(this.projectOrder) };
    if (ids.length > 0) next[environment] = [...ids];
    else delete next[environment];
    this.projectOrder = next;
    void this.#save("projects.order", Object.keys(next).length > 0 ? next : null);
  }

  /**
   * The stored values of the shareable keys, to put back after an import. A
   * value that could not be read gives `null`: the defaults it left in use
   * are what can be put back, since the backend refuses to store it again.
   */
  snapshot(keys: readonly PrefKey[]): PrefEntry[] {
    return keys.map((key) => ({ key, value: (this.unreadable.includes(key) ? null : (this.#stored.get(key) ?? null)) as JsonValue }));
  }

  /**
   * Stores entries read from a preferences file (or a snapshot). `null`
   * brings back the defaults. Resolves to whether every one was saved.
   */
  async applyEntries(entries: readonly PrefEntry[]): Promise<boolean> {
    const saves: Promise<boolean>[] = [];
    for (const entry of entries) {
      if (!isPrefKey(entry.key)) continue;
      this.#adopt(entry.key, entry.value);
      saves.push(this.#save(entry.key, entry.value));
    }
    return (await Promise.all(saves)).every(Boolean);
  }

  /** Resolves when every change made so far has been saved or has failed. */
  whenSaved(): Promise<void> {
    return this.#saving;
  }

  /**
   * Queues the save of one key after the ones before it. Resolves to whether
   * it was saved. When one fails, the screen is put back in line with what
   * is stored only after the last queued save of that key has settled, so a
   * later change that did get through is not shown as undone.
   */
  #save(key: PrefKey, value: JsonValue | null): Promise<boolean> {
    this.#pending.set(key, (this.#pending.get(key) ?? 0) + 1);
    const save = async (): Promise<boolean> => {
      let saved = false;
      try {
        await backend.call("prefs_set", { key, value });
        if (value === null) this.#stored.delete(key);
        else this.#stored.set(key, value);
        this.unreadable = this.unreadable.filter((other) => other !== key);
        saved = true;
      } catch (error) {
        this.#failed.add(key);
        toast.error(`Your change to the ${PREF_LABELS[key]} could not be saved.`, {
          description: error instanceof BackendError ? error.message : undefined,
        });
      }
      const left = (this.#pending.get(key) ?? 1) - 1;
      if (left > 0) this.#pending.set(key, left);
      else this.#pending.delete(key);
      if (left === 0 && this.#failed.delete(key)) await this.#reload(key);
      return saved;
    };
    const saved = this.#saving.then(save, save);
    this.#saving = saved.then(() => undefined);
    return saved;
  }

  /** Shows what is really stored for `key` again, after a save failed. */
  async #reload(key: PrefKey): Promise<void> {
    try {
      const entries = await backend.call("prefs_all");
      const value = entries.find((entry) => entry.key === key)?.value ?? null;
      if (value === null) this.#stored.delete(key);
      else this.#stored.set(key, value);
      this.#adopt(key, value);
    } catch {
      // Keep what is shown; the next change tries again.
    }
  }
}

export const preferences = new Preferences();
