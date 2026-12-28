import assert from "node:assert/strict";
import { test } from "node:test";

import { judgeCommit, readCommit } from "./release-commit.mjs";

// Made-up answers in the shape of GitHub's REST API.
const rules = (...contexts) => [
  { type: "deletion" },
  { type: "required_status_checks", parameters: { required_status_checks: contexts.map((context) => (typeof context === "string" ? { context } : context)) } },
];
let next = 0;
const run = (name, conclusion = "success", { suite = 1, status = conclusion ? "completed" : "in_progress", app = 15368, id = ++next } = {}) => ({
  id,
  name,
  status,
  conclusion,
  app: { id: app },
  check_suite: { id: suite },
});
const onMain = { status: "identical" };
const judge = (checkRuns, { comparison = onMain, required = rules("Tests", "Signed off") } = {}) => judgeCommit({ comparison, rules: required, checkRuns });
// What a push to main leaves: the check of pull requests is there, skipped.
const passed = () => [run("Tests"), run("Signed off", "skipped")];

test("a commit of main whose checks passed is ready, whether or not it is the newest", () => {
  for (const status of ["identical", "behind"]) {
    const verdict = judge(passed(), { comparison: { status } });
    assert.deepEqual(verdict.problems, []);
    assert.equal(verdict.notes.length, 2);
  }
});

test("a commit that is not part of main is refused, checks or not", () => {
  for (const status of ["ahead", "diverged", undefined]) {
    const { problems } = judge(passed(), { comparison: { status } });
    assert.equal(problems.length, 1);
    assert.match(problems[0], /not part of main/);
  }
});

test("a required check that never ran is refused as missing", () => {
  const { problems } = judge([run("Signed off", "skipped"), run("Something else")]);
  assert.equal(problems.length, 1);
  assert.match(problems[0], /"Tests" has not run on this commit/);
});

test("a required check that is not finished is refused as not finished", () => {
  for (const status of ["queued", "in_progress", "waiting", "pending"]) {
    const { problems } = judge([run("Tests", null, { status }), run("Signed off", "skipped")]);
    assert.match(problems.join("\n"), /"Tests" has not finished yet/);
  }
});

// A job that waits for others reports nothing until they are done.
test("a required check that has not reported while its run is still going is not finished", () => {
  const { problems } = judge([run("Signed off", "skipped", { suite: 3 }), run("Part 2", null, { suite: 3 })]);
  assert.equal(problems.length, 1);
  assert.match(problems[0], /"Tests" has not finished yet/);
  // What runs in another workflow, the release itself among them, says nothing about it.
  const elsewhere = judge([run("Signed off", "skipped", { suite: 3 }), run("This release", null, { suite: 8 })]);
  assert.match(elsewhere.problems.join("\n"), /"Tests" has not run on this commit/);
});

test("a required check that did not succeed is refused, and says how it ended", () => {
  for (const conclusion of ["failure", "cancelled", "timed_out", "action_required", "neutral", "stale", "startup_failure"]) {
    const { problems } = judge([run("Tests", conclusion), run("Signed off", "skipped")]);
    assert.match(problems.join("\n"), new RegExp(`"Tests" did not pass \\(${conclusion}\\)`));
  }
});

test("a check that passed on a later try counts, and is named as such", () => {
  const verdict = judge([run("Tests", "failure"), run("Tests"), run("Signed off", "skipped")]);
  assert.deepEqual(verdict.problems, []);
  assert.match(verdict.notes.join("\n"), /"Tests" passed on a later try/);
});

test("the latest try decides, in whatever order the tries are listed", () => {
  const worse = [run("Tests"), run("Tests", "failure"), run("Signed off", "skipped")];
  for (const checkRuns of [worse, [...worse].reverse()]) {
    assert.match(judge(checkRuns).problems.join("\n"), /"Tests" did not pass \(failure\)/);
  }
});

test("a skipped check is left out only when nothing failed beside it", () => {
  // Skipped because a job it waits for failed: it never had its turn.
  const { problems } = judge([run("Tests"), run("Build", "failure", { suite: 7 }), run("Signed off", "skipped", { suite: 7 })]);
  assert.equal(problems.length, 1);
  assert.match(problems[0], /"Signed off" was skipped, and "Build" did not pass in the same run/);
});

test("what failed in another run, or passed when tried again, does not count against a skipped check", () => {
  const elsewhere = [run("Tests"), run("Trials", "failure", { suite: 9 }), run("Signed off", "skipped")];
  assert.deepEqual(judge(elsewhere).problems, []);
  const again = [run("Tests"), run("Build", "failure"), run("Build"), run("Signed off", "skipped")];
  assert.deepEqual(judge(again).problems, []);
});

test("a rule that names the app behind a check is not satisfied by another app's", () => {
  const required = rules({ context: "Tests", integration_id: 15368 });
  assert.deepEqual(judge([run("Tests")], { required }).problems, []);
  assert.match(judge([run("Tests", "success", { app: 1 })], { required }).problems.join("\n"), /has not run/);
});

test("every required check of every rule set is asked for", () => {
  const required = [...rules("Tests"), ...rules("Lint")];
  const { problems } = judge([run("Tests")], { required });
  assert.equal(problems.length, 1);
  assert.match(problems[0], /"Lint"/);
});

test("rules that require no check are not taken as nothing to pass", () => {
  for (const required of [[], [{ type: "deletion" }], rules()]) {
    assert.match(judge(passed(), { required }).problems.join("\n"), /require no check/);
  }
});

// GitHub's answer about the rules of a branch holds rulesets only, so whoever set the other kind has to be told.
test("the refusal for no required check says where the checks have to be set", () => {
  const said = judge(passed(), { required: [] }).problems.join("\n");
  assert.match(said, /ruleset for main/);
  assert.match(said, /classic branch protection rule is not read/);
});

test("GitHub is asked for every page of the rules and the check runs", () => {
  const asked = [];
  const many = Array.from({ length: 130 }, (_, at) => run(`Check ${at}`));
  const page = (path) => Number(new URL(path, "https://example.invalid/").searchParams.get("page"));
  const answers = readCommit(
    (path) => {
      asked.push(path);
      if (path.includes("/compare/")) return { status: "behind" };
      const slice = (all) => all.slice((page(path) - 1) * 100, page(path) * 100);
      if (path.includes("/rules/")) return slice(rules("Tests"));
      return { total_count: many.length, check_runs: slice(many) };
    },
    "owner/name",
    "abc123",
  );
  assert.equal(answers.checkRuns.length, 130);
  assert.deepEqual(answers.comparison, { status: "behind" });
  assert.deepEqual(answers.rules, rules("Tests"));
  assert.deepEqual(asked, [
    "repos/owner/name/compare/main...abc123?per_page=1",
    "repos/owner/name/rules/branches/main?per_page=100&page=1",
    "repos/owner/name/commits/abc123/check-runs?filter=all&per_page=100&page=1",
    "repos/owner/name/commits/abc123/check-runs?filter=all&per_page=100&page=2",
  ]);
});

test("a repository or commit that is not one is refused before anything is asked", () => {
  const never = () => assert.fail("asked GitHub");
  assert.throws(() => readCommit(never, "owner/name/../other", "abc123"), /repository/);
  assert.throws(() => readCommit(never, undefined, "abc123"), /repository/);
  assert.throws(() => readCommit(never, "owner/name", ""), /commit/);
  assert.throws(() => readCommit(never, "owner/name", "main"), /commit/);
});
