/**
 * The levels in words, in one place, so that a level has one name on every
 * page: the words of the level sentence. File names such as "user" and "local"
 * are not words a person chose.
 */
import { type ScopeChoice, scopeSentence } from "@/design-system";
import type { ConfigScope } from "@/lib/ipc";

const named = (project: string | null) => project ?? "this project";

/** "You, in every project", at the start of a line or as a choice. */
export function levelName(scope: ScopeChoice, project: string | null = null): string {
  const words = scopeSentence(scope, named(project));
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** Where a value comes from, when it is not this level's own. */
export function fromWords(scope: ConfigScope | readonly ConfigScope[], project: string | null = null): string {
  return `From ${[scope]
    .flat()
    .map((each) => scopeSentence(each, named(project)))
    .join(" and ")}`;
}

/** That another level's value is used in place of the one here. */
export function winsWords(scope: ConfigScope, project: string | null): string {
  switch (scope) {
    case "user":
      return "Your own value is used instead";
    case "project":
      // "The project" first: a bare name such as "App" reads as this app.
      return `${project ? `The project ${project}` : "This project"} has its own value, which is used instead`;
    case "local":
      return `Your value for ${project ? `the project ${project}` : "this project"} is used instead`;
    case "managed":
      return "Your organisation's value is used instead";
  }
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

/** A project's name in a narrow choice; a very long one is left as "this project". */
export const shortProject = (name: string | null | undefined): string | null => (name && name.length <= 24 ? name : null);

/**
 * A level as one of the choices of a form, short enough for one line: the
 * dialogs that add, copy, import and export say it the same way.
 */
export function choiceWords(scope: "user" | "project" | "local", project: string | null = null): string {
  if (scope === "user") return "You, everywhere";
  const name = project ?? "a project";
  return scope === "project" ? `Everyone on ${name}` : `You, in ${name}`;
}
