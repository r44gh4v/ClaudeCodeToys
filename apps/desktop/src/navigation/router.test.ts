import { beforeEach, describe, expect, it, vi } from "vitest";
import { router } from "./router.svelte";

const settled = () => new Promise((resolve) => setTimeout(resolve, 20));

describe("router addresses", () => {
  beforeEach(() => {
    router.blocker = null;
  });

  it.each([
    ["a Windows path", "C:\\work\\my app\\CLAUDE.md"],
    ["characters an address gives a meaning to", "a&b=c#d?e%f+g"],
    ["text that is not English", "réglages/設定"],
  ])("carries %s through the address unchanged", async (_, value) => {
    router.navigate("instructions", { file: value, scope: "user" });
    await settled();
    expect(router.location).toEqual({ path: "instructions", rest: [], query: { file: value, scope: "user" } });
  });

  it.each([
    ["#/appearance", "appearance"],
    ["#/preferences", "general"],
    ["#/preferences?section=overview", "overview"],
  ])("opens %s as a section of the Settings page", async (address, section) => {
    window.location.hash = address;
    await settled();
    expect(router.location).toEqual({ path: "app", rest: [], query: { section } });
  });

  it("takes a parameter named __proto__ as an ordinary entry", async () => {
    window.location.hash = "#/settings?__proto__=x&key=model";
    await settled();
    expect(Object.keys(router.location.query)).toEqual(["__proto__", "key"]);
    expect(Object.getOwnPropertyDescriptor(router.location.query, "__proto__")?.value).toBe("x");
    router.replaceQuery({ scope: "user" });
    expect(window.location.hash).toBe("#/settings?__proto__=x&key=model&scope=user");
  });

  it("reads further segments, and leaves out values that are missing or empty", async () => {
    router.navigate("/skills/review%20pr", { scope: undefined, q: "" });
    await settled();
    expect(router.location).toEqual({ path: "skills", rest: ["review pr"], query: {} });
    expect(router.href("settings", { key: "model", scope: undefined })).toBe("#/settings?key=model");
    expect(router.href("")).toBe("#/");
  });
});

describe("router guard", () => {
  let answer = false;
  const confirm = vi.fn(async () => answer);

  beforeEach(async () => {
    router.blocker = null;
    router.navigate("settings", { scope: "user" });
    await settled();
    confirm.mockClear();
    router.blocker = { blocks: () => true, confirm };
  });

  it("stays when the user keeps editing, for a link and for a change of level", async () => {
    answer = false;
    router.navigate("hooks");
    await settled();
    router.replaceQuery({ scope: "project" });
    await settled();
    expect(confirm).toHaveBeenCalledTimes(2);
    expect(router.location).toMatchObject({ path: "settings", query: { scope: "user" } });
    expect(window.location.hash).toBe("#/settings?scope=user");
  });

  it("goes when the user discards", async () => {
    answer = true;
    router.navigate("hooks");
    await settled();
    expect(router.location.path).toBe("hooks");
    expect(window.location.hash).toBe("#/hooks");
  });

  it("does not ask for a change that closes nothing", async () => {
    router.replaceQuery({ key: "model" });
    router.replaceQuery({ scope: "project" }, { keepDrafts: true });
    await settled();
    expect(confirm).not.toHaveBeenCalled();
    expect(router.location.query).toEqual({ scope: "project", key: "model" });
  });
});
