/**
 * Whether a commit may be released: it is part of main, and the checks that the rules of main
 * require have passed on it. The list of checks is read from those rules, so there is no second
 * list to keep up to date. `scripts/release-commit.mjs` asks GitHub and prints the answer.
 */

const PAGE = 100;

/**
 * Asks GitHub for what `judgeCommit` reads. `get` takes a path of the REST API and returns the
 * parsed answer.
 */
export function readCommit(get, repository, commit) {
  if (!/^[\w.-]+\/[\w.-]+$/.test(repository ?? "")) throw new Error(`not a repository: "${repository ?? ""}"`);
  if (!/^[0-9a-f]{6,64}$/.test(commit ?? "")) throw new Error(`not a commit: "${commit ?? ""}"`);

  const every = (path, items) => {
    const all = [];
    for (let page = 1; ; page++) {
      const found = items(get(`${path}per_page=${PAGE}&page=${page}`));
      all.push(...found);
      if (found.length < PAGE) return all;
    }
  };

  return {
    comparison: get(`repos/${repository}/compare/main...${commit}?per_page=1`),
    rules: every(`repos/${repository}/rules/branches/main?`, (answer) => answer),
    // Every try, so that a check that failed first and passed later is seen as that.
    checkRuns: every(`repos/${repository}/commits/${commit}/check-runs?filter=all&`, (answer) => answer.check_runs),
  };
}

/** The newest try of each check: by name, and by the workflow run it belongs to. */
function newestTries(checkRuns) {
  const newest = new Map();
  for (const run of checkRuns) {
    const key = `${run.check_suite?.id} ${run.name}`;
    if (!newest.has(key) || run.id > newest.get(key).id) newest.set(key, run);
  }
  return [...newest.values()];
}

const failed = (run) => run.status === "completed" && run.conclusion !== "success" && run.conclusion !== "skipped";

/**
 * Judges GitHub's answers. The commit may be released when `problems` is empty; `notes` says how
 * each required check that is in order came to be.
 */
export function judgeCommit({ comparison, rules, checkRuns }) {
  // Compared with main, a commit that main contains is behind it, or is its newest commit.
  if (comparison?.status !== "behind" && comparison?.status !== "identical") {
    return { problems: ["This commit is not part of main. Release a commit that is on main."], notes: [] };
  }

  const required = new Map();
  for (const rule of rules) {
    if (rule.type !== "required_status_checks") continue;
    for (const check of rule.parameters?.required_status_checks ?? []) required.set(`${check.integration_id} ${check.context}`, check);
  }
  if (required.size === 0) {
    return { problems: ["The rules of main require no check, so nothing shows that this commit was checked. Require them in a branch ruleset for main (Settings, Rules, Rulesets): a classic branch protection rule is not read."], notes: [] };
  }

  const problems = [];
  const notes = [];
  const newest = newestTries(checkRuns);
  // The workflow runs that hold required checks. A job that waits for others has no check run until
  // they are done, so while one of these is still going, a check can be on its way.
  const contexts = new Set([...required.values()].map((check) => check.context));
  const suites = new Set(checkRuns.filter((run) => contexts.has(run.name)).map((run) => run.check_suite?.id));
  const stillGoing = newest.some((run) => suites.has(run.check_suite?.id) && run.status !== "completed");
  for (const { context, integration_id: app } of required.values()) {
    const ofThisCheck = (run) => run.name === context && (app == null || run.app?.id === app);
    const tries = checkRuns.filter(ofThisCheck);
    const last = tries.reduce((latest, run) => (!latest || run.id > latest.id ? run : latest), null);

    if (last ? last.status !== "completed" : stillGoing) {
      problems.push(`"${context}" has not finished yet. Wait for it, then start the release again.`);
    } else if (!last) {
      problems.push(`"${context}" has not run on this commit. CI runs on the newest commit of a push to main: release that one.`);
    } else if (last.conclusion === "skipped") {
      // A check for pull requests only is skipped on main. So is one whose turn never came
      // because another job of its run failed, and that one has checked nothing.
      const beside = newest.find((run) => run.check_suite?.id === last.check_suite?.id && failed(run));
      if (beside) problems.push(`"${context}" was skipped, and "${beside.name}" did not pass in the same run, so it may never have had its turn. Fix that first.`);
      else notes.push(`"${context}" does not run for this commit.`);
    } else if (last.conclusion !== "success") {
      problems.push(`"${context}" did not pass (${last.conclusion}). Fix it, or run it again if it failed by chance, then start the release again.`);
    } else if (tries.some(failed)) {
      notes.push(`"${context}" passed on a later try.`);
    } else {
      notes.push(`"${context}" passed.`);
    }
  }
  return { problems, notes };
}
