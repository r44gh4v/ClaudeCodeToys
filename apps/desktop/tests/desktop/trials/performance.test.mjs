// How long the real app takes to show its first page and to appear, what it
// holds in memory and how much processor time it takes while nobody touches it.
// The figures are printed, one "[performance]" line each, and the Desktop workflow
// copies those lines into the job summary. The limits are far above what is
// expected (docs/testing/performance.md), so that a slow machine does not fail.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";

import { launch, sandbox } from "../lib/app.mjs";
import { descendants, system } from "../lib/system.mjs";
import { trial } from "../lib/trial.mjs";
import { sleep, until } from "../lib/wait.mjs";

const mac = process.platform === "darwin";
const IDLE_SECONDS = 30;

/** Processor seconds used so far and resident megabytes, summed over the processes. */
function usage(pids) {
  if (process.platform === "linux") {
    let cpu = 0;
    let megabytes = 0;
    for (const pid of pids) {
      try {
        const stat = fs.readFileSync(`/proc/${pid}/stat`, "utf8");
        const fields = stat.slice(stat.lastIndexOf(")") + 2).split(" ");
        // User and system time, in the kernel's ticks of a hundredth of a second.
        cpu += (Number(fields[11]) + Number(fields[12])) / 100;
        megabytes += Number(/VmRSS:\s+(\d+)/.exec(fs.readFileSync(`/proc/${pid}/status`, "utf8"))?.[1] ?? 0) / 1024;
      } catch {
        /* ended between being listed and being read */
      }
    }
    return { cpu, megabytes };
  }
  if (mac) {
    const rows = execFileSync("ps", ["-o", "rss=,time=", "-p", pids.join(",")], { encoding: "utf8" }).trim().split("\n");
    return rows.reduce(
      (sum, row) => {
        const [rss, time] = row.trim().split(/\s+/);
        const seconds = time.split(":").reduce((total, part) => total * 60 + Number(part), 0);
        return { cpu: sum.cpu + seconds, megabytes: sum.megabytes + Number(rss) / 1024 };
      },
      { cpu: 0, megabytes: 0 },
    );
  }
  const script = `Get-Process -Id ${pids.join(",")} -ErrorAction SilentlyContinue | ForEach-Object { "$($_.TotalProcessorTime.TotalSeconds) $($_.WorkingSet64)" }`;
  const rows = execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim().split("\n");
  return rows.reduce(
    (sum, row) => {
      const [cpu, bytes] = row.trim().split(" ").map((part) => Number(part.replace(",", ".")));
      return { cpu: sum.cpu + cpu, megabytes: sum.megabytes + bytes / 1024 / 1024 };
    },
    { cpu: 0, megabytes: 0 },
  );
}

function report(figure, value) {
  console.log(`[performance] ${figure}: ${value}`);
}

trial("start time, memory and processor use while idle are recorded", async (t) => {
  const box = sandbox("performance");
  // A first start fills the data folder, as any use before would have.
  const first = await launch(t, box, { page: !mac });
  await first.mainWindow();
  await sleep(5000);
  await first.stop();

  // The second start, with what the first one stored: from starting the program
  // until the Overview names the version the stand-in gives. No driver reaches
  // the web view on macOS.
  if (!mac) {
    const began = Date.now();
    const paged = await launch(t, box);
    await until(
      () => paged.driver.evaluate(() => document.querySelector("main")?.innerText.includes("Claude Code 2.1.0") ?? false),
      "Claude Code's version on the Overview",
      60_000,
    );
    report("Claude Code's version on the Overview after, second start, the script's own attaching included", `${Date.now() - began} ms`);
    await paged.stop();
  }

  const earlier = new Set((await system.processes()).map((each) => each.pid));
  const started = Date.now();
  const app = await launch(t, box, { page: false });
  await app.mainWindow();
  const visible = Date.now() - started;
  report("window there after", `${visible} ms`);

  await sleep(10_000);
  // macOS starts the web view's processes itself, so they are told by being new.
  const processes = async () => {
    const all = await system.processes();
    const own = all.find((each) => each.pid === app.pid);
    const mine = own ? [own, ...(await descendants(own))] : [];
    const webKit = mac ? all.filter((each) => each.name.startsWith("com.apple.WebKit") && !earlier.has(each.pid)) : [];
    return [...new Set([...mine, ...webKit].map((each) => each.pid))];
  };
  const before = usage(await processes());
  await sleep(IDLE_SECONDS * 1000);
  const pids = await processes();
  const after = usage(pids);
  const busy = (Math.max(0, after.cpu - before.cpu) / IDLE_SECONDS) * 100;
  report(`resident memory of ${pids.length} processes, shared pages counted in each`, `${Math.round(after.megabytes)} MB`);
  report(`processor use over ${IDLE_SECONDS} s of doing nothing`, `${busy.toFixed(1)} % of one core`);
  await app.stop();

  assert.ok(after.megabytes > 0, "no memory was read, so nothing was measured");
  assert.ok(visible < 30_000, `the window took ${visible} ms`);
  assert.ok(after.megabytes < 2000, `${Math.round(after.megabytes)} MB`);
  assert.ok(busy < 50, `${busy.toFixed(1)} % of a core while idle`);

});
