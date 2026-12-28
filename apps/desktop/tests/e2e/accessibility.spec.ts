/**
 * Runs the accessibility audit (tests/a11y/audit-in-page.js) on every page
 * in every theme and mode, with a project selected. Any violation of the
 * WCAG A and AA rules that axe can decide fails the test.
 */
import fs from "node:fs";
import path from "node:path";
import { expect, test } from "./fixtures";

interface Violation {
  id: string;
  impact: string;
  pages: Record<string, number>;
  samples: { page: string; target: string; why: string }[];
}
interface ThemeReport {
  theme: string;
  mode: string;
  pages: number;
  violations: Violation[];
}

interface Audit {
  done: boolean;
  report: ThemeReport[];
  /** Pages that were not ready in time, and so were not checked. */
  notReady: string[];
  error?: string;
}

const audit = fs.readFileSync(path.resolve(import.meta.dirname, "../a11y/audit-in-page.js"), "utf8");

// One test for each look, so that a failure names it and groups of tests can share the work.
for (const theme of ["workshop", "toybox", "terminal", "contrast"]) {
  for (const mode of ["light", "dark"]) {
    test(`every page passes the automated accessibility rules: ${theme}, ${mode}`, async ({ app, backend }) => {
      test.setTimeout(3 * 60_000);

      // Project-level views only have content when a project is selected.
      const projects = await backend.call<{ id: string }[]>("projects_list", { environment: "host" });
      const project = projects[0];
      expect(project, "the sample data has a project").toBeTruthy();
      await backend.call("prefs_set", { key: "session", value: { environment: "host", projects: { host: project?.id }, advanced: false } });
      await app.reload();
      await expect(app.getByRole("button", { name: /^Project:/ })).not.toContainText("No project");

      await app.evaluate((options) => void Object.assign(window, { __axeOptions: options }), { themes: [theme], modes: [mode] });
      await app.evaluate(audit);
      await expect
        .poll(() => app.evaluate(() => (window as unknown as { __axeReport: Audit }).__axeReport.done), { timeout: 2.5 * 60_000, intervals: [1_000] })
        .toBe(true);

      const result = await app.evaluate(() => (window as unknown as { __axeReport: Audit }).__axeReport);
      expect(result.error, "the audit ran to the end").toBeUndefined();
      expect(result.notReady, "every page became ready to be checked").toEqual([]);
      const report = result.report;
      expect(report.map((entry) => `${entry.theme}/${entry.mode}`)).toEqual([`${theme}/${mode}`]);

      const problems = report.flatMap((entry) =>
        entry.violations.map((violation) => `${violation.id} on ${Object.keys(violation.pages).join(" ")} — ${violation.samples[0]?.target ?? ""} — ${violation.samples[0]?.why ?? ""}`),
      );
      expect(problems, problems.join("\n")).toEqual([]);
      for (const entry of report) expect(entry.pages).toBeGreaterThanOrEqual(17);
    });
  }
}

// The audit's own patience: a page that takes its time is waited for, and one that never
// finishes is reported instead of being checked half-drawn.
for (const [name, held] of [["waits for a slow page", 2_500], ["reports a page that never finishes", null]] as const) {
  test(`the audit ${name}`, async ({ app }) => {
    let release = () => {};
    const released = new Promise<void>((resolve) => (release = resolve));
    await app.route("**/__cct/call", async (route) => {
      if ((route.request().postDataJSON() as { cmd: string }).cmd === "usage_summary") await released;
      await route.fallback();
    });
    const timer = held === null ? undefined : setTimeout(() => release(), held);
    await app.evaluate(() => void Object.assign(window, { __axeOptions: { themes: ["workshop"], modes: ["light"], pages: ["#/usage"], readyLimit: 4_000 } }));
    await app.evaluate(audit);
    await expect.poll(() => app.evaluate(() => (window as unknown as { __axeReport: Audit }).__axeReport.done), { intervals: [250], timeout: 15_000 }).toBe(true);
    const result = await app.evaluate(() => (window as unknown as { __axeReport: Audit }).__axeReport);
    expect(result.notReady).toEqual(held === null ? ["workshop light #/usage: something is still loading"] : []);
    // Checked means drawn: once the slow answer is in, nothing says it is loading any more.
    expect(await app.locator('main [aria-busy="true"]').count()).toBe(held === null ? 1 : 0);
    clearTimeout(timer);
    release();
  });
}
