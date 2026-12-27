#!/usr/bin/env node
// Fails when an npm package that ships in the app has a license outside the policy
// (docs/legal/third-party-audit.md). Rust crates are covered by cargo deny.

import { execSync } from "node:child_process";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { disallowedPackages } from "./lib/npm-licenses.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
// A shell, because pnpm is a .cmd script on Windows. The command is fixed.
const output = execSync("pnpm --filter @cct/desktop licenses list --prod --json", { cwd: root, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
const found = JSON.parse(output);
const problems = disallowedPackages(found);
if (problems.length > 0) {
  console.error(`License outside the policy (docs/legal/third-party-audit.md):\n  ${problems.join("\n  ")}`);
  process.exit(1);
}
console.log(`npm licenses: ${Object.values(found).flat().length} shipped packages, all within the policy`);
