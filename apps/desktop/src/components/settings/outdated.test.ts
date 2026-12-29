import { describe, expect, it } from "vitest";
import { type CapabilityEntry, type JsonValue, REMOVED_NOTE, type SettingsOverview } from "@/lib/ipc";
import { type SettingItem, globalRows, outdatedSettings, resetEdits } from "./model";

function item(key: string, here: JsonValue | undefined, entry: Partial<CapabilityEntry> | null = {}): SettingItem {
  return {
    key,
    path: key.split("."),
    entry: entry === null ? null : ({ name: key, deprecated: null, removedIn: null, value: { valueType: { type: "boolean" } }, ...entry } as CapabilityEntry),
    title: key,
    description: "",
    longDescription: null,
    category: "",
    resolution: undefined,
    here,
    effective: here,
    state: "set-here",
    credentials: { here: [], effective: [] },
    ignoredReason: null,
    needs: null,
    levels: [],
  };
}

describe("reset", () => {
  it("removes what is set and keeps keys the app does not know", () => {
    expect(resetEdits([item("a.b", true), item("c", undefined), item("mystery", 1, null)])).toEqual([{ op: "remove", path: ["a", "b"] }]);
  });
});

describe("outdated settings", () => {
  const overview = (...values: JsonValue[]) =>
    ({ layers: values.map((value, index) => ({ scope: (["user", "project", "local"] as const)[index], value })) }) as unknown as SettingsOverview;
  const items = [
    item("gone", true, { removedIn: "2.1.257" }),
    item("unset", undefined, { removedIn: "2.0.0" }),
    item("old", false, { deprecated: "Going away." }),
    item("keybindingFlavor", "readline", null),
    item("mystery", 1, null),
  ];
  const offered = (installed: string | null) => outdatedSettings(items, overview({}), "user", installed).map((found) => found.key);

  it("offers only what the installed version no longer reads", () => {
    expect(offered("2.1.261")).toEqual(["gone", "keybindingFlavor"]);
    expect(offered("2.1.260")).toEqual(["gone"]);
    expect(offered("2.1.100")).toEqual([]);
  });

  it("offers a setting removed on a date, which no version tells", () => {
    const removed = [item("dated", true, { deprecated: REMOVED_NOTE }), item("versioned", true, { deprecated: REMOVED_NOTE, removedIn: "2.1.353" })];
    const at = (installed: string | null) => outdatedSettings(removed, overview({}), "user", installed).map((found) => found.key);
    expect(at("2.1.353")).toEqual(["dated", "versioned"]);
    // A version that is given still decides.
    expect(at("2.1.352")).toEqual(["dated"]);
    expect(at(null)).toEqual(["dated"]);
  });

  it("says nothing when the installed version is not known", () => {
    expect(offered(null)).toEqual([]);
    expect(offered("latest")).toEqual([]);
  });

  const edits = (here: boolean, installed: string, ...others: JsonValue[]) =>
    outdatedSettings([item("includeCoAuthoredBy", here)], overview({ includeCoAuthoredBy: here }, ...others), "user", installed).flatMap((found) => found.edits);

  it("moves a turned-off co-author line to attribution", () => {
    expect(edits(false, "2.1.300")).toEqual([
      { op: "set", path: ["attribution", "commit"], value: "" },
      { op: "set", path: ["attribution", "pr"], value: "" },
      { op: "remove", path: ["includeCoAuthoredBy"] },
    ]);
    expect(edits(true, "2.1.300")).toEqual([{ op: "remove", path: ["includeCoAuthoredBy"] }]);
  });

  it("leaves it where updating could change what happens", () => {
    expect(edits(false, "2.0.0")).toEqual([]);
    expect(edits(false, "2.1.300", { attribution: { commit: "x" } })).toEqual([]);
    expect(edits(false, "2.1.300", { includeCoAuthoredBy: true })).toEqual([]);
    expect(edits(true, "2.1.300", { includeCoAuthoredBy: false })).toEqual([]);
  });
});

describe("settings kept in Claude Code's own file", () => {
  const entries = [
    { kind: "setting", name: "diffTool", aliases: [] as string[], globalConfig: true, title: null, description: "Where changes show" },
    { kind: "setting", name: "model", aliases: [] as string[], globalConfig: false, title: null, description: "" },
  ] as CapabilityEntry[];
  const names = (search: string, onlySet: boolean, focusKey: string | null) => globalRows(entries, {}, { search, onlySet, focusKey }).map((entry) => entry.name);

  it("follows the filters and always shows the linked one", () => {
    expect(names("", false, null)).toEqual(["diffTool"]);
    expect(names("nothing", false, null)).toEqual([]);
    expect(names("", true, null)).toEqual([]);
    expect(names("nothing", true, "diffTool")).toEqual(["diffTool"]);
  });
});
