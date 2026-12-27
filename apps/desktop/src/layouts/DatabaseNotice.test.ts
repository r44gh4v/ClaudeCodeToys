/**
 * The notice about the app's own database: absent while all is well, and
 * the way to a fresh one when the file is damaged.
 */
import { render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type * as Ipc from "@/lib/ipc";
import { queryClient } from "@/lib/query";
import Harness from "./DatabaseNotice.harness.svelte";

const call = vi.hoisted(() => vi.fn());
vi.mock("@/lib/ipc", async (original) => ({
  ...(await original<typeof Ipc>()),
  backend: { call, request: call },
}));
vi.mock("svelte-sonner", () => ({ toast: { error: vi.fn(), success: vi.fn() } }));

let problem: string | null = null;
const status = () => ({ problem, path: "/data/claudecodetoys.db", detail: null });

beforeEach(() => {
  queryClient.clear();
  call.mockReset();
  call.mockImplementation((cmd: string) => {
    if (cmd === "database_start_fresh") problem = null;
    return Promise.resolve(status());
  });
});

describe("the database notice", () => {
  it("is not there when the database works", async () => {
    problem = null;
    render(Harness);
    await waitFor(() => expect(call).toHaveBeenCalled());
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("says what is wrong and starts fresh after asking", async () => {
    problem = "damaged";
    const user = userEvent.setup();
    render(Harness);
    const notice = await screen.findByRole("alert");
    expect(notice.textContent).toContain("The database file is damaged.");
    expect(notice.textContent).toContain("/data/claudecodetoys.db");

    await user.click(screen.getByRole("button", { name: "Start fresh" }));
    await screen.findByRole("dialog");
    expect(call).not.toHaveBeenCalledWith("database_start_fresh");
    await user.click(screen.getAllByRole("button", { name: "Start fresh" }).at(-1)!);
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  });

  it("offers no fresh start for a database that could not be opened", async () => {
    problem = "unavailable";
    render(Harness);
    await screen.findByRole("alert");
    expect(screen.queryByRole("button", { name: "Start fresh" })).toBeNull();
  });
});
