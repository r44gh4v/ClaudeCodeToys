/**
 * Text the user has typed and not saved.
 *
 * Editors keep their text here, together with the content it was started
 * from, so that a file changing underneath never clears it and leaving the
 * editor can ask first. Things that hold input but are not one file's text
 * (a profile being edited, an open form) register a guard instead.
 */
import { SvelteMap, SvelteSet } from "svelte/reactivity";

export interface TextDraft {
  text: string;
  /** The saved content the draft was started from. */
  base: string;
  /** What to call it when asking about it. */
  label: string;
}

export interface Guard {
  dirty: () => boolean;
  label: () => string;
  discard: () => void;
}

interface Question {
  labels: string[];
  /** What choosing to discard throws away; everything when absent. */
  discard?: () => void;
  resolve: (discard: boolean) => void;
}

/** Text boxes turn CRLF into LF, so content is compared without the difference. */
export function sameText(a: string, b: string): boolean {
  return a === b || a.replace(/\r\n/g, "\n") === b.replace(/\r\n/g, "\n");
}

class Drafts {
  private texts = new SvelteMap<string, TextDraft>();
  private guards = new SvelteSet<Guard>();
  /** The question waiting for the user, rendered by DraftDialog. */
  pending = $state<Question | null>(null);

  get(key: string): TextDraft | undefined {
    return this.texts.get(key);
  }

  /** Records what was typed. The base is kept from when the draft started. */
  set(key: string, text: string, base: string, label: string): void {
    const started = this.texts.get(key)?.base ?? base;
    if (sameText(text, base) && sameText(started, base)) this.texts.delete(key);
    else this.texts.set(key, { text, base: started, label });
  }

  delete(key: string): void {
    this.texts.delete(key);
  }

  /** The user keeps their text although the saved content changed: it now counts from the new content. */
  rebase(key: string, base: string): void {
    const draft = this.texts.get(key);
    if (draft) this.texts.set(key, { ...draft, base });
  }

  /** After a save: drops the draft, unless more was typed while it was being written. */
  saved(key: string, sent: string): void {
    const draft = this.texts.get(key);
    if (!draft) return;
    if (draft.text === sent) this.texts.delete(key);
    else this.rebase(key, sent);
  }

  guard(guard: Guard): () => void {
    this.guards.add(guard);
    return () => void this.guards.delete(guard);
  }

  /** What would be lost by leaving now. */
  unsaved(): string[] {
    return this.unsavedBesides();
  }

  /**
   * The same, leaving out one form's own draft: what is typed in a box inside
   * it and not put into the form yet.
   */
  unsavedBesides(form?: Guard): string[] {
    const labels = [...this.texts.values()].filter((draft) => !sameText(draft.text, draft.base)).map((draft) => draft.label);
    for (const guard of this.guards) if (guard !== form && guard.dirty()) labels.push(guard.label());
    return [...new Set(labels)];
  }

  /** Drops the text typed in the boxes of a form that is gone. */
  deleteUnder(prefix: string): void {
    for (const key of [...this.texts.keys()]) if (key.startsWith(prefix)) this.texts.delete(key);
  }

  discardAll(): void {
    this.texts.clear();
    for (const guard of [...this.guards]) if (guard.dirty()) guard.discard();
  }

  /**
   * Asks before something that would lose unsaved text. Resolves true at
   * once when there is none, and otherwise when the user chooses to discard.
   */
  confirmLeave(): Promise<boolean> {
    const labels = this.unsaved();
    if (labels.length === 0) return Promise.resolve(true);
    this.pending?.resolve(false);
    return new Promise((resolve) => {
      this.pending = { labels, resolve };
    });
  }

  /** The same question for one form that is being closed: nothing else is discarded. */
  confirmClose(guard: Guard): Promise<boolean> {
    if (!guard.dirty()) return Promise.resolve(true);
    this.pending?.resolve(false);
    return new Promise((resolve) => {
      this.pending = { labels: [guard.label()], discard: guard.discard, resolve };
    });
  }

  /** Called by the dialog. */
  settle(discard: boolean): void {
    const question = this.pending;
    if (!question) return;
    this.pending = null;
    if (discard) (question.discard ?? (() => this.discardAll()))();
    question.resolve(discard);
  }
}

export const drafts = new Drafts();
