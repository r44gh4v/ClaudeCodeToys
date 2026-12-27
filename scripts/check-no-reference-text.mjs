#!/usr/bin/env node
// Checks that no wording from the reference material has found its way into the repository.
//
// The reference folder (Anthropic's pages and real `--help` captures) lives outside the
// repository. This reads it, takes every run of words long enough to be somebody's sentence,
// and looks for each in the files git tracks. It can only run where the reference folder
// exists, so it is a check for the maintainer before publishing, not a CI job.
//
//   node scripts/check-no-reference-text.mjs [--min-words 7]

import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const reference = process.env.CCT_REFERENCE_DIR ? resolve(process.env.CCT_REFERENCE_DIR) : resolve(root, "..", "reference");
if (!existsSync(reference)) {
  console.log(`no reference folder at ${reference}; nothing to compare against`);
  process.exit(0);
}
const at = process.argv.indexOf("--min-words");
const minWords = at >= 0 ? Number(process.argv[at + 1]) : 7;

function walk(dir, found = []) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path, found);
    else if (name !== "README.md") found.push(path);
  }
  return found;
}

/**
 * The text as a list of words, with everything that is not an ordinary word replaced by a
 * break. Names of settings, flags, variables, paths and addresses are facts, not wording, and
 * a run of them must not count as a copied sentence. Case, punctuation, Markdown and line
 * wrapping do not hide one.
 */
function words(text) {
  return text.split(/\s+/).map((token) => {
    const bare = token.replace(/^[("'`*_\[<]+|[)"'`*_\]>.,;:!?]+$/g, "");
    return /^[A-Z]?[a-z]+(?:'[a-z]+)?$/.test(bare) ? bare.toLowerCase() : null;
  });
}

/** Every run of `minWords` consecutive ordinary words, with where it starts. */
function* runs(list) {
  for (let i = 0; i + minWords <= list.length; i++) {
    const run = list.slice(i, i + minWords);
    if (run.every((word) => word !== null)) yield [run.join(" "), i];
  }
}

const shingles = new Map();
for (const file of walk(reference)) {
  for (const [key] of runs(words(readFileSync(file, "utf8")))) {
    if (!shingles.has(key)) shingles.set(key, file);
  }
}

const tracked = execFileSync("git", ["ls-files"], { cwd: root, encoding: "utf8" }).split("\n").filter(Boolean);
// Not scanned: binary files and lockfiles; license texts;
// and the settings schema, which is a third party's work under an open license (JSON Schema
// Store, Apache-2.0) and is attributed in the notices. Its descriptions resemble the
// documentation because they describe the same settings.
const skip =
  /\.(png|ico|icns|lock|woff2?)$|pnpm-lock\.yaml$|^LICENSE$|\/apache-2\.0\.LICENSE\.txt$|^crates\/application\/data\/claude-code-settings\.schema\.json$/;
const hits = [];
for (const file of tracked) {
  if (skip.test(file)) continue;
  let text;
  try {
    text = readFileSync(join(root, file), "utf8");
  } catch {
    continue;
  }
  // A usage line is a command's syntax, not a sentence.
  text = text.replace(/^\s*Usage:.*$/gm, "");
  let skipUntil = -1;
  for (const [key, at] of runs(words(text))) {
    if (at >= skipUntil && shingles.has(key)) {
      hits.push({ file, phrase: key, from: shingles.get(key) });
      skipUntil = at + minWords;
    }
  }
}

if (hits.length === 0) {
  console.log(`no reference wording found: ${shingles.size} phrases of ${minWords} words checked against ${tracked.length} tracked files`);
  process.exit(0);
}
const byFile = Map.groupBy(hits, (hit) => hit.file);
for (const [file, list] of byFile) {
  console.log(`\n${file} (${list.length})`);
  for (const hit of list.slice(0, process.env.CCT_SHOW_ALL ? 999 : 8)) console.log(`  "${hit.phrase}"`);
  if (list.length > 8) console.log(`  … and ${list.length - 8} more`);
}
console.log(`\n${hits.length} phrase${hits.length === 1 ? "" : "s"} of ${minWords} words also appear in the reference material. Rewrite them, or confirm they are coincidence.`);
process.exit(1);
