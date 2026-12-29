import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import Chip from "./Chip.svelte";
import CopyButton from "./CopyButton.svelte";
import DiffView from "./DiffView.svelte";
import ErrorState from "./ErrorState.svelte";
import Notice from "./Notice.svelte";
import Page from "./Page.svelte";
import Segmented from "./Segmented.svelte";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const clipboard = (writeText: () => Promise<void>) => vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });

describe("CopyButton", () => {
  it("copies the text and says so", async () => {
    const writeText = vi.fn(async () => {});
    clipboard(writeText);
    render(CopyButton, { text: "claude --verbose", label: "Copy" });
    await fireEvent.click(screen.getByRole("button"));
    expect(writeText).toHaveBeenCalledWith("claude --verbose");
    await vi.waitFor(() => expect(screen.getByRole("button").textContent).toContain("Copied to clipboard"));
  });

  it("does not claim to have copied when the clipboard refuses", async () => {
    const writeText = vi.fn(async () => Promise.reject(new Error("refused")));
    clipboard(writeText);
    render(CopyButton, { text: "x", label: "Copy" });
    await fireEvent.click(screen.getByRole("button"));
    expect(screen.getByRole("button").textContent).not.toContain("Copied");
  });
});

const words = (text: string) => createRawSnippet(() => ({ render: () => `<span>${text}</span>` }));

describe("Chip", () => {
  it("marks a state with a dot, and leaves a plain fact as words alone", () => {
    const state = render(Chip, { tone: "success", children: words("Connected") });
    expect(state.container.querySelector("[data-dot]")?.getAttribute("aria-hidden")).toBe("true");
    const fact = render(Chip, { children: words("Not set") });
    expect(fact.container.querySelector("[data-dot]")).toBeNull();
  });
});

describe("Page", () => {
  it("names the page once, so the slim title bar adds nothing to read or find", () => {
    const { container } = render(Page, { title: "Permissions", children: words("Rules") });
    expect(screen.getAllByText("Permissions")).toHaveLength(1);
    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Permissions");
    expect(container.querySelector("[data-slim-bar]")?.getAttribute("aria-hidden")).toBe("true");
  });
});

describe("ErrorState", () => {
  it("shows the detail when asked, and tries again", async () => {
    const onretry = vi.fn();
    render(ErrorState, { message: "The file could not be read.", detail: "os error 5", onretry });
    expect(screen.queryByText("os error 5")).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "Show details" }));
    expect(screen.getByText("os error 5")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(onretry).toHaveBeenCalledOnce();
  });

  it("is marked in the page, so a page that failed is told from one with a warning", () => {
    const failed = render(ErrorState, { message: "Access was refused." });
    expect(failed.container.querySelector("[data-failed]")?.textContent).toContain("Access was refused.");
    const warning = render(Notice, { tone: "danger", title: "This rule is wide." });
    expect(warning.container.querySelector("[data-failed]")).toBeNull();
  });
});

describe("Segmented", () => {
  it("moves with the arrow keys, past a choice that is not offered, and round the ends", async () => {
    const onchange = vi.fn();
    const options = [
      { value: "a", label: "A" },
      { value: "b", label: "B", disabled: true },
      { value: "c", label: "C" },
    ];
    render(Segmented, { value: "a", options, label: "Level", onchange });
    const group = screen.getByRole("radiogroup", { name: "Level" });
    await fireEvent.keyDown(group, { key: "ArrowRight" });
    await fireEvent.keyDown(group, { key: "ArrowLeft" });
    expect(onchange.mock.calls).toEqual([["c"], ["c"]]);
  });
});

describe("DiffView", () => {
  it("says in words which lines are added and removed", () => {
    const lines = [
      { kind: "removed", oldLine: 1, newLine: null, text: "old" },
      { kind: "added", oldLine: null, newLine: 1, text: "new" },
    ];
    render(DiffView, { diff: { identical: false, added: 1, removed: 1, hunks: [{ lines }] } as never });
    const rows = screen.getAllByRole("row").map((row) => row.textContent?.replace(/\s+/g, " ").trim());
    expect(rows).toEqual([expect.stringContaining("removed old"), expect.stringContaining("added new")]);
  });

  it("shows a line that only gained a comma as unchanged, unless that is the whole change", () => {
    const line = (kind: string, text: string) => ({ kind, oldLine: null, newLine: null, text });
    const added = [line("removed", '  "a": 1'), line("added", '  "a": 1,'), line("added", '  "b": 2')];
    // Enough lines around them for the change to be counted.
    const around = Array.from({ length: 12 }, (_, index) => line("context", `  "k${index}": 0,`));
    render(DiffView, { diff: { identical: false, added: 2, removed: 1, hunks: [{ lines: [...around, ...added] }] } as never });
    const rows = () => screen.getAllByRole("row").map((row) => row.textContent?.replace(/\s+/g, " ").trim());
    expect(rows().slice(around.length)).toEqual([expect.stringContaining('unchanged "a": 1,'), expect.stringContaining('added "b": 2')]);
    expect(screen.getByText("+1")).toBeTruthy();
    expect(screen.getByText("−0")).toBeTruthy();
    cleanup();

    render(DiffView, { diff: { identical: false, added: 1, removed: 1, hunks: [{ lines: added.slice(0, 2) }] } as never });
    expect(rows()).toHaveLength(2);
  });

  it("counts the lines of a long change only", () => {
    const line = (index: number) => ({ kind: "added", oldLine: null, newLine: index, text: `${index}` });
    const change = (length: number) => ({ identical: false, added: length, removed: 0, hunks: [{ lines: Array.from({ length }, (_, index) => line(index)) }] }) as never;
    render(DiffView, { diff: change(3) });
    expect(screen.queryByText("+3")).toBeNull();
    cleanup();
    render(DiffView, { diff: change(13) });
    expect(screen.getByText("+13")).toBeTruthy();
  });

  it("says when nothing would change", () => {
    render(DiffView, { diff: { identical: true, added: 0, removed: 0, hunks: [] } });
    expect(screen.getByText("The file content does not change.")).toBeTruthy();
  });
});
