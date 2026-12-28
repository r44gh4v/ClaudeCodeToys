/**
 * What the Environments page says about an installation: where it really is,
 * that the way it was installed is a guess, which copy a terminal runs and
 * when this was last looked at.
 */
import { cleanup, fireEvent, render, screen, within } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { EnvironmentStatus, Installation } from "@/lib/ipc";

const env = { id: "host", label: "This computer", os: "linux", wsl: null, available: true, home: "/home/me", configDir: "/home/me/.claude" };
const shown = vi.hoisted(() => ({ status: undefined as unknown }));

vi.mock("@/stores/context.svelte", () => ({
  useEnvironments: () => ({ data: [env], isPending: false, isError: false }),
  useEnvironmentStatus: () => ({ data: shown.status }),
}));
vi.mock("@/stores/session.svelte", () => ({ session: { environment: "host" } }));
vi.mock("@/lib/query", () => ({ refresh: () => Promise.resolve(), useCommand: () => ({ data: undefined }) }));
vi.mock("./AccountAndUpdates.svelte", () => ({ default: () => {} }));
vi.mock("@/lib/ipc", async () => {
  const transport = await import("@/lib/ipc/transport");
  return { ...transport, backend: { call: () => new Promise(() => undefined) } };
});

const { default: EnvironmentsPage } = await import("./EnvironmentsPage.svelte");

afterEach(cleanup);

const copy = (path: string, over: Partial<Installation> = {}): Installation => ({ path, resolvedPath: null, version: "2.1.0", method: "unknown", onPath: true, active: false, problem: null, ...over });

const words = () => document.body.textContent!.replace(/\s+/g, " ");

function page(installations: Installation[], over: Partial<EnvironmentStatus> = {}) {
  shown.status = { environment: env, installations, activeVersion: null, recordedInstallMethod: null, searched: [], checkedAt: new Date().toISOString(), ...over };
  render(EnvironmentsPage);
  return words();
}

/** Opens the details of the first installation. */
async function details() {
  await fireEvent.click(screen.getByRole("button", { name: /^Claude Code / }));
  return words();
}

/** The words on the row that shows this path. */
const row = (path: string) => screen.getByText(path, { selector: "code" }).closest("div")!.parentElement!.textContent!.replace(/\s+/g, " ");

describe("an installation", () => {
  it("shows where a link leads, that the install method is a guess, and when it was looked at", async () => {
    const closed = page([copy("/home/me/.local/bin/claude", { resolvedPath: "/home/me/.local/share/claude/2.1.0", method: "native", active: true })], { recordedInstallMethod: "native" });
    expect(closed).toContain("checked just now");
    expect(closed).not.toContain("Native installer");
    const said = await details();
    expect(said).toMatch(/Points to ?\/home\/me\/\.local\/share\/claude\/2\.1\.0/);
    expect(said).toContain("Native installer (guess)");
    expect(said).toContain('Claude Code records its install method as "native".');
    expect(said).not.toContain("More than one installation");
  });

  it("does not repeat a path or call an unknown source a guess", async () => {
    page([copy("/opt/claude", { resolvedPath: "/opt/claude", active: true })]);
    const said = await details();
    expect(said).not.toContain("Points to");
    expect(said).toContain("Unknown source");
    expect(said).not.toContain("(guess)");
    expect(said).not.toContain("records its install method");
  });

  it("is not said to run from a terminal when it is not on the PATH", () => {
    const said = page([copy("/home/me/.claude/local/claude", { onPath: false, active: true })]);
    expect(said).not.toContain("Runs when you type claude");
    expect(said).toContain("Used by this app");
  });
});

describe("several installations", () => {
  it("says which one runs and that the order of PATH decides, without offering a choice", () => {
    const said = page([copy("/usr/bin/claude", { active: true }), copy("/home/me/.local/bin/claude")]);
    expect(said).toContain("Typing claude runs the one at /usr/bin/claude.");
    expect(said).toContain("The order of the folders on your PATH decides");
    expect(screen.queryByRole("button", { name: /use this|choose|make default/i })).toBeNull();
  });

  it("tells a broken first copy, which a terminal runs, from the one the app uses", () => {
    const said = page([copy("/usr/bin/claude", { version: null, problem: "It did not answer." }), copy("/home/me/.local/bin/claude", { active: true })]);
    expect(row("/usr/bin/claude")).toContain("Runs when you type claude");
    expect(row("/home/me/.local/bin/claude")).toContain("Used by this app");
    expect(said).toContain("Typing claude runs the one at /usr/bin/claude, which did not report a version. ClaudeCodeToys uses /home/me/.local/bin/claude.");
  });

  it("says that none runs from a terminal when none is on the PATH", () => {
    const said = page([copy("/a/claude", { onPath: false, active: true }), copy("/b/claude", { onPath: false })]);
    expect(said).toContain("None of them is on your PATH");
  });
});

describe("no installation", () => {
  it("lists where Claude Code was looked for, with the steps to install it", async () => {
    const closed = page([], { searched: ["/home/me/.local/bin", "/usr/local/bin"] });
    expect(closed).not.toContain("Looked for in the folders");
    await fireEvent.click(screen.getByRole("button", { name: "How to install" }));
    expect(words()).toContain("Looked for in the folders on your PATH, and in:");
    const list = screen.getByRole("list", { name: "Other folders searched" });
    expect(within(list).getAllByRole("listitem").map((item) => item.textContent)).toEqual(["/home/me/.local/bin", "/usr/local/bin"]);
  });
});
