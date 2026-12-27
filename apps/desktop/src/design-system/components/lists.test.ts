import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import KeyValueList from "./KeyValueList.svelte";
import StringList from "./StringList.svelte";

afterEach(cleanup);

const value = (name: string) => (screen.getByRole("textbox", { name }) as HTMLInputElement).value;
const type = (name: string, text: string) => fireEvent.input(screen.getByRole("textbox", { name }), { target: { value: text } });
const press = () => fireEvent.click(screen.getByRole("button", { name: "Add" }));

describe("StringList", () => {
  it("shows a list holding the same entry twice and removes only the one asked for", async () => {
    const onchange = vi.fn();
    render(StringList, { items: ["a", "a", "b"], label: "Rules", onchange });
    await fireEvent.click(screen.getAllByRole("button", { name: "Remove a" })[1]!);
    expect(onchange).toHaveBeenCalledWith(["a", "b"]);
  });

  it("keeps the typed entry when the list was not saved", async () => {
    const onchange = vi.fn(async () => false);
    render(StringList, { items: [], label: "Rules", onchange });
    await type("Add to Rules", "Read(./x)");
    await press();
    expect(value("Add to Rules")).toBe("Read(./x)");
    onchange.mockResolvedValue(true);
    await press();
    await vi.waitFor(() => expect(value("Add to Rules")).toBe(""));
  });
});

describe("KeyValueList", () => {
  it("keeps the typed pair when the map was not saved", async () => {
    const onchange = vi.fn(async () => false);
    render(KeyValueList, { entries: {}, label: "Variables", onchange });
    await type("New name", "API_HOST");
    await type("New value", "example");
    await press();
    expect([value("New name"), value("New value")]).toEqual(["API_HOST", "example"]);
    onchange.mockResolvedValue(true);
    await press();
    await vi.waitFor(() => expect(value("New name")).toBe(""));
  });
});
