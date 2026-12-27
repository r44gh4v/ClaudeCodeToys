/**
 * Queries every page shares: the environments, the status of the active
 * one, and the projects in it. Call these from a component's script.
 */
import { useCommand } from "@/lib/query";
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
