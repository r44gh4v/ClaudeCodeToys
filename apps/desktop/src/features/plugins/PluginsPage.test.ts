/** What the page asks before a plugin is installed or removed, and says about a list of versions. */
import { render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";

const copy = (folder: string, applies: boolean) => ({ scope: "project", projectPath: folder, projectRoot: folder, applies, automatic: false });
const replies: Record<string, unknown> = {
  projects_list: [{ id: "a", path: "/work/a" }],
  settings_overview: { layers: [{ scope: "user", writable: true, file: { environment: "host", path: "/settings.json" }, revision: "r", value: {} }] },
  plugins_catalog: {
    plugins: [
      { id: "lint@m", name: "lint", marketplace: "m", downloaded: true, skills: ["fix"], agents: [], commands: [], hasHooks: true, hasMcpServers: true, dependencies: ["base"] },
      { id: "far@m", name: "far", marketplace: "m", downloaded: false, skills: [], agents: [], commands: [], hasHooks: false, hasMcpServers: false, dependencies: [] },
    ],
    notes: [],
  },
  plugins_list: {
    notes: [],
    missing: [{ id: "gone@m", scope: "user" }],
    marketplaces: [],
    plugins: [
      { id: "tools@m", name: "tools", marketplace: "m", present: true, elsewhere: false, enablement: [], skills: 0, agents: 0, commands: 0, installs: [copy("/work/a", true), copy("/work/b", false)] },
      {
        id: "pinned@m",
        name: "pinned",
        marketplace: "m",
        present: true,
        elsewhere: false,
        enabled: true,
        versions: ["^1.2.0", "2.0.0"],
        enablement: [{ scope: "user", enabled: true, versions: ["^1.2.0", "2.0.0"] }],
        skills: 0,
        agents: 0,
        commands: 0,
        installs: [copy("/work/a", true)],
      },
    ],
  },
};
const apply = vi.fn(async () => true);
const run = vi.fn(async () => true);
vi.mock("@/stores/runner.svelte", () => ({ runner: { busy: false, run } }));
vi.mock("@/stores/changes.svelte", () => ({ changes: { apply, busy: false } }));
vi.mock("@/lib/query", () => ({ useCommand: (cmd: string) => ({ data: replies[cmd], isPending: false, error: null }), refreshAll: vi.fn() }));

const { default: PluginsPage } = await import("./PluginsPage.svelte");

beforeEach(() => void run.mockClear());

it("names the folder of the copy it is about to remove", async () => {
  const user = userEvent.setup();
  render(PluginsPage);
  await user.click(screen.getByRole("button", { name: "tools" }));
  screen.getByRole("button", { name: "More for tools for everyone on this project in /work/b" }).focus();
  await user.keyboard("{Enter}");
  // Nothing has a size here, so the menu counts as not placed yet and its entries have no name: find one by its words.
  const menu = await screen.findByRole("menu", { hidden: true });
  within(menu).getByText("Uninstall").closest<HTMLElement>('[role="menuitem"]')!.focus();
  await user.keyboard("{Enter}");
  const dialog = await screen.findByRole("dialog");
  expect(dialog.textContent).toContain("everyone on this project (/work/b)");
  expect(dialog.textContent).not.toContain("/work/a");
});

it("shows the versions a plugin is on for", async () => {
  const user = userEvent.setup();
  render(PluginsPage);
  await user.click(screen.getByRole("button", { name: "pinned" }));
  expect(screen.getByText("On, for these versions: ^1.2.0, 2.0.0")).toBeTruthy();
});

it("asks before installing, says what it can do, and gives the focus back on Cancel", async () => {
  const user = userEvent.setup();
  render(PluginsPage);
  const button = screen.getByRole("button", { name: "Install lint" });
  await user.click(button);

  const question = await screen.findByRole("alertdialog");
  const text = question.textContent ?? "";
  expect(text).toContain('Install "lint"?');
  expect(text).toContain('the marketplace "m"');
  expect(text).toContain("can run code on this computer");
  for (const part of ["Skills: fix", "Hooks", "MCP servers", "It also needs: base"]) expect(text).toContain(part);
  expect(run).not.toHaveBeenCalled();

  await user.click(within(question).getByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  expect(run).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(button);
});

it("installs once agreed, with the agreement in the request", async () => {
  const user = userEvent.setup();
  render(PluginsPage);
  await user.click(screen.getByRole("button", { name: "Install far" }));
  const question = await screen.findByRole("alertdialog");
  expect(question.textContent).toContain("not known until it is downloaded");
  await user.click(within(question).getByRole("button", { name: "Install" }));
  await waitFor(() => expect(run).toHaveBeenCalledWith("Installing far@m", ["plugin", "install", "far@m", "-s", "user"], { cwd: null, confirmed: true }));
});

it("asks for a typed name and for a plugin the settings turn on", async () => {
  const user = userEvent.setup();
  render(PluginsPage);
  await user.click(screen.getByRole("button", { name: "Install by name" }));
  const box = screen.getByRole("textbox", { name: "Plugin to install" });

  for (const [open, shown] of [
    [() => user.type(box, "typed@elsewhere{Enter}"), 'the marketplace "elsewhere"'],
    [() => user.click(screen.getByRole("button", { name: "Install it" })), 'the marketplace "m"'],
  ] as const) {
    await open();
    const question = await screen.findByRole("alertdialog");
    expect(question.textContent).toContain(shown);
    expect(question.textContent).toContain("can run code on this computer");
    await user.click(within(question).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  }
  // A name without a marketplace is asked about too.
  await user.clear(box);
  await user.type(box, "typed{Enter}");
  expect((await screen.findByRole("alertdialog")).textContent).toContain("No marketplace is named");
  expect(run).not.toHaveBeenCalled();
});

it("says what a marketplace is trusted with beside the box that adds one", () => {
  render(PluginsPage);
  expect(screen.getByText(/decides what its plugins contain/)).toBeTruthy();
});
