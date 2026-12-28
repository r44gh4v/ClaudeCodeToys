/**
 * Installing Claude Code, for someone who has not used a terminal: the steps
 * are those of the system, and the app itself runs and opens nothing.
 */
import { cleanup, render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { EnvironmentInfo } from "@/lib/ipc";
import InstallSteps from "./InstallSteps.svelte";

const call = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("@/lib/ipc", () => ({ backend: { call } }));

afterEach(() => {
  cleanup();
  call.mockClear();
});

const windows = { os: "windows", wsl: null } as unknown as EnvironmentInfo;
const macos = { os: "macos", wsl: null } as unknown as EnvironmentInfo;
const linux = { os: "linux", wsl: null } as unknown as EnvironmentInfo;
const ubuntu = { os: "linux", wsl: { name: "Ubuntu" } } as unknown as EnvironmentInfo;

const said = () => document.body.textContent!.replace(/\s+/g, " ");
const commands = () => [...document.querySelectorAll("code")].map((code) => code.textContent);

describe("the steps to install Claude Code", () => {
  it("on Windows: PowerShell, the installer, WinGet as another way, and Git for Windows", () => {
    render(InstallSteps, { env: windows, checking: false, oncheck: vi.fn() });
    expect(said()).toContain("type PowerShell and press Enter");
    expect(commands()).toEqual(["irm https://claude.ai/install.ps1 | iex", "winget install Anthropic.ClaudeCode", "claude", "claude"]);
    expect(said()).toContain("Git for Windows is recommended");
    expect(screen.getByRole("button", { name: "Copy the install command" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Copy the WinGet command" })).toBeTruthy();
  });

  it("on macOS: Terminal, the installer, and Homebrew as another way", () => {
    render(InstallSteps, { env: macos, checking: false, oncheck: vi.fn() });
    expect(said()).toContain("type Terminal");
    expect(commands()).toEqual(["curl -fsSL https://claude.ai/install.sh | bash", "brew install --cask claude-code", "claude", "claude"]);
    expect(said()).not.toContain("Git for Windows");
  });

  it("on Linux and in WSL: where the command is typed", () => {
    render(InstallSteps, { env: linux, checking: false, oncheck: vi.fn() });
    expect(commands()).toEqual(["curl -fsSL https://claude.ai/install.sh | bash", "claude", "claude"]);
    expect(said()).toContain("apt, dnf or apk");
    cleanup();
    render(InstallSteps, { env: ubuntu, checking: false, oncheck: vi.fn() });
    expect(said()).toContain("type Ubuntu and press Enter");
    expect(said()).not.toContain("Git for Windows");
    expect(said()).not.toContain("PowerShell");
  });

  it("says what to do when the terminal cannot find claude", () => {
    render(InstallSteps, { env: windows, checking: false, oncheck: vi.fn() });
    expect(said()).toContain("If the terminal says that claude is not found, the folder it was installed in is not on your PATH");
    expect(said()).toContain("Press Check again: the Diagnostics page then says where it is");
  });

  it("says what signing in needs, and opens the setup page only when asked", async () => {
    const user = userEvent.setup();
    const oncheck = vi.fn();
    render(InstallSteps, { env: linux, checking: false, oncheck });
    expect(said()).toContain("paid Claude plan or a Console account");
    expect(call).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Official setup page" }));
    expect(call).toHaveBeenCalledWith("open_external", { url: "https://code.claude.com/docs/en/setup" });
    await user.click(screen.getByRole("button", { name: "Check again" }));
    expect(oncheck).toHaveBeenCalledOnce();
  });
});
