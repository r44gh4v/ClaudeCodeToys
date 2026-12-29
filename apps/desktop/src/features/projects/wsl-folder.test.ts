/**
 * Projects inside WSL: the system's folder dialog opens in the distribution's
 * files, and a folder of a distribution typed while this computer is in use is
 * offered to that distribution instead.
 */
import { cleanup, render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

const windows = { id: "host", kind: "host", label: "Windows", pathStyle: "windows", wsl: null, home: "D:\\people\\me" };
const ubuntu = { id: "wsl:Ubuntu", kind: "wsl", label: "Ubuntu (WSL)", pathStyle: "posix", wsl: { name: "Ubuntu" }, home: "/home/dev" };

const call = vi.hoisted(() => vi.fn((command: string, args: { path: string }) => Promise.resolve(command === "projects_add" ? { id: "p", name: "app", path: args.path } : null)));
const pickFolder = vi.hoisted(() => vi.fn(async (_title: string, _startIn?: string) => "\\\\wsl.localhost\\Ubuntu\\home\\dev\\app"));
const session = vi.hoisted(() => ({
  environment: "host",
  projectId: null,
  setEnvironment(id: string) {
    this.environment = id;
  },
}));
const open = vi.hoisted(() => vi.fn());
const listed = vi.hoisted(() => ({ home: "/home/dev" }));
const registered = vi.hoisted(() => ({ projects: [] as { id: string; environment: string; name: string; path: string; exists: boolean; favorite: boolean }[] }));
const probe = vi.hoisted(() => vi.fn(async () => ({ data: { environment: { home: "/home/probed" } } })));

vi.mock("@/lib/ipc", async () => ({ ...(await import("@/lib/ipc/transport")), backend: { call } }));
vi.mock("@/lib/native", () => ({ inDesktopApp: () => true, pickFolder, reportTheme: () => {} }));
vi.mock("@/lib/query", () => ({ refresh: () => Promise.resolve(), useCommand: () => ({ data: [], isPending: false, error: null }) }));
vi.mock("@/stores/session.svelte", () => ({ session }));
vi.mock("@/stores/context.svelte", () => ({
  useProjects: () => ({ data: registered.projects, isPending: false, error: null }),
  useEnvironments: () => ({ data: [windows, { ...ubuntu, home: listed.home }] }),
  useEnvironmentStatus: () => ({ data: undefined, refetch: probe }),
  openProject: open,
}));
vi.mock("@/stores/preferences.svelte", () => ({ preferences: { projectOrder: {}, setProjectOrder: vi.fn() } }));
vi.mock("@/stores/drafts.svelte", () => ({ drafts: { confirmLeave: () => Promise.resolve(true) } }));

const { default: ProjectsPage } = await import("./ProjectsPage.svelte");

afterEach(() => {
  cleanup();
  session.environment = "host";
  listed.home = "/home/dev";
  registered.projects = [];
  probe.mockClear();
  call.mockClear();
  pickFolder.mockClear();
});

const added = () => call.mock.calls.filter(([command]) => command === "projects_add").map(([, args]) => args);

describe("a project inside WSL", () => {
  it("is browsed for in the distribution's own files", async () => {
    session.environment = "wsl:Ubuntu";
    const user = userEvent.setup();
    render(ProjectsPage);
    await user.click(screen.getByRole("button", { name: /Browse/ }));
    expect(pickFolder).toHaveBeenCalledWith("Choose a project folder", "\\\\wsl.localhost\\Ubuntu\\home\\dev");
    await waitFor(() => expect(added()).toEqual([{ environment: "wsl:Ubuntu", path: "\\\\wsl.localhost\\Ubuntu\\home\\dev\\app", name: null }]));
  });

  it("is browsed for from the home folder even before the distribution has been looked at", async () => {
    session.environment = "wsl:Ubuntu";
    listed.home = "";
    const user = userEvent.setup();
    render(ProjectsPage);
    await user.click(screen.getByRole("button", { name: /Browse/ }));
    expect(probe).toHaveBeenCalledOnce();
    await waitFor(() => expect(pickFolder).toHaveBeenCalledWith("Choose a project folder", "\\\\wsl.localhost\\Ubuntu\\home\\probed"));
  });

  it("is offered to its distribution when typed for this computer", async () => {
    const user = userEvent.setup();
    render(ProjectsPage);
    await user.type(screen.getByRole("textbox", { name: "Project folder path" }), "//WSL$/ubuntu/home/dev/app");
    await user.click(screen.getByRole("button", { name: "Add" }));
    expect(document.body.textContent).toContain("That folder is inside Ubuntu (WSL)");
    expect(added()).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Add it in Ubuntu (WSL)" }));
    await waitFor(() => expect(added()).toEqual([{ environment: "wsl:Ubuntu", path: "//WSL$/ubuntu/home/dev/app", name: null }]));
    expect(session.environment).toBe("wsl:Ubuntu");
    expect(open).toHaveBeenCalledWith("p");
  });
});

describe("a project on a network share", () => {
  const project = (name: string, path: string) => ({ id: name, environment: "host", name, path, exists: true, favorite: false });

  it("says that commands of an npm install cannot run there", () => {
    registered.projects = [project("shared", "\\\\server\\share\\app"), project("here", "D:\\work\\app")];
    render(ProjectsPage);
    expect(screen.getAllByText(/On a network share/)).toHaveLength(1);
  });
});
