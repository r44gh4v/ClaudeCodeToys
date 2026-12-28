/** A document holding a credential is shown only when asked for, and saving it never writes the mask. */
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";

const SECRET = "made-up-value-123";
const REAL = `---\nname: deploy\n---\ntoken=${SECRET}\n`;
const MASKED = "---\nname: deploy\n---\ntoken=********\n";

const file = { environment: "host", path: "/home/me/.claude/skills/deploy/SKILL.md" };
const applied = vi.fn(async (_request: { change: { text: string } }) => true);

const replies: Record<string, unknown> = {
  config_read: { file, exists: true, text: REAL, revision: "r1", writable: true, holdsCredentials: true, lenient: false },
  docs_inspect: { frontmatter: { name: "deploy" }, problems: [], approxTokens: 9, masked: MASKED },
};
vi.mock("@/lib/query", () => ({
  useCommand: (command: string) => ({ data: replies[command], isPending: false, error: null, refetch: vi.fn() }),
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

beforeEach(() => applied.mockClear());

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
