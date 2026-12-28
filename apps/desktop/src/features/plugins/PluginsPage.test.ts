/** What the page says before a plugin is removed or a list of versions is dropped. */
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";

const copy = (folder: string, applies: boolean) => ({ scope: "project", projectPath: folder, projectRoot: folder, applies, automatic: false });
const replies: Record<string, unknown> = {
  projects_list: [{ id: "a", path: "/work/a" }],
  settings_overview: { layers: [{ scope: "user", writable: true, file: { environment: "host", path: "/settings.json" }, revision: "r", value: {} }] },
  plugins_catalog: { plugins: [], notes: [] },
  plugins_list: {
    notes: [],
    missing: [],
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
vi.mock("@/stores/changes.svelte", () => ({ changes: { apply, busy: false } }));
vi.mock("@/lib/query", () => ({ useCommand: (cmd: string) => ({ data: replies[cmd], isPending: false, error: null }), refreshAll: vi.fn() }));

const { default: PluginsPage } = await import("./PluginsPage.svelte");

it("names the folder of the copy it is about to remove", async () => {
  const user = userEvent.setup();
  render(PluginsPage);
  await user.click(screen.getByRole("button", { name: "Uninstall tools for everyone on this project in /work/b" }));
  const dialog = await screen.findByRole("dialog");
  expect(dialog.textContent).toContain("everyone on this project (/work/b)");
  expect(dialog.textContent).not.toContain("/work/a");
});

it("shows the versions a plugin is on for, and reviews the change that would drop them", async () => {
  const user = userEvent.setup();
  render(PluginsPage);
  expect(screen.getByText("On, for these versions: ^1.2.0, 2.0.0")).toBeTruthy();

  await user.click(screen.getByRole("switch", { name: "Turn pinned on or off" }));
  expect(apply).toHaveBeenLastCalledWith(expect.anything(), expect.objectContaining({ review: true }));
  await user.click(screen.getByRole("switch", { name: "Turn tools on or off" }));
  expect(apply).toHaveBeenLastCalledWith(expect.anything(), expect.objectContaining({ review: false }));
});
