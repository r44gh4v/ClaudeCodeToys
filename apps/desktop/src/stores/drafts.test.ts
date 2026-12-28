import { afterEach, describe, expect, it, vi } from "vitest";
import { drafts } from "./drafts.svelte";

afterEach(() => {
  drafts.settle(false);
  drafts.discardAll();
});

describe("drafts", () => {
  it("keeps the content a draft started from while the file changes", () => {
    drafts.set("a", "mine", "old", "the file");
    drafts.set("a", "mine, longer", "new on disk", "the file");
    expect(drafts.get("a")).toMatchObject({ text: "mine, longer", base: "old" });
    drafts.rebase("a", "new on disk");
    expect(drafts.get("a")?.base).toBe("new on disk");
  });

  it("is not unsaved once the text is back to what is stored, whatever the line endings", () => {
    drafts.set("a", "one\ntwo\n", "one\r\ntwo\r\n", "the file");
    expect(drafts.unsaved()).toEqual([]);
  });

  it("keeps what was typed while a save was being written", () => {
    drafts.set("a", "sent and more", "old", "the file");
    drafts.saved("a", "sent");
    expect(drafts.get("a")).toMatchObject({ text: "sent and more", base: "sent" });
    drafts.saved("a", "sent and more");
    expect(drafts.get("a")).toBeUndefined();
  });

  it("asks only when something would be lost, and discards only on yes", async () => {
    await expect(drafts.confirmLeave()).resolves.toBe(true);
    expect(drafts.pending).toBeNull();

    const discard = vi.fn();
    const stop = drafts.guard({ dirty: () => true, label: () => "the form", discard });
    drafts.set("a", "mine", "", "the file");

    const stayed = drafts.confirmLeave();
    expect(drafts.pending?.labels).toEqual(["the file", "the form"]);
    drafts.settle(false);
    await expect(stayed).resolves.toBe(false);
    expect(drafts.get("a")?.text).toBe("mine");
    expect(discard).not.toHaveBeenCalled();

    const left = drafts.confirmLeave();
    drafts.settle(true);
    await expect(left).resolves.toBe(true);
    expect(drafts.get("a")).toBeUndefined();
    expect(discard).toHaveBeenCalled();
    stop();
  });
});

it("closing one form asks about that form and discards nothing else", async () => {
  const discard = vi.fn();
  drafts.set("file", "typed", "saved", "a file");
  const leaving = drafts.confirmClose({ dirty: () => true, label: () => "a form", discard });
  expect(drafts.pending?.labels).toEqual(["a form"]);
  drafts.settle(true);
  expect(await leaving).toBe(true);
  expect(discard).toHaveBeenCalledOnce();
  expect(drafts.get("file")?.text).toBe("typed");
  drafts.delete("file");
});

it("tells a form's own draft from what is typed in its boxes, and drops those with the form", () => {
  const form = { dirty: () => true, label: () => "the form", discard: vi.fn() };
  const stop = drafts.guard(form);
  drafts.set("form:1:rules", "half", "", "a box of the form");
  drafts.set("elsewhere", "typed", "", "another file");
  expect(drafts.unsavedBesides(form)).toEqual(["a box of the form", "another file"]);
  drafts.deleteUnder("form:1:");
  expect(drafts.unsaved()).toEqual(["another file", "the form"]);
  stop();
});
