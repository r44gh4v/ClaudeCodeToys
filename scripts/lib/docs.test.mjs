import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { anchors, boldNames, brokenLinks, interfaceStrings, linkTargets, unknownNames } from "./docs.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");

/** Files git tracks or would add, so that a page not committed yet is checked too. */
function repositoryFiles() {
  const listed = execFileSync("git", ["ls-files", "-z", "--cached", "--others", "--exclude-standard"], { cwd: root, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  // A file removed but not committed yet is still listed.
  return listed.split("\0").filter((file) => file && existsSync(join(root, file)));
}

const read = (file) => [file, readFileSync(join(root, file), "utf8")];

test("links are read from text, not from code", () => {
  const markdown = "[a](one.md) ![b](two.png \"t\") [c]: three.md\n\n[d]: four.md\n\n`[e](no.md)`\n\n```\n[f](no.md)\n```\n[g](<five.md>)";
  assert.deepEqual(linkTargets(markdown).sort(), ["five.md", "four.md", "one.md", "two.png"]);
});

test("headings are named the way GitHub names them", () => {
  const markdown = "# Start here\n## What it *never* does\n## What it never does\n### `.env` files, and [links](x.md)\n```\n# not a heading\n```";
  assert.deepEqual([...anchors(markdown)], ["start-here", "what-it-never-does", "what-it-never-does-1", "env-files-and-links"]);
});

test("a link to a file or a heading that is not there is reported", () => {
  const files = new Map([
    ["docs/guide/a.md", "# A\n[ok](b.md#in-b) [up](../../LICENSE) [here](#a) [web](https://example.com/x.md)\n[gone](c.md) [wrong](b.md#other) [out](../../../x.md)"],
    ["docs/guide/b.md", "## In B"],
  ]);
  const exists = (path) => files.has(path) || path === "LICENSE";
  assert.deepEqual(brokenLinks(files, exists), [
    "docs/guide/a.md: c.md (no such file)",
    "docs/guide/a.md: b.md#other (no such heading)",
    "docs/guide/a.md: ../../../x.md (no such file)",
  ]);
});

test("a name in bold has to be on screen somewhere", () => {
  const source = `<!-- Purge everything -->
    <script>
      // "Purge all" was the old name.
      const label = batch ? "Undo all" : 'Restore';
    </script>
    <Button onclick={() => remove(1)}><Eraser /> Delete history…</Button>
    <h2>
      Recent changes
    </h2>
    <script>const labels = { skill: { noun: "skill" } };</script>
    <p>Claude's files</p> <Button title='Say "hi"'>{\`Copy \${name}\`}</Button> <Button title="Copy or move">x</Button>`;
  const strings = interfaceStrings([source]);
  const page = new Map([["g.md", "**Undo all**, **Restore**, **Delete history**, **Recent\nchanges**, **Purge everything**, **Purge all**, **Delete**, **New skill**, **Create skill**, **Copy or move**, `**code**`"]]);
  assert.deepEqual(boldNames(page.get("g.md")).length, 10);
  assert.deepEqual(unknownNames(page, strings), ["g.md: **Purge everything**", "g.md: **Purge all**", "g.md: **Delete**"]);
});

test("every link in the repository's documents leads somewhere", () => {
  const all = repositoryFiles();
  // Test input holds made-up pages, whose links are part of what is being tested.
  const documents = new Map(all.filter((file) => file.endsWith(".md") && !file.startsWith("tests/fixtures/")).map(read));
  assert.ok(documents.has("docs/guide/README.md"), "the guide's start page is missing");
  assert.deepEqual(brokenLinks(documents, (path) => existsSync(join(root, path))), []);
});

test("the start page of the guide leads to every other page of it", () => {
  const pages = repositoryFiles().filter((file) => file.startsWith("docs/guide/") && file.endsWith(".md"));
  const linked = new Set(linkTargets(read("docs/guide/README.md")[1]).map((target) => `docs/guide/${target.split("#")[0]}`));
  assert.deepEqual(
    pages.filter((page) => page !== "docs/guide/README.md" && !linked.has(page)),
    [],
  );
});

test("the pages and buttons the guide names in bold are in the interface", () => {
  const all = repositoryFiles();
  const source = all.filter((file) => /^apps\/desktop\/src\/.*\.(svelte|ts)$/.test(file) && !/\.(test|harness)\.|\/generated\//.test(file));
  const guide = new Map(all.filter((file) => file.startsWith("docs/guide/") && file.endsWith(".md")).map(read));
  assert.deepEqual(unknownNames(guide, interfaceStrings(source.map((file) => read(file)[1]))), []);
});
