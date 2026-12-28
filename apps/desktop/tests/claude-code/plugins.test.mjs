// Plugins: a marketplace made here, added, installed from, switched off and on,
// updated and removed through the app. After every step the app's lists agree
// with `claude plugin list`.
import assert from "node:assert/strict";
import path from "node:path";
import { before, describe, test } from "node:test";
import { ENV, claudeProgram, environment, fresh, installedHome, run, startApp, writeFile } from "./lib/trial.mjs";

const MARKET = "cct-trial";
const PLUGIN = "trial-kit";
const ID = `${PLUGIN}@${MARKET}`;

let app;
let home;
let env;
let config;
let market;

/** The marketplace and its one plugin, with a skill and a hook, at `version`. */
function publish(version) {
  const plugin = path.join(market, "plugins", PLUGIN);
  writeFile(path.join(market, ".claude-plugin", "marketplace.json"), {
    name: MARKET,
    owner: { name: "Trial" },
    plugins: [{ name: PLUGIN, source: `./plugins/${PLUGIN}`, description: "Made for a trial." }],
  });
  writeFile(path.join(plugin, ".claude-plugin", "plugin.json"), { name: PLUGIN, version, description: "Made for a trial." });
  writeFile(path.join(plugin, "skills", "trial-skill", "SKILL.md"), "---\nname: trial-skill\ndescription: Made for a trial.\n---\n\nSay hello.\n");
  writeFile(path.join(plugin, "hooks", "hooks.json"), { hooks: { SessionStart: [{ hooks: [{ type: "command", command: "node --version" }] }] } });
}

const claudeJson = async (...args) => {
  const result = await run(claudeProgram(home), [...args, "--json"], { env });
  assert.equal(result.code, 0, `The app relies on \`claude ${args.join(" ")}\`:\n${result.stdout}${result.stderr}`);
  return JSON.parse(result.stdout);
};

/** What the app lists and what Claude Code lists, in the same terms. They must be the same. */
async function agreed(step) {
  const ours = await app.call("plugins_list", { environment: ENV, projectRoot: null });
  const theirs = await claudeJson("plugin", "list");
  const marketplaces = await claudeJson("plugin", "marketplace", "list");
  assert.deepEqual(
    ours.plugins.map(({ id, version, enabled }) => ({ id, version, enabled: enabled !== false })),
    // The plugins built into Claude Code are part of the program, and the app does not list them.
    theirs.filter((plugin) => !plugin.id.endsWith("@builtin")).map(({ id, version, enabled }) => ({ id, version, enabled })),
    `${step}: the app reads Claude Code's plugin records; they no longer match \`claude plugin list\`.`,
  );
  assert.deepEqual(
    ours.marketplaces.map((item) => item.name).sort(),
    marketplaces.map((item) => item.name).sort(),
    `${step}: the app's marketplaces no longer match \`claude plugin marketplace list\`.`,
  );
  return ours;
}

const skills = async () => (await app.call("docs_list", { environment: ENV, projectRoot: null, kinds: ["skill"] })).items.filter((item) => item.owner === "plugin").map((item) => item.name);
const hooks = async () => (await app.call("hooks_list", { environment: ENV, projectRoot: null })).hooks.filter((hook) => hook.source === "plugin").map((hook) => `${hook.origin} ${hook.event} ${hook.active}`);
/** The Plugins page switches a plugin in the settings file. */
const turn = (enabled) => app.edit(path.join(config, "settings.json"), [{ op: "set", path: ["enabledPlugins", ID], value: enabled }], "plugins");

before(async () => {
  home = await installedHome();
  config = fresh("plugins", "config");
  env = environment({ home, config });
  market = fresh("plugins", "market place");
  app = await startApp("plugins", env);
});

describe("plugins", () => {
  test("a marketplace is added and offers its plugin", async () => {
    publish("1.0.0");
    await app.manage(["plugin", "marketplace", "add", market]);
    await agreed("After adding the marketplace");
    const catalog = await app.call("plugins_catalog", { environment: ENV, projectRoot: null });
    assert.deepEqual(catalog.notes, []);
    assert.deepEqual(
      catalog.plugins.map(({ id, version, skills: names, hasHooks }) => ({ id, version, skills: names, hasHooks })),
      [{ id: ID, version: "1.0.0", skills: ["trial-skill"], hasHooks: true }],
      "The app reads a marketplace from the folder Claude Code records for it.",
    );
  });

  test("an installed plugin is listed with its skill and hook", async () => {
    await app.manage(["plugin", "install", ID, "-s", "user"]);
    const list = await agreed("After installing");
    const installed = list.plugins[0];
    assert.equal(installed.present, true, "The app looks for the plugin's files where Claude Code records them.");
    assert.deepEqual({ skills: installed.skills, hasHooks: installed.hasHooks, scopes: installed.installs.map((item) => item.scope) }, { skills: 1, hasHooks: true, scopes: ["user"] });
    assert.deepEqual(await skills(), [`${PLUGIN}:trial-skill`]);
    assert.deepEqual(await hooks(), [`${PLUGIN} SessionStart true`]);
  });

  test("switching it off and on in the app is what Claude Code does", async () => {
    await turn(false);
    await agreed("After turning it off");
    assert.deepEqual(await hooks(), [`${PLUGIN} SessionStart false`]);
    await turn(true);
    await agreed("After turning it on");
    assert.deepEqual(await hooks(), [`${PLUGIN} SessionStart true`]);
  });

  test("a newer version is picked up", async () => {
    publish("1.1.0");
    await app.manage(["plugin", "marketplace", "update", MARKET]);
    await app.manage(["plugin", "update", ID, "-s", "user"]);
    const list = await agreed("After updating");
    assert.equal(list.plugins[0].version, "1.1.0", "`claude plugin update` should bring the newer version.");
    assert.deepEqual(await skills(), [`${PLUGIN}:trial-skill`]);
  });

  test("a built-in plugin switched off and on again is not reported as missing", async () => {
    const builtin = (await claudeJson("plugin", "list")).find((plugin) => plugin.id.endsWith("@builtin"));
    assert.ok(builtin, "The app expects the plugins built into Claude Code to be named `…@builtin`.");
    for (const action of ["disable", "enable"]) {
      const result = await run(claudeProgram(home), ["plugin", action, builtin.id], { env });
      assert.equal(result.code, 0, `claude plugin ${action} ${builtin.id}: ${result.stdout}${result.stderr}`);
    }
    assert.deepEqual((await agreed("After switching a built-in plugin off and on")).missing, [], `${builtin.id} is part of Claude Code, so it is not missing.`);
  });

  test("removing the plugin and the marketplace leaves neither", async () => {
    await app.manage(["plugin", "uninstall", ID, "-s", "user"]);
    const list = await agreed("After removing the plugin");
    assert.deepEqual(list.plugins, []);
    assert.deepEqual(list.missing, [], "Claude Code should not leave a removed plugin switched on.");
    assert.deepEqual(await skills(), []);
    assert.deepEqual(await hooks(), []);
    await app.manage(["plugin", "marketplace", "remove", MARKET]);
    const after = await agreed("After removing the marketplace");
    assert.deepEqual(after.marketplaces, []);
  });
});
