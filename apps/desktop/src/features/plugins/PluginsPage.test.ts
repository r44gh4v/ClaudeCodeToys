/** The question before an uninstall says which project's copy goes. */
import { render, screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";

const copy = (folder: string, applies: boolean) => ({ scope: "project", projectPath: folder, projectRoot: folder, applies, automatic: false });
const replies: Record<string, unknown> = {
  projects_list: [{ id: "a", path: "/work/a" }],
  settings_overview: { layers: [] },
  plugins_catalog: { plugins: [], notes: [] },
  plugins_list: {
    notes: [],
    missing: [],
    marketplaces: [],
    plugins: [
      { id: "tools@m", name: "tools", marketplace: "m", present: true, elsewhere: false, enablement: [], skills: 0, agents: 0, commands: 0, installs: [copy("/work/a", true), copy("/work/b", false)] },
    ],
  },
};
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
