// What differs between the systems: windows, processes and the system's own
// dialogs.
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import readline from "node:readline";
import { fileURLToPath } from "node:url";

import { sleep } from "./wait.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const run = (program, args) => {
  try {
    return execFileSync(program, args, { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
  } catch {
    return "";
  }
};

function windowsSystem() {
  let helper;
  const waiting = [];
  const ask = (op, values = {}) => {
    if (!helper) {
      helper = spawn("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(here, "windows.ps1")], { stdio: ["pipe", "pipe", "inherit"] });
      readline.createInterface({ input: helper.stdout }).on("line", (line) => {
        const reply = JSON.parse(line);
        const next = waiting.shift();
        if (reply.error) next.reject(new Error(reply.error));
        else next.resolve(reply.ok);
      });
      helper.unref();
      helper.stdout.unref?.();
    }
    return new Promise((resolve, reject) => {
      helper.ref();
      waiting.push({
        resolve: (value) => (helper.unref(), resolve(value)),
        reject: (error) => (helper.unref(), reject(error)),
      });
      helper.stdin.write(`${JSON.stringify({ op, ...values })}\n`);
    });
  };
  return {
    windows: (pid) => ask("windows", { pid }),
    close: (id) => ask("close", { id }),
    minimise: (id) => ask("show", { id, command: 7 }),
    restore: (id) => ask("show", { id, command: 9 }),
    processes: () => ask("processes"),
    /** Types a path into a file or folder dialog, or presses a button of a message. */
    answerDialog: (id, { text = null, button = "", cancel = false } = {}) => ask("dialog", { id, text, button, cancel }),
    stop: () => helper?.stdin.end(),
  };
}

function linuxSystem() {
  const processes = async () =>
    fs
      .readdirSync("/proc")
      .filter((name) => /^\d+$/.test(name))
      .flatMap((name) => {
        try {
          const stat = fs.readFileSync(`/proc/${name}/stat`, "utf8");
          const after = stat.slice(stat.lastIndexOf(")") + 2).split(" ");
          if (after[0] === "Z") return [];
          return [{ pid: Number(name), ppid: Number(after[1]), name: stat.slice(stat.indexOf("(") + 1, stat.lastIndexOf(")")) }];
        } catch {
          return [];
        }
      });
  const seen = new Set();
  const ids = (args) => run("xdotool", args).split("\n").filter(Boolean).map(Number);
  return {
    // GTK also has a window of its own with the app's name that is never shown.
    // A minimised window is one that was on screen and no longer is.
    async windows(pid) {
      const shown = new Set(ids(["search", "--onlyvisible", "--pid", String(pid)]));
      for (const id of shown) seen.add(id);
      return ids(["search", "--pid", String(pid), "--name", "."])
        .filter((id) => seen.has(id))
        .map((id) => {
          const title = run("xdotool", ["getwindowname", String(id)]).trim();
          // GTK's dialogs are windows of their own; the app's is the one with its name.
          return { id, title, dialog: title !== "ClaudeCodeToys", minimised: !shown.has(id) };
        })
        .filter((window) => window.title === "ClaudeCodeToys" || !window.minimised);
    },
    close: async (id) => void execFileSync("python3", [path.join(here, "x11-close.py"), String(id)]),
    minimise: async (id) => void run("xdotool", ["windowminimize", String(id)]),
    restore: async (id) => void run("xdotool", ["windowmap", String(id), "windowactivate", String(id)]),
    processes,
    async answerDialog(id, { text = null, cancel = false } = {}) {
      run("xdotool", ["windowactivate", "--sync", String(id)]);
      await sleep(300);
      if (text !== null) {
        run("xdotool", ["key", "ctrl+a"]);
        run("xdotool", ["type", "--delay", "10", text]);
        await sleep(500);
      }
      run("xdotool", ["key", cancel ? "Escape" : "Return"]);
    },
    stop() {},
  };
}

function macSystem() {
  const tool = path.join(process.env.RUNNER_TEMP ?? here, "cct-mac-window");
  const helper = (...args) => {
    if (!fs.existsSync(tool)) execFileSync("swiftc", ["-o", tool, path.join(here, "mac-window.swift")]);
    return run(tool, args);
  };
  return {
    windows: async (pid) => Array.from({ length: Number(helper("windows", String(pid))) || 0 }, (_, id) => ({ id: pid, title: "ClaudeCodeToys", dialog: false, minimised: false, index: id })),
    close: async (pid) => void helper("quit", String(pid)),
    processes: async () =>
      run("ps", ["-axo", "pid=,ppid=,comm="])
        .split("\n")
        .flatMap((line) => {
          const match = line.match(/^\s*(\d+)\s+(\d+)\s+(.+)$/);
          return match ? [{ pid: Number(match[1]), ppid: Number(match[2]), name: path.basename(match[3]) }] : [];
        }),
    stop() {},
  };
}

export const system = process.platform === "win32" ? windowsSystem() : process.platform === "darwin" ? macSystem() : linuxSystem();

/** The processes started by `pid`, at any depth. */
export async function descendants(pid) {
  const all = await system.processes();
  const found = [];
  const queue = [pid];
  while (queue.length) {
    const parent = queue.shift();
    for (const process of all.filter((other) => other.ppid === parent && other.pid !== parent)) {
      found.push(process);
      queue.push(process.pid);
    }
  }
  return found;
}

export async function alive(pids) {
  const running = new Set((await system.processes()).map((process) => process.pid));
  return pids.filter((pid) => running.has(pid));
}
