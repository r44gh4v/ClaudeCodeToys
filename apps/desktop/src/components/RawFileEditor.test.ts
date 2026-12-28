/** A file holding credentials is shown as text only when asked for, and the keyboard follows it. */
import { fireEvent, render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import { SvelteMap } from "svelte/reactivity";
import { beforeEach, expect, it, vi } from "vitest";
import { drafts } from "@/stores/drafts.svelte";

const file = { environment: "host", path: "/work/app/.mcp.json" };
const text = '{ "env": { "API_KEY": "made-up-value-123" } }\n';
const state = { file, exists: true, text, revision: "r1", writable: true, holdsCredentials: true, lenient: false };
// Reactive, so that a test can change what the file holds while it is open.
const replies = new SvelteMap<string, unknown>();

vi.mock("@/lib/query", () => ({
  useCommand: (command: string) => ({
    get data() {
      return replies.get(command);
    },
    isPending: false,
    error: null,
  }),
}));
vi.mock("@/stores/changes.svelte", () => ({ changes: { apply: vi.fn(async () => true), busy: false } }));

const { default: RawFileEditor } = await import("./RawFileEditor.svelte");

const props = { file, feature: "mcp", summary: "Edited" };
const editor = () => screen.queryByRole<HTMLTextAreaElement>("textbox", { name: `Contents of ${file.path}` });
const ask = () => screen.queryByRole("button", { name: "Show the file, including credentials" });
/** The file as it is read again: after a save, or after another program wrote it. */
async function onDisk(next: string, holdsCredentials: boolean) {
  replies.set("config_read", { ...state, text: next, holdsCredentials });
  await tick();
}

beforeEach(() => {
  replies.set("config_read", state);
  drafts.discardAll();
});

it("moves to the text once the user agrees to see it", async () => {
  const user = userEvent.setup();
  const { container } = render(RawFileEditor, props);
  expect(container.innerHTML).not.toContain("made-up-value-123");
  ask()!.focus();
  await user.keyboard("{Enter}");
  expect(editor()?.value).toBe(text);
  expect(document.activeElement).toBe(editor());
});

it("keeps what the user saved on screen, and asks again once another program changes it", async () => {
  const user = userEvent.setup();
  replies.set("config_read", { ...state, text: "{}\n", holdsCredentials: false });
  const onsave = vi.fn();
  const { container } = render(RawFileEditor, { ...props, onsave });

  await fireEvent.input(editor()!, { target: { value: text } });
  await user.click(screen.getByRole("button", { name: "Review and save" }));
  expect(onsave).toHaveBeenCalled();
  await onDisk(text, true);
  expect(editor()?.value).toBe(text);

  await onDisk(text.replace("123", "456"), true);
  expect(ask()).not.toBeNull();
  expect(container.innerHTML).not.toContain("made-up-value");
});
