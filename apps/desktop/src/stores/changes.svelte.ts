/**
 * The one way features save configuration changes.
 *
 * `changes.apply` asks the backend for a preview, shows the review dialog
 * when the change deserves a look (it weakens protection, it would be
 * invalid, or the caller asked), then commits. Low-risk changes save at
 * once with an Undo in the confirmation toast. The backend enforces the
 * same rules, so this flow is about clarity, not about safety.
 */
import { toast } from "svelte-sonner";
import { BackendError, type ChangePreview, type ChangeRequest, backend } from "@/lib/ipc";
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
}

interface PendingReview {
  preview: ChangePreview;
  title: string;
  confirmLabel: string;
  resolve: (confirmed: boolean) => void;
}

class ChangeFlow {
  /** The review waiting for the user, rendered by ReviewDialog. */
  pending = $state<PendingReview | null>(null);
  /** True while a change is being previewed or written. */
  busy = $state(false);

  private review(preview: ChangePreview, title: string, confirmLabel: string): Promise<boolean> {
    return new Promise((resolve) => {
      this.pending = { preview, title, confirmLabel, resolve };
    });
  }

  /** Called by the dialog. */
  settle(confirmed: boolean): void {
    this.pending?.resolve(confirmed);
    this.pending = null;
  }

  /** Previews, reviews when needed, and saves. Resolves true when saved. */
  async apply(request: ChangeRequest, options: ApplyOptions): Promise<boolean> {
    this.busy = true;
    try {
      const preview = await backend.call("config_preview", request);
      if (preview.unchanged) return true;

      const blocked = preview.problems.length > 0;
      const needsReview = options.review === true || preview.requiresConfirmation || blocked || preview.reformatted;
      if (needsReview) {
        const confirmed = await this.review(preview, options.summary ?? "Review this change", options.confirmLabel ?? "Save change");
        if (!confirmed || blocked) return false;
      }

      const result = await backend.call("config_commit", {
        request,
        confirmed: needsReview,
        feature: options.feature,
        summary: options.summary ?? null,
      });
      await refreshAll();
      const historyId = result.historyId;
      toast.success(options.summary ?? "Saved", {
        description: preview.createsFile ? "The file was created." : undefined,
        action: historyId ? { label: "Undo", onClick: () => void this.undo(historyId) } : undefined,
      });
      return true;
    } catch (error) {
      this.report(error);
      return false;
    } finally {
      this.busy = false;
    }
  }

  /** Restores the file to how it was before a recorded change. */
  async undo(historyId: string): Promise<boolean> {
    this.busy = true;
    try {
      const detail = await backend.call("history_detail", { id: historyId });
      const preview = detail.restorePreview;
      if (preview.unchanged) {
        toast.info("Nothing to undo: the file already matches that version.");
        return true;
      }
      // Undoing a safety improvement loosens things again, so it is reviewed.
      if (preview.requiresConfirmation || preview.problems.length > 0) {
        const confirmed = await this.review(preview, "Restore the earlier version", "Restore");
        if (!confirmed || preview.problems.length > 0) return false;
      }
      await backend.call("history_restore", { id: historyId, baseRevision: detail.currentRevision ?? null, confirmed: true });
      await refreshAll();
      toast.success("Restored the earlier version");
      return true;
    } catch (error) {
      this.report(error);
      return false;
    } finally {
      this.busy = false;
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
    this.busy = true;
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
        toast.error("This change needs a closer look before it is undone.", {
          description: "Open its steps in History and restore them one at a time, so you can review each.",
        });
        return false;
      }
      const result = await backend.call("history_restore_batch", { batch, state: shownState ?? detail.state, confirmed: false });
      await refreshAll();
      toast.success(result.restored === 1 ? "Undid the change" : `Undid all ${result.restored} steps of the change`, {
        description: "Every file is back as it was. History keeps the undo too.",
      });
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
      this.busy = false;
    }
  }

  private report(error: unknown): void {
    const failure = error instanceof BackendError ? error : null;
    if (failure?.code === "CONFLICT") {
      void refreshAll();
      toast.warning("The file changed on disk", {
        description: "It was reloaded. Check the current values and make your change again.",
      });
      return;
    }
    toast.error(failure?.message ?? "The change could not be saved.", {
      description: failure?.detail ?? undefined,
    });
  }
}

export const changes = new ChangeFlow();
