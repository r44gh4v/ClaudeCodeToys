// Finding Claude Code, reading what it offers, and asking about the sign-in.
import assert from "node:assert/strict";
import { before, describe, test } from "node:test";
import { ENV, MADE_UP_KEY, claudeProgram, environment, fresh, installedHome, run, startApp, versionOf } from "./lib/trial.mjs";

let app;
let home;
let env;

before(async () => {
  home = await installedHome();
  env = environment({ home, config: fresh("finding", "config") });
  app = await startApp("finding", env);
});

describe("finding Claude Code", () => {
  test("the app finds what the official installer made, and its version", async () => {
    const status = await app.call("environment_status", { environment: ENV, refresh: false });
    const active = status.installations.find((installation) => installation.active);
    assert.ok(active, `The app looks in ~/.local/bin and on the PATH for Claude Code. It found: ${JSON.stringify(status.installations)}`);
    assert.equal(active.path.toLowerCase(), claudeProgram(home).toLowerCase(), "The active installation should be the one the official installer made.");
    assert.equal(active.version, await versionOf(home, env), "The app reads the version from `claude --version`.");
    assert.equal(active.method, "native", `The app recognises the official installer by where the program lies (${active.resolvedPath ?? active.path}).`);
  });

  test("the help of the program and its subcommands is read and understood", async () => {
    const view = await app.call("registry_refresh", { environment: ENV, refresh: true });
    const warnings = view.notes.filter((note) => note.source === "cli-help" && note.level === "warning").map((note) => note.message);
    const unread = view.entries.flatMap((entry) => (entry.raw?.unparsed ?? []).map((line) => `${entry.name}: ${line}`));
    assert.deepEqual({ warnings, unread }, { warnings: [], unread: [] }, "The app reads every command's `--help`. Some of it is laid out in a way it does not understand any more.");
    const fromHelp = (entry) => entry.sources.some((source) => source.kind === "cli-help");
    const options = view.entries.filter((entry) => entry.kind === "cli-option" && fromHelp(entry));
    assert.ok(options.length > 80, `The app found only ${options.length} options in the help of Claude Code.`);
    // Of a flag named only in a usage line the help says nothing, and the app says so.
    const odd = options.filter((entry) => !entry.name.startsWith("-") || !entry.value?.valueType?.type || entry.value.valueType.type === "unknown" || (!entry.understood && !entry.raw.fromUsageOnly));
    assert.deepEqual(
      odd.map((entry) => `${entry.commandPath.join(" ")} ${entry.name}: ${entry.raw?.term}`),
      [],
      "Every option in the help should come out with a name, a type and values. These are written in a way the app does not understand.",
    );
    const root = new Map(options.filter((entry) => entry.commandPath.length === 0).map((entry) => [entry.name, entry]));
    for (const [name, type] of Object.entries({ "--print": "boolean", "--model": "string", "--output-format": "enum", "--allowedTools": "list", "--add-dir": "list" })) {
      assert.equal(root.get(name)?.value.valueType.type, type, `The app expects \`claude --help\` to describe ${name} as ${type}.`);
    }
    assert.ok(root.get("--output-format").value.accepted.some((value) => value.value === "json"), "The app reads the choices of an option from the help.");
    const commands = new Set(view.entries.filter((entry) => entry.kind === "cli-command" && fromHelp(entry)).map((entry) => entry.name));
    for (const command of ["claude mcp add-json", "claude mcp remove", "claude mcp list", "claude plugin install", "claude plugin marketplace add", "claude auth status"]) {
      assert.ok(commands.has(command), `The app runs \`${command}\`, which the help of Claude Code no longer leads to.`);
    }
  });

  test("looking again reports no change", async () => {
    const first = await app.call("registry_refresh", { environment: ENV, refresh: true });
    const second = await app.call("registry_refresh", { environment: ENV, refresh: true });
    assert.deepEqual(await app.call("registry_changes", { environment: ENV, refresh: false }), [], "Two readings of the same Claude Code should not differ.");
    const names = (view) => view.entries.map((entry) => `${entry.id} ${entry.value?.valueType?.type ?? ""}`).sort();
    assert.deepEqual(names(second), names(first), "Two readings of the same Claude Code should give the same list.");
  });
});

describe("sign-in check", () => {
  const askClaude = async (variables) => {
    const result = await run(claudeProgram(home), ["auth", "status"], { env: variables });
    return JSON.parse(result.stdout);
  };

  test("not signed in is reported, and nothing about an account", async () => {
    const answer = await app.call("claude_auth_status", { environment: ENV, refresh: false });
    assert.deepEqual(answer, { signedIn: false, method: null }, "The app reads `loggedIn` and `authMethod` from the JSON of `claude auth status`.");
  });

  test("with a key in the environment it says what Claude Code says", async () => {
    const variables = { ...env, ANTHROPIC_API_KEY: MADE_UP_KEY };
    const keyed = await startApp("finding-key", variables);
    const said = await askClaude(variables);
    assert.equal(typeof said.loggedIn, "boolean", "The app reads `loggedIn` from the JSON of `claude auth status`.");
    assert.equal(typeof said.authMethod, "string", "The app reads `authMethod` from the JSON of `claude auth status`.");
    const answer = await keyed.call("claude_auth_status", { environment: ENV, refresh: false });
    assert.deepEqual(answer, { signedIn: said.loggedIn, method: said.authMethod }, "The app passes on whether Claude Code is signed in and how, and nothing else.");
    assert.ok(!JSON.stringify(answer).includes(MADE_UP_KEY.slice(-12)), "No part of the key may appear in the answer.");
  });
});
