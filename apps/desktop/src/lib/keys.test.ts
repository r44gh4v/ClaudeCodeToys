import { describe, expect, it } from "vitest";
import {
  type KeyPress,
  comboLabels,
  comboOf,
  comboSpoken,
  comboText,
  formatCombo,
  heldText,
  isTypingTarget,
  parseCombo,
  readKeyPress,
  refusal,
  worksWhileTyping,
} from "./keys";

/** A key press with nothing held unless said. */
function press(key: string, code: string, held: Partial<KeyPress> = {}): KeyPress {
  return { key, code, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...held };
}

describe("the stored form of a combination", () => {
  it("reads modifiers in their fixed order, each once, then one key", () => {
    expect(parseCombo("Mod+Shift+K")).toEqual({ mod: true, ctrl: false, alt: false, shift: true, key: "K" });
    expect(parseCombo("F2")).toEqual({ mod: false, ctrl: false, alt: false, shift: false, key: "F2" });
    expect(parseCombo("Mod+Ctrl+Alt+Shift+BracketRight")?.key).toBe("BracketRight");
    for (const bad of ["", "Mod+", "Shift+Mod+K", "Mod+Mod+K", "mod+k", "Mod+k", "Cmd+K", "Mod+Shift", "Mod+Meta", "Mod+K+J", 7, null]) {
      expect(parseCombo(bad), String(bad)).toBeNull();
    }
  });

  it("writes back what it reads", () => {
    for (const text of ["Mod+K", "Alt+Shift+1", "Mod+Ctrl+F", "Shift+F10", "Mod+Comma"]) {
      expect(formatCombo(parseCombo(text)!)).toBe(text);
    }
  });
});

describe("reading a key press", () => {
  it("takes Ctrl as the command key on Windows and Linux, and Cmd on macOS", () => {
    expect(comboOf(press("k", "KeyK", { ctrlKey: true }), "windows")).toBe("Mod+K");
    expect(comboOf(press("k", "KeyK", { ctrlKey: true }), "linux")).toBe("Mod+K");
    expect(comboOf(press("k", "KeyK", { metaKey: true }), "macos")).toBe("Mod+K");
    // On a Mac, Control is a key of its own.
    expect(comboOf(press("k", "KeyK", { ctrlKey: true }), "macos")).toBe("Ctrl+K");
  });

  it("names the key printed on the keyboard, and falls back to its position", () => {
    expect(comboOf(press("K", "KeyK", { ctrlKey: true, shiftKey: true }), "windows")).toBe("Mod+Shift+K");
    // AZERTY: the key in the Q position types A.
    expect(comboOf(press("a", "KeyQ", { ctrlKey: true }), "windows")).toBe("Mod+A");
    // Option changes the character on a Mac; the position still says K.
    expect(comboOf(press("˚", "KeyK", { altKey: true }), "macos")).toBe("Alt+K");
    // A layout that is not Latin.
    expect(comboOf(press("л", "KeyK", { ctrlKey: true }), "linux")).toBe("Mod+K");
    // Shift turns 1 into !, but the key is still 1.
    expect(comboOf(press("!", "Digit1", { altKey: true, shiftKey: true }), "windows")).toBe("Alt+Shift+1");
    expect(comboOf(press(",", "Comma", { ctrlKey: true }), "windows")).toBe("Mod+Comma");
    expect(comboOf(press("<", "Comma", { ctrlKey: true, shiftKey: true }), "windows")).toBe("Mod+Shift+Comma");
    expect(comboOf(press("F2", "F2"), "windows")).toBe("F2");
    expect(comboOf(press(" ", "Space", { ctrlKey: true }), "windows")).toBe("Mod+Space");
    expect(comboOf(press("ArrowUp", "ArrowUp", { altKey: true }), "windows")).toBe("Alt+ArrowUp");
  });

  it("tells modifiers alone, the system key, AltGr and keys that cannot be used apart", () => {
    expect(readKeyPress(press("Control", "ControlLeft", { ctrlKey: true }), "windows")).toEqual({
      kind: "modifiers",
      held: { mod: true, ctrl: false, alt: false, shift: false },
    });
    expect(readKeyPress(press("k", "KeyK", { metaKey: true }), "windows").kind).toBe("system-key");
    expect(readKeyPress(press("Meta", "MetaLeft", { metaKey: true }), "linux").kind).toBe("system-key");
    const altGr = { ...press("@", "KeyQ", { ctrlKey: true, altKey: true }), getModifierState: (key: string) => key === "AltGraph" };
    expect(readKeyPress(altGr, "windows").kind).toBe("typing");
    // macOS has no AltGr: Option is Alt there.
    expect(readKeyPress({ ...altGr, ctrlKey: false }, "macos").kind).toBe("combo");
    expect(readKeyPress(press("MediaPlayPause", "MediaPlayPause"), "windows").kind).toBe("unsupported");
  });
});

describe("showing a combination", () => {
  it("uses words on Windows and Linux and the usual symbols on macOS", () => {
    expect(comboText("Mod+Shift+K", "windows")).toBe("Ctrl+Shift+K");
    expect(comboText("Mod+Shift+K", "linux")).toBe("Ctrl+Shift+K");
    expect(comboText("Mod+Shift+K", "macos")).toBe("⇧⌘K");
    expect(comboText("Mod+Ctrl+Alt+F", "macos")).toBe("⌃⌥⌘F");
    expect(comboLabels("Mod+Comma", "windows")).toEqual(["Ctrl", ","]);
    expect(comboLabels("Alt+Enter", "macos")).toEqual(["⌥", "↩"]);
  });

  it("says it in words for a screen reader", () => {
    expect(comboSpoken("Mod+Shift+K", "windows")).toBe("Control Shift K");
    expect(comboSpoken("Mod+Shift+K", "macos")).toBe("Shift Command K");
    expect(comboSpoken("Alt+ArrowUp", "linux")).toBe("Alt Up arrow");
  });

  it("shows the modifiers being held while a shortcut is recorded", () => {
    expect(heldText({ mod: true, ctrl: false, alt: false, shift: true }, "windows")).toBe("Ctrl+Shift+");
    expect(heldText({ mod: true, ctrl: false, alt: false, shift: true }, "macos")).toBe("⇧⌘");
    expect(heldText({ mod: false, ctrl: false, alt: false, shift: false }, "linux")).toBe("");
  });
});

describe("which combinations may be shortcuts", () => {
  it("refuses a plain key, so typing never sets one off", () => {
    expect(refusal("K", "windows")).toMatch(/^Add Ctrl or Alt/);
    expect(refusal("Shift+K", "linux")).toMatch(/^Add Ctrl or Alt/);
    expect(refusal("Shift+K", "macos")).toMatch(/^Add ⌘, ⌃ or ⌥/);
    expect(refusal("Alt+K", "windows")).toBeNull();
    expect(refusal("F2", "windows")).toBeNull();
    expect(refusal("Mod+Shift+S", "macos")).toBeNull();
  });

  it("refuses what text editing, the web view and the system already use, and says what for", () => {
    expect(refusal("Mod+C", "windows")).toBe("Ctrl+C is used for copying, so it can't be a shortcut here.");
    expect(refusal("Mod+Z", "macos")).toBe("⌘Z is used for undoing, so it can't be a shortcut here.");
    expect(refusal("Mod+ArrowLeft", "linux")).toMatch(/moving the cursor/);
    expect(refusal("F5", "windows")).toMatch(/reloading the window/);
    expect(refusal("Mod+Q", "macos")).toMatch(/quitting the app/);
    expect(refusal("Alt+F4", "windows")).toMatch(/closing the window/);
    // Ctrl+Y is redo on Windows and Linux only.
    expect(refusal("Mod+Y", "windows")).toMatch(/redoing/);
    expect(refusal("Mod+Y", "macos")).toBeNull();
    expect(refusal("Mod+Alt+Delete", "windows")).toBe("Ctrl+Alt+Delete is used for the security screen, so it can't be a shortcut here.");
    expect(refusal("Mod+Backquote", "macos")).toMatch(/switching windows/);
    // The messages in the corner take Alt+T to move to their list.
    expect(refusal("Alt+T", "linux")).toMatch(/moving to messages/);
    expect(refusal("nonsense", "windows")).toBe("That is not a key combination.");
  });

  it("lets only command-key shortcuts and function keys run while typing", () => {
    expect(worksWhileTyping("Mod+K")).toBe(true);
    expect(worksWhileTyping("F2")).toBe(true);
    expect(worksWhileTyping("Alt+K")).toBe(false);
    expect(worksWhileTyping("Ctrl+K")).toBe(false);
  });

  it("knows a text box from a button", () => {
    const text = document.createElement("input");
    const box = document.createElement("input");
    box.type = "checkbox";
    const area = document.createElement("textarea");
    const editable = document.createElement("div");
    editable.setAttribute("contenteditable", "true");
    const inside = document.createElement("span");
    editable.append(inside);
    const button = document.createElement("button");
    expect([text, area, editable, inside].map(isTypingTarget)).toEqual([true, true, true, true]);
    expect([box, button, null].map(isTypingTarget)).toEqual([false, false, false]);
  });
});
