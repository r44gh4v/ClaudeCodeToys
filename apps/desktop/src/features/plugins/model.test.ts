import { describe, expect, it } from "vitest";
import type { CatalogPlugin, PluginInfo, PluginInstall } from "@/lib/ipc";
import { contentsSummary, decidedAbove, isInstalledAt, lockedReason, pluginCommand, searchCatalog } from "./model";

const install = (over: Partial<PluginInstall>): PluginInstall => ({ scope: "user", applies: true, automatic: false, ...over });
const entry = (over: Partial<CatalogPlugin>): CatalogPlugin => ({
  id: "a@m",
  name: "a",
  marketplace: "m",
  dependencies: [],
  downloaded: true,
  skills: [],
  agents: [],
  commands: [],
  hasHooks: false,
  hasMcpServers: false,
  ...over,
});

describe("plugin commands", () => {
  it("names the level, and runs project and local ones in the project", () => {
    expect(pluginCommand("install", "a@m", "user", "/work/app")).toEqual({ args: ["plugin", "install", "a@m", "-s", "user"], cwd: null });
    expect(pluginCommand("uninstall", "a@m", "project", "/work/app")).toEqual({ args: ["plugin", "uninstall", "a@m", "-s", "project"], cwd: "/work/app" });
    expect(pluginCommand("update", "a@m", "local", "/work/app")).toEqual({ args: ["plugin", "update", "a@m", "-s", "local"], cwd: "/work/app" });
  });

  it("says why an install cannot be changed", () => {
    expect(lockedReason(install({}))).toBeNull();
    expect(lockedReason(install({ scope: "project", projectRoot: "/work/app" }))).toBeNull();
    expect(lockedReason(install({ scope: "local", projectPath: "/elsewhere" }))).toContain("/elsewhere");
    expect(lockedReason(install({ scope: "managed" }))).toContain("organisation");
  });

  it("tells which level overrules the one being changed, and what is installed where", () => {
    const plugin = {
      id: "a@m",
      enablement: [
        { scope: "user", enabled: true },
        { scope: "local", enabled: false },
      ],
      installs: [install({ scope: "project" }), install({ scope: "local", applies: false })],
    } as unknown as PluginInfo;
    expect(decidedAbove(plugin, "user")?.scope).toBe("local");
    expect(decidedAbove(plugin, "local")).toBeUndefined();
    expect(isInstalledAt([plugin], "a@m", "project")).toBe(true);
    expect(isInstalledAt([plugin], "a@m", "local")).toBe(false);
  });
});

describe("the catalogue", () => {
  it("searches names, descriptions and contents", () => {
    const entries = [entry({ name: "lint", skills: ["tidy"] }), entry({ id: "b@m", name: "deploy", description: "Ships it" })];
    expect(searchCatalog(entries, "TIDY").map((e) => e.name)).toEqual(["lint"]);
    expect(searchCatalog(entries, "ships deploy").map((e) => e.name)).toEqual(["deploy"]);
    expect(searchCatalog(entries, "")).toHaveLength(2);
    expect(contentsSummary(entry({ skills: ["x", "y"], hasHooks: true }))).toBe("Skills: x, y · Hooks");
  });
});
