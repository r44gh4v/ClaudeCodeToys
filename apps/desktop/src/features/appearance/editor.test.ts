import type { ThemeToken } from "@/lib/ipc";
import { draftOf, groupTokens, modesLabel, sameDraft, tokensOf } from "./editor";

const token = (name: string, group: string, kind: ThemeToken["kind"] = "colour"): ThemeToken => ({ name, label: name, group, kind, required: true });

describe("the theme editor's model", () => {
  it("keeps tokens under their headings, in order, and marks the colour groups", () => {
    const groups = groupTokens([token("--bg-app", "Backgrounds"), token("--fg", "Text"), token("--bg-sidebar", "Backgrounds"), token("--shape-control", "Shape", "length")]);
    expect(groups.map((group) => [group.title, group.tokens.map((t) => t.name), group.colours])).toEqual([
      ["Backgrounds", ["--bg-app", "--bg-sidebar"], true],
      ["Text", ["--fg"], true],
      ["Shape", ["--shape-control"], false],
    ]);
  });

  it("turns saved values into a draft and back, tidying space and leaving out what was cleared", () => {
    const draft = draftOf([{ mode: "dark", tokens: { "--fg": "#fff", "--type-sm": "14px" } }]);
    expect(draft).toEqual({ dark: { "--fg": "#fff", "--type-sm": "14px" } });
    draft.dark!["--fg"] = "  #eee ";
    draft.dark!["--type-sm"] = "  ";
    expect(tokensOf(draft, ["light", "dark"])).toEqual([
      { mode: "light", tokens: {} },
      { mode: "dark", tokens: { "--fg": "#eee" } },
    ]);
  });

  it("notices a change, and not a change of spacing alone", () => {
    const saved = draftOf([{ mode: "light", tokens: { "--fg": "#000", "--bg-app": "#fff" } }]);
    expect(sameDraft(saved, { light: { "--fg": " #000", "--bg-app": "#fff " } })).toBe(true);
    expect(sameDraft(saved, { light: { "--fg": "#111", "--bg-app": "#fff" } })).toBe(false);
    expect(sameDraft(saved, { light: { "--fg": "#000" } })).toBe(false);
    expect(sameDraft(saved, { ...saved, dark: { "--fg": "#fff" } })).toBe(false);
  });

  it("names the modes a theme has", () => {
    expect(modesLabel(["light", "dark"])).toBe("Light and dark");
    expect(modesLabel(["dark"])).toBe("Dark only");
    expect(modesLabel(["light"])).toBe("Light only");
  });
});
