# Trials of the real desktop app

These start the built application (real window, real backend, real files), not the sample backend of the browser journeys. They live in `apps/desktop/tests/desktop/` and run with Node's own test runner.

## What runs where

| Job of `.github/workflows/desktop.yml` | How the app is reached | What runs |
|---|---|---|
| Windows | The web view's DevTools port (`CCT_WEBVIEW_DEBUG_PORT`, debug builds only), with Playwright; windows and the system's dialogs by window messages | All of `trials/`, then `ci-only/` |
| Linux | `WebKitWebDriver` on a virtual screen with the fluxbox window manager; `xdotool` for dialogs | All of `trials/`, then `ci-only/` |
| macOS | No driver reaches this web view | `trials/smoke.test.mjs`: the app starts, shows a window (screenshot kept), quits and leaves nothing running |
| Claude Code | The real Claude Code from its official installer, not signed in | `real-claude.mjs`: version, help, `mcp add/list/remove` and plugin listing against a throwaway configuration |

Every trial has its own `CLAUDE_CONFIG_DIR`, `CCT_DATA_DIR` and project folder, and a small stand-in (`stand-in/claude.mjs`) answers where `claude` would. Screenshots are kept as artifacts of the run.

| File | What it tries |
|---|---|
| `trials/smoke` | Start and close, close while starting, a second start, an unusable data folder and its dialog |
| `trials/pages` | Every page without an error, one save by keyboard alone, three pages at 200% zoom, a damaged database |
| `trials/saves` | One save on each page that writes Claude Code's files, checked on disk, undone from History; what the app keeps itself, after a restart |
| `trials/closing` | Unsaved text in an editor and a form, minimised window, dead page |
| `trials/runs` | Escape and Cancel, closing while a command runs, 4000 lines of output |
| `trials/files` | A change made outside, copying an MCP server without its credential, the save and folder dialogs |
| `ci-only/app-data` | Moving an earlier data folder, a half-finished move, Remove app data, and its failure dialog |

## How to start it

On GitHub: Actions, Desktop, Run workflow. It also runs for pull requests that change the desktop host, the trials or the workflow, for every change of the app on `main`, and before a release.

On your own machine, `trials/` only:

```
pnpm --filter @cct/desktop tauri build --debug --no-bundle
cd apps/desktop/tests/desktop
node --test --test-concurrency=1 trials/*.test.mjs
```

The windows appear on your screen, and on Windows the app must not already be running, because a second start only brings the first forward. On Linux, install `webkit2gtk-driver`, `xdotool` and `fluxbox` and run the command through `sh ./on-virtual-screen.sh` inside `xvfb-run`. `CCT_TRIAL_DIR` says where the throwaway folders go (default `target/desktop-trials`).

`ci-only/` works on the signed-in account's real data folders and removes them. It refuses to run unless `GITHUB_ACTIONS`, `RUNNER_ENVIRONMENT=github-hosted` and `CCT_DESTRUCTIVE_TRIALS=1` are all set. Do not set them on your own machine.

## Not covered

- macOS beyond starting and quitting: no page, save or dialog.
- Linux: choosing a folder in the folder dialog (cancelling it is tried), and 200% zoom.
- 200% zoom is emulated in the page on Windows. The app has no zoom keys of its own, so this stands for the system's display scaling.
- Windows: the outside-change trial. No window gets the focus on a desktop nobody is using, so it is skipped there; on Linux it must pass.
- Quitting from the taskbar or by signing out, a real keyboard or mouse, screen readers, and how anything looks.
- Installed packages (the [installer workflow](../distribution/releasing.md) tries those), Windows on ARM64, and WSL.
