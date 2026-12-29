import { describe, expect, it } from "vitest";
import type { SettingsOverview } from "@/lib/ipc";
import { type SettingItem, buildItems, categorySlug, splitCategories } from "./model";

const groups = (...names: string[]) => names.map((name) => [name, [] as SettingItem[]] as const);
const names = (split: readonly (readonly [string, unknown])[]) => split.map(([name]) => name);

describe("the categories shown open", () => {
  it("are the everyday ones and the keys the app does not know, in their order", () => {
    const split = splitCategories(groups("Model and responses", "Permission settings", "Sandbox settings", "Other", "Unrecognised keys"));
    expect(names(split.open)).toEqual(["Model and responses", "Sandbox settings", "Unrecognised keys"]);
    expect(names(split.folded)).toEqual(["Permission settings", "Other"]);
  });

  it("are any that hold a key of the user's own that the app does not know", () => {
    const unknown = { entry: null, levels: [{ scope: "user", value: 1, hidden: false }] } as unknown as SettingItem;
    const split = splitCategories([...groups("Model and responses", "MCP"), ["Other", [unknown]] as const]);
    expect(names(split.open)).toEqual(["Model and responses", "Other"]);
  });

  it("are the first one where none is an everyday one, so that a page is never all folded", () => {
    const split = splitCategories(groups("MCP", "Other"));
    expect(names(split.open)).toEqual(["MCP"]);
    expect(names(split.folded)).toEqual(["Other"]);
  });

  it("are named in the address by a plain word", () => {
    expect(categorySlug("Agents, sessions, and worktrees")).toBe("agents-sessions-and-worktrees");
  });
});

describe("where a setting is set", () => {
  const file = (scope: string) => ({ environment: "host", path: `/${scope}.json` });
  const layer = (scope: string, value: Record<string, unknown>, secretKeys: string[] = []) => ({ scope, value, secretKeys, file: file(scope), exists: true });
  const overview = {
    layers: [layer("user", { model: "opus", apiKeyHelper: "made-up-token" }, ["apiKeyHelper"]), layer("project", { model: "sonnet" }), layer("local", {})],
    effective: { merged: { model: "sonnet", apiKeyHelper: "made-up-token" }, resolutions: [] },
    effectiveSecretKeys: ["apiKeyHelper"],
  } as unknown as SettingsOverview;

  it("lists every file that sets it, the one that takes precedence first", () => {
    const [model] = buildItems([], overview, "effective").filter((item) => item.key === "model");
    expect(model?.levels).toEqual([
      { scope: "project", value: "sonnet", hidden: false },
      { scope: "user", value: "opus", hidden: false },
    ]);
  });

  it("marks a value that holds a credential", () => {
    const [helper] = buildItems([], overview, "user").filter((item) => item.key === "apiKeyHelper");
    expect(helper?.levels).toEqual([{ scope: "user", value: "made-up-token", hidden: true }]);
  });
});
