/** A name for one run, to cancel it by. Unique across reloads of the interface. */
export function newRunId(): string {
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
}
