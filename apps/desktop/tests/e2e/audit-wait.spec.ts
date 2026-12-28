/**
 * The audit's own patience (tests/a11y/audit-in-page.js): a page that takes
 * its time is waited for, and one that never finishes is reported instead of
 * being checked half drawn.
 */
import fs from "node:fs";
import path from "node:path";
import { expect, test } from "./fixtures";

interface Audit {
  done: boolean;
  /** Pages that were not ready in time, and so were not checked. */
  notReady: string[];
}

const audit = fs.readFileSync(path.resolve(import.meta.dirname, "../a11y/audit-in-page.js"), "utf8");

for (const [name, held] of [["waits for a slow page", 2_500], ["reports a page that never finishes", null]] as const) {
  test(`the audit ${name}`, async ({ app }) => {
    let release = () => {};
    const released = new Promise<void>((resolve) => (release = resolve));
    await app.route("**/__cct/call", async (route) => {
      if ((route.request().postDataJSON() as { cmd: string }).cmd === "usage_summary") await released;
      await route.fallback();
    });
    const timer = held === null ? undefined : setTimeout(() => release(), held);
    await app.evaluate(() => void Object.assign(window, { __axeOptions: { themes: ["standard"], modes: ["light"], pages: ["#/usage"], readyLimit: 4_000 } }));
    await app.evaluate(audit);
    await expect.poll(() => app.evaluate(() => (window as unknown as { __axeReport: Audit }).__axeReport.done), { intervals: [250], timeout: 15_000 }).toBe(true);
    const result = await app.evaluate(() => (window as unknown as { __axeReport: Audit }).__axeReport);
    expect(result.notReady).toEqual(held === null ? ["standard light #/usage: something is still loading"] : []);
    // Checked means drawn: once the slow answer is in, nothing says it is loading any more.
    expect(await app.locator('main [aria-busy="true"]').count()).toBe(held === null ? 1 : 0);
    clearTimeout(timer);
    release();
  });
}
