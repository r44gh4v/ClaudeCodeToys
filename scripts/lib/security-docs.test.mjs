/**
 * The security documents name, for every operation of the contract and every
 * requirement, what proves it. Both are read here against the source, so that
 * an operation added without a row, or a test renamed or removed, is noticed.
 */
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(join(root, file), "utf8").replace(/\r\n/g, "\n");

/** The names of the requests and streamed requests the interface can send. */
function operations() {
  const api = /^define_api! \{\n([\s\S]*?)^\}/m.exec(read("crates/contracts/src/api.rs"));
  const stream = /^pub enum StreamRequest \{\n([\s\S]*?)^\}/m.exec(read("crates/contracts/src/stream.rs"));
  assert.ok(api && stream, "the contract's command lists were not found");
  const commands = [...api[1].matchAll(/^ {4}([a-z0-9_]+) => /gm)].map(([, name]) => name);
  const streamed = [...stream[1].matchAll(/^ {4}([A-Z]\w*)\(/gm)].map(([, name]) => name.replace(/(?!^)[A-Z]/g, "_$&").toLowerCase());
  return [...commands, ...streamed];
}

/** Every Rust test of the repository, by name. */
function rustTests() {
  const names = new Set();
  const walk = (folder) => {
    for (const entry of readdirSync(join(root, folder), { withFileTypes: true })) {
      const path = `${folder}/${entry.name}`;
      if (entry.isDirectory()) walk(path);
      else if (entry.name.endsWith(".rs")) {
        for (const [, name] of read(path).matchAll(/#\[(?:tokio::)?test\b[^\]]*\]\s*(?:(?:#\[[^\]]*\]|\/\/[^\n]*)\s*)*(?:async )?fn (\w+)/g)) names.add(name);
      }
    }
  };
  walk("crates");
  walk("apps/desktop/src-tauri/src");
  walk("apps/desktop/src-tauri/tests");
  return names;
}

/** The cells of each table row whose first cell matches `first`. */
function rows(markdown, first) {
  return markdown
    .split("\n")
    .filter((line) => line.startsWith("| "))
    .map((line) => line.slice(2, -2).split(" | "))
    .filter((cells) => first.test(cells[0]));
}

const quoted = (text) => [...text.matchAll(/`([^`]+)`/g)].map(([, name]) => name);
const tests = rustTests();

test("every operation of the contract has its row, and no row is left over", () => {
  const listed = rows(read("docs/architecture/security-operations.md"), /^`\w+`$/).map((cells) => quoted(cells[0])[0]);
  const known = operations();
  assert.ok(known.length > 90, `only ${known.length} operations were read from the contract`);
  assert.deepEqual(known.filter((name) => !listed.includes(name)), [], "operations without a row in security-operations.md");
  assert.deepEqual(listed.filter((name) => !known.includes(name)), [], "rows for operations the contract does not have");
  assert.equal(listed.length, new Set(listed).size, "an operation is listed twice");
});

test("every operation names a test that exists", () => {
  const page = read("docs/architecture/security-operations.md");
  const missing = rows(page, /^`\w+`$/).flatMap((cells) => {
    const named = quoted(cells.at(-1));
    return named.length === 0 ? [`${cells[0]}: none`] : named.filter((name) => !tests.has(name)).map((name) => `${cells[0]}: ${name}`);
  });
  assert.deepEqual(missing, []);
  // The rules that hold for all of them, listed above the tables.
  const above = page.split("\n").filter((line) => line.startsWith("- ")).flatMap((line) => [...line.matchAll(/\((`[^)]*)\)/g)].flatMap(([, inside]) => quoted(inside)));
  assert.ok(above.length > 0);
  assert.deepEqual(above.filter((name) => !tests.has(name)), []);
});

test("every security requirement names a test or a file that exists", () => {
  const requirements = rows(read("docs/specs/security-and-privacy.md"), /^S\d+$/);
  assert.ok(requirements.length >= 19, `only ${requirements.length} requirements were read`);
  const places = ["", "apps/desktop/src-tauri/", "apps/desktop/src/"];
  const missing = requirements.flatMap(([id, requirement, , proof]) => {
    // A requirement for something not built yet has nothing to prove it.
    if (/^Updates are verified/.test(requirement)) return [];
    const named = quoted(proof);
    if (named.length === 0) return [`${id}: names nothing`];
    return named.filter((name) => !tests.has(name) && !places.some((place) => name.includes(".") && existsSync(join(root, place + name)))).map((name) => `${id}: ${name}`);
  });
  assert.deepEqual(missing, []);
});
