/**
 * Paths made short enough to read on one line. The full path stays one step
 * away (a tooltip, a row's details or a copy button): these forms are for
 * the eye.
 */

interface Places {
  /** The person's home folder, written as `~`. */
  home?: string | null;
  /** The project's folder: a path inside it is shown from there. */
  project?: string | null;
}

/** Windows names do not differ by case; the others do. */
const windows = (path: string) => /^[A-Za-z]:|^\\\\/.test(path);

/** What follows `folder` in `path`, starting with its separator, or null when `path` is not inside it. */
function inside(path: string, folder: string | null | undefined): string | null {
  const base = folder?.replace(/[\\/]+$/, "");
  if (!base) return null;
  const head = path.slice(0, base.length);
  const same = windows(path) ? head.toLowerCase() === base.toLowerCase() : head === base;
  const rest = path.slice(base.length);
  return same && /^[\\/]./.test(rest) ? rest : null;
}

/** `path` from the project's folder when it is in it, else with the home folder as `~`. */
export function shortPath(path: string, { home, project }: Places): string {
  const fromProject = inside(path, project);
  if (fromProject !== null) return fromProject.slice(1);
  const fromHome = inside(path, home);
  return fromHome === null ? path : `~${fromHome}`;
}

/** The last part of a path: the file's or folder's own name. */
export function fileName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

/** A long path with its middle left out: where it starts and what it ends in say the most. */
export function middle(path: string, max = 56): string {
  if (path.length <= max) return path;
  const separator = path.includes("\\") ? "\\" : "/";
  const parts = path.split(/(?<=[\\/])/);
  let start = 0;
  let lead = "";
  while (start < parts.length - 1 && (lead.length <= 1 || lead.length + parts[start]!.length <= max / 3)) lead += parts[start++]!;
  let end = parts.length - 1;
  let tail = "";
  while (end >= start && (tail === "" || lead.length + 2 + parts[end]!.length + tail.length <= max)) tail = parts[end--]! + tail;
  const short = `${lead}…${separator}${tail}`;
  if (end >= start && short.length <= max) return short;
  // One name alone is too long: cut through it, keeping both ends.
  const half = Math.floor((max - 1) / 2);
  return `${path.slice(0, half)}…${path.slice(-half)}`;
}
