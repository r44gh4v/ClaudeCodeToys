import { describe, expect, it } from "vitest";
import { type Os, parseCombo, refusal } from "@/lib/keys";
import { pageId, pages } from "./pages";
import { type ShortcutAction, actionFor, holderOf, resolveBindings, shortcutActions, withShortcut } from "./shortcuts";

const action = (id: string, defaultCombo: string | null): ShortcutAction => ({ id, title: id, defaultCombo });

describe("the shortcut registry", () => {
  it("declares every action once", () => {
    const ids = shortcutActions.map((entry) => entry.id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it("has a Go to action for every page", () => {
    for (const page of pages) {
      expect(shortcutActions.find((entry) => entry.id === `go.${pageId(page)}`)?.page, page.title).toBe(page.path);
    }
  });

  it("ships with search on the command key and K, and a few useful others", () => {
    const defaults = Object.fromEntries(shortcutActions.filter((entry) => entry.defaultCombo).map((entry) => [entry.id, entry.defaultCombo]));
    expect(defaults).toMatchObject({ search: "Mod+K", "go.settings": "Mod+Shift+S", "go.history": "Mod+Shift+H", "theme.mode": "Mod+Shift+L" });
  });

  it("ships defaults that are valid, allowed on every platform and never shared", () => {
    const defaults = shortcutActions.flatMap((entry) => (entry.defaultCombo ? [entry.defaultCombo] : []));
    expect(new Set(defaults).size).toBe(defaults.length);
    for (const combo of defaults) {
      expect(parseCombo(combo), combo).not.toBeNull();
      for (const os of ["windows", "macos", "linux"] as Os[]) expect(refusal(combo, os), `${combo} on ${os}`).toBeNull();
    }
  });
});

describe("resolving shortcuts with the user's changes", () => {
  const actions = [action("search", "Mod+K"), action("go.settings", "Mod+Shift+S"), action("go.usage", null)];

  it("uses the defaults when nothing was changed", () => {
    expect(resolveBindings(actions, {}).map((binding) => [binding.action.id, binding.combo, binding.state])).toEqual([
      ["search", "Mod+K", "default"],
      ["go.settings", "Mod+Shift+S", "default"],
      ["go.usage", null, "default"],
    ]);
  });

  it("applies changes, turns off, and ignores actions it does not know", () => {
    const bindings = resolveBindings(actions, { search: "Mod+J", "go.settings": null, "go.usage": "Mod+Shift+U", "gone.away": "Mod+K" });
    expect(bindings.map((binding) => [binding.combo, binding.state])).toEqual([
      ["Mod+J", "custom"],
      [null, "off"],
      ["Mod+Shift+U", "custom"],
    ]);
    expect(actionFor(bindings, "Mod+J")?.id).toBe("search");
    expect(actionFor(bindings, "Mod+K")).toBeUndefined();
  });

  it("lets the user's choice win over a default that wants the same keys", () => {
    // As after an update that gave Settings a default the user had already used.
    const bindings = resolveBindings(actions, { "go.usage": "Mod+Shift+S" });
    const settings = bindings.find((binding) => binding.action.id === "go.settings");
    expect(settings).toMatchObject({ combo: null, state: "displaced" });
    expect(settings?.heldBy?.id).toBe("go.usage");
    expect(actionFor(bindings, "Mod+Shift+S")?.id).toBe("go.usage");
  });

  it("never gives one combination to two actions, even from a damaged value", () => {
    const bindings = resolveBindings(actions, { search: "Mod+J", "go.usage": "Mod+J" });
    expect(bindings.filter((binding) => binding.combo === "Mod+J")).toHaveLength(1);
    expect(bindings.find((binding) => binding.action.id === "go.usage")?.state).toBe("displaced");
  });

  it("leaves out a choice this computer refuses, and keeps its keys for others", () => {
    const refuse = (combo: string) => (combo === "Mod+Y" ? "Ctrl+Y is used for redoing, so it can't be a shortcut here." : null);
    const bindings = resolveBindings(actions, { "go.settings": "Mod+Y", "go.usage": "Mod+Shift+S" }, refuse);
    const settings = bindings.find((binding) => binding.action.id === "go.settings");
    expect(settings).toMatchObject({ combo: null, state: "refused", refused: { combo: "Mod+Y" } });
    expect(actionFor(bindings, "Mod+Y")).toBeUndefined();
    expect(actionFor(bindings, "Mod+Shift+S")?.id).toBe("go.usage");
  });

  it("names the action that already holds a combination, but not the one being changed", () => {
    const bindings = resolveBindings(actions, {});
    expect(holderOf(bindings, "Mod+K", "go.usage")?.id).toBe("search");
    expect(holderOf(bindings, "Mod+K", "search")).toBeUndefined();
    expect(holderOf(bindings, "Mod+Shift+X", "go.usage")).toBeUndefined();
  });
});

describe("changing one shortcut", () => {
  it("stores a new combination or none, and forgets it when it is the default again", () => {
    expect(withShortcut({}, "search", "Mod+J")).toEqual({ search: "Mod+J" });
    expect(withShortcut({}, "search", null)).toEqual({ search: null });
    expect(withShortcut({ search: "Mod+J" }, "search", undefined)).toEqual({});
    expect(withShortcut({ search: "Mod+J" }, "search", "Mod+K")).toEqual({});
    expect(withShortcut({ "go.future": "Mod+9" }, "search", "Mod+J")).toEqual({ "go.future": "Mod+9", search: "Mod+J" });
  });
});

describe("choices made for pages that are now the Settings page", () => {
  const settings = (overrides: Record<string, string | null>) => resolveBindings(shortcutActions, overrides).find((binding) => binding.action.id === "go.app");

  it("opens Settings with the key that Preferences had", () => {
    expect(settings({})).toMatchObject({ combo: "Mod+Comma", state: "default" });
    expect(settings({ "go.preferences": "Mod+9" })).toMatchObject({ combo: "Mod+9", state: "custom" });
    expect(settings({ "go.appearance": "Mod+8" })).toMatchObject({ combo: "Mod+8", state: "custom" });
  });

  it("keeps a key that was turned off turned off", () => {
    expect(settings({ "go.preferences": null, "go.appearance": "Mod+8" })).toMatchObject({ combo: null, state: "off" });
  });

  it("lets a newer choice for Settings win", () => {
    expect(settings({ "go.app": "Mod+7", "go.preferences": "Mod+9" })).toMatchObject({ combo: "Mod+7" });
  });

  it("does not bring an old choice back once the default is chosen again", () => {
    expect(withShortcut({ "go.preferences": "Mod+9" }, "go.app", undefined)).toEqual({});
    expect(withShortcut({ "go.preferences": null }, "search", "Mod+J")).toEqual({ "go.app": null, search: "Mod+J" });
  });
});
