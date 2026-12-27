/**
 * Queries every page shares: the environments, the status of the active
 * one, and the projects in it. Call these from a component's script.
 */
import { backend } from "@/lib/ipc";
import { refresh, useCommand } from "@/lib/query";
import { session } from "./session.svelte";

export function useEnvironments() {
  return useCommand("environments_list", () => ({ refresh: false }), { staleTime: 60_000 });
}

/** Installations in the active environment. Starts a stopped WSL distribution. */
export function useEnvironmentStatus() {
  return useCommand("environment_status", () => ({ environment: session.environment, refresh: false }), { staleTime: 5 * 60_000 });
}

export function useProjects() {
  return useCommand("projects_list", () => ({ environment: session.environment }));
}

/** Makes a project the one worked on and records that it was opened, which is what orders recent projects. */
export function openProject(id: string): void {
  session.setProject(id);
  void backend
    .call("projects_update", { id, name: null, favorite: null, touch: true })
    .then(() => refresh("projects_list"))
    .catch(() => undefined);
}
