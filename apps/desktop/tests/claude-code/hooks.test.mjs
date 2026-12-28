// Hooks: each ready-made hook the app offers for this system, added through the
// app, then a session against the stand-in in which Claude Code runs them. A
// value the app writes into the settings must reach them.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { after, before, describe, test } from "node:test";
import { hooksFor, templatesFor } from "../../src/features/hooks/templates.ts";
import { startApi } from "./lib/api.mjs";
import { ENV, claudeProgram, environment, fresh, installedHome, macos, run, standInEnvironment, startApp, windows, writeFile } from "./lib/trial.mjs";

const platform = windows ? "windows" : macos ? "macos" : "linux";
const templates = templatesFor(platform);
const notify = templates.find((template) => template.id === "notify");
const format = templates.find((template) => template.id === "format");

let app;
let home;
let env;
let config;
let project;
let tools;
let api;
let debug = "";

const settingsFile = () => path.join(config, "settings.json");

async function add(hooks) {
  const plan = await app.call("hooks_plan_add", { file: { environment: ENV, path: settingsFile() }, hooks });
  await app.save(plan, "hooks");
}

/** How Claude Code's debug output says a hook's command ended: one number per run. */
function ended(event, command) {
  return debug
    .split("\n")
    .filter((line) => line.includes(` ${event}`) && line.includes(`[${command}] finished with status `))
    .map((line) => Number(/finished with status (\d+)/.exec(line)[1]));
}

before(async () => {
  home = await installedHome();
  config = fresh("hooks", "config");
  project = fresh("hooks", "my project");
  tools = fresh("hooks", "tools");
  // Linux machines without a desktop have no notify-send; this one writes down what it was given.
  if (platform === "linux") {
    writeFile(path.join(tools, "notify-send"), `#!/bin/sh\nprintf '%s\\n' "$@" > '${path.join(tools, "notified")}'\n`);
    fs.chmodSync(path.join(tools, "notify-send"), 0o755);
  }
  api = await startApi();
  env = environment({ home, config }, standInEnvironment(api));
  const pathKey = Object.keys(env).find((key) => key.toUpperCase() === "PATH");
  env[pathKey] = [tools, env[pathKey]].join(path.delimiter);
  app = await startApp("hooks", env);
  await app.addProject(project);

  // A Prettier of the project's own, which marks what it is given.
  writeFile(
    path.join(project, "node_modules", "prettier", "bin", "prettier.cjs"),
    'const fs = require("fs");\nconst file = process.argv.at(-1);\nfs.appendFileSync(file, `// formatted ${process.argv.slice(2, -1).join(" ")}\\n`);\n',
  );

  for (const template of templates) await add(hooksFor(template));
  // The notification fires only when a person is being waited for, so the same
  // command is also run when the session stops.
  await add({ Stop: [{ hooks: [{ type: "command", command: notify.command, timeout: notify.timeout }] }] });
  await app.edit(settingsFile(), [{ op: "set", path: ["env", "CCT_TRIAL_VAR"], value: "written by the app" }], "settings");
  // Written like the ready-made one: every shell Claude Code uses takes single quotes around backticks.
  const witness = "node -e 'require(`fs`).writeFileSync(`seen.txt`, process.env.CCT_TRIAL_VAR || ``)'";
  await add({ SessionStart: [{ hooks: [{ type: "command", command: witness }] }] });

  api.queue.push({ tool: { name: "Write", input: { file_path: path.join(project, "made.js"), content: "const made = 1;\n" } } });
  const log = path.join(tools, "debug.txt");
  const result = await run(claudeProgram(home), ["-p", "Make the file.", "--permission-mode", "acceptEdits", "--debug-file", log], { env, cwd: project });
  assert.equal(result.code, 0, `A session with the hooks did not run:\n${result.stdout}${result.stderr}`);
  debug = fs.readFileSync(log, "utf8");
});

after(() => api.close());

describe("hooks", () => {
  test("Claude Code takes the file with the ready-made hooks, and the app lists them", async () => {
    const result = await run(claudeProgram(home), ["doctor"], { env, cwd: project });
    assert.doesNotMatch(result.stdout, /Invalid settings/, result.stdout);
    const listed = (await app.call("hooks_list", { environment: ENV, projectRoot: null })).hooks;
    assert.deepEqual(listed.map((hook) => hook.event).sort(), ["Notification", "PostToolUse", "SessionStart", "Stop"]);
    assert.ok(listed.every((hook) => hook.active && !hook.problem), JSON.stringify(listed));
  });

  test("the formatting hook runs Prettier on the file Claude wrote", () => {
    assert.match(
      fs.readFileSync(path.join(project, "made.js"), "utf8"),
      /\/\/ formatted --write --ignore-unknown/,
      `The ready-made hook reads \`tool_input.file_path\` from what Claude Code hands a hook, and runs after Write. Claude Code says:\n${debug.split("\n").filter((line) => line.includes("Hook")).join("\n")}`,
    );
    assert.deepEqual(ended("PostToolUse:Write", format.command), [0], "The trial reads from Claude Code's debug output that a hook ran and how it ended.");
  });

  test("the notification command is started as written and ends well", () => {
    assert.deepEqual(ended("Stop", notify.command), [0], `Claude Code should run \`${notify.command}\` in its shell. It says:\n${debug.split("\n").filter((line) => line.includes("Stop")).join("\n")}`);
    if (platform === "linux") assert.equal(fs.readFileSync(path.join(tools, "notified"), "utf8"), "Claude Code\nClaude Code needs your attention\n");
  });

  test("a variable the app wrote into the settings is in force", () => {
    assert.equal(fs.readFileSync(path.join(project, "seen.txt"), "utf8"), "written by the app", "A hook should see the variables under `env` in the settings.");
  });
});
