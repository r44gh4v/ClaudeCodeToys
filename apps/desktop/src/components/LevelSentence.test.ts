/** The level sentence: what it says, what it offers and what it writes into the address. */
import { cleanup, render, screen, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import LevelSentence from "./LevelSentence.svelte";

const context = vi.hoisted(() => ({
  projects: [] as { id: string; name: string; path: string }[],
  projectId: null as string | null,
}));
vi.mock("@/lib/query", () => ({ useCommand: () => ({ data: { layers: [{ scope: "user", exists: true, file: { path: "/home/me/.claude/settings.json" } }] } }) }));
vi.mock("@/stores/context.svelte", () => ({
  useEnvironments: () => ({ data: [{ id: "host", label: "This computer", available: true, wsl: null }] }),
  useEnvironmentStatus: () => ({ data: undefined }),
  useProjects: () => ({ data: context.projects, isPending: false }),
}));
vi.mock("@/stores/session.svelte", () => ({
  session: {
    environment: "host",
    get projectId() {
      return context.projectId;
    },
  },
}));

afterEach(() => {
  cleanup();
  context.projects = [];
  context.projectId = null;
});

describe("LevelSentence", () => {
  it("says the whole sentence, and explains the project choices while there is no project", async () => {
    const user = userEvent.setup();
    const onchange = vi.fn();
    render(LevelSentence, { value: "user", onchange });
    expect(screen.getByRole("group", { name: "Applying settings for you, in every project, on This computer" })).toBeTruthy();
    expect(screen.getByRole("status").textContent).toBe("");

    screen.getByRole("button", { name: /^Settings for:/ }).focus();
    await user.keyboard("{Enter}");
    // Nothing has a size here, so the menu counts as not placed yet and therefore as hidden.
    const menu = await screen.findByRole("menu", { hidden: true });
    const choices = within(menu).getAllByRole("menuitemradio", { hidden: true });
    expect(choices).toHaveLength(5);
    expect(choices[0]).toHaveTextContent("/home/me/.claude/settings.json");
    expect(choices[0]).toHaveAttribute("aria-checked", "true");
    // Still reached with the keyboard, so that the explanation is read.
    expect(choices[1]).toHaveAttribute("aria-disabled", "true");
    expect(choices[1]).toHaveTextContent("Choose a project first");
    choices[1]!.focus();
    await user.keyboard("{Enter}");
    expect(onchange).not.toHaveBeenCalled();
    choices[4]!.focus();
    await user.keyboard("{Enter}");
    expect(onchange).toHaveBeenCalledExactlyOnceWith("effective");
  });

  it("names the project, and does not say it applies what cannot be changed", () => {
    context.projects = [{ id: "p", name: "app", path: "/work/app" }];
    context.projectId = "p";
    render(LevelSentence, { value: "local" });
    expect(screen.getByRole("group", { name: "Applying settings for you, in app only, on This computer" })).toBeTruthy();
    cleanup();
    render(LevelSentence, { value: "effective" });
    expect(screen.getByRole("group", { name: "Showing what applies now, on This computer" })).toBeTruthy();
    expect(screen.getByRole("status")).toHaveTextContent("All your files together.");
    cleanup();
    render(LevelSentence, { value: "managed", note: false });
    expect(screen.getByRole("group", { name: "Showing settings from your organisation, on This computer" })).toBeTruthy();
    expect(screen.getByRole("status").textContent).toBe("");
  });
});
