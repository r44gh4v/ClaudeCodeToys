/** A folder's path written one way. Windows drive and share paths ignore case. */
function folded(path: string): string {
  const slashed = path.replaceAll("\\", "/").replace(/(?<=.)\/+$/, "");
  return /^([a-z]:|\/\/)/i.test(slashed) ? slashed.toLowerCase() : slashed;
}

/** The name of the registered project at this folder, if it is one. */
export function projectName(path: string, projects: readonly { path: string; name: string }[] | undefined): string | undefined {
  const wanted = folded(path);
  return projects?.find((project) => folded(project.path) === wanted)?.name;
}
