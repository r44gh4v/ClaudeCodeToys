import { describe, expect, it } from "vitest";
import { mergeOrder, moveId, sameOrder, sortBySaved } from "./ordering";

describe("a saved order combined with what exists now", () => {
  const defaults = ["overview", "settings", "launch", "permissions", "history"];

  it("follows the saved order", () => {
    expect(mergeOrder(defaults, ["history", "overview", "settings", "launch", "permissions"])).toEqual(["history", "overview", "settings", "launch", "permissions"]);
  });

  it("is the default order when nothing was saved", () => {
    expect(mergeOrder(defaults, [])).toEqual(defaults);
  });

  it("drops ids that no longer exist, and repeats", () => {
    expect(mergeOrder(defaults, ["launch", "gone", "launch", "overview", "settings", "permissions", "history"])).toEqual([
      "launch",
      "overview",
      "settings",
      "permissions",
      "history",
    ]);
  });

  it("puts a new id after the one it follows by default, not at the end", () => {
    // "permissions" was added by an update after the user saved this order.
    expect(mergeOrder(defaults, ["history", "launch", "settings", "overview"])).toEqual(["history", "launch", "permissions", "settings", "overview"]);
    // A new first id stays first.
    expect(mergeOrder(["new", ...defaults], defaults)).toEqual(["new", ...defaults]);
    // Several new ids each follow their own default neighbour.
    expect(mergeOrder(defaults, ["launch", "overview"])).toEqual(["launch", "permissions", "history", "overview", "settings"]);
  });
});

describe("projects in a saved order", () => {
  const projects = [{ id: "a" }, { id: "b" }, { id: "c" }, { id: "d" }];

  it("puts the named ones first, in that order, and the rest after in the order they came", () => {
    expect(sortBySaved(projects, (project) => project.id, ["c", "a"]).map((project) => project.id)).toEqual(["c", "a", "b", "d"]);
  });

  it("ignores ids that are gone and keeps the first of a repeat", () => {
    expect(sortBySaved(projects, (project) => project.id, ["gone", "d", "b", "d"]).map((project) => project.id)).toEqual(["d", "b", "a", "c"]);
  });

  it("changes nothing without a saved order", () => {
    expect(sortBySaved(projects, (project) => project.id, [])).toEqual(projects);
  });
});

describe("moving one id", () => {
  it("swaps it with its neighbour", () => {
    expect(moveId(["a", "b", "c"], "b", -1)).toEqual(["b", "a", "c"]);
    expect(moveId(["a", "b", "c"], "b", 1)).toEqual(["a", "c", "b"]);
  });

  it("stays put at either end, or when the id is unknown", () => {
    expect(moveId(["a", "b", "c"], "a", -1)).toEqual(["a", "b", "c"]);
    expect(moveId(["a", "b", "c"], "c", 1)).toEqual(["a", "b", "c"]);
    expect(moveId(["a", "b"], "x", 1)).toEqual(["a", "b"]);
  });

  it("stays in its group, passing over ids of other groups", () => {
    const group: Record<string, string> = { a: "one", b: "two", c: "one", d: "two" };
    const sameGroupAs = (id: string) => (other: string) => group[other] === group[id];
    expect(moveId(["a", "b", "c", "d"], "c", -1, sameGroupAs("c"))).toEqual(["c", "b", "a", "d"]);
    expect(moveId(["a", "b", "c", "d"], "b", -1, sameGroupAs("b"))).toEqual(["a", "b", "c", "d"]);
  });
});

describe("comparing orders", () => {
  it("needs the same ids in the same places", () => {
    expect(sameOrder(["a", "b"], ["a", "b"])).toBe(true);
    expect(sameOrder(["a", "b"], ["b", "a"])).toBe(false);
    expect(sameOrder(["a"], ["a", "b"])).toBe(false);
  });
});
