/**
 * What the last sign-in check said, per environment, for as long as the app
 * is open. The check runs Claude Code, so it only happens when someone asks
 * for it, on the Environments page or the Overview; nothing asks by itself.
 * Nothing about the account is kept, and nothing is stored.
 */
import { SvelteDate, SvelteMap } from "svelte/reactivity";
import { type AuthStatus, backend } from "@/lib/ipc";

export interface SignInCheck {
  /** Null when the answer could not be read. */
  signedIn: boolean | null;
  checkedAt: string;
}

const checks = new SvelteMap<string, SignInCheck>();

function note(environment: string, signedIn: boolean | null): void {
  checks.set(environment, { signedIn, checkedAt: new SvelteDate().toISOString() });
}

export const signIns = {
  of: (environment: string): SignInCheck | undefined => checks.get(environment),
  /** Asks Claude Code. A check that fails says nothing, and an older answer may be wrong by now. */
  async check(environment: string): Promise<AuthStatus> {
    try {
      const status = await backend.call("claude_auth_status", { environment, refresh: false });
      note(environment, status.signedIn ?? null);
      return status;
    } catch (error) {
      checks.delete(environment);
      throw error;
    }
  },
};
