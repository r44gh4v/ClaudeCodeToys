/**
 * Signing in is a command the user runs, shown ready to copy. Signing out is
 * run for them, after saying what is lost.
 */
import { cleanup, render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ComposeArgs, EnvironmentInfo, McpServer } from "@/lib/ipc";
import { canSignOut, signInFolder } from "./health";
import SignIn from "./SignIn.svelte";
import SignOut from "./SignOut.svelte";

const asked = vi.hoisted(() => [] as unknown[]);
const run = vi.hoisted(() => vi.fn());
vi.mock("@/lib/query", () => ({
  useCommand: (_: string, args: () => ComposeArgs) => {
    asked.push(args());
    return { data: { commandLine: `claude mcp login ${args().positionals[0]}` }, isPending: false, error: null };
  },
}));
vi.mock("@/stores/runner.svelte", () => ({ runner: { busy: false, run } }));

afterEach(() => {
  cleanup();
  asked.length = 0;
  run.mockReset();
});

function server(over: Partial<McpServer> = {}): McpServer {
  return { name: "notion", scope: "user", owner: "user", transport: "http", url: "https://mcp.example.com", args: [], envKeys: [], headerKeys: [], config: {}, source: "", approval: "not-needed", rejectedIn: [], problems: [], ...over };
}

const windows = { id: "host", os: "windows", wsl: null } as unknown as EnvironmentInfo;
const ubuntu = { id: "wsl:Ubuntu", os: "linux", wsl: { name: "Ubuntu" } } as unknown as EnvironmentInfo;

const said = () => document.body.textContent!.replace(/\s+/g, " ");

describe("the command that signs in", () => {
  it("is quoted for the shell of the environment, with the folder it has to be run in", () => {
    render(SignIn, { name: "notion", folder: "C:\\work\\my app", environment: windows });
    expect(asked[0]).toEqual({ environment: "host", commandPath: ["mcp", "login"], selections: [], positionals: ["notion"], shell: "powershell" });
    expect(screen.getByText("claude mcp login notion")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Copy the sign-in command for notion" })).toBeTruthy();
    expect(said()).toContain("Run this in a terminal, in this folder. Your browser opens to finish.");
    expect(screen.getByText("C:\\work\\my app")).toBeTruthy();
  });

  it("writes a character of the name that cannot be seen as an escape", () => {
    render(SignIn, { name: "no\u202Etion", folder: null, environment: windows });
    expect(screen.getByText("claude mcp login no\\u{202E}tion")).toBeTruthy();
  });

  it("says that it is typed inside the distribution", () => {
    render(SignIn, { name: "notion", folder: null, environment: ubuntu });
    expect(asked[0]).toMatchObject({ environment: "wsl:Ubuntu", shell: "posix" });
    expect(said()).toContain("Run this in a terminal inside Ubuntu");
    expect(said()).not.toContain("folder");
  });

  it("needs the project's folder only for a server of that project", () => {
    expect(signInFolder(server({ scope: "project" }), "/work/app")).toBe("/work/app");
    expect(signInFolder(server({ scope: "local" }), "/work/app")).toBe("/work/app");
    expect(signInFolder(server({ scope: "user" }), "/work/app")).toBeNull();
    expect(signInFolder(undefined, "/work/app")).toBeNull();
  });
});

describe("signing out", () => {
  it("is offered for a server reached over the web that Claude Code signs in to", () => {
    expect(canSignOut(server())).toBe(true);
    expect(canSignOut(server({ transport: "sse" }))).toBe(true);
    expect(canSignOut(server({ transport: "streamable-http" }))).toBe(true);
    expect(canSignOut(server({ transport: "stdio" }))).toBe(false);
    expect(canSignOut(server({ transport: "ws" }))).toBe(false);
    // With a header of its own there is no stored sign-in to clear.
    expect(canSignOut(server({ headerKeys: ["authorization"] }))).toBe(false);
    expect(canSignOut(server({ shadowedBy: "local" }))).toBe(false);
    expect(canSignOut(server({ name: "-s" }))).toBe(false);
  });

  it("says what is lost and runs only after that is accepted", async () => {
    const user = userEvent.setup();
    render(SignOut, { server: server(), cwd: "/work/app" });
    await user.click(screen.getByRole("button", { name: "Sign out of notion" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain("deletes the sign-in it has stored");
    await user.click(screen.getByRole("button", { name: "Stay signed in" }));
    expect(run).not.toHaveBeenCalled();
    // The closed dialog lets go of the page a moment later.
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(document.body.style.pointerEvents).not.toBe("none");
    });

    await user.click(screen.getByRole("button", { name: "Sign out of notion" }));
    await user.click(await screen.findByRole("button", { name: "Sign out" }));
    expect(run).toHaveBeenCalledWith("Signing out of notion", ["mcp", "logout", "notion"], { cwd: "/work/app" });
  });
});
