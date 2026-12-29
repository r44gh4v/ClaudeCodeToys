/**
 * The levels in the words of the level sentence, for the lines, buttons and
 * headings of Claude settings and Status line. File names such as "user" and
 * "local" are not words a person chose.
 */
import { valueWords } from "@/components/value/describe";
import { scopeSentence } from "@/design-system";
import type { ConfigScope } from "@/lib/ipc";

const named = (project: string | null) => project ?? "this project";

/** Where a value comes from, when it is not this level's own. */
export function fromWords(scope: ConfigScope, project: string | null): string {
  switch (scope) {
    case "user":
      return "From your settings";
    case "project":
      return `From ${named(project)}`;
    case "local":
      return `From your settings for ${named(project)}`;
    case "managed":
      return "From your organisation";
  }
}

/** That another level's value is used in place of the one here. */
export function winsWords(scope: ConfigScope, project: string | null): string {
  switch (scope) {
    case "user":
      return "Your own value is used instead";
    case "project":
      return `${project ?? "This project"}'s own value is used instead`;
    case "local":
      return `Your value for ${named(project)} is used instead`;
    case "managed":
      return "Your organisation's value is used instead";
  }
}

/** Why a value is not used, with the choice it quotes in the words that the lists show. */
export function reasonWords(reason: string): string {
  return reason.replace(/^"([^"]+)"/, (_, value: string) => `"${valueWords(value)}"`);
}

/** Whose file it is, to follow "Remove from" and "saved to". */
export function fileWords(scope: ConfigScope, project: string | null): string {
  switch (scope) {
    case "user":
      return "your settings";
    case "project":
      return `the settings of ${named(project)}`;
    case "local":
      return `your settings for ${named(project)}`;
    case "managed":
      return "your organisation's settings";
  }
}

/** The same, for a sentence about what is saved or reset. */
export function ownWords(scope: ConfigScope, project: string | null): string {
  return scope === "user" ? "your own settings" : fileWords(scope, project);
}

/** The short heading of a level's column. */
export function columnWords(scope: ConfigScope, project: string | null): string {
  switch (scope) {
    case "user":
      return "You";
    case "project":
      return `Everyone on ${named(project)}`;
    case "local":
      return `You in ${named(project)}`;
    case "managed":
      return "Organisation";
  }
}

/** The level as the level picker lists it. */
export function levelWords(scope: ConfigScope, project: string | null): string {
  const words = scopeSentence(scope, project ?? "this project");
  return words.charAt(0).toUpperCase() + words.slice(1);
}
