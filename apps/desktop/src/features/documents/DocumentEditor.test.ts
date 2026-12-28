/** A document holding a credential is drawn only when asked for. */
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";

const SECRET = "plain-value-1";
const text = `---\nname: held\ndescription: Calls a server\n---\nUse ${SECRET}.\n`;
const state = { exists: true, text, writable: true, revision: "r", holdsCredentials: true };
const inspection = { frontmatter: { name: "held", description: "Calls a server" }, problems: [{ level: "warning", message: `A problem quoting ${SECRET}` }], approxTokens: 9 };

vi.mock("@/lib/query", () => ({
  useCommand: (cmd: string) => ({ data: cmd === "config_read" ? state : inspection, isPending: false, error: null }),
}));
vi.mock("@/stores/changes.svelte", () => ({ changes: { apply: vi.fn(async () => true), busy: false } }));

const { default: DocumentEditor } = await import("./DocumentEditor.svelte");

const file = { environment: "host", path: "/home/me/.claude/agents/held.md" };
const item = { kind: "agent", scope: "user", owner: "user", name: "held", file, approxTokens: 9, imports: [], note: null };
const fields = [{ key: "description", label: "Description", help: "What it does", shape: "text", primary: true, required: false, choices: [] }];
const nothing = () => undefined;
const props = { kind: "agent", file, item, fields, noun: "agent", projectRoot: null, onopen: nothing, onsaved: nothing, ondeleted: nothing, onsaveastemplate: nothing } as const;

/** Everything on screen, what the boxes hold included. */
const drawn = () => [document.body.textContent, ...Array.from(document.querySelectorAll<HTMLInputElement>("input, textarea"), (box) => box.value)].join("\n");
const editor = () => screen.queryByRole<HTMLTextAreaElement>("textbox", { name: "The whole file" });

beforeEach(() => {
  state.holdsCredentials = true;
});

it("draws nothing of the text until asked, then moves to the editor", async () => {
  const user = userEvent.setup();
  render(DocumentEditor, props);
  expect(screen.getByRole("alert").textContent).toContain("This file holds credentials");
  expect(drawn()).not.toContain(SECRET);
  expect(drawn()).not.toContain("Calls a server");
  expect(editor()).toBeNull();
  expect(screen.queryByRole("button", { name: "Save this agent as a template" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Save" })).toBeNull();

  await user.click(screen.getByRole("button", { name: "Show it anyway" }));
  expect(editor()?.value).toBe(text);
  expect(document.activeElement).toBe(editor());
  expect(screen.getByRole("button", { name: "Save this agent as a template" })).toBeTruthy();
});

it("draws a read-only document the same way", () => {
  state.writable = false;
  render(DocumentEditor, { ...props, item: { ...item, owner: "plugin" } });
  expect(screen.getByRole("button", { name: "Show it anyway" })).toBeTruthy();
  expect(drawn()).not.toContain(SECRET);
  state.writable = true;
});

it("holds back a planned document that is not saved yet", () => {
  render(DocumentEditor, { ...props, item: null, template: text, holdsCredentials: true, onsaveastemplate: undefined });
  expect(screen.getByRole("button", { name: "Show it anyway" })).toBeTruthy();
  expect(drawn()).not.toContain(SECRET);
});

it("opens a document without a credential at once", () => {
  state.holdsCredentials = false;
  render(DocumentEditor, props);
  expect(editor()?.value).toBe(text);
  expect(screen.queryByRole("button", { name: "Show it anyway" })).toBeNull();
});

it("does not hide again what was just written", () => {
  render(DocumentEditor, { ...props, revealed: true });
  expect(editor()?.value).toBe(text);
});
