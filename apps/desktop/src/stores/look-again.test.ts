import { beforeEach, describe, expect, it, vi } from "vitest";

const call = vi.fn();
const refresh = vi.fn();
vi.mock("@/lib/ipc", () => ({ backend: { call: (...args: unknown[]) => call(...args) as unknown } }));
vi.mock("@/lib/query", () => ({ refresh: (...args: unknown[]) => refresh(...args) as unknown }));
vi.mock("./session.svelte", () => ({ session: { environment: "wsl:Ubuntu" } }));

const { lookAgain, lookAgainOnFocus } = await import("./look-again");

function environments(state: "running" | "stopped") {
  call.mockImplementation((command: string) =>
    Promise.resolve(command === "environments_list" ? [{ id: "wsl:Ubuntu", available: true, wsl: { state } }] : {}),
  );
}

describe("looking again", () => {
  beforeEach(() => {
    call.mockReset();
    refresh.mockReset();
  });

  it("re-lists the environments and checks a running one", async () => {
    environments("running");
    await lookAgain();
    expect(call.mock.calls).toEqual([
      ["environments_list", { refresh: true }],
      ["environment_status", { environment: "wsl:Ubuntu", refresh: true }],
    ]);
    expect(refresh).toHaveBeenCalled();
  });

  it("does not start a stopped distribution", async () => {
    environments("stopped");
    await lookAgain();
    expect(call.mock.calls.map((args) => args[0] as string)).toEqual(["environments_list"]);
  });

  it("still renews what is shown when the check fails", async () => {
    environments("running");
    const listed = call.getMockImplementation() as (command: string) => Promise<unknown>;
    call.mockImplementation((command: string) => (command === "environment_status" ? Promise.reject(new Error("no answer")) : listed(command)));
    await expect(lookAgain()).rejects.toThrow("no answer");
    expect(refresh).toHaveBeenCalled();
  });

  it("looks when the window comes back, but not every time", async () => {
    environments("stopped");
    let time = 0;
    const stop = lookAgainOnFocus(window, () => time);
    window.dispatchEvent(new Event("focus"));
    expect(call).not.toHaveBeenCalled();
    time = 20_000;
    window.dispatchEvent(new Event("focus"));
    window.dispatchEvent(new Event("focus"));
    expect(call).toHaveBeenCalledTimes(1);
    stop();
    time = 60_000;
    window.dispatchEvent(new Event("focus"));
    expect(call).toHaveBeenCalledTimes(1);
    await Promise.resolve();
  });
});
