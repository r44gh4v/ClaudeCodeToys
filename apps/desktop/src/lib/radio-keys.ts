/**
 * The arrow keys of a set of radio buttons: they move to the next or the
 * previous choice, go round at the ends, and choose it. The buttons carry
 * `role="radio"` and `aria-checked`, and only the chosen one is a Tab stop.
 */
export function radioKeys<T>(event: KeyboardEvent, values: readonly T[], current: T, choose: (value: T) => void): void {
  const step = event.key === "ArrowRight" || event.key === "ArrowDown" ? 1 : event.key === "ArrowLeft" || event.key === "ArrowUp" ? -1 : 0;
  if (step === 0) return;
  event.preventDefault();
  const next = values[(values.indexOf(current) + step + values.length) % values.length];
  if (next === undefined) return;
  choose(next);
  const group = event.currentTarget as HTMLElement;
  queueMicrotask(() => group.querySelector<HTMLElement>('[aria-checked="true"]')?.focus());
}
