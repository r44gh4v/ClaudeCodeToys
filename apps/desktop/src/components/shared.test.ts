import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import ArrangeList from "./ArrangeList.svelte";
import ChangedOnDisk from "./ChangedOnDisk.svelte";
import OwnerChip from "./OwnerChip.svelte";
import { scopeFromQuery } from "./LevelSentence.svelte";
import InlineValue from "./value/InlineValue.svelte";

afterEach(cleanup);

describe("scopeFromQuery", () => {
  it("falls back when the address asks for a level that cannot be shown", () => {
    const allowed = ["user", "project", "local"] as const;
    expect(scopeFromQuery("local", true, allowed)).toBe("local");
    expect(scopeFromQuery("local", false, allowed)).toBe("user");
    expect(scopeFromQuery("managed", true, allowed)).toBe("user");
    expect(scopeFromQuery(undefined, true, allowed, "project")).toBe("project");
  });
});

describe("OwnerChip", () => {
  it("marks what is not the user's own, and says why", () => {
    render(OwnerChip, { owner: "user" });
    expect(screen.queryByText("Yours")).toBeNull();
    cleanup();
    render(OwnerChip, { owner: "managed" });
    expect(screen.getByText("Organisation").closest("[title]")?.getAttribute("title")).toContain("cannot be changed");
  });
});

describe("ArrangeList", () => {
  it("moves only where there is room, and shows why an item cannot be hidden", async () => {
    const onmove = vi.fn();
    const items = [
      { id: "home", title: "Overview", fixed: "Always shown" },
      { id: "usage", title: "Usage" },
    ];
    render(ArrangeList, { items, label: "Pages", onmove, ontoggle: vi.fn() });
    expect(screen.getByRole("button", { name: "Move Overview up" })).toHaveProperty("disabled", true);
    expect(screen.getByRole("button", { name: "Move Usage down" })).toHaveProperty("disabled", true);
    expect(screen.queryByRole("switch", { name: "Show Overview" })).toBeNull();
    expect(screen.getByText("Always shown")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Move Usage up" }));
    expect(onmove).toHaveBeenCalledWith("usage", -1);
  });
});

describe("ChangedOnDisk", () => {
  it("shows the new version on request and leaves the choice to the user", async () => {
    const onkeep = vi.fn();
    const onreload = vi.fn();
    render(ChangedOnDisk, { current: "", onkeep, onreload });
    await fireEvent.click(screen.getByRole("button", { name: "Compare" }));
    expect(screen.getByLabelText("The new version").textContent).toBe("(empty)");
    expect(onkeep).not.toHaveBeenCalled();
    expect(onreload).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("button", { name: "Keep mine" }));
    expect(onkeep).toHaveBeenCalledOnce();
  });
});

describe("InlineValue number", () => {
  const spec = { valueType: { type: "integer" }, accepted: [] } as never;
  const field = () => screen.getByRole("spinbutton", { name: "Days" }) as HTMLInputElement;
  const enter = async (text: string) => {
    field().value = text;
    await fireEvent.change(field());
  };

  it("drops the fraction of a whole-number setting, and clears an emptied one", async () => {
    const onchange = vi.fn();
    render(InlineValue, { kind: "number", spec, value: 30, label: "Days", onchange });
    await enter("14.9");
    expect(onchange).toHaveBeenLastCalledWith(14);
    await vi.waitFor(() => expect(field().value).toBe("30"));
    await enter("");
    expect(onchange).toHaveBeenLastCalledWith(undefined);
  });
});
