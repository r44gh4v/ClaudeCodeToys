## What and why

<!-- What this changes and the reason. Link the issue if there is one. -->

## How it was checked

<!-- Commands run, and for interface changes what you looked at. -->

Platforms run on:

- [ ] Windows
- [ ] WSL
- [ ] macOS
- [ ] Linux

## Checklist

- [ ] `cargo fmt --all` and `pnpm verify` pass
- [ ] Tests cover the behaviour added or changed
- [ ] Contract changes include the regenerated bindings (`pnpm contracts`)
- [ ] Configuration is saved only through the existing write path; file access goes through the policy check
- [ ] New dependencies and assets have an allowed license (`docs/legal/third-party-audit.md`)
- [ ] Documents made untrue by this change are updated, including `PRIVACY.md` if network or data handling changed
- [ ] Commits are signed off (`git commit -s`)
