/**
 * Shared set-up for the browser tests.
 *
 * `app` is a page with the interface loaded, the first-run welcome already
 * dismissed, and the session back at its starting point. `backend` calls
 * the sample backend directly, to arrange state or to check what a save
 * really wrote.
 */
import { type APIRequestContext, type Page, test as base, expect } from "@playwright/test";

interface Reply<T> {
  ok?: T;
  error?: { code: string; message: string };
}

export class Backend {
  constructor(private readonly request: APIRequestContext) {}

  async call<T = unknown>(cmd: string, args: unknown = null): Promise<T> {
    const response = await this.request.post("/__cct/call", { data: { cmd, args } });
    const reply = (await response.json()) as Reply<T>;
    if (reply.error) throw new Error(`${cmd}: ${reply.error.code} ${reply.error.message}`);
    return reply.ok as T;
  }

  /** The text of a file in the sample environment. */
  async file(path: string, environment = "host"): Promise<string> {
    const state = await this.call<{ text: string }>("config_read", { environment, path });
    return state.text;
  }
}

export const USER_SETTINGS = "/home/me/.claude/settings.json";

/** A value in the sample settings that looks like a credential. It must never reach the screen. */
export const SAMPLE_SECRET = "ghp_sample";

export const test = base.extend<{ backend: Backend; app: Page }>({
  backend: async ({ request }, use) => {
    const backend = new Backend(request);
    // These tests save and delete things. They must only ever run against
    // the in-memory sample backend, never one connected to a real machine.
    const info = await backend.call<{ version: string }>("app_info");
    if (!info.version.includes("+fake")) throw new Error(`refusing to run: the backend is not the sample-data one (version ${info.version})`);
    await use(backend);
  },

  app: async ({ page, backend }, use) => {
    await backend.call("prefs_set", { key: "welcome", value: { seen: true } });
    // One backend serves the whole run, so each test starts from the same place.
    await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: {}, advanced: false } });
    await page.goto("/");
    await expect(page.getByRole("heading", { level: 1, name: "Overview" })).toBeVisible();
    await use(page);
  },
});

export { expect };

/** Opens a page of the app through the sidebar, as a user would. */
export async function openPage(page: Page, name: string): Promise<void> {
  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name, exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name, exact: true })).toBeVisible();
}

/** The dialog that shows a change before it is saved. */
export function reviewDialog(page: Page) {
  return page.getByRole("dialog");
}
