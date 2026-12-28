import { describe, expect, it } from "vitest";
import type { CapabilityEntry, JsonValue, ValueType } from "@/lib/ipc";
import { commandOf, draftFrom, editsFor, problemWith, shapeFrom } from "./model";

function entry(name: string, valueType: ValueType, extra: { accepted?: string[]; minimum?: number; description?: string } = {}): CapabilityEntry {
  return {
    id: `setting:${name}`,
    kind: "setting",
    name,
    aliases: [],
    description: extra.description ?? "",
    value: {
      valueType,
      accepted: (extra.accepted ?? []).map((value) => ({ value })),
      acceptedIsExhaustive: extra.accepted !== undefined,
      repeatable: false,
      minimum: extra.minimum ?? null,
    },
    commandPath: [],
    scopes: [],
    globalConfig: false,
    advanced: false,
    status: "official",
    securitySensitive: false,
    sources: [],
    confidence: "high",
    understood: true,
  };
}

// The shape the registry reports today, plus one field it may add later and one the form cannot show.
const entries = [
  entry("statusLine", { type: "object" }),
  entry("statusLine.type", { type: "enum" }, { accepted: ["command"] }),
  entry("statusLine.padding", { type: "number" }, { description: "Extra space. See https://example.com/docs#padding" }),
  entry("statusLine.command", { type: "string" }),
  entry("statusLine.refreshInterval", { type: "integer" }, { minimum: 1 }),
  entry("statusLine.hideVimModeIndicator", { type: "boolean" }),
  entry("statusLine.futureColour", { type: "string" }),
  entry("statusLine.layout", { type: "object" }),
  entry("statusLine.layout.rows", { type: "integer" }),
  entry("model", { type: "string" }),
];
const shape = shapeFrom(entries);

describe("the form follows the registry", () => {
  it("lists the setting's own fields, command first, and fixes the type", () => {
    expect(shape.fields.map((field) => field.key)).toEqual(["command", "padding", "refreshInterval", "futureColour", "hideVimModeIndicator"]);
    expect(shape.fixed).toEqual({ type: "command" });
    expect(shape.fields.find((field) => field.key === "refreshInterval")).toMatchObject({ kind: "integer", minimum: 1, label: "Refresh interval" });
    expect(shape.fields.find((field) => field.key === "padding")?.description).toBe("Extra space.");
  });

  it("heads a field with its plain title and short sentence where it has them", () => {
    const worded = { ...entry("statusLine.padding", { type: "number" }, { description: "A much longer description." }), title: "Space around status line", summary: "Extra spaces beside the line." };
    expect(shapeFrom([worded]).fields[0]).toMatchObject({ label: "Space around status line", description: "Extra spaces beside the line." });
  });

  it("is empty when the registry knows nothing about the setting", () => {
    expect(shapeFrom([entry("model", { type: "string" })])).toEqual({ fields: [], fixed: {} });
  });
});

describe("reading and checking the form", () => {
  const stored: JsonValue = { type: "command", command: "~/bin/line.sh", padding: 2, hideVimModeIndicator: true, layout: { rows: 2 } };

  it("starts from what is stored", () => {
    expect(draftFrom(stored, shape)).toEqual({ command: "~/bin/line.sh", padding: "2", refreshInterval: "", hideVimModeIndicator: true, futureColour: "" });
    expect(draftFrom(undefined, shape).command).toBe("");
    expect(commandOf(stored)).toBe("~/bin/line.sh");
    expect(commandOf({ type: "command" })).toBeNull();
    expect(commandOf("not an object")).toBeNull();
  });

  it("asks for a command and numbers within their limits", () => {
    const draft = draftFrom(stored, shape);
    expect(problemWith(draft, shape)).toBeNull();
    expect(problemWith({ ...draft, command: "  " }, shape)).toMatch(/command/);
    expect(problemWith({ ...draft, refreshInterval: "0" }, shape)).toMatch(/at least 1/);
    expect(problemWith({ ...draft, refreshInterval: "1.5" }, shape)).toMatch(/whole number/);
    expect(problemWith({ ...draft, padding: "wide" }, shape)).toMatch(/number/);
    expect(problemWith({ ...draft, padding: "" }, shape)).toBeNull();
  });

  it("refuses to save when the registry gives no command field", () => {
    expect(problemWith({}, { fields: [], fixed: {} })).toMatch(/command/);
  });
});

describe("saving changes only what the form changed", () => {
  it("writes the whole setting when there is none yet", () => {
    const draft = { ...draftFrom(undefined, shape), command: " ~/bin/line.sh ", refreshInterval: "5" };
    expect(editsFor(undefined, draft, shape)).toEqual([{ op: "set", path: ["statusLine"], value: { type: "command", command: "~/bin/line.sh", refreshInterval: 5 } }]);
  });

  it("sets and removes single fields and leaves the rest alone", () => {
    const stored: JsonValue = { type: "command", command: "~/bin/line.sh", padding: 2, hideVimModeIndicator: true, layout: { rows: 2 } };
    const draft = { ...draftFrom(stored, shape), padding: "", refreshInterval: "10", hideVimModeIndicator: false };
    expect(editsFor(stored, draft, shape)).toEqual([
      { op: "set", path: ["statusLine", "refreshInterval"], value: 10 },
      { op: "remove", path: ["statusLine", "padding"] },
      { op: "remove", path: ["statusLine", "hideVimModeIndicator"] },
    ]);
    expect(editsFor(stored, draftFrom(stored, shape), shape)).toEqual([]);
  });

  it("puts the fixed type back when it is missing or wrong", () => {
    const stored: JsonValue = { command: "x" };
    expect(editsFor(stored, draftFrom(stored, shape), shape)).toEqual([{ op: "set", path: ["statusLine", "type"], value: "command" }]);
  });
});
