/**
 * Gives focus back when a dialog that the app opened by itself closes, such
 * as the review before saving or a running command.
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

const latest = () => visited.findLast((element) => element.isConnected && !element.closest(CLOSING));

/** For `onCloseAutoFocus` of a dialog's content. */
export function returnFocus(event: Event): void {
  const target = latest();
  if (!target) return;
  event.preventDefault();
  if (!target.matches(":disabled")) {
    target.focus({ preventScroll: true });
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
