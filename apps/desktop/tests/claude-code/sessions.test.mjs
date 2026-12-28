// A launch command built by the app, the conversations and usage of the
// sessions it started, and the line that continues one. The sessions talk to
// the stand-in, which chooses the token counts.
import assert from "node:assert/strict";
import path from "node:path";
import { after, before, describe, test } from "node:test";
import { startApi, textsOf } from "./lib/api.mjs";
import { ENV, claudeProgram, environment, fresh, inShell, installedHome, run, shells, standInEnvironment, startApp, windows, writeFile } from "./lib/trial.mjs";

/** Characters that every shell treats in its own way. */
const AWKWARD = 'Trial note: "two words", it\'s a&b %PATH% !x! ^y^ $HOME `z` C:\\folder\\ café';
const FIRST_MODEL = "claude-sonnet-4-5";
const SECOND_MODEL = "claude-haiku-4-5";

let app;
let home;
let env;
let project;
let extra;
let api;

const option = (name, value) => ({ id: `opt:claude:${name}`, value });
const compose = (shell, selections, positionals) => app.call("cli_compose", { environment: ENV, commandPath: [], selections, positionals, shell });
const conversations = (shell) => app.call("conversations_list", { environment: ENV, shell, limit: 50 });
const usage = () => app.call("usage_summary", { environment: ENV, days: 2 });
const sum = (replies) =>
  replies.reduce(
    (all, { usage }) => ({ input: all.input + usage.input, output: all.output + usage.output, cacheRead: all.cacheRead + usage.cacheRead, cacheWrite: all.cacheWrite + usage.cacheWrite }),
    { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 },
  );

before(async () => {
  home = await installedHome();
  project = fresh("sessions", "my project");
  extra = fresh("sessions", "more files");
  api = await startApi();
  env = environment({ home, config: fresh("sessions", "config") }, standInEnvironment(api));
  app = await startApp("sessions", env);
  await app.addProject(project);
});

// An open server would keep the trial from ending.
after(() => api.close());

describe("launch options", () => {
  for (const target of shells) {
    test(`the line built for ${target.name} is accepted, with every character in place`, async () => {
      const composed = await compose(
        target.shell,
        [
          option("--print", true),
          option("--model", FIRST_MODEL),
          option("--append-system-prompt", AWKWARD),
          option("--add-dir", [extra]),
          option("--allowedTools", ["Read", "Bash(git status)"]),
          option("--permission-mode", "plan"),
          option("--output-format", "json"),
        ],
        ["Say something short."],
      );
      const before = api.requests.length;
      const result = await inShell(target, composed.commandLine, { env, cwd: project });
      assert.equal(result.code, 0, `Claude Code does not take the line the app built:\n${composed.commandLine}\n${result.stdout}${result.stderr}`);
      assert.equal(JSON.parse(result.stdout).is_error, false, result.stdout);
      const asked = api.requests.slice(before).find((request) => request.conversation);
      assert.equal(asked.body.model, FIRST_MODEL, "The session should use the model chosen in the app.");
      const system = [asked.body.system].flat().map((block) => block.text ?? block).join("\n");
      assert.ok(system.includes(AWKWARD), `The text typed into the app should arrive unchanged through ${target.name}. The line:\n${composed.commandLine}\nThe end of what arrived:\n${system.slice(-300)}`);
      assert.ok(textsOf(asked.body).includes("Say something short."), "The prompt after a list of values should stay the prompt.");
    });
  }

  test("the arguments the app gives are accepted without a shell too", async () => {
    const composed = await compose("posix", [option("--print", true), option("--append-system-prompt", AWKWARD), option("--max-budget-usd", "5")], ["Say something short."]);
    const result = await run(claudeProgram(home), composed.argv.slice(1), { env, cwd: project });
    assert.equal(result.code, 0, `${JSON.stringify(composed.argv)}\n${result.stdout}${result.stderr}`);
  });
});

describe("conversations and usage", () => {
  let before_;

  before(async () => {
    before_ = { usage: await usage(), replies: api.replies.length, conversations: (await conversations(shells[0].shell)).total };
    // A session with a tool call, so that it has two responses, then one with another model.
    writeFile(path.join(project, "note.txt"), "A note.\n");
    api.queue.push({ tool: { name: "Read", input: { file_path: path.join(project, "note.txt") } }, usage: { input: 700, output: 30, cacheRead: 40, cacheWrite: 5 } });
    api.queue.push({ text: "Read it.", usage: { input: 800, output: 25, cacheRead: 900, cacheWrite: 0 } });
    for (const [model, prompt] of [
      [FIRST_MODEL, "Read the note."],
      [SECOND_MODEL, "Answer briefly."],
    ]) {
      const result = await run(claudeProgram(home), ["-p", prompt, "--model", model], { env, cwd: project });
      assert.equal(result.code, 0, `${result.stdout}${result.stderr}`);
    }
  });

  test("the usage counts exactly the tokens the stand-in reported", async () => {
    const now = await usage();
    assert.deepEqual(now.totals, sum(api.replies), "The app adds up the `usage` of each response in Claude Code's transcripts. It counts something else than the API reported.");
    assert.equal(now.messages, api.replies.length, "Each response should be counted once.");
    assert.ok(now.totals.cacheRead > 0 && now.totals.cacheWrite > 0);
    assert.ok([FIRST_MODEL, SECOND_MODEL].every((name) => now.models.some((model) => model.model === name)), "Both models should be counted.");
    assert.deepEqual(
      Object.fromEntries(now.models.map((model) => [model.model, model.tokens])),
      // The launch trials above used a model of their own choosing too.
      Object.fromEntries(Object.entries(Object.groupBy(api.replies, (reply) => reply.model)).map(([name, replies]) => [name, sum(replies)])),
      "The tokens should be shared out by model.",
    );
    assert.equal(now.sessions, before_.usage.sessions + 2);
    assert.deepEqual(now.projects.map((item) => item.path), [project], "The app reads the folder of a session from its transcript.");
    assert.equal(now.filesSkipped, 0);
  });

  test("the conversations are listed with their folder and model", async () => {
    const list = await conversations(shells[0].shell);
    assert.equal(list.total, before_.conversations + 2, "Each session should be one conversation.");
    assert.equal(list.unreadable, 0);
    assert.deepEqual([...new Set(list.items.map((item) => item.project))], [project]);
    assert.deepEqual(
      list.items.slice(0, 2).map((item) => item.model),
      [SECOND_MODEL, FIRST_MODEL],
      "The app reads the model of a conversation from the end of its transcript.",
    );
  });

  for (const target of shells) {
    test(`the line that continues a conversation does continue it in ${target.name}`, async () => {
      const item = (await conversations(target.shell)).items.find((found) => found.model === SECOND_MODEL);
      const before = api.requests.length;
      // Run from somewhere else: the line has to go to the folder itself.
      const result = await inShell(target, `${item.resume} -p "And once more."`, { env, cwd: extra });
      assert.equal(result.code, 0, `${item.resume}\n${result.stdout}${result.stderr}`);
      const asked = api.requests.slice(before).find((request) => request.conversation);
      assert.ok(asked && textsOf(asked.body).includes("Answer briefly."), `\`${item.resume}\` should send what was said before along with the new prompt.`);
    });
  }

  test("nothing of what was said is in the list", async () => {
    const text = JSON.stringify(await conversations(windows ? "powershell" : "posix"));
    assert.doesNotMatch(text, /Read the note|Answer briefly|Read it\./);
  });
});
