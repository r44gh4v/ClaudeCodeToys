import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import ComplexValue from "./ComplexValue.svelte";

afterEach(cleanup);

it("keeps list entries that are not text where they were", async () => {
  const onchange = vi.fn();
  render(ComplexValue, { kind: "string-list", value: ["a", { keep: true }, "b", 7], label: "Rules", draftKey: "k", onchange });
  await fireEvent.click(screen.getByRole("button", { name: "Remove a" }));
  expect(onchange).toHaveBeenCalledWith([{ keep: true }, "b", 7]);
});
