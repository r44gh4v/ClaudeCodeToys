/** A document holding a credential is shown only when asked for, and saving it never writes the mask. */
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { tick } from "svelte";
import { SvelteMap } from "svelte/reactivity";
import { beforeEach, expect, it, vi } from "vitest";
import { drafts } from "@/stores/drafts.svelte";

const SECRET = "made-up-value-123";
const REAL = `---\nname: deploy\n---\ntoken=${SECRET}\n`;
const MASKED = "---\nname: deploy\n---\ntoken=********\n";

const file = { environment: "host", path: "/home/me/.claude/skills/deploy/SKILL.md" };
const applied = vi.fn(async (_request: { change: { text: string } }, _options?: { review?: boolean }) => true);

const read = { file, exists: true, text: REAL, revision: "r1", writable: true, holdsCredentials: true, lenient: false };
const inspected = { frontmatter: { name: "deploy" }, problems: [], approxTokens: 9, masked: MASKED };
// Reactive, so that a test can change what a file holds while it is open.
const replies = new SvelteMap<string, unknown>();
// What the inspection of the text says about itself besides its answer.
let pending: { error?: { message: string; detail: null }; isPlaceholderData?: boolean } = {};
const refetch = vi.fn();
vi.mock("@/lib/query", () => ({
  useCommand: (command: string) => ({
    get data() {
      return replies.get(command);
    },
    isPending: false,
    error: null,
    refetch,
    ...(command === "docs_inspect" ? pending : {}),
  }),
  refresh: vi.fn(),
  refreshAll: vi.fn(),
}));
vi.mock("@/stores/changes.svelte", () => ({ changes: { apply: applied, busy: false } }));

// jsdom has no layout, and no way to watch it: the file's path is measured to fit its line.
vi.stubGlobal(
  "ResizeObserver",
  class {
    observe() {}
    unobserve() {}
    disconnect() {}
  },
);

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
  replies.set("config_read", read);
  replies.set("docs_inspect", inspected);
  drafts.discardAll();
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

it("shows an imported file as a change to review before it is written", async () => {
  const user = userEvent.setup();
  replies.set("docs_inspect", { ...inspected, masked: null });
  render(DocumentEditor, { ...props, item: null, template: REAL, imported: true });
  await user.click(screen.getByRole("button", { name: "Create command" }));
  expect(applied.mock.calls[0]?.[1]?.review).toBe(true);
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
  replies.set("docs_inspect", answer);
  pending = state;
  const { container } = render(DocumentEditor, { ...props, item: null, template: REAL });
  expect(container.textContent).toContain("Reading the file");
  expect(container.innerHTML).not.toContain(SECRET);
  expect(editor()).toBeNull();
  expect(screen.queryByRole("button", { name: "Create command" })).toBeNull();
});

it("keeps a new document off the screen when the check fails, and offers to try again", async () => {
  const user = userEvent.setup();
  replies.delete("docs_inspect");
  pending = { error: { message: "The app did not answer.", detail: null } };
  const { container } = render(DocumentEditor, { ...props, item: null, template: REAL });
  expect(screen.getByRole("alert").textContent).toContain("could not be checked for passwords or keys");
  expect(container.innerHTML).not.toContain(SECRET);
  expect(editor()).toBeNull();
  await user.click(screen.getByRole("button", { name: "Try again" }));
  expect(refetch).toHaveBeenCalled();
});

it("opens a document without a credential at once", () => {
  replies.set("config_read", { ...read, holdsCredentials: false });
  replies.delete("docs_inspect");
  render(DocumentEditor, { ...props, item });
  expect(editor()?.value).toBe(REAL);
  expect(show()).toBeNull();
});

const CLEAN = "---\nname: deploy\n---\nBody.\n";
function openClean() {
  replies.set("config_read", { ...read, text: CLEAN, holdsCredentials: false });
  replies.set("docs_inspect", { ...inspected, masked: null });
  return render(DocumentEditor, { ...props, item });
}
/** Another program writes a credential into the open file. */
function changeOnDisk() {
  replies.set("docs_inspect", inspected);
  replies.set("config_read", read);
}

it("asks before it shows a credential that another program wrote into the open file", async () => {
  const user = userEvent.setup();
  const { container } = openClean();
  await user.type(editor()!, "x");
  await user.click(screen.getByRole("button", { name: "Discard" }));
  changeOnDisk();
  await tick();
  expect(show()).not.toBeNull();
  expect(container.innerHTML).not.toContain(SECRET);
});

it("keeps that credential out of Compare while the user's own text stays", async () => {
  const user = userEvent.setup();
  const { container } = openClean();
  await user.type(editor()!, "mine");
  changeOnDisk();
  await tick();
  expect(editor()?.value).toContain("mine");
  await user.click(screen.getByRole("button", { name: "Compare" }));
  expect(screen.getByLabelText("The new version").textContent).toBe(MASKED);
  expect(container.innerHTML).not.toContain(SECRET);
  await user.click(screen.getByRole("button", { name: "Use the new version" }));
  expect(show()).not.toBeNull();
  expect(container.innerHTML).not.toContain(SECRET);
});

it("leaves a credential the user typed on screen after saving it", async () => {
  const user = userEvent.setup();
  openClean();
  applied.mockImplementationOnce(async ({ change }) => {
    replies.set("config_read", { ...read, text: change.text, revision: "r2" });
    return true;
  });
  await user.type(editor()!, "token=typed-by-hand-456");
  await user.click(screen.getByRole("button", { name: "Save" }));
  expect(editor()?.value).toContain("typed-by-hand-456");
  expect(show()).toBeNull();
});

it("says a note as a remark, not as a fault", () => {
  replies.set("config_read", { ...read, text: CLEAN, holdsCredentials: false });
  replies.set("docs_inspect", { ...inspected, masked: null, problems: [{ level: "note", message: "A made-up remark." }] });
  render(DocumentEditor, { ...props, item });
  expect(screen.getByText("A made-up remark.").closest("[role]")?.getAttribute("role")).toBe("status");
  expect(screen.queryByRole("alert")).toBeNull();
});

it("shows what a document that cannot be changed says as text, and folds what it leaves empty", async () => {
  const user = userEvent.setup();
  replies.set("config_read", { ...read, text: CLEAN, holdsCredentials: false, writable: false });
  replies.set("docs_inspect", { ...inspected, masked: null });
  const fields = [
    { key: "name", label: "Name", help: "What it is called.", shape: "text", choices: [], required: false, primary: true },
    { key: "model", label: "Model", help: "What it runs on.", shape: "text", choices: [], required: false, primary: true },
  ];
  render(DocumentEditor, { ...props, item: { ...item, owner: "plugin" as const, note: "From the plugin sample" }, fields: fields as never });
  expect(screen.getByText("From the plugin sample")).not.toBeNull();
  expect(screen.queryByText("Yours")).toBeNull();
  expect(screen.getByText("deploy", { selector: "[data-field-value]" })).not.toBeNull();
  expect(screen.queryByRole("textbox", { name: "Name" })).toBeNull();
  expect(screen.queryByText("What it runs on.")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Show 1 more field" }));
  expect(screen.getByText("Not set")).not.toBeNull();
});
