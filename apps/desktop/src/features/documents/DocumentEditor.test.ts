/** A document holding a credential is shown only when asked for, and saving it never writes the mask. */
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";

const SECRET = "made-up-value-123";
const REAL = `---\nname: deploy\n---\ntoken=${SECRET}\n`;
const MASKED = "---\nname: deploy\n---\ntoken=********\n";

const file = { environment: "host", path: "/home/me/.claude/skills/deploy/SKILL.md" };
const applied = vi.fn(async (_request: { change: { text: string } }) => true);

const read = { file, exists: true, text: REAL, revision: "r1", writable: true, holdsCredentials: true, lenient: false };
const inspected = { frontmatter: { name: "deploy" }, problems: [], approxTokens: 9, masked: MASKED };
const replies: Record<string, unknown> = {};
// What the inspection of the text says about itself besides its answer.
let pending: { error?: { message: string; detail: null }; isPlaceholderData?: boolean } = {};
const refetch = vi.fn();
vi.mock("@/lib/query", () => ({
  useCommand: (command: string) => ({
    data: replies[command],
    isPending: false,
    error: null,
    refetch,
    ...(command === "docs_inspect" ? pending : {}),
  }),
  refresh: vi.fn(),
  refreshAll: vi.fn(),
}));
vi.mock("@/stores/changes.svelte", () => ({ changes: { apply: applied, busy: false } }));

const { default: DocumentEditor } = await import("./DocumentEditor.svelte");

const props = {
  kind: "command" as const,
  file,
  fields: [],
  noun: "command",
  projectRoot: null,
  onopen: () => undefined,
  onsaved: () => undefined,
  ondeleted: () => undefined,
};
const item = {
  kind: "command" as const,
  scope: "user" as const,
  name: "deploy",
  file,
  description: "",
  frontmatter: {},
  problems: [],
  owner: "user" as const,
  writable: true,
  sizeBytes: 40,
  approxTokens: 9,
  imports: [],
};

beforeEach(() => {
  applied.mockClear();
  refetch.mockClear();
  replies.config_read = read;
  replies.docs_inspect = inspected;
  pending = {};
});

it("asks before it shows the credential", async () => {
  const user = userEvent.setup();
  const { container } = render(DocumentEditor, { ...props, item });
  expect(screen.getByTestId("hidden-credential").textContent).toBe(MASKED);
  expect(container.innerHTML).not.toContain(SECRET);
  await user.click(screen.getByRole("button", { name: "Show and edit, including the credential" }));
  expect(screen.getByRole<HTMLTextAreaElement>("textbox", { name: "Contents" }).value).toBe(REAL);
});

it("creates a copy with the real text while it is still hidden", async () => {
  const user = userEvent.setup();
  const { container } = render(DocumentEditor, { ...props, item: null, template: REAL });
  expect(container.innerHTML).not.toContain(SECRET);
  await user.click(screen.getByRole("button", { name: "Create command" }));
  expect(applied.mock.calls[0]?.[0].change.text).toBe(REAL);
});

const show = () => screen.queryByRole("button", { name: "Show and edit, including the credential" });
const editor = () => screen.queryByRole<HTMLTextAreaElement>("textbox", { name: "Contents" });

it("moves to the editor once the user agrees", async () => {
  const user = userEvent.setup();
  render(DocumentEditor, { ...props, item });
  show()?.focus();
  await user.keyboard("{Enter}");
  expect(document.activeElement).toBe(editor());
});

it("asks again for the file of the same path somewhere else", async () => {
  const user = userEvent.setup();
  const view = render(DocumentEditor, { ...props, item });
  await user.click(screen.getByRole("button", { name: "Show and edit, including the credential" }));
  const elsewhere = { ...file, environment: "wsl:Ubuntu" };
  await view.rerender({ ...props, file: elsewhere, item: { ...item, file: elsewhere } });
  expect(show()).not.toBeNull();
  expect(editor()).toBeNull();
});

it.each([
  ["has not answered", undefined, {}],
  ["still answers for an earlier text", { ...inspected, masked: null }, { isPlaceholderData: true }],
])("draws nothing of a new document while the check %s", (_, answer, state) => {
  replies.docs_inspect = answer;
  pending = state;
  const { container } = render(DocumentEditor, { ...props, item: null, template: REAL });
  expect(container.textContent).toContain("Reading the file");
  expect(container.innerHTML).not.toContain(SECRET);
  expect(editor()).toBeNull();
  expect(screen.queryByRole("button", { name: "Create command" })).toBeNull();
});

it("keeps a new document off the screen when the check fails, and offers to try again", async () => {
  const user = userEvent.setup();
  replies.docs_inspect = undefined;
  pending = { error: { message: "The app did not answer.", detail: null } };
  const { container } = render(DocumentEditor, { ...props, item: null, template: REAL });
  expect(screen.getByRole("alert").textContent).toContain("could not be checked for passwords or keys");
  expect(container.innerHTML).not.toContain(SECRET);
  expect(editor()).toBeNull();
  await user.click(screen.getByRole("button", { name: "Try again" }));
  expect(refetch).toHaveBeenCalled();
});

it("opens a document without a credential at once", () => {
  replies.config_read = { ...read, holdsCredentials: false };
  replies.docs_inspect = undefined;
  render(DocumentEditor, { ...props, item });
  expect(editor()?.value).toBe(REAL);
  expect(show()).toBeNull();
});
