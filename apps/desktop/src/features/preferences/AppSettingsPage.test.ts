/**
 * The app's own Settings page: an address opens the right part, one long
 * editor is open at a time, and "Restore defaults" can be undone.
 */
import { cleanup, render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as Ipc from "@/lib/ipc";

const call = vi.fn();
vi.mock("@/lib/ipc", async (original) => ({
  ...(await original<typeof Ipc>()),
  backend: { kind: "bridge", call: (...args: unknown[]) => call(...args) as unknown },
}));
vi.mock("@/lib/query", () => ({ useCommand: () => ({ data: undefined }), refreshAll: () => Promise.resolve() }));
vi.mock("svelte-sonner", () => ({ toast: { error: vi.fn(), success: vi.fn(), warning: vi.fn() } }));

const { toast } = await import("svelte-sonner");
const { router } = await import("@/navigation/router.svelte");
const { preferences } = await import("@/stores/preferences.svelte");
const { appearance } = await import("@/themes/appearance.svelte");
const { default: AppSettingsPage } = await import("./AppSettingsPage.svelte");

let stored: Record<string, unknown> = {};

beforeEach(async () => {
  stored = {};
  call.mockReset();
  vi.mocked(toast.success).mockClear();
  call.mockImplementation((cmd: string, args?: { key: string; value: unknown }) => {
    if (cmd === "prefs_all") return Promise.resolve(Object.entries(stored).map(([key, value]) => ({ key, value })));
    if (cmd === "prefs_set" && args) {
      if (args.value === null) delete stored[args.key];
      else stored[args.key] = args.value;
    }
    return Promise.resolve(null);
  });
  // jsdom does not scroll.
  Element.prototype.scrollIntoView = vi.fn();
  router.location = { path: "app", rest: [], query: {} };
  await preferences.restore();
});

afterEach(cleanup);

describe("the app's Settings page", () => {
  it("has its four parts under one title", () => {
    render(AppSettingsPage);
    expect(screen.getByRole("heading", { level: 1, name: "Settings" })).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent?.trim())).toEqual(["Appearance", "General", "Data", "About"]);
  });

  it("opens the editor an address names, and gives its button the focus", async () => {
    router.location = { path: "app", rest: [], query: { section: "overview" } };
    render(AppSettingsPage);
    expect(await screen.findByRole("list", { name: "Sections of the Overview" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Done with Overview" })).toHaveFocus());
  });

  it("keeps one editor open at a time", async () => {
    const user = userEvent.setup();
    render(AppSettingsPage);
    expect(screen.queryByRole("list", { name: "Sections of the Overview" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Choose Overview parts" }));
    expect(screen.getByRole("list", { name: "Sections of the Overview" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Choose sidebar entries" }));
    expect(screen.queryByRole("list", { name: "Sections of the Overview" })).not.toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Pages under Configure" })).toBeInTheDocument();

    const done = screen.getByRole("button", { name: "Done with Sidebar" });
    expect(done).toHaveAttribute("aria-expanded", "true");
    await user.click(done);
    expect(screen.queryByRole("list", { name: "Pages under Configure" })).not.toBeInTheDocument();
  });

  it("turns movement down and up again with its switch", async () => {
    const user = userEvent.setup();
    render(AppSettingsPage);
    const less = screen.getByRole("switch", { name: "Less movement" });
    expect(less).not.toBeChecked();
    await user.click(less);
    expect(appearance.settings.motion).toBe("reduced");
    await user.click(less);
    expect(appearance.settings.motion).toBe("full");
  });

  it("restores the defaults after asking, and can put everything back", async () => {
    const user = userEvent.setup();
    appearance.update({ density: "compact", mode: "dark" });
    preferences.setShortcut("search", "Mod+J");
    render(AppSettingsPage);

    await user.click(screen.getByRole("button", { name: "Restore defaults" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(appearance.settings.density).toBe("compact");
    const confirm = [...dialog.querySelectorAll("button")].find((button) => button.textContent?.trim() === "Restore defaults")!;
    await user.click(confirm);

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(toast.success).toHaveBeenCalled());
    expect(appearance.settings).toMatchObject({ mode: "system", density: "comfortable" });
    expect(stored.shortcuts).toBeUndefined();

    const options = vi.mocked(toast.success).mock.calls[0]![1] as unknown as { action: { onClick: () => void } };
    options.action.onClick();
    await preferences.whenSaved();
    expect(appearance.settings).toMatchObject({ mode: "dark", density: "compact" });
    expect(stored.shortcuts).toEqual({ search: "Mod+J" });
    appearance.update({ mode: "system", density: "comfortable" });
    preferences.resetShortcuts();
  });
});
