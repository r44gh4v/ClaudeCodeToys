import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ChangeRequest, JsonEdit } from "@/lib/ipc";

const call = vi.fn();
const toast = { success: vi.fn(), info: vi.fn(), warning: vi.fn(), error: vi.fn(), loading: vi.fn(() => "notice"), dismiss: vi.fn() };
const refreshAll = vi.fn();
vi.mock("@/lib/ipc", () => ({
  BackendError: class extends Error {},
  backend: { call: (...args: unknown[]) => call(...args) as unknown },
}));
vi.mock("@/lib/query", () => ({ refreshAll: () => refreshAll() as unknown }));
vi.mock("svelte-sonner", () => ({ toast }));

const { changes } = await import("./changes.svelte");

const file = { environment: "host", path: "/s.json" };
const request = (baseRevision: string, ...edits: JsonEdit[]): ChangeRequest => ({ file, baseRevision, change: { kind: "jsonEdits", edits } });
const set = (key: string): JsonEdit => ({ op: "set", path: [key], value: true });
const preview = { unchanged: false, problems: [], requiresConfirmation: false, loosensProtection: false, reformatted: false, createsFile: false };
const committed = () => call.mock.calls.filter(([cmd]) => cmd === "config_commit").map(([, args]) => (args as { request: ChangeRequest }).request.baseRevision);

describe("saving changes", () => {
  let revision: number;

  beforeEach(() => {
    revision = 1;
    call.mockReset();
    refreshAll.mockReset();
    toast.info.mockReset();
    toast.success.mockReset();
    toast.warning.mockReset();
    toast.error.mockReset();
    call.mockImplementation(async (cmd: string) => {
      if (cmd === "config_preview") return preview;
      if (cmd === "config_commit") return { revision: `r${++revision}` };
      return undefined;
    });
  });

  it("queues two quick changes to one file and moves the second on to the new content", async () => {
    const both = [changes.apply(request("r1", set("a")), { feature: "t" }), changes.apply(request("r1", set("b")), { feature: "t" })];
    expect(changes.busy).toBe(true);
    await Promise.all(both);
    expect(committed()).toEqual(["r1", "r2"]);
    expect(changes.busy).toBe(false);
  });

  it("does not move on a change to the same place, which could undo the first", async () => {
    await Promise.all([changes.apply(request("r1", set("a")), { feature: "t" }), changes.apply(request("r1", set("a")), { feature: "t" })]);
    expect(committed()).toEqual(["r1", "r1"]);
  });

  it("does not move on a change to a list entry whose place an earlier removal shifted", async () => {
    const remove: JsonEdit = { op: "remove", path: ["permissions", "ask", 0] };
    const replace: JsonEdit = { op: "set", path: ["permissions", "ask", 1], value: "Read(x)" };
    await Promise.all([changes.apply(request("r1", remove), { feature: "t" }), changes.apply(request("r1", replace), { feature: "t" })]);
    // The second still names the content it was made from, so the backend refuses it.
    expect(committed()).toEqual(["r1", "r1"]);
  });

  it("says it is saving, and that it saved once the views show it", async () => {
    let finish = () => {};
    refreshAll.mockReturnValueOnce(new Promise<void>((resolve) => (finish = resolve)));
    const saved = changes.apply(request("r1", set("a")), { feature: "t" });
    await vi.waitFor(() => expect(toast.loading).toHaveBeenCalledWith("Saving…"));
    await vi.waitFor(() => expect(refreshAll).toHaveBeenCalled());
    // Not yet: the control beside the message would still show the old value.
    expect(toast.success).not.toHaveBeenCalled();
    expect(changes.busy).toBe(true);
    finish();
    await saved;
    expect(toast.success).toHaveBeenCalledWith("Saved", expect.objectContaining({ id: "notice" }));
    expect(changes.busy).toBe(false);
  });

  it("does not hold the message back for long when the views are slow to read", async () => {
    vi.useFakeTimers();
    try {
      let finish = () => {};
      refreshAll.mockReturnValueOnce(new Promise<void>((resolve) => (finish = resolve)));
      const saved = changes.apply(request("r1", set("a")), { feature: "t" });
      await vi.advanceTimersByTimeAsync(1900);
      expect(toast.success).not.toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(100);
      expect(toast.success).toHaveBeenCalledWith("Saved", expect.objectContaining({ id: "notice" }));
      finish();
      await saved;
      expect(toast.success).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it("says that a change was undone once the views show it", async () => {
    call.mockImplementation(async (cmd: string) =>
      cmd === "history_detail" ? { restorePreview: preview, changedSince: false, currentRevision: "r2" } : undefined,
    );
    let finish = () => {};
    refreshAll.mockClear();
    refreshAll.mockReturnValueOnce(new Promise<void>((resolve) => (finish = resolve)));
    const undone = changes.undo("h1");
    await vi.waitFor(() => expect(refreshAll).toHaveBeenCalled());
    expect(toast.success).not.toHaveBeenCalled();
    finish();
    expect(await undone).toBe(true);
    expect(toast.success).toHaveBeenCalledWith("Restored the earlier version", { id: "notice" });
  });

  it("asks once for a change that has to be confirmed, and not again after an earlier step of the same choice", async () => {
    call.mockImplementation(async (cmd: string) => {
      if (cmd === "config_preview") return { ...preview, requiresConfirmation: true };
      if (cmd === "config_commit") return { revision: "r2" };
      return undefined;
    });
    const confirmed = () => call.mock.calls.filter(([cmd]) => cmd === "config_commit").map(([, args]) => (args as { confirmed: boolean }).confirmed);

    await changes.apply(request("r1", set("a")), { feature: "t", confirmedAlready: true });
    expect(changes.pending).toBeNull();
    expect(confirmed()).toEqual([true]);

    const asked = changes.apply(request("r2", set("b")), { feature: "t" });
    await vi.waitFor(() => expect(changes.pending).not.toBeNull());
    changes.settle(true);
    await asked;
    expect(confirmed()).toEqual([true, true]);
  });

  it("still shows a change that would break the file, confirmed before or not", async () => {
    call.mockResolvedValue({ ...preview, requiresConfirmation: true, problems: ["broken"] });
    const asked = changes.apply(request("r1", set("a")), { feature: "t", confirmedAlready: true });
    await vi.waitFor(() => expect(changes.pending).not.toBeNull());
    changes.settle(false);
    await expect(asked).resolves.toBe(false);
  });

  it("says so when an asked-for change is already in place", async () => {
    call.mockResolvedValue({ ...preview, unchanged: true });
    await changes.apply(request("r1", set("a")), { feature: "t", review: true });
    expect(toast.info).toHaveBeenCalledWith("Already set, nothing to change");
  });

  it.each([
    ["the change is all that happened", false, false],
    ["the file changed afterwards", true, true],
  ])("undo when %s", async (_, changedSince, asks) => {
    call.mockImplementation(async (cmd: string) =>
      cmd === "history_detail" ? { changedSince, currentRevision: "r9", restorePreview: preview } : undefined,
    );
    const undone = changes.undo("h1");
    await vi.waitFor(() => expect(changes.pending !== null || call.mock.calls.some(([cmd]) => cmd === "history_restore")).toBe(true));
    expect(changes.pending !== null).toBe(asks);
    changes.settle(false);
    await undone;
    expect(call.mock.calls.some(([cmd]) => cmd === "history_restore")).toBe(!asks);
  });

  it.each([
    ["refused in the review", { requiresConfirmation: true }, false],
    ["confirmed although it has problems", { problems: [{ message: "not valid" }] }, true],
  ])("writes nothing when a change is %s", async (_, extra, confirmed) => {
    call.mockImplementation(async (cmd: string) => (cmd === "config_preview" ? { ...preview, ...extra } : undefined));
    const saved = changes.apply(request("r1", set("a")), { feature: "t" });
    await vi.waitFor(() => expect(changes.pending).not.toBeNull());
    changes.settle(confirmed);
    expect(await saved).toBe(false);
    expect(committed()).toEqual([]);
    expect(changes.busy).toBe(false);
  });

  it("says the file changed on disk, and reads it again, when the save is refused for that", async () => {
    const { BackendError } = await import("@/lib/ipc");
    refreshAll.mockClear();
    call.mockImplementation(async (cmd: string) => {
      if (cmd === "config_preview") return preview;
      throw Object.assign(new (BackendError as unknown as new () => Error)(), { code: "CONFLICT" });
    });
    expect(await changes.apply(request("r1", set("a")), { feature: "t" })).toBe(false);
    expect(toast.warning).toHaveBeenCalledWith("The file changed on disk", { description: "It was reloaded. Check the current values and make your change again." });
    expect(refreshAll).toHaveBeenCalled();

    // Where what was typed stays on the page, the page says what to do with it.
    expect(await changes.apply(request("r1", set("a")), { feature: "t", keepsText: true })).toBe(false);
    expect(toast.warning).toHaveBeenLastCalledWith("The file changed on disk", { description: "It was reloaded. Your text is kept." });
  });

  it.each([
    ["the files changed since they were looked at", { state: "now" }, "Some of these files changed since you looked"],
    ["a step cannot be undone", { state: "seen", problems: ["Gone."] }, "This change cannot be undone as a whole."],
    ["a step needs a review", { state: "seen", requiresConfirmation: true }, "Undo these one at a time"],
  ])("undoes none of a batch when %s", async (_, detail, said) => {
    call.mockImplementation(async (cmd: string) => (cmd === "history_batch" ? { problems: [], ...detail } : undefined));
    expect(await changes.undoBatch("b1", "seen")).toBe(false);
    expect([...toast.warning.mock.calls, ...toast.error.mock.calls].map((args) => args[0])).toContain(said);
    expect(call.mock.calls.some(([cmd]) => cmd === "history_restore_batch")).toBe(false);
  });

  it("sends the person to History for a step that needs a review, when they are not on it", async () => {
    call.mockImplementation(async (cmd: string) => (cmd === "history_batch" ? { problems: [], state: "now", requiresConfirmation: true } : undefined));
    expect(await changes.undoBatch("b1")).toBe(false);
    expect(toast.error).toHaveBeenLastCalledWith("This change needs a closer look before it is undone.", expect.anything());
  });
});
