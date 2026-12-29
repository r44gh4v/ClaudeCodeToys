# Trials of the real desktop app

These start the built application (real window, real backend, real files), not the sample backend of the browser journeys. They live in `apps/desktop/tests/desktop/` and run with Node's own test runner.

## What runs where

| Job of `.github/workflows/desktop.yml` | How the app is reached | What runs |
|---|---|---|
| Windows | The web view's DevTools port (`CCT_WEBVIEW_DEBUG_PORT`, debug builds only), with Playwright; windows and the system's dialogs by window messages | All of `trials/`, then `ci-only/` |
| Linux | `WebKitWebDriver` on a virtual screen with the fluxbox window manager; `xdotool` for dialogs | All of `trials/`, then the two of `ci-only/` about removing the app's data |
| macOS | No driver reaches this web view | `trials/smoke.test.mjs`: the app starts, shows a window (screenshot kept), quits and leaves nothing running, its web view's processes included; Quit in its menu bar is pressed too, and has to reach the window as a request to close (seen in the log), not end the program at once. `trials/performance.test.mjs`, without the Overview figure |

Every trial has its own `CLAUDE_CONFIG_DIR`, `CCT_DATA_DIR` and project folder, and a small stand-in (`stand-in/claude.mjs`) answers where `claude` would; the real Claude Code meets the app's backend in [trials of its own](claude-code.md). Screenshots are kept as artifacts of the run.

| File | What it tries |
|---|---|
| `trials/smoke` | Start and close, close while starting, a second start, an unusable data folder and its dialog |
| `trials/pages` | Every page without an error, one save by keyboard alone, three pages at 200% zoom, a damaged database |
| `trials/saves` | One save on each page that writes Claude Code's files (on Plugins, the switch), checked on disk, undone from History; what the app keeps itself, after a restart |
| `trials/closing` | Unsaved text in an editor and a form, minimised window, dead page |
| `trials/runs` | Escape and Cancel, closing while a command runs, 4000 lines of output |
| `trials/files` | A change made outside, copying an MCP server without its credential, the save and folder dialogs |
| `trials/theme` | The title bar takes the light or dark chosen in the app, at the change and at the next start, and goes back to the computer's: read from the window on Windows and Linux |
| `trials/performance` | Records start time, first Overview, memory and idle processor use, with generous limits ([figures](performance.md)) |
| `ci-only/app-data` | Windows only, because no other system had an earlier place: moving an earlier data folder, and a half-finished move. Both systems: Remove app data, and its failure dialog |
| `ci-only/system-theme` | Windows only: "System" follows a change of the computer's light or dark, title bar and page, before any choice in the app and again after Light and after Dark |

## How to start it

On GitHub: Actions, Desktop, Run workflow. It also runs for pull requests that change the desktop host, the trials or the workflow, for every change of the app on `main`, and before a release.

On your own machine, `trials/` only:

```
pnpm --filter @cct/desktop tauri build --debug --no-bundle
cd apps/desktop/tests/desktop
node --test --test-concurrency=1 trials/*.test.mjs
```

The windows appear on your screen, and on Windows the app must not already be running, because a second start only brings the first forward. On macOS only `trials/smoke.test.mjs` and `trials/performance.test.mjs` run. On Linux, install `webkit2gtk-driver`, `xdotool`, `fluxbox` and `xvfb`, and put `dbus-run-session -- xvfb-run -a -s "-screen 0 1600x1000x24" sh ./on-virtual-screen.sh` in front of the last command: the trials press keys, so they refuse to run on a real screen. `CCT_TRIAL_DIR` says where the throwaway folders go (default `target/desktop-trials`).

`ci-only/` works on the signed-in account's real data folders, which it removes, and on its light or dark setting, which it changes. It refuses to run unless `GITHUB_ACTIONS`, `RUNNER_ENVIRONMENT=github-hosted` and `CCT_DESTRUCTIVE_TRIALS=1` are all set. Do not set them on your own machine.

## Not covered

- macOS beyond starting and quitting: no page, save or dialog, so Quit with unsaved text is not tried there.
- The reload keys and the web view's own menu in a real window: they are tried in the frontend's tests only.
- Installing, updating and removing a plugin through the window: the app's backend does it in the [trials with the real Claude Code](claude-code.md).
- Linux: choosing a folder in the folder dialog (cancelling it is tried), and 200% zoom.
- 200% zoom is emulated in the page on Windows. The app has no zoom keys of its own, so this stands for the system's display scaling.
- Windows: the outside-change trial. No window gets the focus on a desktop nobody is using, so it is skipped there; on Linux it must pass.
- Quitting from the taskbar or by signing out, a real keyboard or mouse, screen readers, and how anything looks.
- Installed packages (the [installer workflow](../distribution/releasing.md) tries those), Windows on ARM64, and WSL.
