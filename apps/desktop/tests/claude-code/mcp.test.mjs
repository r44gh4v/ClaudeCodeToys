// MCP servers: added, changed, copied, checked and removed through the app, and
// read back from Claude Code's own files.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { before, describe, test } from "node:test";
import { fileURLToPath } from "node:url";
import { ENV, claudeProgram, environment, fresh, installedHome, readJson, run, startApp } from "./lib/trial.mjs";

/** Characters that a shell, a batch file or a careless quoting would change. */
const AWKWARD = ["two words", 'say "hi"', "it's", "a&b", "%PATH%", "!name!", "^up^", "C:\\folder\\", "$HOME", "café"];

let app;
let home;
let env;
let config;
let project;
let server;
let seen;

/** A stdio entry that starts the trial's server with awkward arguments and variables. */
function entry(...more) {
  const variables = Object.fromEntries(AWKWARD.map((value, index) => [`CCT_VALUE_${index}`, value]));
  return { command: process.execPath, args: [server, "answer", ...AWKWARD, ...more], env: { ...variables, CCT_SEEN: seen } };
}

const userServers = () => readJson(path.join(config, ".claude.json")).mcpServers ?? {};
/** Claude Code keeps what belongs to one person and one project under the folder, with forward slashes. */
const localServers = () => {
  const projects = readJson(path.join(config, ".claude.json")).projects ?? {};
  const wanted = project.replaceAll("\\", "/").toLowerCase();
  return Object.entries(projects).find(([folder]) => folder.toLowerCase() === wanted)?.[1].mcpServers ?? {};
};
const projectFile = () => path.join(project, ".mcp.json");
const sameEntry = (stored, wanted, message) => assert.deepEqual({ command: stored?.command, args: stored?.args, env: stored?.env }, wanted, message);
const listed = async (scope) => (await app.call("mcp_list", { environment: ENV, projectRoot: project })).servers.filter((item) => item.scope === scope).map((item) => item.name);

before(async () => {
  home = await installedHome();
  config = fresh("mcp", "config");
  env = environment({ home, config });
  project = fresh("mcp", "my project");
  const tools = fresh("mcp", "my tools");
  server = path.join(tools, "trial server.mjs");
  fs.copyFileSync(fileURLToPath(new URL("lib/mcp-server.mjs", import.meta.url)), server);
  seen = path.join(tools, "seen.json");
  app = await startApp("mcp", env);
  await app.addProject(project);
});

describe("MCP servers", () => {
  test("the names the app accepts are the names Claude Code accepts", async () => {
    for (const name of ["trial_Server-2", "my server", "dot.name", "café", 'qu"ote', "a&b", "n".repeat(65)]) {
      const problems = await app.call("mcp_check", { environment: ENV, projectRoot: null, name, scope: "user", config: { command: "node" } });
      const result = await run(claudeProgram(home), ["mcp", "add-json", name, '{"command":"node"}', "-s", "user"], { env });
      assert.equal(problems.length === 0, result.code === 0, `For the name ${JSON.stringify(name)} the app says ${JSON.stringify(problems)} and Claude Code exits ${result.code}: ${result.stdout}${result.stderr}`);
      if (result.code === 0) await run(claudeProgram(home), ["mcp", "remove", name, "-s", "user"], { env });
    }
  });

  test("a server added through the app arrives character for character", async () => {
    const added = entry();
    assert.deepEqual(await app.call("mcp_check", { environment: ENV, projectRoot: project, name: "trial-echo", scope: "user", config: added }), []);
    await app.manage(["mcp", "add-json", "trial-echo", JSON.stringify(added), "-s", "user"], project);
    sameEntry(userServers()["trial-echo"], added, "The app adds a server with `claude mcp add-json` and reads it from .claude.json. What arrived differs from what was typed.");
    assert.deepEqual(await listed("user"), ["trial-echo"]);
  });

  test("a changed server arrives character for character", async () => {
    const changed = entry("added later", 'and "quoted" & %PATH%\\');
    await app.streamed("mcp_edit", { environment: ENV, projectRoot: project, name: "trial-echo", scope: "user", command: null, args: changed.args, url: null, set: {}, remove: [] });
    sameEntry(userServers()["trial-echo"], changed, "The app changes a server by removing it and adding it with `claude mcp add-json`.");
  });

  test("the check reports a server that answers, one that does not start and one that never answers", async () => {
    await app.manage(["mcp", "add-json", "trial-missing", JSON.stringify({ command: "cct-no-such-program" }), "-s", "user"]);
    await app.manage(["mcp", "add-json", "trial-silent", JSON.stringify({ command: process.execPath, args: [server, "silent"] }), "-s", "user"]);
    fs.rmSync(seen, { force: true });
    const started = performance.now();
    const report = await app.call("mcp_check_connections", { environment: ENV, projectRoot: null, runId: null, confirmed: true });
    const took = (performance.now() - started) / 1000;
    const health = Object.fromEntries(report.servers.map((item) => [item.name, item.health]));
    const printed = report.output.map((line) => line.text).join("\n");
    assert.deepEqual(health, { "trial-echo": "connected", "trial-missing": "failed", "trial-silent": "failed" }, `The app reads \`claude mcp list\` into a state per server. It printed:\n${printed}`);
    assert.equal(report.timedOut, false, `The check should end by itself; Claude Code gives up on a silent server. It took ${took} seconds.`);
    assert.ok(took < 80, `The check took ${took} seconds.`);
    const wanted = entry("added later", 'and "quoted" & %PATH%\\');
    const atStart = readJson(seen);
    assert.deepEqual(atStart.args, wanted.args.slice(2), "Claude Code should start the server with the arguments exactly as they were typed.");
    assert.deepEqual(atStart.env, Object.fromEntries(Object.entries(wanted.env).filter(([key]) => key !== "CCT_SEEN")));
    for (const name of ["trial-missing", "trial-silent"]) await app.manage(["mcp", "remove", name, "-s", "user"]);
  });

  test("a server is copied to the project and back, and to this person's own project list", async () => {
    const stored = userServers()["trial-echo"];
    const copy = (scope, toScope) => ({ environment: ENV, projectRoot: project, name: "trial-echo", scope, toScope, toProjectRoot: project, removeSource: false });

    const plan = await app.call("mcp_plan_copy", copy("user", "project"));
    await app.save(plan.change, "mcp");
    const shared = readJson(projectFile()).mcpServers["trial-echo"];
    assert.deepEqual(shared.args, stored.args, "The arguments should reach the project's file unchanged.");
    // A value that already reads as a reference is kept as it is.
    const references = Object.entries(stored.env).map(([key, value]) => (value === "$HOME" ? value : `\${${key}}`));
    assert.deepEqual(Object.values(shared.env), references, "Values are written into a shared file as references.");

    await app.manage(["mcp", "remove", "trial-echo", "-s", "user"]);
    await app.streamed("mcp_copy", copy("project", "user"));
    sameEntry(userServers()["trial-echo"], { command: shared.command, args: shared.args, env: shared.env }, "Copying back should give Claude Code the project's entry as it is.");

    await app.streamed("mcp_copy", copy("user", "local"));
    assert.deepEqual(localServers()["trial-echo"]?.args, stored.args, "The app expects Claude Code to keep a server for one project under the project's folder in .claude.json.");
    assert.deepEqual(await listed("local"), ["trial-echo"], "The app should list what Claude Code keeps for this project.");
  });

  test("removed servers are gone for the app and for Claude Code", async () => {
    await app.manage(["mcp", "remove", "trial-echo", "-s", "user"]);
    await app.manage(["mcp", "remove", "trial-echo", "-s", "local"], project);
    await app.edit(projectFile(), [{ op: "remove", path: ["mcpServers", "trial-echo"] }], "mcp");
    assert.deepEqual((await app.call("mcp_list", { environment: ENV, projectRoot: project })).servers, []);
    assert.deepEqual(userServers(), {});
    assert.deepEqual(localServers(), {});
    const result = await run(claudeProgram(home), ["mcp", "list"], { env, cwd: project });
    assert.doesNotMatch(result.stdout, /trial-/, "`claude mcp list` still knows a server the app removed.");
  });
});
