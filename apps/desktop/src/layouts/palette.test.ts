import { describe, expect, it } from "vitest";
import { searchPalette } from "./palette";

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

  it("counts a match in the plain title like one in the name", () => {
    const settings = [
      { id: "mentions", group: "Settings", label: "fastModePerSessionOptIn", detail: "Starts with fast mode off" },
      { id: "titled", group: "Settings", label: "speedy", title: "Fast mode", detail: "Quicker answers" },
    ];
    expect(searchPalette(settings, "fast mode").flatMap((group) => group.entries.map((entry) => entry.id))).toEqual(["titled", "mentions"]);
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
