#!/usr/bin/env node
/**
 * Refuses a release of a commit that is not part of main, or whose checks have not passed there.
 * The release workflow runs it before anything else:
 *
 *   GITHUB_REPOSITORY=<owner>/<name> GITHUB_SHA=<full commit> node scripts/release-commit.mjs
 *
 * It asks with GitHub's `gh` program, which needs to be signed in (in a workflow: GH_TOKEN), and
 * changes nothing. The rules it applies are in lib/release-commit.mjs.
 */
import { execFileSync } from "node:child_process";

import { judgeCommit, readCommit } from "./lib/release-commit.mjs";

const get = (path) => JSON.parse(execFileSync("gh", ["api", path], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "inherit"] }));

let verdict;
try {
  verdict = judgeCommit(readCommit(get, process.env.GITHUB_REPOSITORY, process.env.GITHUB_SHA));
} catch (error) {
  // Not knowing is not the same as passing.
  console.error(`::error::The commit could not be checked, so nothing is released: ${error.message}`);
  process.exit(1);
}

for (const note of verdict.notes) console.log(note);
for (const problem of verdict.problems) console.error(`::error::${problem}`);
if (verdict.problems.length > 0) process.exit(1);
console.log("This commit is on main and passed the checks main requires.");
