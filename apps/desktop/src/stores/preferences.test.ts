import { beforeEach, describe, expect, it, vi } from "vitest";
import type * as Ipc from "@/lib/ipc";

const call = vi.fn();
const toastError = vi.fn();
vi.mock("@/lib/ipc", async (original) => ({
  ...(await original<typeof Ipc>()),
  backend: { call: (...args: unknown[]) => call(...args) as unknown },
}));
vi.mock("svelte-sonner", () => ({ toast: { error: (...args: unknown[]) => toastError(...args) } }));

const { preferences } = await import("./preferences.svelte");

/** The backend's preferences, kept in memory: what prefs_all returns and prefs_set changes. */
let stored: Record<string, unknown>;

function backendWith(initial: Record<string, unknown>, failSet = false) {
  stored = { ...initial };
  call.mockImplementation((cmd: string, args?: { key: string; value: unknown }) => {
    if (cmd === "prefs_all") return Promise.resolve(Object.entries(stored).map(([key, value]) => ({ key, value })));
    if (cmd === "prefs_set" && args) {
      if (failSet) return Promise.reject(new Error("disk full"));
      if (args.value === null) delete stored[args.key];
      else stored[args.key] = args.value;
      return Promise.resolve(null);
    }
    return Promise.reject(new Error(`unexpected ${cmd}`));
  });
}

describe("the preferences the user arranges", () => {
  beforeEach(() => {
    call.mockReset();
    toastError.mockReset();
  });

  it("start from the defaults when nothing is stored", async () => {
    backendWith({ appearance: { theme: "toybox" } });
    expect(await preferences.restore()).toEqual([]);
    expect(preferences.loaded).toBe(true);
    expect(preferences.shortcuts).toEqual({});
    expect(preferences.sidebar).toEqual({ order: [], hidden: [] });
    expect(preferences.bindings.find((binding) => binding.action.id === "search")?.combo).toBe("Mod+K");
  });

  it("put a stored value into effect", async () => {
    backendWith({ shortcuts: { search: "Mod+J" }, dashboard: { order: ["history"], hidden: ["registry"] }, "projects.order": { host: ["p2", "p1"] } });
    await preferences.restore();
    expect(preferences.bindings.find((binding) => binding.action.id === "search")?.combo).toBe("Mod+J");
    expect(preferences.dashboard).toEqual({ order: ["history"], hidden: ["registry"] });
    expect(preferences.projectOrder).toEqual({ host: ["p2", "p1"] });
  });

  it("use the defaults for a value that cannot be read, report it, and keep what is stored", async () => {
    backendWith({ shortcuts: "garbled", sidebar: { order: "settings" }, dashboard: { hidden: ["registry"] } });
    expect(await preferences.restore()).toEqual(["shortcuts", "sidebar"]);
    expect(preferences.unreadable).toEqual(["shortcuts", "sidebar"]);
    expect(preferences.shortcuts).toEqual({});
    expect(preferences.sidebar).toEqual({ order: [], hidden: [] });
    // The readable one still applies.
    expect(preferences.dashboard.hidden).toEqual(["registry"]);
    // Nothing was written back: the stored values are as they were.
    expect(call).not.toHaveBeenCalledWith("prefs_set", expect.anything());
    expect(stored.shortcuts).toBe("garbled");
  });

  it("undo an import over an unreadable value by going back to the defaults it left in use", async () => {
    backendWith({ shortcuts: "garbled", sidebar: { hidden: ["usage"] } });
    await preferences.restore();
    expect(preferences.snapshot(["shortcuts", "sidebar"])).toEqual([
      { key: "shortcuts", value: null },
      { key: "sidebar", value: { hidden: ["usage"] } },
    ]);
  });

  it("replace an unreadable value only once the user changes that part", async () => {
    backendWith({ shortcuts: "garbled" });
    await preferences.restore();
    preferences.setShortcut("search", "Mod+J");
    await preferences.whenSaved();
    expect(stored.shortcuts).toEqual({ search: "Mod+J" });
    expect(preferences.unreadable).toEqual([]);
  });

  it("save a change at once, in the order made, and remove the key on reset", async () => {
    backendWith({});
    await preferences.restore();
    preferences.setShortcut("search", "Mod+J");
    preferences.setShortcut("go.history", null);
    expect(preferences.bindings.find((binding) => binding.action.id === "search")?.combo).toBe("Mod+J");
    await preferences.whenSaved();
    expect(stored.shortcuts).toEqual({ search: "Mod+J", "go.history": null });

    preferences.setShortcut("search", undefined);
    preferences.setShortcut("go.history", undefined);
    await preferences.whenSaved();
    expect("shortcuts" in stored).toBe(false);

    preferences.setLayout("sidebar", { order: ["history", "settings"], hidden: ["usage"] });
    await preferences.whenSaved();
    expect(stored.sidebar).toEqual({ order: ["history", "settings"], hidden: ["usage"] });
    preferences.resetLayout("sidebar");
    await preferences.whenSaved();
    expect("sidebar" in stored).toBe(false);
  });

  it("keep fields of a layout that a newer version added", async () => {
    backendWith({ dashboard: { order: [], hidden: [], collapsed: ["history"] } });
    await preferences.restore();
    preferences.setLayout("dashboard", { order: ["history"], hidden: [] });
    await preferences.whenSaved();
    expect(stored.dashboard).toEqual({ order: ["history"], hidden: [], collapsed: ["history"] });
  });

  it("keep the project order per environment, and forget an environment's order on reset", async () => {
    backendWith({});
    await preferences.restore();
    preferences.setProjectOrder("host", ["p2", "p1"]);
    preferences.setProjectOrder("wsl:Ubuntu", ["p9"]);
    await preferences.whenSaved();
    expect(stored["projects.order"]).toEqual({ host: ["p2", "p1"], "wsl:Ubuntu": ["p9"] });
    preferences.setProjectOrder("wsl:Ubuntu", []);
    preferences.setProjectOrder("host", []);
    await preferences.whenSaved();
    expect("projects.order" in stored).toBe(false);
  });

  it("say so when a change cannot be saved, and show what is stored again", async () => {
    backendWith({ shortcuts: { search: "Mod+J" } }, true);
    await preferences.restore();
    preferences.setShortcut("search", "Mod+Shift+F");
    await preferences.whenSaved();
    expect(toastError).toHaveBeenCalledOnce();
    expect(preferences.shortcuts).toEqual({ search: "Mod+J" });
    // An import that cannot be saved says so to its caller.
    expect(await preferences.applyEntries([{ key: "sidebar", value: { hidden: ["usage"] } }])).toBe(false);
    expect(preferences.sidebar).toEqual({ order: [], hidden: [] });
  });

  it("keep the screen in line with what is stored when only an earlier save fails", async () => {
    backendWith({});
    await preferences.restore();
    let sets = 0;
    const inner = call.getMockImplementation()!;
    call.mockImplementation((cmd: string, args?: { key: string; value: unknown }) => {
      if (cmd === "prefs_set" && sets++ === 0) return Promise.reject(new Error("busy"));
      return inner(cmd, args) as Promise<unknown>;
    });
    preferences.setShortcut("search", "Mod+J");
    preferences.setShortcut("go.history", "Mod+Shift+J");
    await preferences.whenSaved();
    expect(stored.shortcuts).toEqual({ search: "Mod+J", "go.history": "Mod+Shift+J" });
    expect(preferences.shortcuts).toEqual({ search: "Mod+J", "go.history": "Mod+Shift+J" });
    // The next change builds on both.
    preferences.setShortcut("go.usage", "Mod+Shift+G");
    await preferences.whenSaved();
    expect(Object.keys(stored.shortcuts as object).sort()).toEqual(["go.history", "go.usage", "search"]);
  });

  it("leave out a stored or imported shortcut that this computer keeps for itself", async () => {
    backendWith({ shortcuts: { "go.settings": "K" } });
    await preferences.restore();
    expect(preferences.bindings.find((binding) => binding.action.id === "go.settings")).toMatchObject({ combo: null, state: "refused" });
    // Copying is reserved on every computer.
    await preferences.applyEntries([{ key: "shortcuts", value: { search: "Mod+C" } }]);
    expect(preferences.bindings.find((binding) => binding.action.id === "search")).toMatchObject({ combo: null, state: "refused" });
    expect(stored.shortcuts).toEqual({ search: "Mod+C" });
  });

  it("apply entries from a file, and put back a snapshot to undo them", async () => {
    backendWith({ sidebar: { hidden: ["usage"] } });
    await preferences.restore();
    const before = preferences.snapshot(["shortcuts", "sidebar", "dashboard"]);
    const saved = await preferences.applyEntries([
      { key: "shortcuts", value: { search: "Mod+J" } },
      { key: "sidebar", value: null },
      { key: "session", value: { environment: "elsewhere" } },
    ]);
    expect(saved).toBe(true);
    expect(stored).toEqual({ shortcuts: { search: "Mod+J" } });
    expect(preferences.sidebar).toEqual({ order: [], hidden: [] });

    await preferences.applyEntries(before);
    expect(stored).toEqual({ sidebar: { hidden: ["usage"] } });
    expect(preferences.shortcuts).toEqual({});
    expect(preferences.sidebar.hidden).toEqual(["usage"]);
  });

  it("keep the defaults and report nothing when the preferences cannot be read at all", async () => {
    call.mockRejectedValue(new Error("backend unavailable"));
    expect(await preferences.restore()).toEqual([]);
    expect(preferences.loaded).toBe(true);
  });
});
