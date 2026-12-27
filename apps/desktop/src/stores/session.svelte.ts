/**
 * What the user is working on: which environment and which project.
 * Every page reads these, so switching either one re-targets the whole app.
 */
import { backend } from "@/lib/ipc";

const PREF_KEY = "session";
const STORAGE_KEY = "cct.session";

interface Saved {
  environment: string;
  /** Selected project per environment. */
  projects: Record<string, string>;
  advanced: boolean;
}

function readLocal(): Saved {
  try {
    const parsed = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") as Partial<Saved>;
    return {
      environment: typeof parsed.environment === "string" ? parsed.environment : "host",
      projects: typeof parsed.projects === "object" && parsed.projects !== null ? parsed.projects : {},
      advanced: parsed.advanced === true,
    };
  } catch {
    return { environment: "host", projects: {}, advanced: false };
  }
}

class Session {
  private saved = $state<Saved>(readLocal());

  /** Environment id: `host` or `wsl:<distro>`. */
  get environment(): string {
    return this.saved.environment;
  }

  /** Id of the selected project in the current environment, if any. */
  get projectId(): string | null {
    return this.saved.projects[this.saved.environment] ?? null;
  }

  /** Whether advanced settings and details are shown. */
  get advanced(): boolean {
    return this.saved.advanced;
  }

  setEnvironment(id: string): void {
    this.saved = { ...this.saved, environment: id };
    this.persist();
  }

  setProject(id: string | null): void {
    const projects = { ...this.saved.projects };
    if (id) projects[this.saved.environment] = id;
    else delete projects[this.saved.environment];
    this.saved = { ...this.saved, projects };
    this.persist();
  }

  setAdvanced(advanced: boolean): void {
    this.saved = { ...this.saved, advanced };
    this.persist();
  }

  private persist(): void {
    const snapshot = $state.snapshot(this.saved);
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(snapshot));
    } catch {
      // Ignore: the backend copy persists.
    }
    void backend.call("prefs_set", { key: PREF_KEY, value: snapshot }).catch(() => undefined);
  }

  async restore(): Promise<void> {
    try {
      const prefs = await backend.call("prefs_all");
      const value = prefs.find((pref) => pref.key === PREF_KEY)?.value as Partial<Saved> | undefined;
      if (value && typeof value.environment === "string") {
        this.saved = {
          environment: value.environment,
          projects: typeof value.projects === "object" && value.projects !== null ? value.projects : {},
          advanced: value.advanced === true,
        };
      }
    } catch {
      // Keep the local copy.
    }
  }
}

export const session = new Session();
