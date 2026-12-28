import { afterEach, expect, it, vi } from "vitest";

let asked: (() => Promise<void>) | undefined;
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: () => Promise<void>) => {
    expect(name).toBe("cct://close-asked");
    asked = handler;
    return () => (asked = undefined);
  },
}));
const open = vi.fn(async (_options: unknown): Promise<string | string[] | null> => null);
vi.mock("@tauri-apps/plugin-dialog", () => ({ open }));
const call = vi.fn(async (_command: string, _report: unknown) => {});
vi.mock("@/lib/ipc", () => ({ backend: { call } }));

const { guardWindowClose, pickFolder, reportUnsaved } = await import("./native");

const desktop = () => ((window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {});
const sent = () => call.mock.calls.map(([, report]) => report);

afterEach(() => {
  delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  call.mockClear();
});

it("tells the desktop window whether anything is unsaved, and a browser nothing", () => {
  reportUnsaved(true);
  expect(call).not.toHaveBeenCalled();
  desktop();
  reportUnsaved(true);
  reportUnsaved(false);
  expect(sent()).toEqual([{ kind: "unsaved", unsaved: true }, { kind: "unsaved", unsaved: false }]);
});

it("confirms a request to close at once, and closes only when the user discards", async () => {
  desktop();
  let answer: (discard: boolean) => void = () => {};
  const confirm = vi.fn(() => new Promise<boolean>((resolve) => (answer = resolve)));
  const stop = guardWindowClose(() => true, confirm);
  await vi.waitFor(() => expect(asked).toBeDefined());

  const first = asked!();
  expect(sent()).toEqual([{ kind: "closeReceived" }]);
  // Asked again while the question is up: received, and not asked twice.
  await asked!();
  expect(sent()).toEqual([{ kind: "closeReceived" }, { kind: "closeReceived" }]);
  expect(confirm).toHaveBeenCalledTimes(1);
  answer(false);
  await first;
  expect(sent()).not.toContainEqual({ kind: "close" });

  const second = asked!();
  answer(true);
  await second;
  expect(sent()).toContainEqual({ kind: "close" });
  stop();
  expect(asked).toBeUndefined();
});

it("asks the system for one folder, and gives nothing when the user backs out or in a browser", async () => {
  expect(await pickFolder("Choose")).toBeNull();
  expect(open).not.toHaveBeenCalled();
  desktop();
  open.mockResolvedValueOnce("C:\\work\\app");
  expect(await pickFolder("Choose")).toBe("C:\\work\\app");
  expect(open).toHaveBeenLastCalledWith({ directory: true, multiple: false, title: "Choose" });
  expect(await pickFolder("Choose")).toBeNull();
  await pickFolder("Choose", "\\\\wsl.localhost\\Ubuntu\\home\\dev");
  expect(open).toHaveBeenLastCalledWith({ directory: true, multiple: false, title: "Choose", defaultPath: "\\\\wsl.localhost\\Ubuntu\\home\\dev" });
});
