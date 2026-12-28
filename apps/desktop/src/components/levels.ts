/**
 * The levels in the words of the level sentence, for text that stands beside
 * or inside something else, so that one level has one name everywhere.
 */
import { type ScopeChoice, scopeSentence } from "@/design-system";

/** "You, in every project", at the start of a line or as a choice. */
export function levelName(scope: ScopeChoice, project: string | null = null): string {
  const words = scopeSentence(scope, project ?? "this project");
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** The quiet word beside a title, where several levels are shown together. */
export function levelMark(scope: ScopeChoice, project: string | null = null): string {
  return scope === "user" ? "yours" : scopeSentence(scope, project ?? "this project");
}

/** A project's name in a narrow choice; a very long one is left as "this project". */
export const shortProject = (name: string | null | undefined): string | null => (name && name.length <= 24 ? name : null);
