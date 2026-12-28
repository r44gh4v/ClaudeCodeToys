/**
 * What the last sign-in check said, per environment, for as long as the app
 * is open. The check runs Claude Code, so it only happens when someone asks
 * for it on the Environments page; the Overview repeats its answer and never
 * asks by itself. Nothing about the account is kept, and nothing is stored.
 */
import { SvelteDate, SvelteMap } from "svelte/reactivity";

export interface SignInCheck {
  /** Null when the answer could not be read. */
  signedIn: boolean | null;
  checkedAt: string;
}

const checks = new SvelteMap<string, SignInCheck>();

export const signIns = {
  of: (environment: string): SignInCheck | undefined => checks.get(environment),
  note(environment: string, signedIn: boolean | null): void {
    checks.set(environment, { signedIn, checkedAt: new SvelteDate().toISOString() });
  },
  /** A check that failed says nothing, and an older answer may be wrong by now. */
  forget(environment: string): void {
    checks.delete(environment);
  },
};
