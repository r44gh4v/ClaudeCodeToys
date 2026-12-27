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
