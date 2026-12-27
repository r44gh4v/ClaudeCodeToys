import { describe, expect, it } from "vitest";
import { readSetups, withSetup } from "./setups";

const setup = { name: "b", command: "", options: {}, arguments: {} };

describe("saved commands", () => {
  it("leaves out what it cannot read", () => {
    expect(readSetups([setup, null, { name: 1 }, "x"])).toEqual([setup]);
    expect(readSetups(undefined)).toEqual([]);
  });

  it("replaces one of the same name and keeps them in order", () => {
    const list = withSetup(withSetup([setup], { ...setup, name: "a" }), { ...setup, command: "mcp" });
    expect(list.map((item) => [item.name, item.command])).toEqual([["a", ""], ["b", "mcp"]]);
  });
});
