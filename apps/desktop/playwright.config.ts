/**
 * Browser tests of the interface against the sample-data backend.
 *
 * They start their own backend and dev server on their own ports. The
 * backend runs with `--fake`: everything it reads and writes is in memory,
 * so a test can save, delete and restore freely and nothing on the machine
 * changes. `tests/e2e/fixtures.ts` refuses to run against any other backend.
 */
import path from "node:path";
import { defineConfig, devices } from "@playwright/test";

const repoRoot = path.resolve(import.meta.dirname, "../..");
// CCT_E2E_PORT moves both servers, so that runs in two checkouts at once
// do not meet. The backend takes the port after the interface's.
const WEB_PORT = Number(process.env.CCT_E2E_PORT ?? 1430);
const BRIDGE_PORT = WEB_PORT + 1;
const HANDOFF = `.e2e-bridge-${WEB_PORT}.json`;

export default defineConfig({
  testDir: "tests/e2e",
  // One backend holds the state for the whole run, so tests take turns.
  workers: 1,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["github"], ["html", { open: "never" }]] : [["list"]],
  timeout: 30_000,
  expect: { timeout: 7_000 },
  use: {
    baseURL: `http://127.0.0.1:${WEB_PORT}`,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"], viewport: { width: 1280, height: 820 } } }],
  webServer: [
    {
      // `--channel direct`: the sample app says it came from the downloadable installer, as a
      // user's copy would, so the About section shows what those users see.
      command: `cargo run -q -p cct-devbridge -- --fake --channel direct --port ${BRIDGE_PORT} --handoff apps/desktop/${HANDOFF}`,
      cwd: repoRoot,
      // The bridge answers 401 without its token, which is enough to know it is up.
      url: `http://127.0.0.1:${BRIDGE_PORT}/health`,
      reuseExistingServer: false,
      timeout: 300_000,
    },
    {
      command: "pnpm dev",
      url: `http://127.0.0.1:${WEB_PORT}`,
      env: { CCT_WEB_PORT: String(WEB_PORT), CCT_BRIDGE_HANDOFF: HANDOFF },
      reuseExistingServer: false,
      timeout: 120_000,
    },
  ],
});
