/**
 * Native desktop affordances that only exist inside the Tauri window.
 * In a plain browser (development, UI tests) they degrade gracefully.
 */
import { backend } from "@/lib/ipc";

export function inDesktopApp(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Opens the system folder picker, in `startIn` when given. Resolves to the
 * chosen folder, or null when the user cancels or no native dialog is
 * available.
 */
export async function pickFolder(title: string, startIn?: string): Promise<string | null> {
  if (!inDesktopApp()) return null;
  const { open } = await import("@tauri-apps/plugin-dialog");
  const chosen = await open({ directory: true, multiple: false, title, ...(startIn ? { defaultPath: startIn } : {}) });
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
 * Tells the desktop window whether closing it now would lose typed text. The
 * window closes by itself when it would not.
 */
export function reportUnsaved(unsaved: boolean): void {
  if (inDesktopApp()) void backend.call("window_report", { kind: "unsaved", unsaved });
}

/**
 * Asks before the window closes while something is unsaved. The desktop host
 * sends the request here, and expects to hear at once that it arrived; a
 * plain browser can only show its own question. Returns a function that stops
 * asking.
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
  let asking = false;
  const onAsked = async () => {
    void backend.call("window_report", { kind: "closeReceived" });
    // The question is already on screen.
    if (asking) return;
    asking = true;
    try {
      if (await confirm()) await backend.call("window_report", { kind: "close" });
    } finally {
      asking = false;
    }
  };
  void import("@tauri-apps/api/event").then(async ({ listen }) => {
    stop = await listen("cct://close-asked", onAsked);
    if (stopped) stop();
  });
  return () => {
    stopped = true;
    stop?.();
  };
}
