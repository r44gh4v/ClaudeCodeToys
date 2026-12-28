# Contributing

Thank you for considering a contribution. This page gets you from a clean machine to a reviewed change.

## Before you start

- For anything larger than a small fix, open an issue first so the approach can be agreed before you spend time on it.
- Security problems are reported privately. See [SECURITY.md](SECURITY.md).
- By taking part you agree to the [code of conduct](CODE_OF_CONDUCT.md).

## Set up

1. Install Rust 1.94 or newer, Node.js 22 (22.22.2 or newer), 24 (24.15 or newer), or 26 and later, pnpm, and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system.
2. `pnpm install`
3. Start the interface with sample data, which touches nothing on your machine:

   ```sh
   cargo run -p cct-devbridge -- --fake   # keeps running; leave it open
   pnpm dev:web   # in a second terminal, then open http://127.0.0.1:1420
   ```

   For the desktop app itself, run `pnpm dev`.

On Windows, stop the bridge before rebuilding it; a running program cannot be replaced.

## Find your way around

[AGENTS.md](AGENTS.md) has the repository layout, every command, and the rules that are easy to break. Read its "Rules that are easy to break" section before your first change; reviewers check against it. The [architecture overview](docs/architecture/overview.md) explains how the layers fit together, and [docs/decisions](docs/decisions/README.md) explains why.

## Make a change

- Keep it small and about one thing.
- Put logic in the innermost layer that can hold it: pure rules in `crates/domain`, use cases in `crates/application`, operating-system work in `crates/infrastructure`. The interface displays what the backend decided.
- Changing the contract between interface and backend: edit `crates/contracts`, run `pnpm contracts`, commit the generated file.
- Saving configuration always goes through the existing write path, so the change is previewed, recorded and undoable.
- Write for all four platforms (Windows, macOS, Linux, WSL) and say in the pull request which ones you ran.
- Add tests for behaviour you add or change. Tests use real fixtures where they exist.
- Update the documents your change makes untrue, in the same pull request.
- A change of the interface updates the [user guide](docs/guide/README.md) too. `pnpm test:scripts` checks that the links in the documents lead somewhere and that the names the guide writes in bold are still in the interface.

## Check it

```sh
cargo fmt --all
pnpm verify
```

`pnpm verify` runs the format check, Clippy, the Rust and frontend tests, the type-check, the linter, the architecture rules and the release script tests. A pull request runs them too: Clippy and the Rust tests on Windows, macOS and Linux, the rest on Linux. It also gets the browser journeys, dependency and secret checks, and CodeQL code scanning.

If you changed the interface, look at it, and run `pnpm e2e`: it drives the user journeys in a browser against sample data and checks every page for accessibility in light and dark. The first time, install its browser: `pnpm --filter @cct/desktop exec playwright install chromium`. Say in the pull request what you looked at.

## Dependencies and assets

A new dependency must have a license on the allowed list in [docs/legal/third-party-audit.md](docs/legal/third-party-audit.md). Fonts, icons, images and copied code need their source and license stated. Do not copy text from Anthropic's documentation or other material you do not have the right to redistribute.

## Sign your commits off

Contributions are accepted under the project's license with the [Developer Certificate of Origin](https://developercertificate.org/): a statement that you wrote the change or otherwise have the right to submit it. Every commit needs a `Signed-off-by` line, and a check on pull requests looks for it. Add it with:

```sh
git commit -s
```

which appends `Signed-off-by: Your Name <you@example.com>` to the message. There is no agreement to sign.

## Review

A maintainer will look at correctness, the rules in `AGENTS.md`, tests, and whether the change could be smaller. Expect a first response within about a week; the project is maintained in spare time, so that is an aim and not a promise. Decisions are explained, and a decision that would be hard to reverse is written up in `docs/decisions`.

How the project is run is described in [GOVERNANCE.md](GOVERNANCE.md).
