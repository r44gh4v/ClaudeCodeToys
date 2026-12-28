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
