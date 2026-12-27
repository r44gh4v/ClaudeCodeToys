import { beforeEach, describe, expect, it, vi } from "vitest";

const call = vi.fn();
vi.mock("@/lib/ipc", () => ({ backend: { call: (...args: unknown[]) => call(...args) as unknown } }));

const { welcome } = await import("./welcome.svelte");

describe("the first-run welcome", () => {
  beforeEach(() => {
    call.mockReset();
    welcome.open = false;
  });

  it("opens when the app has never recorded that it was seen", async () => {
    call.mockImplementation((cmd: string) =>
      Promise.resolve(cmd === "database_status" ? { problem: null, path: "/d.db", detail: null } : [{ key: "appearance", value: {} }]),
    );
    await welcome.restore();
    expect(call).toHaveBeenCalledWith("prefs_all");
    expect(welcome.open).toBe(true);
  });

  it("stays closed when the database could not be opened, since what it remembers is not there", async () => {
    call.mockImplementation((cmd: string) => Promise.resolve(cmd === "database_status" ? { problem: "damaged", path: "/d.db", detail: null } : []));
    await welcome.restore();
    expect(welcome.open).toBe(false);
  });

  it("stays closed for a returning user", async () => {
    call.mockResolvedValueOnce([{ key: "welcome", value: { seen: true } }]);
    await welcome.restore();
    expect(welcome.open).toBe(false);
  });

  it("stays closed when the preferences cannot be read, so nobody is greeted by mistake", async () => {
    call.mockRejectedValueOnce(new Error("backend unavailable"));
    await welcome.restore();
    expect(welcome.open).toBe(false);
  });

  it("closes and remembers when dismissed, even if saving fails", async () => {
    welcome.open = true;
    call.mockRejectedValueOnce(new Error("disk full"));
    welcome.dismiss();
    expect(welcome.open).toBe(false);
    expect(call).toHaveBeenCalledWith("prefs_set", { key: "welcome", value: { seen: true } });
    await Promise.resolve();
  });

  it("can be shown again on request", () => {
    welcome.show();
    expect(welcome.open).toBe(true);
  });
});
