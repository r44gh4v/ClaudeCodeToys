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
const HANDOFF = `.e2e-bridge-${WEB_PORT}.json`;
// A second backend and dev server, whose sample computer runs Windows.
const WINDOWS_WEB_PORT = WEB_PORT + 2;
const WINDOWS_HANDOFF = `.e2e-bridge-${WINDOWS_WEB_PORT}.json`;

/** A sample backend and the dev server in front of it. */
function servers(webPort: number, handoff: string, sample: string) {
  const bridgePort = webPort + 1;
  return [
    {
      // `--channel direct`: the sample app says it came from the downloadable installer, as a
      // user's copy would, so the About section shows what those users see.
      command: `cargo run -q -p cct-devbridge -- --fake ${sample} --channel direct --port ${bridgePort} --handoff apps/desktop/${handoff}`,
      cwd: repoRoot,
      // The bridge answers 401 without its token, which is enough to know it is up.
      url: `http://127.0.0.1:${bridgePort}/health`,
      reuseExistingServer: false,
      timeout: 300_000,
    },
    {
      command: "pnpm dev",
      url: `http://127.0.0.1:${webPort}`,
      env: { CCT_WEB_PORT: String(webPort), CCT_BRIDGE_HANDOFF: handoff },
      reuseExistingServer: false,
      timeout: 120_000,
    },
  ];
}

export default defineConfig({
  testDir: "tests/e2e",
  // One backend holds the state for the whole run, so tests take turns.
  workers: 1,
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  // A second try tells a journey that fails every time from one that fails now and then, and
  // either way the run fails: a journey that only passes when tried again is still to be fixed.
  retries: process.env.CI ? 1 : 0,
  failOnFlakyTests: !!process.env.CI,
  reporter: process.env.CI ? [["github"], ["html", { open: "never" }]] : [["list"]],
  timeout: 30_000,
  expect: { timeout: 7_000 },
  use: {
    baseURL: `http://127.0.0.1:${WEB_PORT}`,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  projects: [
    { name: "chromium", testIgnore: "windows.spec.ts", use: { ...devices["Desktop Chrome"], viewport: { width: 1280, height: 820 } } },
    {
      name: "windows",
      testMatch: "windows.spec.ts",
      use: { ...devices["Desktop Chrome"], viewport: { width: 1280, height: 820 }, baseURL: `http://127.0.0.1:${WINDOWS_WEB_PORT}` },
    },
  ],
  webServer: [...servers(WEB_PORT, HANDOFF, ""), ...servers(WINDOWS_WEB_PORT, WINDOWS_HANDOFF, "--windows")],
});
