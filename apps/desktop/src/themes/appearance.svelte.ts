/**
 * Appearance state: which theme, which mode, how dense, how much motion.
 *
 * The choice is applied as attributes on the root element; the theme CSS
 * does the rest. It is mirrored to localStorage so the first paint already
 * has the right theme (see index.html), and saved through the backend so it
 * survives a cleared web cache. A user theme's rules are mirrored too, so it
 * paints first time as well.
 */
import { backend } from "@/lib/ipc";
import { DEFAULT_THEME_ID, type ThemeDefinition, type ThemeMode, themes } from "./registry";
import { cssOf, isUserThemeId, userThemes } from "./user.svelte";

export type ModePreference = ThemeMode | "system";
export type Density = "comfortable" | "compact";
export type Motion = "full" | "reduced";

export interface AppearanceSettings {
  theme: string;
  mode: ModePreference;
  density: Density;
  motion: Motion;
}

const STORAGE_KEY = "cct.appearance";
/** The rules and modes of the user theme in use, for the first paint (index.html reads it). */
const USER_THEME_KEY = "cct.userTheme";
const PREF_KEY = "appearance";

interface CachedUserTheme {
  id: string;
  modes: ThemeMode[];
  css: string;
}

const defaults: AppearanceSettings = {
  theme: DEFAULT_THEME_ID,
  mode: "system",
  density: "comfortable",
  motion: "full",
};

/** A theme id that can be kept: a built-in one, or one that names a user theme. */
function knownTheme(id: unknown): id is string {
  return typeof id === "string" && (themes.some((theme) => theme.id === id) || isUserThemeId(id));
}

function sanitise(value: unknown): AppearanceSettings {
  const input = (typeof value === "object" && value !== null ? value : {}) as Partial<AppearanceSettings>;
  return {
    theme: knownTheme(input.theme) ? input.theme : defaults.theme,
    mode: input.mode === "light" || input.mode === "dark" || input.mode === "system" ? input.mode : defaults.mode,
    density: input.density === "compact" ? "compact" : "comfortable",
    motion: input.motion === "reduced" ? "reduced" : "full",
  };
}

function readLocal(): AppearanceSettings {
  try {
    return sanitise(JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}"));
  } catch {
    return { ...defaults };
  }
}

function readCachedUserTheme(): CachedUserTheme | null {
  try {
    const cached = JSON.parse(localStorage.getItem(USER_THEME_KEY) ?? "null") as CachedUserTheme | null;
    return cached && typeof cached.id === "string" && Array.isArray(cached.modes) ? cached : null;
  } catch {
    return null;
  }
}

class Appearance {
  settings = $state<AppearanceSettings>(readLocal());
  private systemDark = $state(false);
  private cached = readCachedUserTheme();

  /**
   * Every theme that can be chosen: the built-in ones, then the user's own
   * that can be used.
   */
  readonly available: ThemeDefinition[] = $derived([...themes, ...userThemes.definitions]);

  /** The theme in use. A user theme not read yet is described by what was cached at the last start. */
  readonly current: ThemeDefinition = $derived.by(() => {
    const id = this.settings.theme;
    const known = this.available.find((theme) => theme.id === id);
    if (known) return known;
    if (isUserThemeId(id) && !userThemes.loaded) {
      const modes = this.cached?.id === id ? this.cached.modes : (["light", "dark"] as ThemeMode[]);
      return { id, name: "", description: "", modes, defaultMode: modes[0] ?? "light" };
    }
    return themes.find((theme) => theme.id === DEFAULT_THEME_ID) ?? themes[0]!;
  });

  /** The mode in effect after resolving "system" and the theme's modes. */
  readonly resolvedMode: ThemeMode = $derived.by(() => {
    const wanted: ThemeMode = this.settings.mode === "system" ? (this.systemDark ? "dark" : "light") : this.settings.mode;
    return this.current.modes.includes(wanted) ? wanted : this.current.defaultMode;
  });

  constructor() {
    if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
      const query = window.matchMedia("(prefers-color-scheme: dark)");
      this.systemDark = query.matches;
      query.addEventListener("change", (event) => {
        this.systemDark = event.matches;
        this.apply();
      });
    }
    this.apply();
  }

  /** Writes the current choice onto the root element. */
  apply(): void {
    if (typeof document === "undefined") return;
    const root = document.documentElement;
    root.dataset.theme = this.current.id;
    root.dataset.mode = this.resolvedMode;
    root.dataset.density = this.settings.density;
    root.dataset.motion = this.settings.motion;
  }

  /** Keeps the rules of the user theme in use for the next first paint, or forgets them. */
  private remember(): void {
    const theme = userThemes.find(this.settings.theme);
    try {
      if (theme) {
        this.cached = { id: this.settings.theme, modes: theme.modes, css: cssOf(theme) };
        localStorage.setItem(USER_THEME_KEY, JSON.stringify(this.cached));
      } else if (userThemes.loaded) {
        this.cached = null;
        localStorage.removeItem(USER_THEME_KEY);
      }
    } catch {
      // Storage may be unavailable; the theme still applies once loaded.
    }
  }

  update(change: Partial<AppearanceSettings>): void {
    this.settings = sanitise({ ...this.settings, ...change });
    this.apply();
    this.remember();
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(this.settings));
    } catch {
      // Storage may be unavailable; the backend copy still persists.
    }
    void backend.call("prefs_set", { key: PREF_KEY, value: { ...this.settings } }).catch(() => undefined);
  }

  /**
   * Reads the user's themes again, after one was added, changed or removed.
   * If the theme in use can no longer be used, the default takes its place.
   */
  async refreshUserThemes(): Promise<void> {
    await userThemes.load();
    if (isUserThemeId(this.settings.theme) && !userThemes.find(this.settings.theme)) {
      this.update({ theme: DEFAULT_THEME_ID });
    } else {
      this.apply();
      this.remember();
    }
  }

  /** Adopts the saved choice from the backend, when it differs, and reads the user's themes. */
  async restore(): Promise<void> {
    try {
      const prefs = await backend.call("prefs_all");
      const saved = prefs.find((pref) => pref.key === PREF_KEY);
      if (saved) {
        this.settings = sanitise(saved.value);
        this.apply();
        localStorage.setItem(STORAGE_KEY, JSON.stringify(this.settings));
      }
    } catch {
      // Keep the local choice.
    }
    try {
      await this.refreshUserThemes();
    } catch {
      // The user's themes could not be read; a cached one stays in place.
    }
  }
}

export const appearance = new Appearance();
