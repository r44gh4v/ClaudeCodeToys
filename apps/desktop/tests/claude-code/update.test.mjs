// Updating: an older version installed by the official installer, then brought
// up to date by the app.
import assert from "node:assert/strict";
import { before, describe, test } from "node:test";
import { ENV, environment, fresh, install, installedHome, startApp, versionOf } from "./lib/trial.mjs";

const newer = (a, b) => a.localeCompare(b, "en", { numeric: true }) > 0;

/** A version published shortly before `current`. Releases are listed where the npm package is. */
async function olderThan(current) {
  const response = await fetch("https://registry.npmjs.org/@anthropic-ai/claude-code", { headers: { accept: "application/vnd.npm.install-v1+json" } });
  assert.ok(response.ok, `The list of releases could not be read (${response.status}).`);
  const released = Object.keys((await response.json()).versions)
    .filter((version) => /^\d+\.\d+\.\d+$/.test(version) && newer(current, version))
    .sort((a, b) => (newer(a, b) ? 1 : -1));
  const older = released.at(-3);
  assert.ok(older, `No release before ${current} is listed.`);
  return older;
}

let home;
let env;
let app;
let older;

before(async () => {
  const current = await installedHome();
  const latest = await versionOf(current, environment({ home: current, config: fresh("update", "current-config") }));
  older = await olderThan(latest);
  home = fresh("update", "home");
  const dirs = { home, config: fresh("update", "config") };
  await install(dirs, older);
  env = environment(dirs);
  app = await startApp("update", env);
});

describe("updating", () => {
  test("the app updates Claude Code, shows what it says and notices the new version", async () => {
    const status = () => app.call("environment_status", { environment: ENV, refresh: false });
    assert.equal((await status()).activeVersion, older, "The installer takes a version to install.");

    const events = await app.streamed("claude_update", { environment: ENV });
    const lines = events.filter((event) => event.type === "stdout" || event.type === "stderr");
    assert.ok(lines.length >= 2, `The output of \`claude update\` should arrive line by line. It was: ${JSON.stringify(events)}`);
    // The update says something before it downloads, so lines that are passed
    // on as they come are here well before it ends.
    const early = events.at(-1).at - lines[0].at;
    assert.ok(early > 200, `The app should pass the output on as it comes. The first line arrived only ${Math.round(early)} ms before the end.`);
    assert.ok(lines.every((event) => !event.line.includes("\n")), "Each event should be one line.");

    const after = await versionOf(home, env);
    assert.ok(newer(after, older), `After the update the version is ${after}, and it was ${older}:\n${lines.map((event) => event.line).join("\n")}`);
    assert.equal((await status()).activeVersion, after, "The app should look again after an update.");
  });
});
