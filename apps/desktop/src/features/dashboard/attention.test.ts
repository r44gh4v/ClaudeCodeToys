import { describe, expect, it } from "vitest";
import type { Finding, HistoryEntry } from "@/lib/ipc";
import { furtherFindings, wasUndone } from "./attention";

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
