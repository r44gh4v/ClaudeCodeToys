import { render, screen } from "@testing-library/svelte";
import { DiffView } from "@/design-system";
import { showHidden } from "./hidden";

it("shows what reorders, hides or spells invisibly", () => {
  expect(showHidden("a\u202Eb\u{E0041}\u200B")).toBe("a\\u{202E}b\\u{E0041}\\u{200B}");
});

it("leaves joiners, flags and right-to-left text", () => {
  for (const text of ["\u{1F468}\u200D\u{1F469}", "\u{1F3F4}\u{E0067}\u{E0062}\u{E007F}", "می\u200Cخواهم", "שלום"]) {
    expect(showHidden(text)).toBe(text);
  }
});

it("is used by the view of a change", () => {
  render(DiffView, {
    diff: { identical: false, added: 1, removed: 0, hunks: [{ lines: [{ kind: "added", oldLine: null, newLine: 1, text: "rm \u202Efdp.txt" }] }] },
  });
  expect(screen.getByText("rm \\u{202E}fdp.txt")).toBeInTheDocument();
});
