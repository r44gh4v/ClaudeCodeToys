import { describe, expect, it } from "vitest";
import type { ConfigScope, SettingsLayerInfo } from "@/lib/ipc";
import { memoryNote, placeChoice, planVisibility, suggestName, visibilityOf } from "./model";

const layer = (scope: ConfigScope, overrides?: Record<string, string>, more: Partial<SettingsLayerInfo> = {}): SettingsLayerInfo => ({
  scope,
  owner: "user",
  file: { environment: "host", path: `/${scope}.json` },
  exists: true,
  value: overrides ? { skillOverrides: overrides } : {},
  lenient: false,
  writable: scope !== "managed",
  secretKeys: [],
  ...more,
});

describe("skill visibility", () => {
  it("takes the entry of the strongest file", () => {
    expect(visibilityOf([layer("user", { a: "off" }), layer("local", { a: "name-only" })], "a")).toEqual({ value: "name-only", scope: "local" });
    expect(visibilityOf([layer("user")], "a")).toBeNull();
  });

  it("writes where the skill lives when nothing decides yet", () => {
    const layers = [layer("user"), layer("project"), layer("local")];
    expect(planVisibility(layers, "a", "user", "off")).toMatchObject({ layer: { scope: "user" }, edit: { op: "set", value: "off" } });
    expect(planVisibility(layers, "a", "project", "off")).toMatchObject({ layer: { scope: "local" } });
  });

  it("removes the entry to turn a skill on, unless a weaker file turns it off", () => {
    expect(planVisibility([layer("user", { a: "off" })], "a", "user", "on")).toMatchObject({ edit: { op: "remove" } });
    expect(planVisibility([layer("user", { a: "off" }), layer("local", { a: "off" })], "a", "user", "on")).toMatchObject({
      layer: { scope: "local" },
      edit: { op: "set", value: "on" },
    });
  });

  it("never changes the project's shared settings, only your local ones", () => {
    const layers = [layer("user"), layer("project", { a: "off" }), layer("local")];
    expect(planVisibility(layers, "a", "user", "on")).toMatchObject({ layer: { scope: "local" }, edit: { op: "set", value: "on" } });
    expect(planVisibility(layers, "a", "project", "name-only")).toMatchObject({ layer: { scope: "local" }, edit: { value: "name-only" } });
  });

  it("refuses what an organisation decides or a broken file holds", () => {
    expect(planVisibility([layer("managed", { a: "off" })], "a", "user", "on")).toHaveProperty("blocked");
    const broken = layer("user", undefined, { parseProblem: { message: "bad", line: 1, column: 1 } });
    expect(planVisibility([broken], "a", "user", "off")).toHaveProperty("blocked");
  });
});

describe("the name of an imported file", () => {
  it("comes from the file's own header, else from the file name", () => {
    expect(suggestName("x.md", "---\nname: My Helper\n---\n")).toBe("my-helper");
    expect(suggestName("Deploy Now.md", "Body")).toBe("deploy-now");
    expect(suggestName("SKILL.md", "Body")).toBe("");
  });
});

it("finds the folder in the note about auto memory, and leaves other notes whole", () => {
  expect(memoryNote("Auto memory is read from /home/me/.claude/projects/-work-app/memory.")).toEqual({ folder: "/home/me/.claude/projects/-work-app/memory", after: "" });
  expect(memoryNote("Auto memory is read from /home/me/.claude/projects/-work/memory. It is shared by everything in the repository at /work.")).toEqual({
    folder: "/home/me/.claude/projects/-work/memory",
    after: "It is shared by everything in the repository at /work.",
  });
  expect(memoryNote("Auto memory is read from /notes, the folder your settings name (autoMemoryDirectory).")).toEqual({
    folder: "/notes",
    after: "That is the folder your settings name (autoMemoryDirectory).",
  });
  expect(memoryNote("No auto memory is listed: the path is too long.")).toBeNull();
});

it("names who a new document is for", () => {
  expect(placeChoice("user", "App")).toBe("You, in every project");
  expect(placeChoice("project", "App")).toBe("Everyone on App");
  expect(placeChoice("local", "App")).toBe("You, in App only");
});
