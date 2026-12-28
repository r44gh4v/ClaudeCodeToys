import { cleanup, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { CapabilityEntry, ConfigScope, JsonValue, Requirement, SettingsOverview } from "@/lib/ipc";
import SettingRow from "./SettingRow.svelte";
import { type ScopeView, buildItems } from "./model";

afterEach(cleanup);

function setting(name: string, type: "boolean" | "string", fallback?: JsonValue, requires?: Requirement): CapabilityEntry {
  return {
    id: `setting:${name}`,
    kind: "setting",
    name,
    aliases: [],
    title: null,
    description: "",
    category: "Sandbox settings",
    scopes: [],
    globalConfig: false,
    advanced: false,
    deprecated: null,
    status: "official",
    understood: true,
    value: { valueType: { type }, accepted: [], default: fallback ?? null },
    requires: requires ?? null,
  } as unknown as CapabilityEntry;
}

const entries = [
  setting("sandbox.enabled", "boolean", false),
  setting("sandbox.excludedCommands", "string", undefined, { setting: "sandbox.enabled", value: true, sparesManaged: false }),
  setting("editorMode", "string", "normal"),
  setting("vimInsertModeRemaps", "string", undefined, { setting: "editorMode", value: "vim", sparesManaged: false }),
  setting("disableAllHooks", "boolean"),
  setting("statusLine", "string", undefined, { setting: "disableAllHooks", value: false, sparesManaged: true }),
  setting("fileSuggestion.command", "string", undefined, { setting: "disableAllHooks", value: false, sparesManaged: true }),
  setting("fileSuggestion.type", "string", undefined, { setting: "disableAllHooks", value: false, sparesManaged: true }),
];

/** An overview of these files: what each level holds, merged lowest first. */
function overview(files: Partial<Record<ConfigScope, Record<string, JsonValue>>>): SettingsOverview {
  const order: ConfigScope[] = ["user", "project", "local", "managed"];
  const merged: Record<string, Record<string, JsonValue> | JsonValue> = {};
  const held = new Map<string, { scope: ConfigScope; value: JsonValue }[]>();
  for (const scope of order) {
    for (const [key, value] of Object.entries(files[scope] ?? {})) {
      const [head = "", tail] = key.split(".");
      if (tail === undefined) merged[head] = value;
      else merged[head] = { ...(merged[head] as Record<string, JsonValue> | undefined), [tail]: value };
      // The backend reports every depth: a group is set wherever a member of it is.
      for (const each of tail === undefined ? [key] : [head, key]) held.set(each, [...(held.get(each) ?? []), { scope, value }]);
    }
  }
  const nested = (values: Record<string, JsonValue>) => {
    const out: Record<string, JsonValue> = {};
    for (const [key, value] of Object.entries(values)) {
      const [head = "", tail] = key.split(".");
      out[head] = tail === undefined ? value : { ...(out[head] as object | undefined), [tail]: value };
    }
    return out;
  };
  return {
    layers: order.map((scope) => ({ scope, value: nested(files[scope] ?? {}), secretKeys: [] })),
    effective: {
      merged,
      resolutions: [...held].map(([key, contributions]) => ({ key, merge: "override", winner: contributions.at(-1)!.scope, contributions, ignored: [] })),
    },
    effectiveSecretKeys: [],
  } as unknown as SettingsOverview;
}

const needs = (key: string, files: Parameters<typeof overview>[0], scope: ScopeView = "user") =>
  buildItems(entries, overview(files), scope).find((item) => item.key === key)!.needs;

describe("a setting that has no effect while another one is off", () => {
  it("is judged from the value in effect, or the default when no file sets it", () => {
    const off = { setting: "sandbox.enabled", title: "Sandbox enabled", condition: "is off" };
    expect(needs("sandbox.excludedCommands", {})).toEqual(off);
    expect(needs("sandbox.excludedCommands", { user: { "sandbox.enabled": false } })).toEqual(off);
    expect(needs("sandbox.excludedCommands", { user: { "sandbox.enabled": true } })).toBeNull();
    // What applies counts, not what the file being looked at says.
    expect(needs("sandbox.excludedCommands", { project: { "sandbox.enabled": true } })).toBeNull();
    expect(needs("sandbox.excludedCommands", { user: { "sandbox.enabled": true }, local: { "sandbox.enabled": false } })).toEqual(off);
    expect(needs("sandbox.enabled", {})).toBeNull();
  });

  it("says which value is needed when it is not an on or off switch", () => {
    expect(needs("vimInsertModeRemaps", {})).toEqual({ setting: "editorMode", title: "Editor mode", condition: 'is not "vim"' });
    expect(needs("vimInsertModeRemaps", { user: { editorMode: "vim" } })).toBeNull();
  });

  it("works the other way round for what turning hooks off takes away", () => {
    expect(needs("statusLine", {})).toBeNull();
    expect(needs("statusLine", { project: { disableAllHooks: true } })).toEqual({ setting: "disableAllHooks", title: "Disable all hooks", condition: "is on" });
  });

  it("does not say it of an organisation's status line, which runs anyway", () => {
    const files = { user: { disableAllHooks: true }, managed: { statusLine: "managed" } };
    expect(needs("statusLine", files, "managed")).toBeNull();
    expect(needs("statusLine", files, "effective")).toBeNull();
    // Nothing set in your own file: what applies is the organisation's.
    expect(needs("statusLine", files, "user")).toBeNull();
    // Your own one does not run, whatever the organisation has.
    expect(needs("statusLine", { user: { disableAllHooks: true, statusLine: "mine" }, managed: { statusLine: "managed" } }, "user")).not.toBeNull();
    // Turned off by the organisation itself, nothing runs.
    expect(needs("statusLine", { managed: { disableAllHooks: true, statusLine: "managed" } }, "managed")).not.toBeNull();
  });

  it("takes a member of a group as the organisation's when any of the group is", () => {
    const files = { user: { disableAllHooks: true }, managed: { "fileSuggestion.command": "managed" } };
    expect(needs("fileSuggestion.type", files, "user")).toBeNull();
    expect(needs("fileSuggestion.type", { user: { disableAllHooks: true } }, "user")).not.toBeNull();
  });

  it("is said on the row, with a link to the other setting, and the control stays", () => {
    const item = buildItems(entries, overview({}), "user").find((found) => found.key === "vimInsertModeRemaps")!;
    render(SettingRow, { item, scope: "user", file: undefined, editable: true, onchange: vi.fn() });
    expect(screen.getByText(/Has no effect while/).textContent?.replace(/\s+/g, " ").trim()).toBe(
      'Has no effect while Editor mode is not "vim" in these settings files.',
    );
    expect(screen.getByRole("link", { name: "Editor mode" }).getAttribute("href")).toBe("#/settings?key=editorMode");
    expect(screen.getByRole("textbox", { name: "Vim insert mode remaps" })).toHaveProperty("disabled", false);
  });
});
