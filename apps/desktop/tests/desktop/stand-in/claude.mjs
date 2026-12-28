// A small program that answers where the real `claude` would, so that trials
// need no Claude Code and no network. It writes only into the folder named by
// CCT_STANDIN_STATE.
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const args = process.argv.slice(2);
const state = process.env.CCT_STANDIN_STATE;
const has = (...words) => words.every((word, index) => args[index] === word);
const note = (name, text) => state && fs.appendFileSync(path.join(state, name), `${text}\n`);
const wait = () => setTimeout(() => {}, 10 * 60_000);

note("calls", JSON.stringify(args));

if (has("--version")) console.log("2.1.0 (Claude Code)");
else if (has("--help")) console.log("Usage: claude [options]\n\nOptions:\n  --verbose   Say more\n  -h, --help  Show this text");
else if (args[0] === "sleep") wait();
else if (args.at(-1) === "example/never-answers") {
  // It starts a program of its own, which a cancel has to end as well.
  const child = spawn(process.execPath, [process.argv[1], "sleep"], { stdio: "ignore" });
  note("pids", `${process.pid}\n${child.pid}`);
  console.log("Fetching the marketplace");
  wait();
} else if (args.at(-1) === "example/floods") {
  // Written at once, without a pause, from the very start of the run.
  const lines = Array.from({ length: 4000 }, (_, index) => `line ${index + 1}`);
  process.stdout.write(`${lines.join("\n")}\n`);
} else if (args.includes("--json")) console.log("[]");
