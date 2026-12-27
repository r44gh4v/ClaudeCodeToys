/**
 * Looks again at what can change outside the app: which environments exist,
 * whether a distribution is running, and what is installed in the one in use.
 */
import { backend } from "@/lib/ipc";
import { refresh } from "@/lib/query";
import { session } from "./session.svelte";

/** Coming back to the window more often than this looks only once. */
const QUIET_MS = 15_000;

export async function lookAgain(): Promise<void> {
  const environments = await backend.call("environments_list", { refresh: true });
  const current = environments.find((item) => item.id === session.environment);
  // Checking a stopped distribution would start it, so only a running one is checked.
  try {
    if (current?.available && (!current.wsl || current.wsl.state === "running")) {
      await backend.call("environment_status", { environment: current.id, refresh: true });
    }
  } finally {
    // The list above may have changed even when the check did not answer.
    await refresh("environments_list", "environment_status", "registry_get", "registry_changes", "diagnostics_run");
  }
}

/** Looks again each time the window comes back to the front. Returns the way to stop. */
export function lookAgainOnFocus(target: Window = window, now: () => number = Date.now): () => void {
  let last = now();
  const onFocus = () => {
    if (now() - last < QUIET_MS) return;
    last = now();
    // A failure here leaves what was shown; the pages report their own errors.
    void lookAgain().catch(() => undefined);
  };
  target.addEventListener("focus", onFocus);
  return () => target.removeEventListener("focus", onFocus);
}
