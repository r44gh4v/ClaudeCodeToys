# Performance

What has been measured, against what target, and how to measure it again.

## Targets and where they stand

| Target | Result |
|---|---|
| Window visible in under 1.5 s | Met: the window was there after 0.1 s on Linux and 0.2 s on Windows (below), and after 0.7 s on GitHub's macOS runner |
| First Overview data in under 3 s, with what discovery found already stored | Met on Linux and Windows: the backend's part is about 0.3 s for the large setup below (Linux), and on a second start the real window named Claude Code's version on the Overview 1.3 s after the program was started on Linux and 1.1 s on GitHub's Windows runner, with a small setup, the driving script's own attaching included. macOS: not measured, since no driver reaches its web view |
| Idle processor use near zero, no polling | Met: a browser journey runs ten minutes of the page's clock and counts no request, and the real app on Linux used less than 0.1 % of one core over 30 s |
| Installer under 15 MB | Met: the built bundles were 6.8 MB (Windows), 10 MB (macOS) and 11 MB (Linux, `.deb` and `.rpm` together), as the compressed sizes GitHub reports for the build's artifacts |
| Nothing blocks the interface | Backend commands run off the window's thread. Drawing was measured only in a browser, below |
| Lists of more than 200 rows stay smooth | See the pages below. No list is virtualised |
| Search waits for a pause in the typing | History, the document lists and the settings filter wait. The launch option, command and plugin filters do not: they narrow what is already loaded, and typing in the launch option filter showed in about 0.1 s with 200 extra options |
| First look at a new Claude Code version (reading its help) | Not measured: it depends on the installed program |

## The backend with a large setup

```text
cargo run --release -p cct-devbridge --example perf -- 2000
```

The number is the megabytes of transcripts to make. The tool also makes 10,000 History entries, 200 projects, 150 skills and 150 commands, 60 MCP servers, a `~/.claude.json` of about 4 MB, a `CLAUDE.md` of about 2 MB and 400 variables, all in a folder beside the built program that it removes again. The transcripts and History entries are dated over the 12 months before the day it runs, so that the 365 days of the usage request hold them whenever it is repeated. It runs no `claude` and reads nothing of the real setup.

Measured on Linux (12th generation Intel Core i7, 20 threads, 16 GB) on a shared machine whose figures vary several times over with its load, so these are the best of repeated runs. "First" is the first request, "again" the best of three more. The files had just been written, so they were in the system's cache.

| Request | First | Again | Note |
|---|---:|---:|---|
| Starting the backend | 10 ms | | |
| Projects (200) | 6 ms | 5 ms | |
| Settings | 9 ms | 8 ms | |
| Options, settings and variables | 63 ms | 4 ms | without a `claude` to read |
| Diagnostics | 240 ms | 240 ms | the slowest part of the Overview |
| MCP servers (60) | 13 ms | 13 ms | |
| Skills and commands (300) | 30 ms | 30 ms | |
| Searching their text | 33 ms | 33 ms | |
| History, newest 300 | 1 ms | 1 ms | |
| History, all 10,000 | 54 ms | 54 ms | |
| History, search | 14 ms | 14 ms | |
| Opening a 2 MB `CLAUDE.md` | 95 ms | 95 ms | |
| Conversations, newest 50 | 40 ms | 40 ms | |
| Conversations, 2,000 | 260 ms | 260 ms | |
| Usage, 2 GB in 2,000 transcripts | 2.8 s | 175 ms | peak memory of the whole tool: about 210 MB |

Usage reads every transcript once while the app runs, then only those that changed. Before the figures it keeps were shared instead of copied, the same request peaked at about 550 MB and took 340 ms again. The figures are not kept between starts.

## Long pages

```text
pnpm --filter @cct/desktop exec playwright test performance.spec.ts
```

The sample backend's answers are multiplied on their way to the page. Each line the test prints is the time from a click or a change in a filter until the page has drawn it. The test runs the development build of the interface, which is slower than the one that ships. Best of several runs:

| Page | Time |
|---|---:|
| History, first 300 changes | 0.4 s |
| History, "Show older changes" up to 1,200 | 0.3 to 0.9 s each |
| Conversations, 300 and then 600 | 0.4 s each |
| Skills and commands, 300 | 0.3 s |
| MCP servers, 60 | 0.4 s |
| Projects, 200 | 0.5 s |
| Claude settings, every setting with 400 variables set | 1.8 s |
| Claude settings, filter cleared again | 1.0 s |
| Launch options, 200 extra | 0.6 s |

Why nothing is virtualised: History and Conversations add rows a step at a time, plugins from marketplaces are cut off at 50, and search results in the command palette at 30 per group. The other long pages drew in under two seconds. 2,000 conversations arriving at once took 5 to 7 s, which the page only reaches after about 40 presses of "Show more". Revisit this if a real list gets that long.

## Coming back to the window

Each return reads again what other programs write (settings, documents, History, Diagnostics and the like), because nothing watches the files. At most once in 15 seconds it also asks which environments and installations exist, which refreshes Diagnostics a second time. With the large setup that is about 0.5 s of background work; the page stays usable and keeps what it showed.

## The real window

`apps/desktop/tests/desktop/trials/performance.test.mjs` starts the built app as the other [desktop trials](desktop.md) do, prints the figures for the Desktop workflow to copy into its job summary (also when a trial fails), and fails only far above what is expected (30 s to a window, 2 GB, half a core while idle, 60 s to the Overview). The first figure is from the second start, on Windows and Linux: from starting the program until the Overview names Claude Code's version.

One run on Linux (the machine above, a virtual screen without graphics acceleration, a debug build, a stand-in for `claude`, a small setup, a data folder used once before):

| Figure | Value |
|---|---:|
| Claude Code's version on the Overview after, second start, the script's attaching included | 1.3 s |
| Window there after | 130 ms |
| Resident memory of the app and its web view (3 processes, shared pages counted in each) | 424 MB |
| Processor use while idle, over 30 s | 0.0 % of one core |

One run on Windows (GitHub's Windows Server 2025 runner, a debug build, a stand-in for `claude`, a small setup, a data folder used once before):

| Figure | Value |
|---|---:|
| Claude Code's version on the Overview after, second start, the script's attaching included | 1.1 s |
| Window there after | 160 ms |
| Resident memory of the app and its web view (7 processes, shared pages counted in each) | 378 MB |
| Processor use while idle, over 30 s | 0.2 % of one core |

"Window there" is when the system lists it, which can be a moment before its first paint.

## Still to measure

A release build on a person's computer, with a large setup, on each system.
