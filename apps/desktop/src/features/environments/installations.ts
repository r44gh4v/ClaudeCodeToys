/**
 * Which copy of Claude Code a terminal runs and which one the app uses. They
 * differ when the first one on the PATH does not answer, or none is on it.
 */
import type { Installation } from "@/lib/ipc";

/** The copy a plain `claude` starts: the first found on the PATH, working or not. */
export function typedCopy(installations: readonly Installation[]): Installation | undefined {
  return installations.find((installation) => installation.onPath);
}

/** What to say when there is more than one copy, or null for one or none. */
export function severalNote(installations: readonly Installation[]): string | null {
  if (installations.length < 2) return null;
  const typed = typedCopy(installations);
  const used = installations.find((installation) => installation.active);
  if (!typed) return `None is on your PATH, so typing claude finds none.${used ? ` This app uses ${used.path}.` : ""}`;
  const runs = `Your terminal runs ${typed.path}`;
  if (used && used !== typed) return `${runs}, which did not report a version. This app uses ${used.path}.`;
  return `${runs}. Keeping only one avoids mix-ups.`;
}
