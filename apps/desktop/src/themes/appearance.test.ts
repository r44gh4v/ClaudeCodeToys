import { readFileSync } from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const call = vi.hoisted(() => vi.fn<(command: string, args?: unknown) => Promise<unknown>>(() => Promise.resolve([])));
vi.mock("@/lib/ipc", () => ({ backend: { call } }));

/** The script index.html runs before the first paint, read from the file the app ships. */
const firstPaint = /<script>([\s\S]*?)<\/script>/.exec(readFileSync(path.join(import.meta.dirname, "../../index.html"), "utf8"))![1]!;

const root = document.documentElement;
const attributes = () => ({ ...root.dataset });

beforeEach(() => {
  vi.resetModules();
  call.mockClear();
  call.mockImplementation(() => Promise.resolve([]));
  localStorage.clear();
  for (const name of Object.keys(root.dataset)) delete root.dataset[name];
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: false, media: query, addEventListener: () => undefined }));
});
afterEach(() => vi.unstubAllGlobals());

const load = async () => (await import("./appearance.svelte")).appearance;

describe("a saved appearance", () => {
  it.each(["workshop", "toybox", "terminal", "contrast", "user:night-shift"])("that names the removed theme %s gets the standard one", async (theme) => {
    localStorage.setItem("cct.appearance", JSON.stringify({ theme, mode: "dark", density: "compact" }));
    localStorage.setItem("cct.userTheme", JSON.stringify({ id: theme, modes: ["dark"], css: "x" }));

    new Function(firstPaint)();
    expect(attributes()).toEqual({ theme: "standard", mode: "dark", density: "compact", face: "geist", motion: "full" });
    expect(localStorage.getItem("cct.userTheme")).toBeNull();

    const appearance = await load();
    expect(appearance.settings.theme).toBe("standard");
    expect(attributes()).toEqual({ theme: "standard", mode: "dark", density: "compact", face: "geist", motion: "full" });
  });

  it("is in place before the first paint, typeface and movement included", () => {
    localStorage.setItem("cct.appearance", JSON.stringify({ mode: "light", face: "system", motion: "reduced" }));
    new Function(firstPaint)();
    expect(attributes()).toEqual({ theme: "standard", mode: "light", density: "comfortable", face: "system", motion: "reduced" });
  });

  it("kept by the app wins over the local copy, and a removed theme in it is no error", async () => {
    call.mockImplementation((command) =>
      Promise.resolve(command === "prefs_all" ? [{ key: "appearance", value: { theme: "toybox", mode: "dark", face: "system" } }] : []),
    );
    const appearance = await load();
    await appearance.restore();
    expect(appearance.settings).toEqual({ theme: "standard", mode: "dark", density: "comfortable", face: "system", motion: "full" });
    expect(root.dataset.face).toBe("system");
  });

  it("keeps the typeface when something else changes", async () => {
    const appearance = await load();
    appearance.update({ face: "system" });
    appearance.update({ density: "compact" });
    expect(root.dataset.face).toBe("system");
    expect(call).toHaveBeenLastCalledWith("prefs_set", {
      key: "appearance",
      value: { theme: "standard", mode: "system", density: "compact", face: "system", motion: "full" },
    });
  });
});
