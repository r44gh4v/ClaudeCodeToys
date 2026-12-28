import { describe, expect, it } from "vitest";
import type { TextDiffResult } from "@/lib/ipc";
import { isReverse, keepDaysOf, parseDays, retentionChoices } from "./model";

describe("keeping history", () => {
  it("keeps everything unless a usable number of days is stored", () => {
    expect(keepDaysOf(undefined)).toBeNull();
    expect(keepDaysOf([])).toBeNull();
    expect(keepDaysOf([{ key: "history", value: { keepDays: 90 } }])).toBe(90);
    expect(keepDaysOf([{ key: "history", value: { keepDays: null } }])).toBeNull();
    for (const value of [{ keepDays: 0 }, { keepDays: 1.5 }, { keepDays: "30" }, { keepDays: 4000 }, [30], 30, null]) {
      expect(keepDaysOf([{ key: "history", value }])).toBeNull();
    }
    expect(keepDaysOf([{ key: "session", value: { keepDays: 30 } }])).toBeNull();
  });

  it("offers the usual choices, and a stored value that is not one of them", () => {
    expect(retentionChoices(null).map((choice) => choice.value)).toEqual(["forever", "30", "90", "365"]);
    expect(retentionChoices(90)).toHaveLength(4);
    expect(retentionChoices(45).at(-1)).toEqual({ value: "45", label: "For 45 days" });
    expect(retentionChoices(1).at(-1)).toEqual({ value: "1", label: "For 1 day" });
  });

  it("accepts whole days from 1 to 3650", () => {
    expect(parseDays("30")).toBe(30);
    expect(parseDays(" 7 ")).toBe(7);
    for (const text of ["", "0", "-1", "1.5", "3651", "ten", "1e3"]) expect(parseDays(text)).toBeNull();
  });
});

describe("what restoring would do", () => {
  const diff = (removed: string[], added: string[]): TextDiffResult => ({
    hunks: [{ lines: [{ kind: "context", text: "{" }, ...removed.map((text) => ({ kind: "removed" as const, text })), ...added.map((text) => ({ kind: "added" as const, text }))] }],
    added: added.length,
    removed: removed.length,
    identical: false,
  });

  it("is the reverse of the change while nothing else has touched those lines", () => {
    expect(isReverse(diff(["a"], ["b"]), diff(["b"], ["a"]))).toBe(true);
  });

  it("is not once the file has moved on", () => {
    expect(isReverse(diff(["a"], ["b"]), diff(["c"], ["a"]))).toBe(false);
    expect(isReverse(diff(["a"], ["b"]), diff(["b", "d"], ["a"]))).toBe(false);
  });
});
