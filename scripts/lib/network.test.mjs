import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { networkProblems, shippedTargets } from "./network.mjs";

const app = "cct-desktop v1.0.0 (/somewhere/apps/desktop/src-tauri)\ntauri v2.0.0\nserde v1.0.0 (*)\n";

test("a network library linked on one system only is caught, with the system named", () => {
  const listed = (target) => (target === "aarch64-apple-darwin" ? `${app}reqwest v0.13.0\n` : app);
  assert.deepEqual(networkProblems(listed), [{ name: "reqwest", targets: ["aarch64-apple-darwin"] }]);
});

test("the development bridge is caught like a network library", () => {
  const problems = networkProblems(() => `${app}cct-devbridge v1.0.0\n`);
  assert.deepEqual(problems, [{ name: "cct-devbridge", targets: shippedTargets }]);
});

test("an app without one has nothing to report", () => {
  assert.deepEqual(networkProblems(() => app), []);
});

test("the systems looked at are the ones the installers are built for", () => {
  const installers = readFileSync(fileURLToPath(new URL("../../.github/workflows/installers.yml", import.meta.url)), "utf8");
  // Windows and macOS are named by their Rust targets. Linux builds on a
  // machine of each processor, named in the job's matrix.
  const named = installers.match(/\b(?:x86_64|aarch64)-(?:pc-windows-msvc|apple-darwin)\b/g);
  const linux = { x64: "x86_64-unknown-linux-gnu", arm64: "aarch64-unknown-linux-gnu" };
  const matrix = [...installers.matchAll(/- arch: (\w+)/g)].map(([, arch]) => linux[arch]);
  assert.ok(matrix.length > 0 && !matrix.includes(undefined), "the Linux job names a processor this test does not know");
  assert.deepEqual([...shippedTargets].sort(), [...new Set([...named, ...matrix])].sort());
});
