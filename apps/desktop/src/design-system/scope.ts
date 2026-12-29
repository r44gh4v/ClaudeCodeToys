import type { ConfigScope } from "@/lib/ipc";

export interface ScopeMeta {
  label: string;
  /** Who the scope affects, in plain language. */
  affects: string;
  /** Tailwind classes that colour an element with the scope's colour. */
  dot: string;
  text: string;
}

/** Display facts for each configuration scope, lowest precedence first. */
export const scopeMeta: Record<ConfigScope, ScopeMeta> = {
  user: { label: "User", affects: "You, in every project", dot: "bg-scope-user", text: "text-scope-user" },
  project: { label: "Project", affects: "Everyone on this project", dot: "bg-scope-project", text: "text-scope-project" },
  local: { label: "Local", affects: "You, in this project only", dot: "bg-scope-local", text: "text-scope-local" },
  managed: { label: "Managed", affects: "Set by your organisation", dot: "bg-scope-managed", text: "text-scope-managed" },
};

export const scopeOrder: readonly ConfigScope[] = ["user", "project", "local", "managed"];

/** What a page can show: one level's file, or the combined result of all of them. */
export type ScopeChoice = ConfigScope | "effective";

/**
 * A level in the words of the level sentence ("Applying settings for ...").
 * The short names in `scopeMeta` stay for chips, messages and narrow choices.
 */
export function scopeSentence(choice: ScopeChoice, project: string | null = null): string {
  const name = project ?? "a project";
  switch (choice) {
    case "user":
      return "you, in every project";
    case "project":
      return `everyone on ${name}`;
    case "local":
      return `you, in ${name} only`;
    case "managed":
      return "your organisation";
    case "effective":
      return "what applies now";
  }
}
