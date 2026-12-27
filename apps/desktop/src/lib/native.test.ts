import { afterEach, expect, it, vi } from "vitest";

type Handler = (event: { preventDefault: () => void }) => Promise<void>;
let onClose: Handler | undefined;
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onCloseRequested: async (handler: Handler) => {
      onClose = handler;
      return () => (onClose = undefined);
    },
  }),
}));
vi.mock("@/lib/ipc", () => ({ backend: {} }));

const { guardWindowClose } = await import("./native");

afterEach(() => {
  delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
});

it("holds the desktop window open only when the user keeps editing", async () => {
  (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
  let unsaved = false;
  const confirm = vi.fn(async () => false);
  const stop = guardWindowClose(() => unsaved, confirm);
  await vi.waitFor(() => expect(onClose).toBeDefined());
  const close = async () => {
    const preventDefault = vi.fn();
    await onClose!({ preventDefault });
    return preventDefault.mock.calls.length > 0;
  };

  expect(await close()).toBe(false);
  expect(confirm).not.toHaveBeenCalled();
  unsaved = true;
  expect(await close()).toBe(true);
  confirm.mockResolvedValue(true);
  expect(await close()).toBe(false);
  stop();
  expect(onClose).toBeUndefined();
});
