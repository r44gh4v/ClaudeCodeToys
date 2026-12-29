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
    /** "dark" or "light", as the title bar is drawn; null where Windows does not say. */
    theme: (id) => ask("theme", { id }),
    /** Sets the light or dark of Windows for this account and tells every window. Returns what was set before. */
    setSystemTheme: (light) => ask("system-theme", { light }),
    minimise: (id) => ask("show", { id, command: 7 }),
    restore: (id) => ask("show", { id, command: 9 }),
    processes: () => ask("processes"),
    /** The processes whose command line names the folder, as every one of the web view's does. */
    using: (folder) => ask("using", { folder }),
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
          return [{ pid: Number(name), ppid: Number(after[1]), name: stat.slice(stat.indexOf("(") + 1, stat.lastIndexOf(")")), born: Number(after[19]) }];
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
    theme: async (id) => execFileSync("python3", [path.join(here, "x11-theme.py"), String(id)], { encoding: "utf8" }).trim(),
    minimise: async (id) => void run("xdotool", ["windowminimize", String(id)]),
    restore: async (id) => void run("xdotool", ["windowmap", String(id), "windowactivate", String(id)]),
    processes,
    /** The processes that were given the folder, in their arguments or their environment. */
    using: async (folder) =>
      (await processes())
        .map((process) => process.pid)
        .filter((pid) => {
          try {
            return ["cmdline", "environ"].some((file) => fs.readFileSync(`/proc/${pid}/${file}`, "utf8").includes(folder));
          } catch {
            return false;
          }
        }),
    async answerDialog(id, { text = null, cancel = false } = {}) {
      // Keys go to whichever window is active, so nothing is typed unless that is the dialog.
      const type = (...keys) => {
        const active = ids(["getactivewindow"])[0];
        if (active !== id) throw new Error(`window ${active} is active, not the dialog ${id}`);
        run("xdotool", keys);
      };
      run("xdotool", ["windowactivate", "--sync", String(id)]);
      await sleep(300);
      if (text !== null) {
        type("key", "ctrl+a");
        type("type", "--delay", "10", text);
        await sleep(500);
      }
      type("key", cancel ? "Escape" : "Return");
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
    // Presses Quit in the app's own menu bar, which the Dock's way above goes round.
    quitFromMenu: async (pid) => {
      const app = `(first process whose unix id is ${Number(pid)})`;
      const script = `tell application "System Events" to click menu item "Quit ClaudeCodeToys" of menu 1 of menu bar item 2 of menu bar 1 of ${app}`;
      execFileSync("osascript", ["-e", script], { stdio: ["ignore", "ignore", "pipe"], timeout: 30_000 });
    },
    processes: async () =>
      run("ps", ["-axo", "pid=,ppid=,comm="])
        .split("\n")
        .flatMap((line) => {
          const match = line.match(/^\s*(\d+)\s+(\d+)\s+(.+)$/);
          return match ? [{ pid: Number(match[1]), ppid: Number(match[2]), name: path.basename(match[3]), born: 0 }] : [];
        }),
    stop() {},
  };
}

export const system = process.platform === "win32" ? windowsSystem() : process.platform === "darwin" ? macSystem() : linuxSystem();

/** The process with this id now, or undefined. */
export const processOf = async (pid) => (await system.processes()).find((process) => process.pid === pid);

/**
 * The processes started by `root`, at any depth. Windows keeps a parent's id
 * after the parent has ended and gives ids out again, so a process counts only
 * when it was started after its parent and before the id went to somebody else.
 */
export function startedBy(root, all) {
  const found = [];
  const queue = [root];
  while (queue.length) {
    const parent = queue.shift();
    const next = all.find((other) => other.pid === parent.pid && other.born !== parent.born);
    for (const process of all) {
      if (process.ppid !== parent.pid || process.pid === parent.pid || found.includes(process)) continue;
      if (process.born < parent.born || (next && process.born >= next.born)) continue;
      found.push(process);
      queue.push(process);
    }
  }
  return found;
}

export const descendants = async (root) => startedBy(root, await system.processes());

/** Those of the processes that still run, and are not others with the same id. */
export async function alive(processes) {
  const running = new Map((await system.processes()).map((process) => [process.pid, process.born]));
  return processes.filter((process) => running.get(process.pid) === process.born);
}
