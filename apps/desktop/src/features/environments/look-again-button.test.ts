import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

const env = { id: "host", label: "This computer", os: "linux", available: true, home: "/home/me", configDir: "/home/me/.claude" };

vi.mock("@/stores/context.svelte", () => ({
  useEnvironments: () => ({ data: [env], isPending: false, isError: false }),
  useEnvironmentStatus: () => ({ data: undefined }),
}));
vi.mock("@/stores/session.svelte", () => ({ session: { environment: "host" } }));
vi.mock("@/stores/look-again", () => ({ lookAgain: () => Promise.reject(new Error("no answer")) }));
vi.mock("@/lib/query", () => ({ refresh: () => Promise.resolve() }));
vi.mock("@/lib/ipc", async () => {
  const transport = await import("@/lib/ipc/transport");
  return { ...transport, backend: { call: () => new Promise(() => undefined) } };
});

const { default: EnvironmentsPage } = await import("./EnvironmentsPage.svelte");

describe("look again", () => {
  it("says so when the environment in use does not answer", async () => {
    render(EnvironmentsPage);
    await fireEvent.click(screen.getByRole("button", { name: /find environments/i }));
    expect(await screen.findByText(/could not reach its backend/i)).toBeTruthy();
  });
});
