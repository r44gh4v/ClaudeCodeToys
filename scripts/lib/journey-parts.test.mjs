import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { journeyParts } from "./journey-parts.mjs";

const folder = fileURLToPath(new URL("../../apps/desktop/tests/e2e/", import.meta.url));
const names = readdirSync(folder).filter((name) => name.endsWith(".spec.ts"));
const files = names.map((name) => ({ name, size: readFileSync(folder + name).length }));

test("every browser test file is in one part, and the audit of every page in two", () => {
  for (const count of [4, 6, 9]) {
    const parts = journeyParts(files, count);
    assert.equal(parts.length, count);
    const run = parts.flat().filter((argument) => argument.startsWith("e2e/"));
    assert.deepEqual(run.sort(), [...names, "accessibility.spec.ts"].map((name) => `e2e/${name}`).sort());
  }
});

test("the two halves of the page audit are all of it", () => {
  // The titles end in the mode, and there are no other modes.
  const source = readFileSync(`${folder}accessibility.spec.ts`, "utf8");
  assert.match(source, /for \(const mode of \["light", "dark"\]\)/);
  assert.equal(source.match(/\btest\(/g)?.length, 1);
  assert.match(source, /test\(`[^`]*, \$\{mode\}`/);
});

test("the parts are about the same size", () => {
  const sizes = journeyParts(files, 6)
    .slice(3)
    .map((part) => part.reduce((sum, argument) => sum + (files.find(({ name }) => argument === `e2e/${name}`)?.size ?? 0), 0));
  assert.ok(Math.max(...sizes) < 1.5 * Math.min(...sizes), sizes.join(", "));
});
