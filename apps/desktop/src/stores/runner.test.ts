import { beforeEach, describe, expect, it, vi } from "vitest";
import type { StreamEvent, StreamRequest } from "@/lib/ipc";

const call = vi.fn();
const stream = vi.fn();
vi.mock("@/lib/ipc", () => ({
  BackendError: class extends Error {},
  backend: { call: (...args: unknown[]) => call(...args) as unknown, stream: (...args: unknown[]) => stream(...args) as unknown },
}));
vi.mock("@/lib/query", () => ({ refreshAll: vi.fn() }));
vi.mock("./session.svelte", () => ({ session: { environment: "host" } }));

const { runner } = await import("./runner.svelte");

/** A stream that stays open until the test ends it. */
function openStream() {
  const held = {} as { request: StreamRequest; send: (event: StreamEvent) => void; end: () => void };
  stream.mockImplementationOnce((request: StreamRequest, onEvent: (event: StreamEvent) => void) => {
    held.request = request;
    held.send = onEvent;
    return new Promise<void>((resolve) => (held.end = resolve));
  });
  return held;
}

describe("running a command", () => {
  beforeEach(() => {
    call.mockReset();
    stream.mockReset();
    runner.current = null;
  });

  it("is cancelled by the name it was started with, once", async () => {
    const held = openStream();
    const finished = runner.run("Adding", ["plugin", "marketplace", "add", "example/x"]);
    const id = runner.current?.id;
    expect(id).toBeTruthy();
    expect(held.request).toMatchObject({ cmd: "claude_manage", args: { runId: id } });

    call.mockResolvedValue(undefined);
    await runner.cancel();
    await runner.cancel();
    expect(call.mock.calls).toEqual([["run_cancel", { id }]]);
    expect(runner.current?.cancelling).toBe(true);
    runner.dismiss();
    expect(runner.current, "it stays until the command has ended").not.toBeNull();

    held.send({ type: "failed", error: { code: "CANCELLED", message: "You stopped this command." } } as StreamEvent);
    held.end();
    expect(await finished).toBe(false);
    expect(runner.current).toMatchObject({ status: "failed", error: "You stopped this command." });
    runner.dismiss();
    expect(runner.current).toBeNull();
  });

  it("can be asked again when the request to stop fails", async () => {
    const held = openStream();
    const finished = runner.run("Updating", ["plugin", "update", "x"]);
    call.mockRejectedValueOnce(new Error("no answer"));
    held.send({ type: "stdout", line: "printed before" });
    await runner.cancel();
    expect(runner.current?.cancelling).toBe(false);
    expect(runner.current?.lines.map((line) => line.text)).toEqual(["printed before", "The command could not be stopped."]);
    held.send({ type: "exit", code: 0, success: true });
    held.end();
    expect(await finished).toBe(true);
  });

  it("offers no way to stop a server change part-way", async () => {
    const held = openStream();
    const request = { cmd: "mcp_edit", args: {} } as StreamRequest;
    const finished = runner.start("Changing", "claude mcp remove x", request);
    expect(runner.current?.id).toBeNull();
    await runner.cancel();
    expect(call).not.toHaveBeenCalled();
    expect(held.request).toBe(request);
    held.send({ type: "exit", code: 0, success: true });
    held.end();
    expect(await finished).toBe(true);
  });

  it("adds a burst of output in one go, and all of it before the run ends", async () => {
    vi.useFakeTimers();
    try {
      const held = openStream();
      const finished = runner.run("Adding", ["plugin", "marketplace", "add", "example/x"]);
      for (let line = 1; line <= 1000; line++) held.send({ type: "stdout", line: `line ${line}` });
      expect(runner.current?.lines.length, "each line was drawn by itself").toBe(0);
      vi.advanceTimersByTime(50);
      expect(runner.current?.lines.length).toBe(1000);

      held.send({ type: "stderr", line: "last words" });
      held.send({ type: "exit", code: 0, success: true });
      expect(runner.current?.lines.at(-1)?.text).toBe("last words");
      held.end();
      expect(await finished).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });
});
