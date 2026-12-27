/**
 * Deleting history while the app's database cannot be used: the dialog says
 * the copies beside it are kept, and offers no deletion of nothing.
 */
import { render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type * as Ipc from "@/lib/ipc";
import { queryClient } from "@/lib/query";
import Harness from "./DeleteHistoryDialog.harness.svelte";

const call = vi.hoisted(() => vi.fn());
vi.mock("@/lib/ipc", async (original) => ({
  ...(await original<typeof Ipc>()),
  backend: { call, request: call },
}));

let problem: string | null = null;

beforeEach(() => {
  queryClient.clear();
  call.mockReset();
  call.mockImplementation((cmd: string) =>
    Promise.resolve(cmd === "database_status" ? { problem, path: "/data/claudecodetoys.db", detail: null } : { removed: 0 }),
  );
});

describe("deleting all of an empty history", () => {
  it.each([
    [null, "Copies the app made of its database before an upgrade are removed.", false],
    ["damaged", "its file and the copies beside it are kept", true],
  ])("with the database problem %s", async (state, says, disabled) => {
    problem = state;
    const user = userEvent.setup();
    render(Harness);
    await user.click(await screen.findByRole("radio", { name: "All of them" }));
    await waitFor(() => expect(screen.getByRole("dialog").textContent?.replace(/\s+/g, " ")).toContain(says));
    expect(screen.getByRole("button", { name: "Delete" }).hasAttribute("disabled")).toBe(disabled);
  });
});
