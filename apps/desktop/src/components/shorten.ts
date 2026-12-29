const SHORTEST = 4;

/**
 * A line cut in the middle to at most `fits` characters, with "…" where the
 * middle was. The end keeps about a third, and begins at a space, a slash or
 * another break where there is one, so that no word starts half way through.
 * With no known room (0) the line is left whole.
 */
export function shortened(line: string, fits: number): string {
  if (fits <= 0 || line.length <= fits) return line;
  const room = Math.max(fits - 1, 2);
  const most = Math.max(Math.min(Math.round(room * 0.4), 24), 1);
  const from = line.length - most;
  // A space in the end that is wanted, else another break. A space or a slash stays with the end.
  // Not one so near the last character that the end says nothing, as a lone " ." would.
  const inside = line.slice(from, -SHORTEST);
  const space = inside.search(/\s/);
  const found = space === -1 ? inside.search(/[/\\?&#]|(?<=[-_.=:,])./) : space;
  const tail = line.slice(found === -1 ? from : from + found);
  return `${line.slice(0, room - tail.length)}…${tail}`;
}
