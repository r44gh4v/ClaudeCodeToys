import { describe, expect, it } from "vitest";
import type { Finding, HistoryEntry } from "@/lib/ipc";
import { attentionCard, furtherFindings, inDiagnosticsOrder, invalidFileTitle, wasUndone } from "./attention";

const finding = (id: string, route: string | null = null, severity = "warning") => ({ id, route, severity }) as Finding;
const entry = (summary: string, at: string, path = "/a") => ({ summary, at, file: { environment: "host", path } }) as HistoryEntry;

describe("what the Overview adds from Diagnostics", () => {
  const found = [
    finding("install.missing"),
    finding("settings.invalid-json"),
    finding("settings.ignored-here", "settings?scope=project&key=model"),
    finding("settings.ignored-here", "settings?scope=project&key=language"),
    finding("settings.unrecognised", null, "info"),
  ];

  it("leaves out what has a notice already", () => {
    const further = furtherFindings(found, { notInstalled: true, invalidFile: true, ignoredKeys: ["model"] });
    expect(further.map((item) => item.route)).toEqual(["settings?scope=project&key=language"]);
  });

  it("keeps what has none", () => {
    expect(furtherFindings(found, { notInstalled: false, invalidFile: false, ignoredKeys: [] })).toHaveLength(4);
  });

  it("leaves out a copy without a version where the status card says so", () => {
    const silent = [finding("install.unreadable")];
    expect(furtherFindings(silent, { notInstalled: false, noVersion: true, invalidFile: false, ignoredKeys: [] })).toEqual([]);
    expect(furtherFindings(silent, { notInstalled: false, invalidFile: false, ignoredKeys: [] })).toHaveLength(1);
  });
});

describe("the rows of Needs a look", () => {
  it("lists at most three in all, and counts every one once", () => {
    expect(attentionCard(["history"], true, ["a", "b", "c"], 2)).toEqual({ failed: ["history"], install: true, problems: ["a"], total: 7, more: true });
  });

  it("needs no link when everything is listed", () => {
    expect(attentionCard([], false, ["a", "b", "c"], 0)).toMatchObject({ problems: ["a", "b", "c"], total: 3, more: false });
  });

  it("links to what is only counted", () => {
    expect(attentionCard([], false, [], 1)).toEqual({ failed: [], install: false, problems: [], total: 1, more: true });
  });

  it("keeps to three when the reads that failed fill them", () => {
    expect(attentionCard([1, 2, 3, 4], true, ["a"], 0)).toEqual({ failed: [1, 2, 3], install: false, problems: [], total: 6, more: true });
  });
});

it("names a settings file that does not parse as the Diagnostics page does", () => {
  expect(invalidFileTitle("user", 3)).toBe("Your settings file has a mistake on line 3");
});

describe("the order of Needs a look", () => {
  const finding = (id: string) => ({ id }) as unknown as Finding;
  const found = [finding("first"), finding("second"), finding("third")];

  it("puts the most serious first and keeps the order of Diagnostics among equals", () => {
    const items = [
      { name: "unsaid", mark: "warning" as const },
      { name: "third", mark: "warning" as const, finding: found[2] },
      { name: "first", mark: "warning" as const, finding: found[0] },
      { name: "broken", mark: "danger" as const, finding: found[1] },
    ];
    expect(inDiagnosticsOrder(items, found).map((item) => item.name)).toEqual(["broken", "first", "third", "unsaid"]);
  });
});

describe("whether the last profile applied was undone", () => {
  const applied = entry("Applied X", "2026-01-01T10:00:00Z");

  it("notices an undo, and the undo of that undo", () => {
    expect(wasUndone(applied, [])).toBe(false);
    const undo = entry("Undid: Applied X", "2026-01-01T10:01:00Z");
    expect(wasUndone(applied, [undo])).toBe(true);
    expect(wasUndone(applied, [entry("Undid: Undid: Applied X", "2026-01-01T10:02:00Z"), undo])).toBe(false);
  });

  it("ignores undos of other files, other changes and earlier applies", () => {
    const others = [
      entry("Undid: Applied X", "2026-01-01T10:01:00Z", "/b"),
      entry("Undid: Set model", "2026-01-01T10:01:00Z"),
      entry("Undid: Applied X", "2026-01-01T09:00:00Z"),
    ];
    expect(wasUndone(applied, others)).toBe(false);
  });
});
