import { describe, expect, it } from "vitest";
import { isDefaultLayout, readLayout, readProjectOrder, readShortcuts, unreadableMessage } from "./preferences";

describe("reading stored shortcuts", () => {
  it("reads combinations and turned-off actions, including actions this version does not know", () => {
    expect(readShortcuts({ search: "Mod+J", "go.history": null, "go.future": "Mod+Shift+9" })).toEqual({
      search: "Mod+J",
      "go.history": null,
      "go.future": "Mod+Shift+9",
    });
    expect(readShortcuts({})).toEqual({});
  });

  it("gives up on the whole value when any part has the wrong shape", () => {
    for (const bad of [null, "Mod+K", ["Mod+K"], { search: "Control-K" }, { search: 1 }, { "bad id": "Mod+K" }]) {
      expect(readShortcuts(bad), JSON.stringify(bad)).toBeNull();
    }
  });
});

describe("reading a stored layout", () => {
  it("reads the order and the hidden ids, with fields it does not know ignored", () => {
    expect(readLayout({ order: ["history", "settings"], hidden: ["usage"], collapsed: true })).toEqual({ order: ["history", "settings"], hidden: ["usage"] });
    expect(readLayout({})).toEqual({ order: [], hidden: [] });
  });

  it("drops repeats", () => {
    expect(readLayout({ order: ["a", "b", "a"] })).toEqual({ order: ["a", "b"], hidden: [] });
  });

  it("gives up when a list is not a list of names", () => {
    for (const bad of [null, [], "settings", { order: "settings" }, { hidden: [1] }, { order: ["a b"] }]) {
      expect(readLayout(bad), JSON.stringify(bad)).toBeNull();
    }
  });

  it("knows a layout that changes nothing", () => {
    const defaults = ["a", "b", "c"];
    expect(isDefaultLayout({ order: [], hidden: [] }, defaults)).toBe(true);
    expect(isDefaultLayout({ order: ["a", "b", "c"], hidden: ["gone"] }, defaults)).toBe(true);
    expect(isDefaultLayout({ order: ["b", "a", "c"], hidden: [] }, defaults)).toBe(false);
    expect(isDefaultLayout({ order: [], hidden: ["b"] }, defaults)).toBe(false);
  });
});

describe("reading a stored project order", () => {
  it("is kept per environment", () => {
    expect(readProjectOrder({ host: ["p2", "p1"], "wsl:Ubuntu": [] })).toEqual({ host: ["p2", "p1"], "wsl:Ubuntu": [] });
    expect(readProjectOrder({ host: "p1" })).toBeNull();
    expect(readProjectOrder(["p1"])).toBeNull();
  });
});

describe("saying what could not be read", () => {
  it("names every area in one sentence", () => {
    expect(unreadableMessage(["shortcuts"])).toBe("Your saved keyboard shortcuts could not be read, so the defaults are in use. What was saved is kept until you change it.");
    expect(unreadableMessage(["shortcuts", "sidebar", "dashboard"])).toMatch(/^Your saved keyboard shortcuts, sidebar layout and Overview layout could not be read/);
  });
});
