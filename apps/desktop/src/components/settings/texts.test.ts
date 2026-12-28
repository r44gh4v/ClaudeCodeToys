import { describe, expect, it } from "vitest";
import type { CapabilityEntry, SettingsOverview } from "@/lib/ipc";
import { UNDESCRIBED, buildItems, globalRows, matchesSearch } from "./model";

function setting(name: string, extra: Partial<CapabilityEntry> = {}): CapabilityEntry {
  return {
    id: `setting:${name}`,
    kind: "setting",
    name,
    aliases: [],
    description: "",
    commandPath: [],
    scopes: [],
    globalConfig: false,
    advanced: false,
    status: "official",
    securitySensitive: false,
    sources: [],
    confidence: "high",
    understood: true,
    ...extra,
  };
}

const overview: SettingsOverview = {
  environment: "host",
  layers: [],
  effective: { merged: {}, resolutions: [] },
  effectiveSecretKeys: [],
  globalValues: {},
};

const entries = [
  setting("alwaysThinkingEnabled", {
    title: "Always think first",
    summary: "Claude thinks before answering.",
    description: "A long explanation that mentions reasoning budgets.",
  }),
  setting("permissions.defaultMode", { title: "How much Claude asks", summary: "The mode new sessions start in." }),
  setting("plainOne", { description: "Only the long words." }),
  setting("silentOne", { docUrl: "https://example.com/page" }),
];
const item = (key: string) => buildItems(entries, overview, "user").find((each) => each.key === key)!;

describe("the words of a settings row", () => {
  it("shows the plain title and sentence, and keeps the long description at hand", () => {
    expect(item("alwaysThinkingEnabled")).toMatchObject({
      title: "Always think first",
      description: "Claude thinks before answering.",
      longDescription: "A long explanation that mentions reasoning budgets.",
    });
    // Nothing longer to offer when no source describes it.
    expect(item("permissions.defaultMode")).toMatchObject({ description: "The mode new sessions start in.", longDescription: null });
  });

  it("leaves a setting without a text as before", () => {
    expect(item("plainOne")).toMatchObject({ title: "Plain one", description: "Only the long words.", longDescription: null });
    expect(item("silentOne")).toMatchObject({ title: "Silent one", description: UNDESCRIBED, longDescription: null });
  });

  it("is found by the title, the sentence, the long description and the name it had before", () => {
    const found = (query: string) => buildItems(entries, overview, "user").filter((each) => matchesSearch(each, query)).map((each) => each.key);
    expect(found("always think first")).toEqual(["alwaysThinkingEnabled"]);
    expect(found("before answering")).toEqual(["alwaysThinkingEnabled"]);
    expect(found("reasoning budgets")).toEqual(["alwaysThinkingEnabled"]);
    expect(found("always thinking enabled")).toEqual(["alwaysThinkingEnabled"]);
    expect(found("default mode")).toEqual(["permissions.defaultMode"]);
  });

  it("finds a setting Claude Code keeps itself in the same ways", () => {
    const kept = [setting("diffTool", { globalConfig: true, title: "Where changes are shown", summary: "In the editor or the terminal." })];
    const found = (search: string) => globalRows(kept, {}, { search, onlySet: false, focusKey: null }).length;
    expect([found("changes are shown"), found("editor or the"), found("diff tool"), found("nothing like it")]).toEqual([1, 1, 1, 0]);
  });
});
