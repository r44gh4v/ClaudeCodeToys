/**
 * The shortcut editor as a component: record a new combination, be refused
 * one that is taken (with the name of the action that has it), save, reset.
 */
import { fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type * as Ipc from "@/lib/ipc";

const call = vi.fn();
vi.mock("@/lib/ipc", async (original) => ({
  ...(await original<typeof Ipc>()),
  backend: { call: (...args: unknown[]) => call(...args) as unknown },
}));
vi.mock("svelte-sonner", () => ({ toast: { error: vi.fn(), success: vi.fn(), warning: vi.fn() } }));

const { toast } = await import("svelte-sonner");
const { preferences } = await import("@/stores/preferences.svelte");
const { platform } = await import("@/stores/platform.svelte");
const { findShortcutAction } = await import("@/navigation/shortcuts");
const { default: ShortcutsEditor } = await import("./ShortcutsEditor.svelte");

/** The "Go to" action of Claude Code's settings, by whatever the page is called. */
const SETTINGS = findShortcutAction("go.settings")!.title;

let stored: Record<string, unknown> = {};

beforeEach(async () => {
  stored = {};
  call.mockReset();
  vi.mocked(toast.success).mockClear();
  vi.mocked(toast.warning).mockClear();
  call.mockImplementation((cmd: string, args?: { key: string; value: unknown }) => {
    if (cmd === "prefs_all") return Promise.resolve(Object.entries(stored).map(([key, value]) => ({ key, value })));
    if (cmd === "prefs_set" && args) {
      if (args.value === null) delete stored[args.key];
      else stored[args.key] = args.value;
      return Promise.resolve(null);
    }
    return Promise.reject(new Error(`unexpected ${cmd}`));
  });
  platform.os = "windows";
  await preferences.restore();
});

/** The row of one action in the list. */
function row(title: string): HTMLElement {
  const heading = screen.getByText(title, { selector: "div" });
  return heading.closest<HTMLElement>("[data-action]") ?? heading;
}

async function openRecorder(user: ReturnType<typeof userEvent.setup>, title: string) {
  await user.click(screen.getByRole("button", { name: `Change the shortcut for ${title}` }));
  return screen.findByRole("dialog");
}

describe("the shortcut editor", () => {
  it("lists every action with its keys", () => {
    render(ShortcutsEditor);
    expect(within(row("Search")).getByText("Control K")).toBeInTheDocument();
    expect(within(row(SETTINGS)).getByText("Control Shift S")).toBeInTheDocument();
    expect(within(row("Go to Usage")).getByText("None")).toBeInTheDocument();
  });

  it("refuses keys another action has, naming it, and saves free ones at once", async () => {
    const user = userEvent.setup();
    render(ShortcutsEditor);
    const dialog = await openRecorder(user, SETTINGS);
    const box = within(dialog).getByRole("textbox", { name: "New shortcut" });
    const save = within(dialog).getByRole("button", { name: "Save" });

    await fireEvent.keyDown(box, { key: "H", code: "KeyH", ctrlKey: true, shiftKey: true });
    expect(within(dialog).getByRole("status")).toHaveTextContent("Ctrl+Shift+H is already used by “Go to History”.");
    expect(save).toBeDisabled();

    await fireEvent.keyDown(box, { key: "c", code: "KeyC", ctrlKey: true });
    expect(within(dialog).getByRole("status")).toHaveTextContent("Ctrl+C is used for copying");
    expect(save).toBeDisabled();

    await fireEvent.keyDown(box, { key: "P", code: "KeyP", ctrlKey: true, shiftKey: true });
    expect(box).toHaveValue("Ctrl+Shift+P");
    expect(within(dialog).getByRole("status")).toHaveTextContent("Ctrl+Shift+P is free.");
    await user.click(save);

    // The dialog stays in the page for a moment while it closes.
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(within(row(SETTINGS)).getByText("Control Shift P")).toBeInTheDocument();
    expect(within(row(SETTINGS)).getByText("Changed from Ctrl+Shift+S.")).toBeInTheDocument();
    await preferences.whenSaved();
    expect(stored.shortcuts).toEqual({ "go.settings": "Mod+Shift+P" });
  });

  it("pauses every shortcut while it records", async () => {
    const user = userEvent.setup();
    render(ShortcutsEditor);
    expect(preferences.recording).toBe(false);
    const dialog = await openRecorder(user, "Search");
    expect(preferences.recording).toBe(true);
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(preferences.recording).toBe(false));
    expect(stored.shortcuts).toBeUndefined();
  });

  it("says so when a reset cannot bring back the default", async () => {
    const user = userEvent.setup();
    preferences.setShortcut("search", "Mod+J");
    preferences.setShortcut("go.usage", "Mod+K");
    render(ShortcutsEditor);

    await user.click(screen.getByRole("button", { name: "Reset the shortcut for Search" }));
    expect(toast.warning).toHaveBeenCalledWith("“Search” has no shortcut: its default, Ctrl+K, is used by “Go to Usage”");
    expect(toast.success).not.toHaveBeenCalled();
    expect(within(row("Search")).getByText("None, because Ctrl+K is used by “Go to Usage”.")).toBeInTheDocument();
    await preferences.whenSaved();
    expect(stored.shortcuts).toEqual({ "go.usage": "Mod+K" });
  });

  it("lets a choice that clashes with another be reset", async () => {
    const user = userEvent.setup();
    await preferences.applyEntries([{ key: "shortcuts", value: { search: "Mod+J", "go.settings": "Mod+J" } }]);
    render(ShortcutsEditor);

    await user.click(screen.getByRole("button", { name: `Reset the shortcut for ${SETTINGS}` }));
    expect(within(row(SETTINGS)).getByText("Control Shift S")).toBeInTheDocument();
    await preferences.whenSaved();
    expect(stored.shortcuts).toEqual({ search: "Mod+J" });
  });

  it("turns a shortcut off, and resets it to the default", async () => {
    const user = userEvent.setup();
    render(ShortcutsEditor);
    const dialog = await openRecorder(user, "Go to History");
    await user.click(within(dialog).getByRole("button", { name: "Turn off" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(within(row("Go to History")).getByText("None")).toBeInTheDocument();
    expect(within(row("Go to History")).getByText("Turned off. It was Ctrl+Shift+H.")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Reset the shortcut for Go to History" }));
    expect(within(row("Go to History")).getByText("Control Shift H")).toBeInTheDocument();
    await preferences.whenSaved();
    expect(stored.shortcuts).toBeUndefined();
  });
});
