/**
 * Whether the window is wide enough for a list beside its editor. The one
 * width is the token `--layout-split-min`, so every such page changes at the
 * same size, and zooming in counts as a narrower window.
 *
 * A page that picks an entry by itself asks this first: where the list and
 * the editor stand one after the other, the list is what should be seen.
 */
import { MediaQuery } from "svelte/reactivity";

let query: MediaQuery | undefined;

export function isSideBySide(): boolean {
  if (!query) {
    const min = getComputedStyle(document.documentElement).getPropertyValue("--layout-split-min").trim();
    // Without the style sheets, as in a component test, the window counts as wide.
    query = new MediaQuery(`(min-width: ${min || "0px"})`, true);
  }
  return query.current;
}
