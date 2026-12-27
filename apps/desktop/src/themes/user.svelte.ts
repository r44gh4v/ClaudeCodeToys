/**
 * User themes at run time.
 *
 * The backend reads each folder in the data folder's `themes/`, checks every
 * value, and sends the values as data. This module writes them into one
 * style element as rules for `[data-theme="user:<id>"][data-mode="<mode>"]`,
 * so a user theme applies exactly as a built-in theme's CSS does. Nothing a
 * theme file says is placed in the page as written: the rules are built here
 * from names and values, and anything that does not look like a checked value
 * is left out, as a second line of defence.
 *
 * The content security policy allows this element through
 * `style-src 'unsafe-inline'`. Tauri drops that allowance as soon as
 * `index.html` holds an inline `<style>` of its own, which is why it has none
 * (`scripts/check-layers.mjs` checks).
 */
import { type ThemeMode, type ThemeModeTokens, type ThemeToken, type UserTheme, backend } from "@/lib/ipc";
import type { ThemeDefinition } from "./registry";

/** The `data-theme` value of a user theme is this prefix and its folder name. */
export const USER_PREFIX = "user:";
/** Shared with the first-paint script in index.html. */
export const STYLE_ID = "cct-user-themes";

const SAFE_ID = /^[a-z0-9-]{1,40}$/;
const SAFE_NAME = /^--[a-z0-9-]{1,60}$/;
const SAFE_VALUE = /^[A-Za-z0-9 #.,%+\-()/"'_]{1,240}$/;

/** Whether a value can be written into a style sheet as it is. */
export function isSafeValue(value: string): boolean {
  return SAFE_VALUE.test(value) && !value.includes("/*");
}

export function isUserThemeId(themeId: string): boolean {
  return themeId.startsWith(USER_PREFIX) && SAFE_ID.test(themeId.slice(USER_PREFIX.length));
}

/** The style rules of one theme, one block per mode. */
export function cssOf(theme: Pick<UserTheme, "id" | "tokens">): string {
  if (!SAFE_ID.test(theme.id)) return "";
  return theme.tokens
    .filter((set) => set.mode === "light" || set.mode === "dark")
    .map((set) => {
      const lines = Object.entries(set.tokens)
        .filter(([name, value]) => SAFE_NAME.test(name) && isSafeValue(value))
        .map(([name, value]) => `  ${name}: ${value};`);
      return `[data-theme="${USER_PREFIX}${theme.id}"][data-mode="${set.mode}"] {\n${lines.join("\n")}\n}`;
    })
    .join("\n\n");
}

/** A user theme as an entry of the theme picker. */
export function definitionOf(theme: Pick<UserTheme, "id" | "name" | "description" | "modes">): ThemeDefinition {
  return {
    id: `${USER_PREFIX}${theme.id}`,
    name: theme.name,
    description: theme.description || "A theme of your own.",
    modes: theme.modes,
    defaultMode: theme.modes[0] ?? "light",
  };
}

/** The values of one mode of a user theme. */
export function tokensIn(theme: Pick<UserTheme, "tokens">, mode: ThemeMode): Record<string, string> {
  return { ...(theme.tokens.find((set: ThemeModeTokens) => set.mode === mode)?.tokens ?? {}) };
}

/**
 * The values a built-in theme gives each of `names` in one mode, read from
 * the style sheets the app has loaded: the design system's defaults, then
 * the theme's first block, then the block for the mode. Reading the rules,
 * rather than an element's computed style, keeps the theme in use from
 * leaking into the copy.
 */
export function builtInTokens(themeId: string, mode: ThemeMode, names: readonly string[]): Record<string, string> {
  const plain = (selector: string) => selector.replace(/["'\s]/g, "");
  const ownSelector = `[data-theme=${themeId}]`;
  const modeSelector = `${ownSelector}[data-mode=${mode}]`;
  const defaults: Record<string, string> = {};
  const own: Record<string, string> = {};
  const forMode: Record<string, string> = {};
  const take = (rule: CSSStyleRule, into: Record<string, string>) => {
    for (let index = 0; index < rule.style.length; index++) {
      const name = rule.style.item(index);
      const value = rule.style.getPropertyValue(name).trim();
      if (value && names.includes(name)) into[name] = value;
    }
  };
  const visit = (rules: CSSRuleList) => {
    for (const rule of Array.from(rules)) {
      if (rule instanceof CSSStyleRule) {
        const selectors = rule.selectorText.split(",").map(plain);
        if (selectors.includes(":root")) take(rule, defaults);
        if (selectors.includes(ownSelector)) take(rule, own);
        if (selectors.includes(modeSelector)) take(rule, forMode);
      } else if (typeof CSSMediaRule !== "undefined" && rule instanceof CSSMediaRule) {
        // Values that depend on the system (forced colours) are not part of a theme.
        continue;
      } else if ("cssRules" in rule) {
        visit((rule as CSSGroupingRule).cssRules);
      }
    }
  };
  for (const sheet of Array.from(document.styleSheets)) {
    try {
      visit(sheet.cssRules);
    } catch {
      // A sheet from another origin cannot be read; the app loads none.
    }
  }
  return { ...defaults, ...own, ...forMode };
}

class UserThemes {
  /** Every theme folder, usable or not, as the backend checked it. */
  all = $state<UserTheme[]>([]);
  /** The tokens a theme may set, in the editor's order. */
  tokens = $state<ThemeToken[]>([]);
  loaded = $state(false);

  readonly usable: UserTheme[] = $derived(this.all.filter((theme) => !theme.problem && theme.modes.length > 0));
  readonly definitions: ThemeDefinition[] = $derived(this.usable.map(definitionOf));

  /** Reads the themes from the backend and puts the usable ones in the page. */
  async load(): Promise<void> {
    const overview = await backend.call("themes_list");
    this.all = overview.themes;
    this.tokens = overview.tokens;
    this.loaded = true;
    this.write();
  }

  /** A usable theme by its `data-theme` value. */
  find(themeId: string): UserTheme | undefined {
    return isUserThemeId(themeId) ? this.usable.find((theme) => `${USER_PREFIX}${theme.id}` === themeId) : undefined;
  }

  /** The current values of a theme in one mode, for copying it. */
  tokensOf(themeId: string, mode: ThemeMode): Record<string, string> {
    const user = this.find(themeId);
    if (user) return tokensIn(user, mode);
    return builtInTokens(themeId, mode, this.tokens.map((token) => token.name));
  }

  /** Writes every usable theme into the one style element. */
  write(): void {
    if (typeof document === "undefined") return;
    let style = document.getElementById(STYLE_ID);
    if (!style) {
      style = document.createElement("style");
      style.id = STYLE_ID;
      document.head.append(style);
    }
    style.textContent = this.usable.map(cssOf).join("\n\n");
  }
}

export const userThemes = new UserThemes();
