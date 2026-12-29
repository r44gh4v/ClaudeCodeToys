import { describe, expect, it, vi } from "vitest";

const call = vi.fn();
class BackendError extends Error {
  constructor(readonly code: string) {
    super(code);
  }
}
vi.mock("@/lib/ipc", () => ({ BackendError, backend: { call: (...args: unknown[]) => call(...args) as unknown } }));

const { connectionChecks } = await import("./connection-checks.svelte");

describe("a connection check", () => {
  it("is cancelled by its name, and stopping it is not reported as a failure", async () => {
    let fail = (_: Error) => {};
    call.mockImplementationOnce(() => new Promise((_, reject) => (fail = reject)));
    const running = connectionChecks.run("host", null);
    const { runId, confirmed } = call.mock.calls[0]?.[1] as { runId: string; confirmed: boolean };
    expect(runId).toBeTruthy();
    // The page asks first; the backend starts nothing without being told so.
    expect(confirmed).toBe(true);

    call.mockResolvedValueOnce(undefined);
    await connectionChecks.cancel();
    expect(call).toHaveBeenLastCalledWith("run_cancel", { id: runId });

    fail(new BackendError("CANCELLED"));
    await running;
    expect(connectionChecks.running).toBeNull();
    expect(connectionChecks.failure("host", null)).toBeNull();
  });
});
