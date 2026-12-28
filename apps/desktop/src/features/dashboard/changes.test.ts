import { describe, expect, it } from "vitest";
import type { RegistryChange } from "@/lib/ipc";
import { changeCounts, changeLink, changeTitle, grouped } from "./changes";

const change = (id: string, kind: RegistryChange["kind"], name: string, what: RegistryChange["change"] = "added"): RegistryChange => ({
  id,
  kind,
  name,
  change: what,
  fields: [],
  summary: "",
});

describe("the list of changes", () => {
  it("links settings and launch options to where they are shown", () => {
    expect(changeLink(change("setting:model", "setting", "model"))).toEqual({ page: "settings", query: { key: "model" } });
    expect(changeLink(change("opt:claude mcp add:--scope", "cli-option", "--scope"))).toEqual({ page: "launch", query: { command: "mcp add", q: "--scope" } });
    expect(changeLink(change("cmd:claude mcp", "cli-command", "claude mcp"))).toEqual({ page: "launch", query: { command: "mcp" } });
    expect(changeLink(change("env:X", "env-var", "X"))).toBeNull();
    expect(changeLink(change("setting:old", "setting", "old", "removed"))).toBeNull();
  });

  it("names a version change only when the version changed", () => {
    expect(changeTitle({ fromVersion: "1.0.0", toVersion: "2.0.0", changes: [] })).toBe("Claude Code changed from 1.0.0 to 2.0.0");
    expect(changeTitle({ fromVersion: "2.0.0", toVersion: "2.0.0", changes: [] })).toBe("The list of options and settings changed");
  });

  it("groups by what happened", () => {
    const groups = grouped([change("a", "setting", "a", "removed"), change("b", "setting", "b")]);
    expect(groups.map((group) => group.heading)).toEqual(["New", "Removed"]);
  });
});

describe("how much changed", () => {
  const counted = (...kinds: RegistryChange["change"][]) => changeCounts({ fromVersion: null, toVersion: null, changes: kinds.map((kind) => change(kind, "setting", kind, kind)) });

  it("names only what there is something of", () => {
    expect(counted("added")).toBe("1 new option or setting.");
    expect(counted("removed", "removed")).toBe("2 removed options and settings.");
    expect(counted("added", "changed", "changed")).toBe("1 new and 2 changed options and settings.");
    expect(counted("added", "removed", "changed")).toBe("1 new, 1 removed and 1 changed options and settings.");
    expect(counted()).toBeUndefined();
  });
});
