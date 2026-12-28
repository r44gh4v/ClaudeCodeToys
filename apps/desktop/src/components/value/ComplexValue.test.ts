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

it("shows the list an entry is turned on with", () => {
  const value = { "a@m": ["^1.2.0"], "b@m": [], "c@m": true };
  render(ComplexValue, { kind: "boolean-map", value, label: "enabledPlugins", draftKey: "test", onchange: () => true });
  expect(screen.getByText("On, for: ^1.2.0")).toBeTruthy();
  expect(screen.getByText("On, with an empty list")).toBeTruthy();
  expect(screen.getByRole("switch", { name: "c@m" })).toBeTruthy();
});
