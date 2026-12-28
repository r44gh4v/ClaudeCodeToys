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
  let runs: string;
  if (!typed) {
    runs = `None of them is on your PATH, so typing claude finds none of them.${used ? ` ClaudeCodeToys uses ${used.path}.` : ""}`;
  } else if (used && used !== typed) {
    runs = `Typing claude runs the one at ${typed.path}, which did not report a version. ClaudeCodeToys uses ${used.path}.`;
  } else {
    runs = `Typing claude runs the one at ${typed.path}.`;
  }
  return `${runs} The order of the folders on your PATH decides which one runs. Keeping only one avoids confusion about which version you get.`;
}
