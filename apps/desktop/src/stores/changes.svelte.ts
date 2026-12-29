/**
 * The one way features save configuration changes.
 *
 * `changes.apply` asks the backend for a preview, shows the review dialog
 * when the change deserves a look (it has to be confirmed, it would be
 * invalid, or the caller asked), then commits. Low-risk changes save at
 * once with an Undo in the confirmation toast. The backend enforces the
 * same rules, so this flow is about clarity, not about safety.
 */
import { toast } from "svelte-sonner";
import { keepFocus } from "@/lib/focus-return";
import { BackendError, type ChangePreview, type ChangeRequest, type JsonEdit, backend } from "@/lib/ipc";
import { refreshAll } from "@/lib/query";

export interface ApplyOptions {
  /** Which part of the app is saving, recorded in history. */
  feature: string;
  /** One line for history and the toast, e.g. "Changed the default model". */
  summary?: string;
  /** Always show the diff before saving. */
  review?: boolean;
  /** Wording of the confirm button. */
  confirmLabel?: string;
  /**
   * The title of the review when the change loosens protection, as a question
   * about what it lets happen, such as "Allow this without asking?". It
   * stands for the summary there.
   */
  question?: string;
  /** A line to keep under the question, such as which file it is about. */
  under?: string;
  /**
   * The person already read and confirmed an earlier step of the same choice,
   * so what has to be confirmed is not asked a second time. A change that
   * would be invalid, or that rewrites the file, is still shown.
   */
  confirmedAlready?: boolean;
  /**
   * What was typed stays on the page, which says itself what to do with it
   * when the file has changed: the message then adds no instruction of its own.
   */
  keepsText?: boolean;
}

interface Written {
  from: string | null;
  to: string | null;
  edits: readonly JsonEdit[];
}

/** Whether two edits touch the same place, so one computed without the other could undo it. */
function clash(a: JsonEdit, b: JsonEdit): boolean {
  const list = (edit: JsonEdit) => edit.op === "arrayAdd" || edit.op === "arrayRemove";
  // Adding and removing list entries name what they change, so they can follow one another.
  if (list(a) && list(b)) return false;
  // Removing a list entry moves the ones after it, so it touches the whole list.
  const reach = (edit: JsonEdit) => {
    const at = edit.op === "remove" ? edit.path.findLastIndex((part) => typeof part === "number") : -1;
    return at === -1 ? edit.path : edit.path.slice(0, at);
  };
  const [one, other] = [reach(a), reach(b)];
  const length = Math.min(one.length, other.length);
  return one.slice(0, length).every((part, index) => part === other[index]);
}

/** How long the message about a change waits for the page to show it. */
const CATCH_UP_MS = 2000;

/**
 * Reads every view again and says what was done once they show it, so that no
 * control contradicts the message. A slow read, as in WSL, does not hold the
 * message back for long.
 */
async function announce(say: () => void): Promise<void> {
  const caughtUp = refreshAll();
  let timer: ReturnType<typeof setTimeout> | undefined;
  await Promise.race([caughtUp, new Promise<void>((resolve) => (timer = setTimeout(resolve, CATCH_UP_MS)))]);
  clearTimeout(timer);
  say();
  await caughtUp;
}

interface PendingReview {
  preview: ChangePreview;
  /** A line under the dialog's title, or nothing. */
  title: string;
  confirmLabel: string;
  question?: string;
  /** The title when nothing is loosened or in the way, instead of the general one. */
  heading?: string;
  resolve: (confirmed: boolean) => void;
}

class ChangeFlow {
  /** The review waiting for the user, rendered by ReviewDialog. */
  pending = $state<PendingReview | null>(null);
  private running = $state(0);
  /** Saves of one file run one after another: the last one queued, per file. */
  private queues = new Map<string, Promise<unknown>>();
  /** Saves this app made while others waited for the same file. */
  private written = new Map<string, Written[]>();

  /** True while a change is being previewed or written. */
  get busy(): boolean {
    return this.running > 0;
  }

  private review(preview: ChangePreview, title: string, confirmLabel: string, question?: string, heading?: string): Promise<boolean> {
    this.pending?.resolve(false);
    return new Promise((resolve) => {
      this.pending = { preview, title, confirmLabel, question, heading, resolve };
    });
  }

  /** Called by the dialog. */
  settle(confirmed: boolean): void {
    this.pending?.resolve(confirmed);
    this.pending = null;
  }

  /** Previews, reviews when needed, and saves. Resolves true when saved. */
  async apply(request: ChangeRequest, options: ApplyOptions): Promise<boolean> {
    const file = `${request.file.environment}:${request.file.path}`;
    const focused = document.activeElement;
    this.running += 1;
    const before = this.queues.get(file) ?? Promise.resolve();
    const turn = before.then(() => this.write(file, request, options));
    this.queues.set(file, turn);
    let saved = false;
    try {
      saved = await turn;
      return saved;
    } finally {
      this.done(saved, focused);
      if (this.queues.get(file) === turn) {
        this.queues.delete(file);
        this.written.delete(file);
      }
    }
  }

  /**
   * A change made while an earlier one to the same file was being saved still
   * names the content from before it. When the two touch different places,
   * it moves on to the new content instead of reporting an outside edit.
   */
  private moveOn(file: string, request: ChangeRequest): ChangeRequest {
    if (request.change.kind !== "jsonEdits") return request;
    let base = request.baseRevision ?? null;
    for (const earlier of this.written.get(file) ?? []) {
      if (earlier.from !== base || request.change.edits.some((edit) => earlier.edits.some((other) => clash(edit, other)))) continue;
      base = earlier.to;
    }
    return base === (request.baseRevision ?? null) ? request : { ...request, baseRevision: base };
  }

  /**
   * Says that something is being saved, which in WSL can take seconds. The
   * same message is then replaced by the outcome.
   */
  private saving(text = "Saving…"): string | number {
    return toast.loading(text);
  }

  private async write(file: string, asked: ChangeRequest, options: ApplyOptions): Promise<boolean> {
    let notice: string | number | undefined = this.saving();
    try {
      const request = this.moveOn(file, asked);
      const preview = await backend.call("config_preview", request);
      if (preview.unchanged) {
        if (options.review) toast.info("Already set, nothing to change");
        return true;
      }

      const blocked = preview.problems.length > 0;
      const toConfirm = preview.requiresConfirmation && options.confirmedAlready !== true;
      const needsReview = options.review === true || toConfirm || blocked || preview.reformatted;
      if (needsReview) {
        toast.dismiss(notice);
        // A caller's own question says what the summary would.
        const line = preview.loosensProtection ? (options.question ? (options.under ?? "") : (options.summary ?? "")) : (options.summary ?? "Review this change");
        const confirmed = await this.review(preview, line, options.confirmLabel ?? "Save change", options.question);
        if (!confirmed || blocked) return false;
        notice = this.saving();
      }

      const result = await backend.call("config_commit", {
        request,
        confirmed: needsReview || options.confirmedAlready === true,
        feature: options.feature,
        summary: options.summary ?? null,
      });
      if (request.change.kind === "jsonEdits") {
        const earlier = this.written.get(file) ?? [];
        this.written.set(file, [...earlier, { from: request.baseRevision ?? null, to: result.revision ?? null, edits: request.change.edits }]);
      }
      const historyId = result.historyId;
      await announce(() => {
        toast.success(options.summary ?? "Saved", {
          id: notice,
          description: preview.createsFile ? "The file was created." : undefined,
          action: historyId ? { label: "Undo", onClick: () => void this.undo(historyId) } : undefined,
        });
        notice = undefined;
      });
      return true;
    } catch (error) {
      this.report(error, options.keepsText);
      return false;
    } finally {
      if (notice !== undefined) toast.dismiss(notice);
    }
  }

  /**
   * Restores the file to how it was before a recorded change. That also
   * takes back whatever happened to the file afterwards, so it is shown first
   * when there was anything. `seen` is the revision of the file in the view
   * the user is looking at; without it, the change itself is what they saw.
   */
  async undo(historyId: string, seen?: string | null): Promise<boolean> {
    const focused = document.activeElement;
    this.running += 1;
    let restored = false;
    try {
      const detail = await backend.call("history_detail", { id: historyId });
      const preview = detail.restorePreview;
      if (preview.unchanged) {
        toast.info("Nothing to undo: the file already matches that version.");
        return true;
      }
      const moved = seen === undefined ? detail.changedSince : (detail.currentRevision ?? null) !== seen;
      // Undoing a safety improvement loosens things again, so it is reviewed.
      if (moved || preview.requiresConfirmation || preview.problems.length > 0) {
        const line = moved ? "This file changed afterwards. Restoring takes those changes back too" : "";
        const confirmed = await this.review(preview, line, "Restore", "Restore a version with less protection?", "Restore the earlier version?");
        if (!confirmed || preview.problems.length > 0) return false;
      }
      const notice = this.saving("Restoring…");
      try {
        await backend.call("history_restore", { id: historyId, baseRevision: detail.currentRevision ?? null, confirmed: true });
      } catch (error) {
        toast.dismiss(notice);
        throw error;
      }
      await announce(() => toast.success("Restored the earlier version", { id: notice }));
      restored = true;
      return true;
    } catch (error) {
      this.report(error);
      return false;
    } finally {
      this.done(restored, focused);
    }
  }

  /**
   * Undoes every step of a change that touched several files, newest
   * first. The backend checks that the files are still as the user was
   * shown them, and records the undo as one change of its own.
   *
   * `shownState` is the state of the files in the view the user is looking
   * at. When it is given and the files have changed since, nothing is
   * undone and the view is refreshed so the user can look again. A toast
   * right after a rename has no view to compare with and leaves it out.
   */
  async undoBatch(batch: string, shownState?: string): Promise<boolean> {
    const focused = document.activeElement;
    this.running += 1;
    let restored = false;
    try {
      const detail = await backend.call("history_batch", { batch });
      if (shownState !== undefined && shownState !== detail.state) {
        await refreshAll();
        toast.warning("Some of these files changed since you looked", {
          description: "The change was reloaded and nothing was undone. Look at it again before undoing it.",
        });
        return false;
      }
      if (detail.undone) {
        toast.info("Nothing to undo: every file already matches the version from before.");
        return true;
      }
      if (detail.problems.length > 0) {
        toast.error("This change cannot be undone as a whole.", { description: detail.problems.join(" ") });
        return false;
      }
      if (detail.requiresConfirmation) {
        // The review dialog shows one file, so each is restored on its own instead.
        // Only the History page shows the files, so it alone has a state to pass.
        if (shownState === undefined) {
          toast.error("This change needs a closer look before it is undone.", {
            description: "Open its steps in History and restore them one at a time, so you can review each.",
          });
        } else {
          toast.error("Undo these one at a time", { description: "Open each step below and restore it." });
        }
        return false;
      }
      const notice = this.saving("Restoring…");
      let result;
      try {
        result = await backend.call("history_restore_batch", { batch, state: shownState ?? detail.state, confirmed: false });
      } catch (error) {
        toast.dismiss(notice);
        throw error;
      }
      const { restored: steps } = result;
      await announce(() =>
        toast.success(steps === 1 ? "Undid the change" : `Undid all ${steps} steps of the change`, {
          id: notice,
          description: "Every file is back as it was. History keeps the undo too.",
        }),
      );
      restored = true;
      return true;
    } catch (error) {
      if (error instanceof BackendError && error.code === "CONFLICT") {
        void refreshAll();
        toast.warning("Some of these files changed since you looked", {
          description: "The change was reloaded and nothing was undone. Look at it again before undoing it.",
        });
      } else {
        this.report(error);
      }
      return false;
    } finally {
      this.done(restored, focused);
    }
  }

  /**
   * A button with nothing left to do after a save is disabled, which would
   * drop the keyboard focus on it. Waited with until no other save runs, as
   * the buttons are busy until then.
   */
  private done(changed: boolean, focused: Element | null): void {
    this.running -= 1;
    if (changed && this.running === 0) keepFocus(focused);
  }

  private report(error: unknown, keepsText = false): void {
    const failure = error instanceof BackendError ? error : null;
    if (failure?.code === "CONFLICT") {
      void refreshAll();
      toast.warning("The file changed on disk", {
        description: keepsText ? "It was reloaded. Your text is kept." : "It was reloaded. Check the current values and make your change again.",
      });
      return;
    }
    toast.error(failure?.message ?? "The change could not be saved.", {
      description: failure?.detail ?? undefined,
    });
  }
}

export const changes = new ChangeFlow();
