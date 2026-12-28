/**
 * Whether the first-run welcome is showing.
 *
 * It opens once, the first time the app runs, and is remembered in the
 * app's own preferences. It never opens on a guess: if the preferences
 * cannot be read, it stays closed, so a returning user is not greeted as
 * a newcomer because of a passing error. The same holds when the database
 * could not be opened: the empty one standing in for it remembers nothing.
 */
import { backend } from "@/lib/ipc";

const PREF_KEY = "welcome";

class Welcome {
  open = $state(false);

  /** Opens the welcome if this is the first run. */
  async restore(): Promise<void> {
    try {
      const prefs = await backend.call("prefs_all");
      this.open = !prefs.some((pref) => pref.key === PREF_KEY) && !(await backend.call("database_status")).problem;
    } catch {
      this.open = false;
    }
  }

  /** Closes it and remembers that it has been seen. */
  dismiss(): void {
    this.open = false;
    void backend.call("prefs_set", { key: PREF_KEY, value: { seen: true } }).catch(() => undefined);
  }

  /** Shows it again, from the Settings page. */
  show(): void {
    this.open = true;
  }
}

export const welcome = new Welcome();
