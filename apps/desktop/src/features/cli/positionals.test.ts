import { describe, expect, it } from "vitest";
import { fill, positionalWords } from "./positionals";

const add = [
  { name: "name", required: true, repeatable: false },
  { name: "commandOrUrl", required: true, repeatable: false },
  { name: "args", required: false, repeatable: true },
];

describe("positional values", () => {
  it("keeps them in order and drops empty ones at the end", () => {
    expect(fill(add, { args: ["-y", " "], commandOrUrl: " npx ", name: "fs" })).toEqual({ values: ["fs", "npx", "-y"], missing: [], gaps: [] });
  });

  it("says what is still needed", () => {
    expect(fill(add, {})).toEqual({ values: [], missing: ["name", "commandOrUrl"], gaps: [] });
  });

  it("notices a value that would slide into an earlier place", () => {
    expect(fill(add, { commandOrUrl: "npx" }).gaps).toEqual(["name"]);
  });
});

describe("the words for a value taken by position", () => {
  it("puts code words plainly and spells out any other name", () => {
    expect(["name", "commandOrUrl", "args", "plugin-id"].map(positionalWords)).toEqual(["Name", "Command or web address", "Extra arguments", "Plugin id"]);
  });
});
