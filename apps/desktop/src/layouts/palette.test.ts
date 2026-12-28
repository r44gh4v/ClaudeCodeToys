import { describe, expect, it } from "vitest";
import { markMatch, searchPalette } from "./palette";

const entries = [
  { id: "page", group: "Go to", label: "Skills and commands", keywords: "slash" },
  { id: "model", group: "Settings", label: "model", detail: "Which model answers" },
  { id: "other", group: "Settings", label: "fallbackModel", detail: "Used when busy" },
  { id: "skill", group: "Skills and commands", label: "review-pr", detail: "Review a pull request" },
  { id: "flag", group: "Launch options", label: "--model", detail: "Model for this session" },
];
const ids = (query: string, perGroup?: number) => searchPalette(entries, query, perGroup).flatMap((group) => group.entries.map((entry) => entry.id));

describe("searchPalette", () => {
  it("shows everything, in order, before anything is typed", () => {
    expect(ids("")).toEqual(["page", "model", "other", "skill", "flag"]);
  });

  it("needs every word, and puts a match in the name first", () => {
    expect(ids("review pull")).toEqual(["skill"]);
    expect(ids("model")).toEqual(["model", "other", "flag"]);
    expect(ids("--model")).toEqual(["flag"]);
    expect(ids("nothing here")).toEqual([]);
  });

  it("puts the group with the closest match first", () => {
    expect(ids("review-pr")).toEqual(["skill"]);
    expect(searchPalette(entries, "review")[0]!.group).toBe("Skills and commands");
  });

  it("draws a limited number of each group and says how many are left", () => {
    const many = Array.from({ length: 500 }, (_, n) => ({ id: `${n}`, group: "Variables", label: `VARIABLE_${n}` }));
    const [group] = searchPalette(many, "variable");
    expect([group!.entries.length, group!.more]).toEqual([30, 470]);
    expect(searchPalette(many, "variable_499")[0]!.entries.map((entry) => entry.id)).toEqual(["499"]);
  });
});

describe("markMatch", () => {
  it("finds what was typed, whatever the case", () => {
    expect(markMatch("Default mode", "MOD")).toEqual(["Default ", "mod", "e"]);
    expect(markMatch("Model", "mod")).toEqual(["", "Mod", "el"]);
  });

  it("falls back to one of the words, and marks nothing when none is in the label", () => {
    expect(markMatch("Fast mode", "quick mode")).toEqual(["Fast ", "mode", ""]);
    expect(markMatch("Fast mode", "claude")).toEqual(["Fast mode", "", ""]);
    expect(markMatch("Fast mode", "  ")).toEqual(["Fast mode", "", ""]);
  });
});
