import { describe, expect, it } from "vitest";
import type { KeyPress } from "@/lib/keys";
import { resolveBindings, shortcutActions } from "@/navigation/shortcuts";
import { bindingNote, describeImport, issuesUrl, placeOf, recordPress, shownSummary, startRecording } from "./model";

function press(key: string, code: string, held: Partial<KeyPress> = {}): KeyPress {
  return { key, code, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...held };
}

const bindings = resolveBindings(shortcutActions, {});
const settings = bindings.find((binding) => binding.action.id === "go.settings")!;

describe("the shortcut recorder", () => {
  it("starts by saying what the shortcut is now", () => {
    expect(startRecording(settings, "windows").message).toBe("Now Ctrl+Shift+S. Press the keys you want instead.");
    const usage = bindings.find((binding) => binding.action.id === "go.usage")!;
    expect(startRecording(usage, "macos").message).toBe("Press the keys you want to use.");
  });

  it("offers a free combination for saving", () => {
    const result = recordPress(press("P", "KeyP", { ctrlKey: true, shiftKey: true }), "windows", bindings, "go.settings");
    expect(result).toMatchObject({ display: "Ctrl+Shift+P", candidate: "Mod+Shift+P", tone: "success" });
  });

  it("refuses a combination another action has, and names that action", () => {
    const result = recordPress(press("h", "KeyH", { metaKey: true, shiftKey: true }), "macos", bindings, "go.settings");
    expect(result).toMatchObject({ candidate: null, tone: "danger" });
    expect(result?.message).toBe("⇧⌘H is already used by “Go to History”. Change that one first, or choose other keys.");
  });

  it("refuses keys kept for typing and editing, with the reason", () => {
    expect(recordPress(press("c", "KeyC", { ctrlKey: true }), "linux", bindings, "go.settings")?.message).toBe(
      "Ctrl+C is used for copying, so it can't be a shortcut here.",
    );
    expect(recordPress(press("g", "KeyG"), "linux", bindings, "go.settings")?.message).toMatch(/^Add Ctrl or Alt/);
    expect(recordPress(press("k", "KeyK", { metaKey: true }), "windows", bindings, "go.settings")?.message).toMatch(/Windows key/);
    expect(recordPress(press("k", "KeyK", { metaKey: true }), "linux", bindings, "go.settings")?.message).toMatch(/Super key/);
  });

  it("says when the keys are already this action's own", () => {
    expect(recordPress(press("S", "KeyS", { ctrlKey: true, shiftKey: true }), "windows", bindings, "go.settings")).toMatchObject({
      candidate: null,
      message: "That is already its shortcut.",
    });
  });

  it("shows held modifiers while waiting for the key", () => {
    expect(recordPress(press("Shift", "ShiftLeft", { ctrlKey: true, shiftKey: true }), "windows", bindings, "go.settings")).toMatchObject({
      display: "Ctrl+Shift+",
      partial: true,
      candidate: null,
    });
  });

  it("leaves Tab, Escape and Enter to do their usual job", () => {
    for (const key of ["Tab", "Escape", "Enter"]) expect(recordPress(press(key, key), "windows", bindings, "go.settings"), key).toBeNull();
    expect(recordPress(press("Tab", "Tab", { shiftKey: true }), "windows", bindings, "go.settings")).toBeNull();
    // With the command key they are keys like any other.
    expect(recordPress(press("Enter", "Enter", { ctrlKey: true }), "windows", bindings, "go.settings")?.candidate).toBe("Mod+Enter");
  });
});

describe("notes on a shortcut", () => {
  it("say what changed from the default", () => {
    const changed = resolveBindings(shortcutActions, { "go.settings": "Mod+Shift+J", "go.history": null, "go.usage": "Mod+Shift+O" });
    const note = (id: string) => bindingNote(changed.find((binding) => binding.action.id === id)!, "windows");
    expect(note("go.settings")).toBe("Changed from Ctrl+Shift+S.");
    expect(note("go.history")).toBe("Turned off. It was Ctrl+Shift+H.");
    expect(note("go.overview")).toBe("None, because Ctrl+Shift+O is used by “Go to Usage”.");
    expect(note("search")).toBeUndefined();
  });

  it("name the contested keys when two actions were given the same", () => {
    const clashing = resolveBindings(shortcutActions, { search: "Mod+J", "go.settings": "Mod+J", "go.usage": "Mod+9", "go.mcp": "Mod+9" });
    const note = (id: string) => bindingNote(clashing.find((binding) => binding.action.id === id)!, "windows");
    expect(note("go.settings")).toBe("None. Ctrl+J was chosen for this and for “Search”, which keeps it.");
    // An action without a default says it too.
    expect(clashing.filter((binding) => binding.clash?.chosen).map((binding) => binding.action.id).sort()).toEqual(["go.settings", "go.usage"]);
    expect(note("go.usage")).toBe("None. Ctrl+9 was chosen for this and for “Go to MCP servers”, which keeps it.");
  });

  it("explains a choice left out on this computer", () => {
    const refused = resolveBindings(shortcutActions, { "go.settings": "Mod+C" }, () => "Ctrl+C is used for copying, so it can't be a shortcut here.");
    expect(bindingNote(refused.find((binding) => binding.action.id === "go.settings")!, "windows")).toBe(
      "None. Ctrl+C is used for copying, so it can't be a shortcut here.",
    );
  });
});

describe("what an import would change", () => {
  it("describes each area in words", () => {
    expect(
      describeImport([
        { key: "shortcuts", value: { search: "Mod+J", "go.history": null, "not.known": "Mod+9" } },
        { key: "sidebar", value: { order: ["history", "overview"], hidden: ["usage", "plugins"] } },
      ], "windows"),
    ).toEqual([
      { key: "shortcuts", title: "Keyboard shortcuts", change: "2 shortcuts differ from the defaults" },
      { key: "sidebar", title: "Sidebar", change: "A different order, 2 pages hidden" },
      { key: "dashboard", title: "Overview", change: "Not in this file, so yours stay as they are" },
    ]);
  });

  it("says which shortcuts this computer would leave out", () => {
    const entries = [{ key: "shortcuts", value: { "go.settings": "Mod+Y", search: "Mod+J", "go.history": "Mod+C" } }];
    expect(describeImport(entries, "macos")[0]?.change).toBe("2 shortcuts differ from the defaults, and 1 is left out, because this computer keeps its keys for itself");
    expect(describeImport(entries, "windows")[0]?.change).toBe("1 shortcut differs from the defaults, and 2 are left out, because this computer keeps their keys for itself");
  });

  it("counts keys given to two actions as left out", () => {
    const entries = [{ key: "shortcuts", value: { search: "Mod+J", "go.settings": "Mod+J" } }];
    expect(describeImport(entries, "windows")[0]?.change).toBe("1 shortcut differs from the defaults, and 1 is left out, because another action in the file has its keys");
  });

  it("calls a value of null, or one that changes nothing, the defaults", () => {
    const areas = describeImport([
      { key: "shortcuts", value: null },
      { key: "sidebar", value: { order: [], hidden: [] } },
      { key: "dashboard", value: { hidden: ["registry"] } },
    ], "linux");
    expect(areas.map((area) => area.change)).toEqual(["The defaults", "The defaults", "1 section hidden"]);
  });
});

describe("addresses of parts of the page", () => {
  it("opens the editor a part belongs to", () => {
    expect(placeOf("overview")).toEqual({ id: "choose-overview", editor: "overview" });
    expect(placeOf("appearance")).toEqual({ id: "settings-appearance" });
  });

  it("still understands the names the earlier pages used", () => {
    expect(placeOf("transfer")?.id).toBe("settings-data");
    expect(placeOf("reference")?.id).toBe("settings-general");
    expect(placeOf("shortcuts")?.editor).toBe("shortcuts");
    expect(placeOf("sidebar")?.editor).toBe("sidebar");
  });

  it("ignores what it does not have", () => {
    expect(placeOf(undefined)).toBeNull();
    expect(placeOf("toString")).toBeNull();
  });
});

describe("summaries", () => {
  it("says how much of a list is shown", () => {
    expect(shownSummary(["a", "b"], new Set(), "part", "parts")).toBe("All 2 parts shown");
    // A hidden id the list no longer has is not counted.
    expect(shownSummary(["a", "b"], new Set(["b", "gone"]), "part", "parts")).toBe("1 of 2 parts shown");
  });

  it("finds where problems are reported from the privacy page's address", () => {
    expect(issuesUrl("https://example.com/me/project/blob/main/PRIVACY.md")).toBe("https://example.com/me/project/issues");
  });
});
