// The commands the app relies on, run by the real Claude Code without signing
// in, against a throwaway configuration folder. Run on GitHub only.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";

if (process.env.GITHUB_ACTIONS !== "true") throw new Error("run this on GitHub: it uses whatever claude is installed");

const folder = fs.mkdtempSync(path.join(process.env.RUNNER_TEMP ?? os.tmpdir(), "cct-claude-"));
const claude = (...args) => execFileSync("claude", args, { encoding: "utf8", cwd: folder, env: { ...process.env, CLAUDE_CONFIG_DIR: folder, DISABLE_AUTOUPDATER: "1" }, timeout: 60_000 });

test("its version is in the form the app reads", () => assert.match(claude("--version"), /^\d+\.\d+\.\d+/));

test("its help lists options in the form the app reads", () => assert.match(claude("--help"), /^Options:\n(\s+-.+\n)+/m));

test("a server is added, listed and removed in a throwaway configuration", () => {
  claude("mcp", "add", "--scope", "user", "trial", "--", "cct-no-such-server");
  assert.match(claude("mcp", "list"), /trial/);
  // The app reads user servers from this file.
  assert.ok(JSON.parse(fs.readFileSync(path.join(folder, ".claude.json"), "utf8")).mcpServers.trial);
  claude("mcp", "remove", "--scope", "user", "trial");
  assert.doesNotMatch(claude("mcp", "list"), /^trial:/m);
});

test("the plugin commands the app runs are still there", () => {
  claude("plugin", "list");
  claude("plugin", "marketplace", "list");
});
