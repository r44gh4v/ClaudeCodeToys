import { beforeEach, describe, expect, it, vi } from "vitest";
import { router } from "./router.svelte";

const settled = () => new Promise((resolve) => setTimeout(resolve, 20));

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
