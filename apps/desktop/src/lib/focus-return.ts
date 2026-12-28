/**
 * Gives focus back when a dialog that the app opened by itself closes, such
 * as the review before saving or a running command, and after the work such a
 * button starts.
 *
 * The dialog primitive returns focus to what had it when the dialog appeared.
 * By then the button that started the work is often disabled or gone, and
 * focus is lost to the page, so that a keyboard user starts again at the top.
 * This remembers where focus has been and picks the latest place that is
 * still there.
 */

/** The places focus has been, the latest last. */
let visited: HTMLElement[] = [];

// Enough to reach past the controls of two dialogs to the page behind them.
const REMEMBERED = 30;
/** How long a button that is busy is waited for. */
const PATIENCE_MS = 30_000;

document.addEventListener("focusin", (event) => {
  const target = event.target;
  if (!(target instanceof HTMLElement) || target.id === "main") return;
  visited = [...visited.filter((element) => element !== target && element.isConnected), target].slice(-REMEMBERED);
});

const CLOSING = '[data-dialog-content][data-state="closed"], [data-alert-dialog-content][data-state="closed"]';

const there = (element: HTMLElement) => element.isConnected && !element.closest(CLOSING);
const latest = () => visited.findLast(there);
/** The latest place that can take focus now, such as the box whose button has nothing left to do. */
const latestUsable = () => visited.findLast((element) => there(element) && !element.matches(":disabled"));

/**
 * For `onCloseAutoFocus` of a dialog's content. `working` says whether what
 * the button started is still going on; when it is over, a button that stays
 * disabled is not waited for.
 */
export function returnFocus(event: Event, working = true): void {
  const target = latest();
  if (!target) return;
  event.preventDefault();
  if (!target.matches(":disabled")) {
    target.focus({ preventScroll: true });
    return;
  }
  if (!working) {
    latestUsable()?.focus({ preventScroll: true });
    return;
  }
  // Still busy, for instance while the change is being saved. The page holds focus until
  // the button can take it back, unless the user has moved on by then.
  const holder = document.getElementById("main");
  holder?.focus({ preventScroll: true });
  const held = document.activeElement;
  const observer = new MutationObserver(() => {
    const next = latest();
    if (document.activeElement !== held && document.activeElement !== document.body) stop();
    else if (next && !next.matches(":disabled")) {
      next.focus({ preventScroll: true });
      stop();
    }
  });
  const timer = setTimeout(() => observer.disconnect(), PATIENCE_MS);
  const stop = () => {
    observer.disconnect();
    clearTimeout(timer);
  };
  observer.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ["disabled"] });
}

/**
 * For the end of work that a button started. A form that has emptied itself
 * disables its button, and the focus on it would be lost with that: it goes
 * back to the latest place that can take it. `from` is what had focus when the
 * work began; with nothing focused then, nothing is moved.
 */
export function keepFocus(from: Element | null): void {
  if (!from || from === document.body) return;
  // After the page has drawn what the work changed.
  requestAnimationFrame(() => {
    const at = document.activeElement;
    // Somewhere useful: moved on, or in a dialog that has yet to close and will give it back.
    if (at && at !== document.body && at.id !== "main" && !at.matches(":disabled")) return;
    latestUsable()?.focus({ preventScroll: true });
  });
}
