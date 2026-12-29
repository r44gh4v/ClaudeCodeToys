import { describe, expect, it } from "vitest";
import type { CapabilityEntry, ProfileFinding, ValueSpec, ValueType } from "@/lib/ipc";
import {
  catalogue,
  choiceWord,
  comparedLines,
  credentialsAt,
  editorFor,
  findSettings,
  findingsAt,
  firstValue,
  holdsList,
  onceEach,
  parseSettings,
  profileRows,
  settingTitle,
  settingsOfWords,
  stillEmpty,
  withValue,
} from "./model";

function setting(name: string, type: ValueType["type"], extra: Partial<CapabilityEntry> = {}, spec: Partial<ValueSpec> = {}): CapabilityEntry {
  const valueType = (
    type === "list" ? { type, item: { type: "string" } } : type === "map" ? { type, value: { type: "string" } } : { type }
  ) as ValueType;
  return {
    id: name,
    kind: "setting",
    name,
    aliases: [],
    description: "",
    value: { valueType, accepted: [], acceptedIsExhaustive: false, repeatable: false, ...spec },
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

const known = catalogue([
  setting("model", "string", { title: "Model", description: "Which model answers", category: "Model and responses" }),
  setting("permissions", "object"),
  setting("permissions.allow", "list", { category: "Permission settings" }),
  setting("permissions.defaultMode", "enum", {}, { default: "default", accepted: [{ value: "plan" }, { value: "default" }] }),
  setting("cleanupPeriodDays", "integer", {}, { minimum: 1 }),
  setting("companyAnnouncements", "list", { scopes: ["managed"] }),
  setting("env", "map"),
  { ...setting("DISABLE_TELEMETRY", "string"), kind: "env-var", description: "Stops usage reports" },
]);

const plain = catalogue([setting("model", "string", { title: "Default model", summary: "The model used.", description: "A long explanation." })]);

describe("the words of a profile's rows", () => {
  it("shows the plain title and sentence, with the long description at hand", () => {
    expect(profileRows({ model: "opus" }, plain)[0]).toMatchObject({ title: "Default model", description: "The model used.", longDescription: "A long explanation." });
    expect(findSettings(plain, {}, "default model").map((item) => item.key)).toEqual(["model"]);
  });
});

const keys = (settings: Parameters<typeof profileRows>[0]) => profileRows(settings, known).map((row) => row.key);

describe("the rows of a profile", () => {
  it("shows a group through its members and keeps every key nothing describes", () => {
    const settings = {
      aKeyFromTheFuture: { nested: true },
      permissions: { allow: ["Read"], somethingNew: 1 },
      env: { A: "1" },
    };
    expect(keys(settings)).toEqual(["aKeyFromTheFuture", "permissions.allow", "permissions.somethingNew", "env"]);
    expect(profileRows(settings, known)[0]).toMatchObject({ entry: null, value: { nested: true } });
  });

  it("keeps a name with a dot in it apart from the setting it reads like", () => {
    const rows = profileRows({ permissions: { allow: ["Read"] }, "permissions.allow": "literal" }, known);
    expect(rows.map((row) => row.path)).toEqual([["permissions", "allow"], ["permissions.allow"]]);
    expect(new Set(rows.map((row) => row.id)).size).toBe(2);
    expect(rows[1]).toMatchObject({ entry: null, value: "literal" });
  });

  it("shows a group that is empty or not a group, so that it can be seen and taken out", () => {
    expect(keys({ permissions: {} })).toEqual(["permissions"]);
    expect(keys({ permissions: "all" })).toEqual(["permissions"]);
  });
});

describe("changing a profile", () => {
  const settings = { model: "opus", permissions: { allow: ["Read"] }, last: true };

  it("sets a value where it is, keeping the order", () => {
    const changed = withValue(settings, ["model"], "haiku");
    expect(Object.keys(changed)).toEqual(["model", "permissions", "last"]);
    expect(changed.model).toBe("haiku");
    expect(withValue({}, ["permissions", "defaultMode"], "plan")).toEqual({ permissions: { defaultMode: "plan" } });
    expect(settings.model).toBe("opus");
  });

  it("takes a setting out, and the group it leaves empty with it", () => {
    expect(withValue(settings, ["permissions", "allow"], undefined)).toEqual({ model: "opus", last: true });
  });
});

describe("adding a setting", () => {
  const found = (query: string, settings = {}) => findSettings(known, settings, query).map((item) => item.key);

  it("searches names, descriptions, groups and the variables a map can hold", () => {
    expect(found("model")).toEqual(["model"]);
    expect(found("which model answers")).toEqual(["model"]);
    expect(found("permission settings")).toEqual(["permissions.allow"]);
    expect(found("usage reports")).toEqual(["env"]);
  });

  it("offers nothing the profile holds, and nothing only an organisation may set", () => {
    expect(found("model", { model: "x" })).toEqual([]);
    expect(found("announcements")).toEqual([]);
    expect(found("permissions", { permissions: "all" })).toEqual([]);
  });

  it("starts a setting with a value of its own shape", () => {
    const first = (name: string) => firstValue(known.entries.get(name) ?? null);
    expect(first("permissions.allow")).toEqual([]);
    expect(first("env")).toEqual({});
    expect(first("permissions.defaultMode")).toBe("default");
    expect(first("cleanupPeriodDays")).toBe(1);
    expect(first("model")).toBe("");
    expect(firstValue(setting("model", "string", {}, { accepted: [{ value: "opus" }] }))).toBe("");
    expect(firstValue(null)).toEqual({});
  });
});

describe("comparing", () => {
  it("names a setting plainly, or the group it is in", () => {
    expect(settingTitle(known, "model")).toBe("Model");
    expect(settingTitle(known, "model.added.later")).toBe("Model");
    expect(settingTitle(known, "aKeyFromTheFuture")).toBe("A key from the future");
  });

  it("writes a list one entry to a line, without brackets and quotes", () => {
    expect(comparedLines('["Bash(git status)","Read(./.env)"]')).toEqual(["Bash(git status)", "Read(./.env)"]);
    expect(comparedLines('"plan"')).toEqual(["plan"]);
    expect(comparedLines('""')).toEqual(['""']);
    expect(comparedLines("false")).toEqual(["false"]);
    expect(comparedLines("[]")).toEqual(["empty list"]);
    expect(comparedLines(null)).toEqual(["not set"]);
  });

  it("calls a settings file by whose it is", () => {
    expect(settingsOfWords("user", "App")).toBe("Your settings, in every project");
    expect(settingsOfWords("local", "App")).toBe("Your settings, in App only");
    expect(settingsOfWords("project", "App")).toBe("Settings for everyone on App");
  });
});

describe("showing a value", () => {
  const entry = (name: string) => known.entries.get(name) ?? null;

  it("uses the JSON editor when the value has another shape than the setting", () => {
    expect(editorFor(entry("permissions.allow"), ["Read"])).toBe("string-list");
    expect(editorFor(entry("permissions.allow"), "Read")).toBe("json");
    expect(editorFor(entry("permissions.allow"), ["Read", 1])).toBe("json");
    expect(editorFor(entry("cleanupPeriodDays"), "7")).toBe("json");
    expect(editorFor(entry("env"), { A: 1 })).toBe("json");
    expect(editorFor(null, "anything")).toBe("json");
  });

  it("knows where applying adds to a list", () => {
    expect(holdsList({ Stop: [] })).toBe(true);
    expect(holdsList({ A: "1" })).toBe(false);
  });

  it("finds what the check says about a row, and where it holds a credential", () => {
    const finding = (path: string[], code: string): ProfileFinding => ({ path, code, severity: "danger", message: code, blocks: true });
    const findings = [finding(["env", "TOKEN"], "profile.credential"), finding(["environment"], "other")];
    expect(findingsAt(findings, ["env"])).toEqual([findings[0]]);
    expect(credentialsAt(findings, ["env"])).toEqual(["TOKEN"]);
  });

  it("says the same words once", () => {
    const finding = (name: string): ProfileFinding => ({ path: ["env", name], code: "profile.credential", severity: "danger", message: "A credential.", blocks: true });
    expect(onceEach([finding("A_TOKEN"), finding("B_TOKEN")])).toEqual([finding("A_TOKEN")]);
  });

  it("knows which settings waiting for a value still have none", () => {
    const waiting = ["model", "attribution.commit", "language"];
    expect(stillEmpty({ model: "", attribution: { commit: "" }, effortLevel: "" }, waiting)).toEqual(["model", "attribution.commit"]);
    expect(stillEmpty({ model: "opus", language: "" }, waiting)).toEqual(["language"]);
    expect(stillEmpty(null, waiting)).toEqual([]);
  });

  it("says why a text holds no settings", () => {
    expect(parseSettings("[1]").error).toBe("A profile must be a JSON object, written between { and }.");
    expect(parseSettings("{").error).toMatch(/^Not valid JSON: /);
    expect(parseSettings("{}").settings).toEqual({});
  });
});

it("puts a value of a closed list in words", () => {
  expect(choiceWord("acceptEdits")).toBe("Accept edits");
  expect(choiceWord("default")).toBe("Default");
  expect(choiceWord("dontAsk")).toBe("Don't ask");
  expect(choiceWord("user-invocable-only")).toBe("User invocable only");
});
