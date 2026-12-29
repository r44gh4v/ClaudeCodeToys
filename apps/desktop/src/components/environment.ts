/**
 * Switching the computer or WSL distribution that every page works on. The
 * title bar and the level sentence both do it, through this.
 */
import { drafts } from "@/stores/drafts.svelte";
import { session } from "@/stores/session.svelte";

/** Switching re-targets every page, so unsaved text is asked about first. */
export async function switchTo(current: string | null, next: string | null, change: () => void): Promise<void> {
  if (current !== next && (await drafts.confirmLeave())) change();
}

export function switchEnvironment(id: string): Promise<void> {
  return switchTo(session.environment, id, () => session.setEnvironment(id));
}
