import { describe, expect, it } from "vitest";
import type { JsonValue } from "@/lib/ipc";
import { type HookDraft, appendHook, draftOf, handlerFrom, hookTitle, isEditable, matcherWords, removeHook, replaceHook, locateHook, eventHint, kindWord } from "./model";

const format: JsonValue = { type: "command", command: "prettier --write .", timeout: 30, futureKey: { keep: true } };
const lint: JsonValue = { type: "command", command: "eslint ." };
const groups: JsonValue[] = [
  { matcher: "Edit|Write", hooks: [format, lint], groupNote: "kept" },
  { hooks: [{ type: "prompt", prompt: "Check the result" }] },
];
const frozen = JSON.stringify(groups);

const draft = (over: Partial<HookDraft> = {}): HookDraft => ({ matcher: "Edit|Write", kind: "command", text: "prettier --write .", timeout: 30, ...over });

describe("reading a hook into the form", () => {
  it("fills the form from a handler it understands", () => {
    expect(draftOf("Edit|Write", format as Record<string, JsonValue>)).toEqual(draft());
    expect(draftOf("", { type: "http", url: "https://example.com/hook" })).toEqual({ matcher: "", kind: "http", text: "https://example.com/hook", timeout: null });
  });

  it("declines a handler it cannot represent, so nothing is lost by editing it", () => {
    expect(draftOf("", { type: "agent", prompt: "Review" })).toBeNull();
    expect(draftOf("", { type: "command" })).toBeNull();
    expect(isEditable({ type: "agent", prompt: "Review" })).toBe(false);
    expect(isEditable({ type: "command", command: "ls" })).toBe(true);
  });
});

describe("writing the form back", () => {
  it("keeps keys the form does not show", () => {
    expect(handlerFrom(draft({ text: " prettier --check . " }), format as Record<string, JsonValue>)).toEqual({
      type: "command",
      command: "prettier --check .",
      timeout: 30,
      futureKey: { keep: true },
    });
  });

  it("drops what no longer applies when the kind or the timeout changes", () => {
    expect(handlerFrom(draft({ kind: "prompt", text: "Is this safe?", timeout: null }), format as Record<string, JsonValue>)).toEqual({
      type: "prompt",
      prompt: "Is this safe?",
      futureKey: { keep: true },
    });
    expect(handlerFrom(draft({ timeout: 0 }))).toEqual({ type: "command", command: "prettier --write ." });
  });
});

describe("changing the list for an event", () => {
  it("adds a hook in a group of its own, without a matcher when none is given", () => {
    expect(appendHook(groups, draft({ matcher: " ", text: "echo done", timeout: null }))).toEqual([...groups, { hooks: [{ type: "command", command: "echo done" }] }]);
    expect(appendHook([], draft({ matcher: "Bash" })).at(-1)).toEqual({ matcher: "Bash", hooks: [{ type: "command", command: "prettier --write .", timeout: 30 }] });
  });

  it("a duplicate carries the original's extra keys", () => {
    const copy = appendHook(groups, draft(), format as Record<string, JsonValue>).at(-1);
    expect(copy).toEqual({ matcher: "Edit|Write", hooks: [format] });
  });

  it("removes one handler, and its group only when that was the last one", () => {
    expect(removeHook(groups, { groupIndex: 0, handlerIndex: 0 })).toEqual([{ matcher: "Edit|Write", hooks: [lint], groupNote: "kept" }, groups[1]]);
    expect(removeHook(groups, { groupIndex: 1, handlerIndex: 0 })).toEqual([groups[0]]);
  });

  it("changes a handler in place when its matcher stays the same", () => {
    const next = replaceHook(groups, { groupIndex: 0, handlerIndex: 1 }, draft({ text: "eslint --fix .", timeout: null }));
    expect(next).toEqual([{ matcher: "Edit|Write", hooks: [format, { type: "command", command: "eslint --fix ." }], groupNote: "kept" }, groups[1]]);
  });

  it("gives a handler its own group when its matcher changes and others share the old one", () => {
    const next = replaceHook(groups, { groupIndex: 0, handlerIndex: 1 }, draft({ matcher: "Bash", text: "eslint .", timeout: null }));
    expect(next).toEqual([{ matcher: "Edit|Write", hooks: [format], groupNote: "kept" }, groups[1], { matcher: "Bash", hooks: [lint] }]);
  });

  it("changes the matcher of a group in place when the handler is alone in it", () => {
    expect(replaceHook(groups, { groupIndex: 1, handlerIndex: 0 }, { matcher: "Bash", kind: "prompt", text: "Check the result", timeout: null })).toEqual([
      groups[0],
      { matcher: "Bash", hooks: [{ type: "prompt", prompt: "Check the result" }] },
    ]);
    const single: JsonValue[] = [{ matcher: "Bash", hooks: [lint], groupNote: "kept" }];
    expect(replaceHook(single, { groupIndex: 0, handlerIndex: 0 }, draft({ matcher: "", text: "eslint .", timeout: null }))).toEqual([{ hooks: [lint], groupNote: "kept" }]);
  });

  it("leaves the list alone when the position does not exist", () => {
    expect(replaceHook(groups, { groupIndex: 5, handlerIndex: 0 }, draft())).toEqual(groups);
    expect(removeHook(groups, { groupIndex: 5, handlerIndex: 0 })).toEqual(groups);
  });

  it("never changes what it was given", () => {
    expect(JSON.stringify(groups)).toBe(frozen);
  });
});

describe("finding a hook again in a list another program changed", () => {
  const handler = (command: string) => ({ type: "command", command });
  const was = { groupIndex: 1, handlerIndex: 0, matcher: "Edit", handler: handler("b") };

  it("follows it to its new place", () => {
    expect(locateHook([{ matcher: "Edit", hooks: [handler("b")] }], was)).toEqual({ groupIndex: 0, handlerIndex: 0 });
  });

  it("does not take another hook that now sits in its place", () => {
    expect(locateHook([{ hooks: [handler("a")] }, { matcher: "Edit", hooks: [handler("c")] }], was)).toBeNull();
    expect(locateHook([{ hooks: [handler("b")] }], was)).toBeNull();
  });
});

describe("the words of a hook's row", () => {
  it("says which tools in words, and every time when there is no limit", () => {
    expect(hookTitle("Shell command", "Edit|Write")).toBe("Shell command for Edit or Write");
    expect(hookTitle("Shell command", "Edit|Write|MultiEdit")).toBe("Shell command for Edit, Write or MultiEdit");
    expect(hookTitle("Web request", "")).toBe("Web request, every time");
    expect(hookTitle("Web request", "*")).toBe("Web request, every time");
    expect(hookTitle("Prompt for Claude", "mcp__notes__.*")).toBe("Prompt for Claude for mcp__notes__.*");
  });

  it("leaves a pattern that is more than a list of names as it is written", () => {
    expect(matcherWords("mcp__(a|b)__.*")).toBe("mcp__(a|b)__.*");
    expect(matcherWords("^Bash$")).toBe("^Bash$");
  });
});

describe("what is said under the chosen moment", () => {
  it("leaves out a sentence that only repeats the title, and a bare address", () => {
    expect(eventHint("Hooks that run before tool calls", true)).toBe("");
    expect(eventHint("Hooks that run before tool calls. They can stop the call. See https://example.com/hooks", true)).toBe("They can stop the call.");
    expect(eventHint("Runs when a session is compacted.", true)).toBe("Runs when a session is compacted.");
    expect(eventHint("Hooks that run before tool calls", false)).toBe("Hooks that run before tool calls");
    expect(eventHint(undefined, true)).toBe("");
  });

  it("names a kind the app cannot describe by its own word", () => {
    expect(kindWord("command")).toBe("Shell command");
    expect(kindWord("mcp_tool")).toBe("mcp_tool");
    expect(kindWord(undefined)).toBe("Unknown type");
  });
});
