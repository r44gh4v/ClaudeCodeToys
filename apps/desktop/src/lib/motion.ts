/**
 * Whether less movement was asked for, on the Settings page or in the system. CSS
 * sees to animations by itself (design-system/tokens.css): this is for what a
 * script moves, which that cannot reach.
 */
export function lessMotion(): boolean {
  return document.documentElement.dataset.motion === "reduced" || window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}
