# Environments

Status: describes the feature as built on 2026-11-23.

Code: `apps/desktop/src/features/environments/EnvironmentsPage.svelte`, `stores/context.svelte.ts`; `crates/application/src/environments.rs`; `crates/domain/src/environment.rs`, `scope.rs`, `pathutil.rs`; `crates/infrastructure/src/probe.rs`, `fs.rs`, `process.rs`.

## Purpose

An environment is one place Claude Code can be installed: the host operating system, or one WSL distribution on Windows. Each has its own executable, version, home folder and configuration folder. This feature finds them, finds the installations in each, and gives every other feature a way to read and write files and run processes inside the right one.

## User stories

- As a Windows user with WSL I can see my distributions next to Windows and switch between them.
- As a user I can see which installation runs when I type `claude`, where it is, and how it seems to have been installed.
- As a user with a stopped distribution I am not made to wait for it to start unless I ask.
- As a user without Claude Code I am shown how to install it and can still edit settings.

## Functional requirements

1. `environments_list` returns the host first. On Windows it then adds each WSL distribution found by listing them, which starts none. Tool-support distributions (Docker Desktop, Rancher Desktop, the Podman machine) and names that do not fit the id rule are left out. If the listing fails or WSL is absent, only the host is returned.
2. An environment id is `host` or `wsl:<name>`. A name is letters, digits, hyphen, underscore and dot, at most 128 characters, not starting with a hyphen.
3. The host's home folder is known at once: on Windows the one `USERPROFILE` names, as Claude Code takes it, else the account's own. The configuration folder is `CLAUDE_CONFIG_DIR` when set in the app's environment or, on macOS and Linux, in the login shell's; else `.claude` in the home folder. A WSL environment's home and configuration folder are filled in by the first probe.
4. `environment_status` probes one environment in depth and caches the answer in memory until asked to refresh. Probing a WSL distribution starts it when stopped. When the window comes back to the front (at most every 15 seconds), and on **Find environments**, the environments are listed again and the one in use is checked again, unless it is a stopped distribution.
5. Finding executables on the host: every folder on `PATH` in order, then a short list of usual install folders that may not be on `PATH`, one per folder. On Windows the file names tried are `.exe`, `.cmd` and `.bat`, and folders added to the stored `Path` since the app started are searched too and passed to `claude`. On macOS and Linux the user's login shell is also asked where it finds `claude`, what its `PATH` is and whether `CLAUDE_CONFIG_DIR` is set, because a desktop app does not inherit what a terminal has. Its `claude` goes first and is the only one marked as on the `PATH`.
6. Finding executables in WSL: a fixed script is fed on standard input to `sh` inside the distribution. It asks the user's own shell, first as an interactive login shell without a terminal, then as a login shell, then `sh`, for the same three answers, and lists the usual install locations with their link targets. Nothing is interpolated into the script.
7. Each executable found is asked for its version (`--version`, 20 second limit). Every run of `claude` gets the shell's `PATH` and the overridden configuration folder. An installation records its path, resolved path, version or the reason there is none, whether it is on `PATH`, and a guessed install method from its location: native installer, npm, Homebrew, WinGet, system package or unknown.
8. The active installation is the first on `PATH` that reported a version, else the first that reported a version.
9. The page lists each environment with its kind and, for WSL, version, default flag and state. It checks at once the host, the active environment and any WSL distribution that is already running; any other stopped one waits for the Check button and says that checking will start it.
10. For a checked environment the page shows each installation as a row with its version and path, and at most one state: a problem or "No version" first, else "Used in your terminal" (the first on `PATH`, working or not), else "Used by this app", else "Not on PATH". Its details hold the path with a copy button, the problem, the states the row does not show, the method marked as a guess, "Points to" where a link leads elsewhere, the install method Claude Code records about itself when there is one, and when it was checked. Then the configuration folder, with a note when the variable overrides it. When it was checked also stands under the environment's name. With more than one installation a note says which one a terminal runs, and which one the app uses when that is another; there is nothing to choose. With no installation, "How to install" opens the install steps of requirement 12 and, below them, the folders looked in besides `PATH`. An environment that cannot be used has no "Use this" and no "Check".
11. "Use this" makes an environment the active one for the whole app. What the last sign-in check said (signed in or not, and when) is kept in memory until the app closes, so that the Overview can say it; the Overview can ask for the same check.
12. Where Claude Code is not installed, this page and the Overview say how to install it, for a person who has not used a terminal: how to open one on that system (inside the distribution for WSL); Anthropic's own installer as one command with a copy button; WinGet on Windows and Homebrew on macOS as another way; on Linux that there are apt, dnf and apk packages; on Windows that Git for Windows is recommended; then to run `claude` to sign in, which needs a paid Claude plan, a Console account or a cloud provider; that a terminal which does not find `claude` does not have its folder on `PATH`, and where the app and the setup page say more; a button that opens Anthropic's setup page in the browser; and **Check again**.

### File access inside an environment

| Operation | Host | WSL distribution |
|---|---|---|
| Read, list, stat, delete | Standard file calls | The same calls through the `\\wsl.localhost\<distro>` share |
| Write | Temporary file in the same folder, synced, permissions copied from the old file, renamed over the target | Inside the distribution with Linux tools and no shell: make the folder, copy the old file's mode and ownership onto a temporary file, fill it from standard input, move it over the target |
| Resolve links | Canonicalise the nearest existing ancestor and re-attach the rest | Asked of the distribution only when the host sees a link in the path |

A failed write removes its temporary file. The folder removal that follows the deletion of a skill only removes an empty folder.

## Non-functional requirements

- Processes get argument vectors. In WSL they run through `wsl.exe -d <distro> --exec`, never through a shell string.
- Limits: 10 seconds to list distributions, 45 seconds for a WSL probe, 8 seconds for the login-shell question, 20 seconds for a version.
- Paths, processes and configuration never cross between environments implicitly. Paths are kept in the environment's own style.

## Inputs and outputs

| Input | Output |
|---|---|
| Refresh flag | Environments, each with what is known so far |
| Environment id, refresh flag | Installations, active version, configuration folder, time of the check |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `environments_list` | `RefreshArgs` | `EnvironmentInfo[]` (`EnvKind`, `OsFamily`, `PathStyle`, `WslDistro`, `WslState`) |
| `environment_status` | `EnvArgs` | `EnvironmentStatus` (`Installation[]`, `InstallMethod`, `activeVersion`, `recordedInstallMethod`, `searched`, `checkedAt`) |

Every other command takes an `EnvironmentId`, alone or inside a `FileRef`.

## Dependencies

`wsl.exe` on Windows; `sh`, `mkdir`, `cp`, `dd`, `mv`, `rm` and `readlink` inside a distribution. Used by every feature.

## Edge cases

- The home folder cannot be determined: the host is listed as not available with the reason.
- A distribution appears after the first listing: an unknown id triggers one fresh listing before it is reported as not found.
- A localised header row in the distribution listing is ignored; rows are recognised by shape.
- An executable that runs but prints no version, exits with an error, or times out is listed with the problem and is never the active one.
- The same file reached twice (by `PATH` and by a usual folder) is listed once.
- With `CLAUDE_CONFIG_DIR` set, the global config file is looked for inside that folder.

## Error handling

| Situation | Code |
|---|---|
| Unknown environment id | `ENV_UNAVAILABLE` |
| Environment listed as not available | `ENV_UNAVAILABLE` with its reason |
| WSL probe returns no home folder | `ENV_UNAVAILABLE` |
| WSL share unreachable during a file call | `ENV_UNAVAILABLE` |
| No working installation, when a feature needs to run `claude` | `CLI_NOT_FOUND` |
| Operating system refuses a file | `PERMISSION_DENIED` |

The page shows a failed check per environment with a retry.

## Security implications

- The WSL script is a constant and distribution names are restricted, so nothing a user or a file supplies becomes shell text.
- The only key read from the global config file here is `installMethod`.
- The app never runs an installer. Installing means downloading a script or package from the network and running it with the user's rights, so the user should see the command and run it, and the app makes no network connection of its own for it. The setup page opens only when its button is pressed.
- **Check sign-in** runs `claude auth status` and **Update Claude Code** runs `claude update` (after a confirmation; it cannot be stopped once started, so a package manager is not interrupted part-way), each only when pressed. Nothing about the account is stored or logged; only whether and how it is signed in is shown. Covered by `tests_diagnostics.rs` and `settings-diagnostics.spec.ts`, against a scripted `claude`; neither command has been run for real by the app.
- Reading through the WSL share and writing from inside the distribution keeps Linux ownership and modes.

## Acceptance criteria

1. Environment ids round-trip and hostile names are rejected.
2. The distribution listing is parsed, including a localised header and empty output, and utility distributions are filtered.
3. The WSL probe output is parsed: home, override, executables, `PATH` hit, link targets, duplicates.
4. The login-shell answer is read between its markers despite startup output.
5. Versions are parsed and install locations classified.
6. One installation is detected as active; with several, exactly one is active and a broken one carries its problem.
7. Host writes are atomic, leave no temporary file, handle spaces and non-ASCII names, and resolve links and missing tails.
8. WSL paths map to the share, and WSL commands use `--exec` with no shell.
9. Settings paths follow the environment: Windows paths, WSL paths, and the configuration-folder override.
10. Switching environment shows that environment's own settings.
11. A write into a WSL distribution keeps ownership and mode, checks the written size and replaces the file atomically.
12. A stopped distribution that is not the active environment is not started by listing or by opening the page.

## Testing

| Criterion | Covered by |
|---|---|
| 1 | `domain/src/environment.rs::ids_round_trip`, `rejects_hostile_ids` |
| 2 | `environment.rs::parses_wsl_list`, `parses_localised_header_and_empty_output`; `infrastructure/src/probe.rs::listing_always_includes_the_host` |
| 3 | `probe.rs::parses_wsl_probe_output`, `parses_config_dir_override_and_no_claude` |
| 4 | `probe.rs::login_shell_answer_ignores_startup_noise`; `login_shell_query_runs_on_this_host` is compiled for Unix only |
| 5 | `application/src/environments.rs::parses_versions`, `classifies_install_locations` |
| 6 | `pipeline_tests::installation_is_detected`, `several_installations_are_listed_and_one_is_active` |
| 7 | `infrastructure/src/fs.rs` tests (`write_read_list_remove_round_trip`, `only_an_empty_folder_is_removed`, `resolve_handles_missing_tail_and_dot_segments`; `resolve_follows_links` is Unix only) |
| 8 | `fs.rs::wsl_paths_map_to_the_share`; `process.rs::wsl_commands_use_exec_and_never_a_shell_string` |
| 9 | `domain/src/scope.rs::windows_paths`, `wsl_paths_and_config_dir_override` |
| 10 | Journey "work across environments", against sample data |
| 11 | `infrastructure/tests/wsl_files.rs::a_save_keeps_owner_and_permissions_and_leaves_nothing_behind`, which needs a real distribution and runs only when asked for; it has been run against Ubuntu |
| 12 | Journey "each WSL distribution has its own settings, and a stopped one is left alone until asked" (`windows.spec.ts`) |

Requirement 10: `features/environments/what-is-known.test.ts`, and `probe.rs::the_folders_reported_as_searched_are_the_ones_searched` for the WSL list.

Requirement 12: `components/InstallSteps.test.ts` and the journey "a distribution without Claude Code is shown how to install it, on both pages" (`windows.spec.ts`). The install commands themselves have not been run by following these steps.

The Unix-only tests run in CI. Nobody has used the app on a Mac or a Linux desktop; what automated runs try there is in [desktop.md](../../testing/desktop.md).

## Not built

- Remote environments (SSH, containers).
- Installing, updating or removing Claude Code from the app.
- Choosing which installation is active. The app reports what `PATH` decides.
