/**
 * Browser tests of the interface against the sample-data backend.
 *
 * They start their own backend, and serve the built interface, on their own ports.
 * The backend runs with `--fake`: everything it reads and writes is in memory,
 * so a test can save, delete and restore freely and nothing on the machine
 * changes. `tests/e2e/fixtures.ts` refuses to run against any other backend, and
 * gives every test sample data of its own, so that tests run side by side.
 */
import path from "node:path";
import { defineConfig, devices } from "@playwright/test";

const repoRoot = path.resolve(import.meta.dirname, "../..");
// CCT_E2E_PORT moves both servers, so that runs in two checkouts at once
// do not meet. The backend takes the port after the interface's.
const WEB_PORT = Number(process.env.CCT_E2E_PORT ?? 1430);
const HANDOFF = `.e2e-bridge-${WEB_PORT}.json`;
const BRIDGE_PORT = WEB_PORT + 1;

export default defineConfig({
  testDir: "tests/e2e",
  // GitHub's machine does nothing else. A person's computer keeps half of its processors.
  workers: process.env.CI ? "100%" : "50%",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  // A second try tells a journey that fails every time from one that fails now and then, and
  // either way the run fails: a journey that only passes when tried again is still to be fixed.
  retries: 1,
  failOnFlakyTests: true,
  reporter: process.env.CI ? [["github"], ["html", { open: "never" }]] : [["list"]],
  // Enough for the longest journey on a computer that is busy with all the others.
  timeout: 60_000,
  expect: { timeout: 7_000 },
  use: {
    baseURL: `http://127.0.0.1:${WEB_PORT}`,
    // Recording every test doubles the time of the run. What fails is run again, and recorded then.
    trace: "on-first-retry",
    screenshot: "only-on-failure",
  },
  projects: [
    { name: "chromium", testIgnore: "windows.spec.ts", use: { ...devices["Desktop Chrome"], viewport: { width: 1280, height: 820 } } },
    {
      name: "windows",
      testMatch: "windows.spec.ts",
      use: { ...devices["Desktop Chrome"], viewport: { width: 1280, height: 820 }, extraHTTPHeaders: { "x-cct-sample": "windows" } },
    },
  ],
  webServer: [
    {
      // `--channel direct`: the sample app says it came from the downloadable installer, as a
      // user's copy would, so the About section shows what those users see.
      command: `cargo run -q --profile e2e -p cct-devbridge -- --fake --channel direct --port ${BRIDGE_PORT} --handoff apps/desktop/${HANDOFF}`,
      cwd: repoRoot,
      // The bridge answers 401 without its token, which is enough to know it is up.
      url: `http://127.0.0.1:${BRIDGE_PORT}/health`,
      reuseExistingServer: false,
      timeout: 300_000,
    },
    {
      command: "pnpm exec vite build --config vite.e2e.config.ts --logLevel warn && pnpm exec vite preview --config vite.e2e.config.ts",
      url: `http://127.0.0.1:${WEB_PORT}`,
      env: { CCT_WEB_PORT: String(WEB_PORT), CCT_BRIDGE_HANDOFF: HANDOFF },
      reuseExistingServer: false,
      timeout: 120_000,
    },
  ],
});
