# Security policy

ClaudeCodeToys edits configuration that can run commands and that can contain credentials, so security reports are taken seriously.

## Reporting a vulnerability

**Do not open a public issue for a security problem.**

Report it privately through the "Report a vulnerability" button on the repository's Security tab (GitHub private vulnerability reporting). The report is visible only to the maintainers. There is no security email address.

Please include what you found, how to reproduce it, the version or commit, and your operating system. Remove real credentials from anything you send.

## What to expect

- An acknowledgement, aimed for within a week. The project is maintained in spare time.
- An assessment, and if the report is confirmed, a fix and a release note that credits you unless you prefer otherwise.
- Coordinated disclosure: please give the maintainers reasonable time to release a fix before publishing details.

No bounty is offered.

## Supported versions

There is no release yet. Once there is, security fixes will be made to the latest released version only.

## Scope

In scope, for example:

- A way to make the app write outside Claude Code's configuration files, or read credential files.
- A way to make the app run a command the user did not ask for.
- Secrets appearing in previews, history summaries, logs, diagnostics or exports.
- A change that weakens permissions being applied without the confirmation step.
- Loading or running remote content in the app window.

Out of scope: vulnerabilities in Claude Code itself (report those to Anthropic), and problems that require an attacker who already controls the user's account on the machine.

## How the app is protected

The design is described in [docs/architecture/security.md](docs/architecture/security.md) and the requirements and their tests in [docs/specs/security-and-privacy.md](docs/specs/security-and-privacy.md). They describe measures taken; they are not a guarantee that the software is free of defects. The code is also scanned with CodeQL on every pull request and once a week; [what the scan leaves out](.github/codeql/config.yml) is code that never reaches a user.
