import { describe, expect, it } from "vitest";
import type { HistoryEntry } from "@/lib/ipc";
import { batchTitle, groupHistory, itemOf, keepDaysOf, parseDays, retentionChoices, stepCount, stepLabel } from "./model";

let next = 0;
function entry(summary: string, options: { batch?: string; path?: string; added?: number; removed?: number } = {}): HistoryEntry {
  next += 1;
  return {
    id: `id-${next}`,
    at: `2026-12-01T10:00:${String(next).padStart(2, "0")}Z`,
    file: { environment: "host", path: options.path ?? `/home/me/.claude/skills/x/${next}.md` },
    kind: "created",
    feature: "documents",
    summary,
    linesAdded: options.added ?? 1,
    linesRemoved: options.removed ?? 0,
    batch: options.batch ?? null,
  };
}

const RENAME = 'Renamed the skill "review" to "audit"';

describe("batchTitle", () => {
  it("is what the steps share, up to their own part", () => {
    expect(batchTitle([`${RENAME}: added notes.md`, `${RENAME}: added SKILL.md`, `${RENAME}: removed SKILL.md from the old folder`])).toBe(RENAME);
    expect(batchTitle([`Copied the skill "a" as "b": added x.md`, `Copied the skill "a" as "b": added SKILL.md`])).toBe('Copied the skill "a" as "b"');
  });

  it("keeps the word that says a change was undone", () => {
    expect(batchTitle([`Undid: ${RENAME}: removed a.md from the old folder`, `Undid: ${RENAME}: added a.md`])).toBe(`Undid: ${RENAME}`);
  });

  it("stops at the last separator the steps share, even when a file name holds one", () => {
    expect(batchTitle([`${RENAME}: added notes: v2.md`, `${RENAME}: added notes: v3.md`, `${RENAME}: added SKILL.md`])).toBe(RENAME);
  });

  it("names a change of one recorded step by its own summary", () => {
    expect(batchTitle([`${RENAME}: added SKILL.md`])).toBe(RENAME);
    expect(batchTitle(["Something without a separator"])).toBe("Something without a separator");
    expect(batchTitle([])).toBe("");
  });

  it("falls back to the first step when the steps share nothing", () => {
    expect(batchTitle(["First: one", "Second: two"])).toBe("First");
  });
});

describe("stepLabel", () => {
  it("leaves out the title of the change", () => {
    expect(stepLabel(`${RENAME}: added scripts/run.sh`, RENAME)).toBe("added scripts/run.sh");
    expect(stepLabel("Edited CLAUDE.md", RENAME)).toBe("Edited CLAUDE.md");
    expect(stepLabel(`${RENAME}: `, RENAME)).toBe(`${RENAME}: `);
  });
});

describe("groupHistory", () => {
  it("puts the steps of one change on one row, where its newest step is", () => {
    const listed = [
      entry("Edited CLAUDE.md"),
      entry(`${RENAME}: removed SKILL.md from the old folder`, { batch: "b1", path: "/s/review/SKILL.md", added: 0, removed: 4 }),
      entry(`${RENAME}: added SKILL.md`, { batch: "b1", path: "/s/audit/SKILL.md", added: 4 }),
      entry(`${RENAME}: added notes.md`, { batch: "b1", path: "/s/audit/notes.md", added: 2 }),
      entry("Set model in settings.json"),
    ];
    const items = groupHistory(listed);
    expect(items.map((item) => item.kind)).toEqual(["single", "batch", "single"]);
    const group = items[1];
    expect(group?.kind === "batch" && group).toMatchObject({ batch: "b1", title: RENAME, linesAdded: 6, linesRemoved: 4, at: listed[1]?.at });
    expect(group?.kind === "batch" && group.steps.map((step) => step.id)).toEqual(listed.slice(1, 4).map((step) => step.id));
  });

  it("keeps changes of one file as they were", () => {
    const listed = [entry("One"), entry("Two")];
    expect(groupHistory(listed)).toEqual(listed.map((item) => ({ kind: "single", entry: item })));
  });

  it("finds the row that holds an entry", () => {
    const listed = [entry(`${RENAME}: added a.md`, { batch: "b2" }), entry(`${RENAME}: added SKILL.md`, { batch: "b2" }), entry("Alone")];
    const items = groupHistory(listed);
    expect(itemOf(items, listed[1]?.id ?? "")?.kind).toBe("batch");
    expect(itemOf(items, listed[2]?.id ?? "")?.kind).toBe("single");
    expect(itemOf(items, "missing")).toBeUndefined();
  });

  it("counts steps in words", () => {
    expect(stepCount(1)).toBe("1 step");
    expect(stepCount(6)).toBe("6 steps");
  });
});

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
