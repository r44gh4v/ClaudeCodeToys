// The licenses a shipped npm package may have without review. Keep in step with
// docs/legal/third-party-audit.md, which a test checks.
export const ALLOWED = [
  "MIT",
  "Apache-2.0",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "ISC",
  "Zlib",
  "0BSD",
  "MIT-0",
  "CC0-1.0",
  "Unlicense",
  "BSL-1.0",
  "Unicode-3.0",
  "Unicode-DFS-2016",
  "OFL-1.1",
  "BlueOak-1.0.0",
];

/** Whether a license expression is covered. A choice needs one allowed option; anything
 * that also joins licenses with AND needs every one of them, which errs on the strict side. */
export function isAllowed(expression) {
  const words = expression.replace(/[()]/g, " ").trim().split(/\s+/);
  const names = words.filter((word) => word !== "OR" && word !== "AND");
  if (names.length === 0) return false;
  const choice = words.includes("OR") && !words.includes("AND");
  return choice ? names.some((name) => ALLOWED.includes(name)) : names.every((name) => ALLOWED.includes(name));
}

/** `found` is what `pnpm licenses list --json` prints: packages grouped by license. */
export function disallowedPackages(found) {
  return Object.entries(found)
    .filter(([license]) => !isAllowed(license))
    .flatMap(([license, packages]) => packages.map((pkg) => `${pkg.name}: ${license}`));
}
