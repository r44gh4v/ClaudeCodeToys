/**
 * Which operating system the app runs on, for keyboard shortcuts: Cmd and
 * the macOS key symbols on macOS, Ctrl on Windows and Linux.
 *
 * The backend says which (`app_info.os`). Until it has answered, the
 * browser's own report is used, so the first frame already shows the right
 * keys on almost every machine.
 */
import { backend } from "@/lib/ipc";
import type { Os } from "@/lib/keys";

function guess(): Os {
  if (typeof navigator === "undefined") return "windows";
  const described = `${navigator.platform} ${navigator.userAgent}`;
  if (/Mac|iPhone|iPad/i.test(described)) return "macos";
  return /Linux|X11|CrOS/i.test(described) && !/Android/i.test(described) ? "linux" : "windows";
}

class Platform {
  os = $state<Os>(guess());

  async restore(): Promise<void> {
    try {
      this.os = (await backend.call("app_info")).os;
    } catch {
      // Keep the guess.
    }
  }
}

export const platform = new Platform();
