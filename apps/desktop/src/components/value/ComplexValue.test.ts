import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import { drafts } from "@/stores/drafts.svelte";
import ComplexValue from "./ComplexValue.svelte";

afterEach(cleanup);

it("keeps list entries that are not text where they were", async () => {
  const onchange = vi.fn();
  render(ComplexValue, { kind: "string-list", value: ["a", { keep: true }, "b", 7], label: "Rules", draftKey: "k", onchange });
  await fireEvent.click(screen.getByRole("button", { name: "Remove a" }));
  expect(onchange).toHaveBeenCalledWith([{ keep: true }, "b", 7]);
});

it("empties the add box when what was typed in it is discarded", async () => {
  render(ComplexValue, { kind: "string-list", value: [], label: "Rules", draftKey: "k", onchange: vi.fn() });
  await fireEvent.input(screen.getByRole("textbox", { name: "Add to Rules" }), { target: { value: "half" } });
  expect(drafts.unsaved()).toHaveLength(1);
  const leaving = drafts.confirmLeave();
  drafts.settle(true);
  expect(await leaving).toBe(true);
  await vi.waitFor(() => expect(screen.getByRole("textbox", { name: "Add to Rules" })).toHaveProperty("value", ""));
  expect(drafts.unsaved()).toEqual([]);
});
