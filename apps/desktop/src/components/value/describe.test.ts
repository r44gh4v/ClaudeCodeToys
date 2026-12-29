import { describe, expect, it } from "vitest";
import type { ValueSpec } from "@/lib/ipc";
import { editorKind, isInline, isPlainObject, memberNoun, summarise, valueAt, valueWords } from "./describe";

/** Only the fields the mapping reads; the registry sends more. */
function spec(valueType: unknown, extra: Partial<ValueSpec> = {}): ValueSpec {
  return { valueType, accepted: [], acceptedIsExhaustive: false, ...extra } as unknown as ValueSpec;
}

describe("editorKind", () => {
  it("gives the JSON editor to a value with no known shape, so nothing is uneditable", () => {
    expect(editorKind(null, true)).toBe("json");
    expect(editorKind(undefined, false)).toBe("json");
    expect(editorKind(spec({ type: "object" }), true)).toBe("json");
    expect(editorKind(spec({ type: "something-new" }), true)).toBe("json");
  });

  it("maps simple shapes to simple controls", () => {
    expect(editorKind(spec({ type: "boolean" }), true)).toBe("switch");
    expect(editorKind(spec({ type: "string" }), true)).toBe("text");
    expect(editorKind(spec({ type: "optional-string" }), true)).toBe("text");
    expect(editorKind(spec({ type: "number" }), true)).toBe("number");
    expect(editorKind(spec({ type: "integer" }), true)).toBe("number");
    expect(editorKind(spec({ type: "enum" }), true)).toBe("choice");
  });

  it("offers a closed list for a string only when the accepted values are complete", () => {
    const some = [{ value: "a" }, { value: "b" }] as unknown as ValueSpec["accepted"];
    expect(editorKind(spec({ type: "string" }, { accepted: some, acceptedIsExhaustive: true }), true)).toBe("choice");
    expect(editorKind(spec({ type: "string" }, { accepted: some, acceptedIsExhaustive: false }), true)).toBe("text");
    expect(editorKind(spec({ type: "string" }, { accepted: [], acceptedIsExhaustive: true }), true)).toBe("text");
  });

  it("never turns a guessed shape into a closed list of choices", () => {
    expect(editorKind(spec({ type: "enum" }), false)).toBe("text");
    expect(editorKind(spec({ type: "boolean" }), false)).toBe("switch");
  });

  it("uses list and map editors only for shapes that are understood", () => {
    const strings = spec({ type: "list", item: { type: "string" } });
    const enums = spec({ type: "list", item: { type: "enum" } });
    const objects = spec({ type: "list", item: { type: "object" } });
    const stringMap = spec({ type: "map", value: { type: "string" } });
    const booleanMap = spec({ type: "map", value: { type: "boolean" } });
    const objectMap = spec({ type: "map", value: { type: "object" } });

    expect(editorKind(strings, true)).toBe("string-list");
    expect(editorKind(enums, true)).toBe("string-list");
    expect(editorKind(objects, true)).toBe("json");
    expect(editorKind(stringMap, true)).toBe("string-map");
    expect(editorKind(booleanMap, true)).toBe("boolean-map");
    expect(editorKind(objectMap, true)).toBe("json");

    expect(editorKind(strings, false)).toBe("json");
    expect(editorKind(stringMap, false)).toBe("json");
  });
});

describe("isInline", () => {
  it("keeps one-line controls on the row and opens the rest below it", () => {
    expect(["switch", "choice", "text", "number"].every((kind) => isInline(kind as never))).toBe(true);
    expect(["string-list", "string-map", "boolean-map", "json"].some((kind) => isInline(kind as never))).toBe(false);
  });
});

describe("summarise", () => {
  it("describes every kind of value in words", () => {
    expect(summarise(undefined)).toBe("Not set");
    expect(summarise(null)).toBe("null");
    expect(summarise(true)).toBe("On");
    expect(summarise(false)).toBe("Off");
    expect(summarise("")).toBe("(empty)");
    expect(summarise("opus")).toBe("opus");
    expect(summarise(0)).toBe("0");
    expect(summarise(["a"])).toBe("1 item");
    expect(summarise(["a", "b"])).toBe("2 items");
    expect(summarise([])).toBe("None");
    expect(summarise({ a: 1 })).toBe("1 item");
    expect(summarise({})).toBe("None");
  });
});

describe("valueAt", () => {
  const root = { permissions: { allow: ["Read", "Edit"], defaultMode: "plan" }, n: null };

  it("follows keys and indexes", () => {
    expect(valueAt(root, [])).toBe(root);
    expect(valueAt(root, ["permissions", "defaultMode"])).toBe("plan");
    expect(valueAt(root, ["permissions", "allow", 1])).toBe("Edit");
    expect(valueAt(root, ["n"])).toBeNull();
  });

  it("answers undefined where the path does not exist or does not fit", () => {
    expect(valueAt(root, ["missing"])).toBeUndefined();
    expect(valueAt(root, ["permissions", "allow", "0"])).toBeUndefined();
    expect(valueAt(root, ["permissions", 0])).toBeUndefined();
    expect(valueAt(root, ["n", "deeper"])).toBeUndefined();
    expect(valueAt(undefined, ["a"])).toBeUndefined();
  });
});

describe("isPlainObject", () => {
  it("accepts objects only", () => {
    expect(isPlainObject({})).toBe(true);
    expect(isPlainObject([])).toBe(false);
    expect(isPlainObject(null)).toBe(false);
    expect(isPlainObject("x")).toBe(false);
  });
});

describe("valueWords", () => {
  it("writes a listed word plainly and leaves anything else as it is", () => {
    expect(valueWords("high")).toBe("High");
    expect(valueWords("opus")).toBe("Opus");
    expect(valueWords("acceptEdits")).toBe("Accept edits");
    expect(valueWords("first-wins")).toBe("First wins");
    expect(valueWords("terminal_bell")).toBe("Terminal bell");
    expect(valueWords("dontAsk")).toBe("Don't ask");
    expect(valueWords("powershell")).toBe("PowerShell");
    for (const raw of ["claude-opus-5-5", "5m", "custom:<slug>", "%H:%M", "my model", ""]) expect(valueWords(raw)).toBe(raw);
  });

  it("keeps every name of a list of names as it is written", () => {
    expect(valueWords("my-style", [{ value: "Proactive" }, { value: "my-style" }])).toBe("my-style");
  });

  it("reads the one value of a block as blocked, and keeps the word where there are others", () => {
    expect(valueWords("disable", [{ value: "disable" }])).toBe("Blocked");
    expect(valueWords("disable", [{ value: "disable" }, { value: "allow" }])).toBe("Disable");
  });
});

describe("memberNoun", () => {
  it("names the members after the setting", () => {
    for (const [key, noun] of [
      ["permissions.allow", "rule"],
      ["env", "variable"],
      ["enabledPlugins", "plugin"],
      ["allowedMcpServers", "server"],
      ["availableModels", "model"],
      ["permissions.additionalDirectories", "folder"],
      ["hooks", "event"],
      ["somethingElse", "item"],
    ] as const) {
      expect(memberNoun(key)[0]).toBe(noun);
    }
    expect(summarise({ a: "1", b: "2" }, "env")).toBe("2 variables");
  });
});
