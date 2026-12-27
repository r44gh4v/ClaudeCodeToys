import { describe, expect, it } from "vitest";
import type { CapabilityEntry, JsonValue } from "@/lib/ipc";
import { type SettingItem, globalRows, outdatedSettings, resetEdits } from "./model";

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
  const items = [
    item("gone", true, { removedIn: "2.1.257" }),
    item("unset", undefined, { removedIn: "2.0.0" }),
    item("old", false, { deprecated: "Going away." }),
    item("mystery", 1, null),
  ];
  const offered = (installed: string | null) => outdatedSettings(items, installed).map((found) => found.key);

  it("offers only what the installed version no longer reads", () => {
    expect(offered("2.1.257")).toEqual(["gone"]);
    expect(offered("2.2.0")).toEqual(["gone"]);
    expect(offered("2.1.100")).toEqual([]);
  });

  it("says nothing when the installed version is not known", () => {
    expect(offered(null)).toEqual([]);
    expect(offered("latest")).toEqual([]);
  });
});

describe("settings kept in Claude Code's own file", () => {
  const entries = [
    { kind: "setting", name: "diffTool", globalConfig: true, title: null, description: "Where changes show" },
    { kind: "setting", name: "model", globalConfig: false, title: null, description: "" },
  ] as CapabilityEntry[];
  const names = (search: string, onlySet: boolean, focusKey: string | null) => globalRows(entries, {}, { search, onlySet, focusKey }).map((entry) => entry.name);

  it("follows the filters and always shows the linked one", () => {
    expect(names("", false, null)).toEqual(["diffTool"]);
    expect(names("nothing", false, null)).toEqual([]);
    expect(names("", true, null)).toEqual([]);
    expect(names("nothing", true, "diffTool")).toEqual(["diffTool"]);
  });
});
