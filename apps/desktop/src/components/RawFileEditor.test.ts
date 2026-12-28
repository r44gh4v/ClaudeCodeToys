/** A file holding credentials is shown as text only when asked for, and the keyboard follows it. */
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";

const file = { environment: "host", path: "/work/app/.mcp.json" };
const text = '{ "env": { "API_KEY": "made-up-value-123" } }\n';
const state = { file, exists: true, text, revision: "r1", writable: true, holdsCredentials: true, lenient: false };

vi.mock("@/lib/query", () => ({ useCommand: () => ({ data: state, isPending: false, error: null }) }));
vi.mock("@/stores/changes.svelte", () => ({ changes: { apply: vi.fn(), busy: false } }));

const { default: RawFileEditor } = await import("./RawFileEditor.svelte");

it("moves to the text once the user agrees to see it", async () => {
  const user = userEvent.setup();
  const { container } = render(RawFileEditor, { file, feature: "mcp", summary: "Edited" });
  expect(container.innerHTML).not.toContain("made-up-value-123");
  screen.getByRole("button", { name: "Show the file, including credentials" }).focus();
  await user.keyboard("{Enter}");
  const editor = screen.getByRole<HTMLTextAreaElement>("textbox", { name: `Contents of ${file.path}` });
  expect(editor.value).toBe(text);
  expect(document.activeElement).toBe(editor);
});
