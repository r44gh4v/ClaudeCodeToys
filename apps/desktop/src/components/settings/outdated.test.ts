import { describe, expect, it } from "vitest";
import type { CapabilityEntry, JsonValue } from "@/lib/ipc";
import { type SettingItem, outdatedEdits, outdatedSettings, resetEdits } from "./model";

function item(key: string, here: JsonValue | undefined, entry: Partial<CapabilityEntry> | null = {}): SettingItem {
  return {
    key,
    path: key.split("."),
    entry: entry === null ? null : ({ name: key, deprecated: null, removedIn: null, value: { valueType: { type: "boolean" } }, ...entry } as CapabilityEntry),
    title: key,
    description: "",
    category: "",
    resolution: undefined,
    here,
    effective: here,
    state: "set-here",
    ignoredReason: null,
  };
}

describe("reset", () => {
  it("removes what is set and keeps keys the app does not know", () => {
    expect(resetEdits([item("a.b", true), item("c", undefined), item("mystery", 1, null)])).toEqual([{ op: "remove", path: ["a", "b"] }]);
  });
});

describe("outdated settings", () => {
  it("removes what no longer works and moves a value to its plain replacement", () => {
    const items = [
      item("gone", true, { removedIn: "2.0.0" }),
      item("old", false, { deprecated: "Use fresh instead." }),
      item("fresh", undefined),
      item("stillWorks", true, { deprecated: "Going away." }),
    ];
    expect(outdatedEdits(outdatedSettings(items))).toEqual([
      { op: "remove", path: ["gone"] },
      { op: "set", path: ["fresh"], value: false },
      { op: "remove", path: ["old"] },
    ]);
  });

  it("leaves a deprecated setting whose replacement is already set or takes another kind of value", () => {
    const set = [item("old", false, { deprecated: "Use fresh." }), item("fresh", true)];
    const other = [item("old", false, { deprecated: "Use fresh." }), item("fresh", undefined, { value: { valueType: { type: "string" } } as CapabilityEntry["value"] })];
    expect(outdatedSettings(set)).toEqual([]);
    expect(outdatedSettings(other)).toEqual([]);
  });
});
