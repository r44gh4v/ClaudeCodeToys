/**
 * Native desktop affordances that only exist inside the Tauri window.
 * In a plain browser (development, UI tests) they degrade gracefully.
 */
import { type WindowTheme, backend } from "@/lib/ipc";
import { isTypingTarget } from "@/lib/keys";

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
 * Tells the desktop window the light or dark chosen in the app, so that its
 * title bar is drawn the same way. "system" hands it back to the system.
 */
export function reportTheme(theme: WindowTheme): void {
  if (inDesktopApp()) void backend.call("window_report", { kind: "theme", theme }).catch(() => undefined);
}

/** F5 and Ctrl or Cmd with R, with or without Shift: the web view loads the page anew. */
export function isReloadKey(event: KeyboardEvent): boolean {
  if (event.key === "F5") return true;
  // A keyboard layout without Latin letters types something else on the R key.
  const r = event.key.toLowerCase() === "r" || (event.code === "KeyR" && !/^[a-z]$/i.test(event.key));
  return r && (event.ctrlKey || event.metaKey) && !event.altKey;
}

/**
 * Reloading the page throws away what was typed, and the web view asks nobody.
 * While something is unsaved, its reload keys do nothing, and its own menu,
 * which offers Reload, opens only in text fields, for copy and paste.
 */
function guardReload(blocks: () => boolean): () => void {
  const onKey = (event: KeyboardEvent) => {
    if (isReloadKey(event) && blocks()) event.preventDefault();
  };
  const onMenu = (event: MouseEvent) => {
    if (!isTypingTarget(event.target) && blocks()) event.preventDefault();
  };
  // Capture, so that nothing on the page can keep the event from here.
  window.addEventListener("keydown", onKey, true);
  window.addEventListener("contextmenu", onMenu, true);
  return () => {
    window.removeEventListener("keydown", onKey, true);
    window.removeEventListener("contextmenu", onMenu, true);
  };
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
  const stopGuardingReload = guardReload(blocks);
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
    stopGuardingReload();
  };
}
