/**
 * Native desktop affordances that only exist inside the Tauri window.
 * In a plain browser (development, UI tests) they degrade gracefully.
 */
import { backend } from "@/lib/ipc";

export function inDesktopApp(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Opens the system folder picker. Resolves to the chosen folder, or null
 * when the user cancels or no native dialog is available.
 */
export async function pickFolder(title: string): Promise<string | null> {
  if (!inDesktopApp()) return null;
  const { open } = await import("@tauri-apps/plugin-dialog");
  const chosen = await open({ directory: true, multiple: false, title });
  return typeof chosen === "string" ? chosen : null;
}

/** What became of a file the user asked to keep. */
export type SaveOutcome = { kind: "saved"; path: string } | { kind: "downloaded" } | { kind: "cancelled" };

/**
 * Hands a text file to the user. In the desktop app the system's "Save as"
 * dialog opens and the backend writes where the user points. In a plain
 * browser the browser's own download takes over.
 */
export async function saveTextFile(name: string, text: string): Promise<SaveOutcome> {
  if (inDesktopApp()) {
    const saved = await backend.call("export_save", { name, text });
    return saved.path ? { kind: "saved", path: saved.path } : { kind: "cancelled" };
  }
  const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
  return { kind: "downloaded" };
}

/**
 * Asks before the window closes while something is unsaved. In the desktop
 * app the question is the app's own; a plain browser can only show its own.
 * Returns a function that stops asking.
 */
export function guardWindowClose(blocks: () => boolean, confirm: () => Promise<boolean>): () => void {
  if (!inDesktopApp()) {
    const ask = (event: BeforeUnloadEvent) => {
      if (blocks()) event.preventDefault();
    };
    window.addEventListener("beforeunload", ask);
    return () => window.removeEventListener("beforeunload", ask);
  }
  let stopped = false;
  let stop: (() => void) | undefined;
  void import("@tauri-apps/api/window").then(async ({ getCurrentWindow }) => {
    stop = await getCurrentWindow().onCloseRequested(async (event) => {
      if (blocks() && !(await confirm())) event.preventDefault();
    });
    if (stopped) stop();
  });
  return () => {
    stopped = true;
    stop?.();
  };
}
