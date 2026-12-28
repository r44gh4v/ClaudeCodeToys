import { beforeEach, describe, expect, it } from "vitest";
import { readFolds, toggleFold } from "./folds";

describe("the sidebar's folded groups", () => {
  beforeEach(() => localStorage.clear());

  it("starts with Workspace and Insight closed", () => {
    expect(readFolds()).toEqual(["workspace", "insight"]);
  });

  it("remembers what was opened and closed", () => {
    toggleFold(readFolds(), "workspace");
    expect(readFolds()).toEqual(["insight"]);
    toggleFold(readFolds(), "configure");
    expect(readFolds()).toEqual(["insight", "configure"]);
  });

  it("remembers that every group is open", () => {
    toggleFold(toggleFold(readFolds(), "workspace"), "insight");
    expect(readFolds()).toEqual([]);
  });

  it("starts over when what is stored cannot be read", () => {
    localStorage.setItem("cct.sidebar.folded", "{not json");
    expect(readFolds()).toEqual(["workspace", "insight"]);
  });
});
