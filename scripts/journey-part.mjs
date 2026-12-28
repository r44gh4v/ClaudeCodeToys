/**
 * Prints what `playwright test` should run for one part of the browser tests, one argument a line.
 *
 *   node scripts/journey-part.mjs 4 6      the fourth of six parts
 */
import { readdirSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { journeyParts } from "./lib/journey-parts.mjs";

const folder = fileURLToPath(new URL("../apps/desktop/tests/e2e/", import.meta.url));
const files = readdirSync(folder)
  .filter((name) => name.endsWith(".spec.ts"))
  .map((name) => ({ name, size: statSync(path.join(folder, name)).size }));

const [part, count] = process.argv.slice(2).map(Number);
const chosen = journeyParts(files, count)[part - 1];
if (!chosen) {
  console.error("journey-part: name a part and how many there are, for example: 4 6");
  process.exit(1);
}
console.log(chosen.join("\n"));
