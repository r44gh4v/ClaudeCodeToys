import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import { drafts } from "@/stores/drafts.svelte";
import DataSection from "./DataSection.svelte";

const call = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("@/lib/ipc", () => ({ backend: { call }, BackendError: class extends Error {} }));
vi.mock("@/lib/query", () => ({
  useCommand: (command: string) => ({ data: command === "app_data" ? { folder: "/data", removes: ["/data"], unavailable: null } : undefined }),
}));

afterEach(() => {
  cleanup();
  drafts.settle(false);
  drafts.discardAll();
});

async function confirmRemoval() {
  await fireEvent.click(screen.getByRole("button", { name: "Remove app data" }));
  await fireEvent.click(await screen.findByRole("button", { name: "Remove and close" }));
}

it("asks about unsaved text before the app removes its data and quits", async () => {
  drafts.set("a", "typed", "", "the file");
  render(DataSection);

  await confirmRemoval();
  expect(drafts.pending?.labels).toEqual(["the file"]);
  drafts.settle(false);
  await Promise.resolve();
  expect(call).not.toHaveBeenCalled();
  expect(drafts.get("a")?.text).toBe("typed");

  await confirmRemoval();
  drafts.settle(true);
  await vi.waitFor(() => expect(call).toHaveBeenCalledWith("app_data_remove"));
});
