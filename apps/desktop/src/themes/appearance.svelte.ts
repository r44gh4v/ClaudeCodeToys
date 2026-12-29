/**
 * Appearance state: which theme, which mode, how dense, which typeface, how
 * much motion.
 *
 * The choice is applied as attributes on the root element; the theme CSS
 * does the rest. It is mirrored to localStorage so the first paint already
 * looks right (see index.html), and saved through the backend so it survives
 * a cleared web cache.
 */
import { backend } from "@/lib/ipc";
import { reportTheme } from "@/lib/native";
import { DEFAULT_THEME_ID, type ThemeDefinition, type ThemeMode, findTheme, themes } from "./registry";

export type ModePreference = ThemeMode | "system";
export type Density = "comfortable" | "compact";
export type Face = "geist" | "system";
export type Motion = "full" | "reduced";

export interface AppearanceSettings {
  theme: string;
  mode: ModePreference;
  density: Density;
  face: Face;
  motion: Motion;
}

const STORAGE_KEY = "cct.appearance";
const PREF_KEY = "appearance";

const defaults: AppearanceSettings = {
  theme: DEFAULT_THEME_ID,
  mode: "system",
  density: "comfortable",
  face: "geist",
  motion: "full",
};

/** Reads a saved choice. A theme that no longer exists becomes the default, without complaint. */
function sanitise(value: unknown): AppearanceSettings {
  const input = (typeof value === "object" && value !== null ? value : {}) as Partial<AppearanceSettings>;
  return {
    theme: themes.some((theme) => theme.id === input.theme) ? (input.theme as string) : defaults.theme,
    mode: input.mode === "light" || input.mode === "dark" || input.mode === "system" ? input.mode : defaults.mode,
    density: input.density === "compact" ? "compact" : "comfortable",
    face: input.face === "system" ? "system" : "geist",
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

class Appearance {
  settings = $state<AppearanceSettings>(readLocal());
  private systemDark = $state(false);
  /** The choice the desktop window was last told. */
  private told: ModePreference | undefined;

  /** The theme in use. */
  readonly current: ThemeDefinition = $derived(findTheme(this.settings.theme));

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
    root.dataset.face = this.settings.face;
    root.dataset.motion = this.settings.motion;
    if (this.told !== this.settings.mode) {
      this.told = this.settings.mode;
      reportTheme(this.told);
    }
  }

  update(change: Partial<AppearanceSettings>): void {
    this.settings = sanitise({ ...this.settings, ...change });
    this.apply();
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(this.settings));
    } catch {
      // Storage may be unavailable; the backend copy still persists.
    }
    void backend.call("prefs_set", { key: PREF_KEY, value: { ...this.settings } }).catch(() => undefined);
  }

  /** Adopts the saved choice from the backend, when it differs. */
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
  }
}

export const appearance = new Appearance();
