import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { ALLOWED, disallowedPackages, isAllowed } from "./npm-licenses.mjs";

test("a package outside the policy is named, and a choice needs one allowed option", () => {
  assert.equal(isAllowed("MIT OR GPL-3.0-only"), true);
  assert.equal(isAllowed("(MIT AND OFL-1.1)"), true);
  assert.equal(isAllowed("MIT AND GPL-3.0-only"), false);
  assert.equal(isAllowed("(MIT OR Apache-2.0) AND GPL-3.0-only"), false);
  assert.equal(isAllowed("Unknown"), false);
  assert.deepEqual(disallowedPackages({ MIT: [{ name: "fine" }], "GPL-3.0-only": [{ name: "copyleft" }] }), ["copyleft: GPL-3.0-only"]);
});

test("the list is the one the policy document states", () => {
  const audit = readFileSync(new URL("../../docs/legal/third-party-audit.md", import.meta.url), "utf8");
  const line = audit.split("\n").find((text) => text.startsWith("Allowed without review:"));
  for (const name of ALLOWED) assert.ok(line?.includes(name), `${name} is not in the policy`);
});
