// Settings written by the app: Claude Code must take them without a complaint.
// `claude doctor` lists the settings it could not use.
import assert from "node:assert/strict";
import path from "node:path";
import { before, describe, test } from "node:test";
import { ENV, claudeProgram, environment, fresh, installedHome, run, startApp, writeFile } from "./lib/trial.mjs";

let home;
let project;

before(async () => {
  home = await installedHome();
  project = fresh("settings", "project");
});

/** What Claude Code says is wrong with the settings it reads, or "". */
async function complaints(config) {
  const result = await run(claudeProgram(home), ["doctor"], { env: environment({ home, config }), cwd: project });
  assert.equal(result.code, 0, `\`claude doctor\` failed:\n${result.stdout}${result.stderr}`);
  return /^Invalid settings\r?\n((?:[ \t]*-.*\r?\n)+)/m.exec(result.stdout)?.[1].trim() ?? "";
}

/** A throwaway configuration with the app running on it. */
async function setUp(name) {
  const config = fresh("settings", name);
  const app = await startApp(`settings-${name}`, environment({ home, config }));
  const view = await app.call("registry_get", { environment: ENV, kinds: ["setting"] });
  // What the Settings page offers to change in the person's own settings.
  const offered = view.entries.filter((entry) => !entry.globalConfig && (entry.scopes.length === 0 || entry.scopes.includes("user")));
  return { app, config, offered, file: path.join(config, "settings.json") };
}

const set = (name, value) => ({ op: "set", path: name.split("."), value });
/** What a form must save along with a field, as the app says when it refuses the field alone. */
const COMPANIONS = {
  "fileSuggestion.type": set("fileSuggestion.command", "node --version"),
  "spinnerVerbs.mode": set("spinnerVerbs.verbs", ["Trying"]),
  "statusLine.type": set("statusLine.command", "node --version"),
};

/** The objects in `NEEDED_TOGETHER` (crates/application/src/values.rs), each without one thing it needs. */
const INCOMPLETE = [
  { fileSuggestion: { type: "command" } },
  { sandbox: { ripgrep: { args: [] } } },
  { spinnerVerbs: { mode: "append" } },
  { spinnerVerbs: { verbs: ["Trying"] } },
  { statusLine: { command: "node --version" } },
  { statusLine: { type: "command" } },
];

/** Permission rules of many shapes, some of which Claude Code leaves out. */
const RULES = [
  ...["Bash", "Bash(*)", "Bash(npm run *)", "Bash(npm:*)", "Bash(*:*)", "PowerShell(:*)", "Read(./.env)", "Edit(src/**)", "Edit(a:b)", "Grep(a:*)"],
  ...["Agent(Explore)", "Skill", "WebSearch(*)", "WebFetch", "WebFetch(*)", "WebFetch(domain:*)", "WebFetch(domain:docs.rs)"],
  ...["mcp__a__b", "mcp__a__*", "mcp__a__get_*", "mcp__a__b__*", "mcp__a__b(x:y)", "mcp__a__b(x:*)", "Trial", "_X"],
  ...["bash", "trial", "b*", "Bash()", "Bash(:*)", "Read(a:*)", "Edit(a:*)", "Write(a:*)", "Glob(a:*)", "NotebookEdit(a:*)", "WebSearch(a?)"],
  ...["WebSearch(**)", "WebFetch(example.com)", "WebFetch(https://example.com)", "WebFetch(**)", "Bash(ls) x", "Bash(ls) "],
  ...["mcp__a(x:y)", "mcp__a__*(x:y)", "mcp__a__b(*)", "mcp__a__b(x:)", "mcp__a__b(xy)", "mcp__a__b()"],
  ...["*", "**", "B*", "*__x", "mcp__*", "mcp__a*", "mcp__a*__b"],
];

const shape = (type) => (type.item ? `${type.type} of ${shape(type.item)}` : type.value ? `${type.type} of ${shape(type.value)}` : type.type);

/** One setting of each kind the app offers, and a value for it. */
const SAMPLES = {
  boolean: ["prefersReducedMotion", true],
  string: ["language", "english"],
  number: ["feedbackSurveyRate", 0.5],
  integer: ["cleanupPeriodDays", 40],
  enum: ["editorMode", "vim"],
  unknown: ["taskOutputMaxChars", 10000],
  object: ["statusLine", { type: "command", command: "node --version" }],
  "list of string": ["companyAnnouncements", ["From the trial"]],
  "list of enum": ["sandbox.enabledPlatforms", ["linux"]],
  "list of object": ["deniedMcpServers", [{ serverName: "cct-never" }]],
  "map of string": ["env", { CCT_TRIAL_VAR: "written by the app" }],
  "map of boolean": ["enabledPlugins", { "none@nowhere": false }],
  "map of enum": ["skillOverrides", { "cct-no-skill": "off" }],
  "map of list of string": ["sandbox.ignoreViolations", { "cct-command": ["/tmp/cct"] }],
  "map of object": ["extraKnownMarketplaces", { "cct-settings": { source: { source: "github", repo: "example/none" } } }],
  "map of unknown": ["modelSettings", { "claude-sonnet-4-5": {} }],
};

describe("settings", () => {
  test("Claude Code names a setting it cannot use", async () => {
    const config = fresh("settings", "broken");
    writeFile(path.join(config, "settings.json"), { cleanupPeriodDays: "soon" });
    assert.match(await complaints(config), /cleanupPeriodDays/, "These trials learn from `claude doctor` whether Claude Code accepts a settings file. It no longer says so there.");
  });

  test("a file with one value of every kind the app offers is accepted", async () => {
    const { app, config, offered, file } = await setUp("kinds");
    const kinds = new Set(offered.map((entry) => shape(entry.value?.valueType ?? { type: "unknown" })));
    assert.deepEqual([...kinds].filter((kind) => !(kind in SAMPLES)), [], "The app offers a kind of setting this trial has no example of. Add one.");
    for (const [kind, [name]] of Object.entries(SAMPLES)) {
      const entry = offered.find((item) => item.name === name);
      assert.equal(entry && shape(entry.value.valueType), kind, `The app should offer ${name} as ${kind}.`);
    }
    await app.edit(file, Object.values(SAMPLES).map(([name, value]) => set(name, value)), "settings");
    assert.equal(await complaints(config), "", "Claude Code rejects a value the app let through.");
  });

  test("every switch and every choice the app offers is accepted", async () => {
    const { app, config, offered, file } = await setUp("choices");
    const choosable = offered.filter((entry) => ["boolean", "enum"].includes(entry.value?.valueType.type));
    const values = (entry) => (entry.value.valueType.type === "boolean" ? [true, false] : entry.value.accepted.map((accepted) => accepted.value).filter((value) => !value.includes("<")));
    assert.ok(choosable.length > 100, `Only ${choosable.length} switches and choices are offered.`);
    const rounds = Math.max(...choosable.map((entry) => values(entry).length));
    const rejected = [];
    for (let round = 0; round < rounds; round += 1) {
      const edits = choosable.filter((entry) => round < values(entry).length).map((entry) => set(entry.name, values(entry)[round]));
      await app.edit(file, [...edits, ...edits.map((edit) => COMPANIONS[edit.path.join(".")]).filter(Boolean)], "settings");
      const said = await complaints(config);
      if (said) rejected.push(`round ${round + 1}: ${said}`);
    }
    assert.deepEqual(rejected, [], "Claude Code rejects values that the app offers.");
  });

  test("the app refuses an object that Claude Code would reject for what it lacks", async () => {
    const { app, config, file } = await setUp("incomplete");
    for (const wanted of INCOMPLETE) {
      writeFile(file, wanted);
      assert.notEqual(await complaints(config), "", `Claude Code now takes ${JSON.stringify(wanted)}, so the app need not refuse it: see NEEDED_TOGETHER in values.rs.`);
      writeFile(file, {});
      const state = await app.call("config_read", { environment: ENV, path: file });
      const edits = Object.entries(wanted).map(([name, value]) => set(name, value));
      const preview = await app.call("config_preview", { file: state.file, baseRevision: state.revision ?? null, change: { kind: "jsonEdits", edits } });
      assert.equal(preview.problems.length, 1, `The app should refuse ${JSON.stringify(wanted)}. It said: ${JSON.stringify(preview.problems)}`);
    }
  });

  test("one field of an object, saved alone, is refused by the app or accepted by Claude Code", async () => {
    const { app, config, offered, file } = await setUp("fields");
    const sample = ({ name, value }) => {
      // A list of permission rules takes rules, not any word.
      const choice = value.accepted.map((accepted) => accepted.value).find((item) => !item.includes("<")) ?? (name.startsWith("permissions.") ? "Read(./trial)" : undefined);
      const of = (type) => {
        if (type.type === "list") return of(type.item) === undefined ? undefined : [of(type.item)];
        return { boolean: true, string: choice ?? "trial", enum: choice, number: 1, integer: 1 }[type.type];
      };
      return of(value.valueType);
    };
    // A field of each object in turn, each time into an empty file.
    const objects = Map.groupBy(
      offered.filter((entry) => entry.name.includes(".") && entry.value && sample(entry) !== undefined),
      (entry) => entry.name.split(".")[0],
    );
    assert.ok(objects.size > 3, "The app offers the fields of objects such as `permissions` one by one.");
    const rejected = [];
    for (let round = 0; [...objects.values()].some((fields) => round < fields.length); round += 1) {
      writeFile(file, {});
      const state = await app.call("config_read", { environment: ENV, path: file });
      const accepted = [];
      for (const fields of objects.values()) {
        if (round >= fields.length) continue;
        const edit = set(fields[round].name, sample(fields[round]));
        const request = { file: state.file, baseRevision: state.revision ?? null, change: { kind: "jsonEdits", edits: [edit] } };
        if ((await app.call("config_preview", request)).problems.length === 0) accepted.push(edit);
      }
      if (accepted.length === 0) continue;
      await app.edit(file, accepted, "settings");
      const said = await complaints(config);
      if (said) rejected.push(said);
    }
    assert.deepEqual(rejected, [], "Claude Code rejects a settings file over a field the app saves on its own: add what it needs to NEEDED_TOGETHER in values.rs.");
  });

  test("the app and Claude Code agree which permission rules are left out", async () => {
    const { app, config, file } = await setUp("rules");
    for (const list of ["allow", "ask", "deny"]) {
      writeFile(file, { permissions: { [list]: RULES } });
      const skipped = [...(await complaints(config)).matchAll(/Invalid permission rule "(.*?)" was skipped/g)].map((match) => match[1]);
      const reports = await app.call("permissions_explain", { rules: RULES.map((rule) => ({ rule, list })) });
      const invalid = RULES.filter((_, index) => !reports[index].analysis.valid);
      assert.deepEqual(invalid, RULES.filter((rule) => skipped.includes(rule)), `The rules the app calls not valid are not the ones Claude Code skips in "${list}".`);
    }
  });
});
