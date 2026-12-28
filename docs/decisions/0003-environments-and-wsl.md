# 0003. Everything addressed as environment plus path; WSL written from inside Linux

Status: accepted. Date: 2026-11-17.

## Context

On Windows a user may run Claude Code natively, inside one or more WSL distributions, or both. Each has its own home folder, configuration, binary and environment variables. Treating WSL as a special case in each feature would multiply every code path.

## Decision

1. An **environment** is `host` or `wsl:<distribution>`. Every file and process operation takes an environment and a path as that environment sees it. Features never ask which kind they are talking to.
2. Path arithmetic is done by the domain's own `pathutil` according to the environment's path style, not by the operating system's path type, so a Windows build handles Linux paths correctly.
3. WSL files are **read** through `\\wsl.localhost\<distribution>\…`.
4. WSL files are **written from inside Linux**: one constant `sh` script, run through `wsl.exe -d <distribution> --exec`, gets paths and permissions as arguments and the content on standard input, fills a temporary file and renames it over the target. Ownership, permissions and atomic rename therefore follow Linux rules. Writing through the network path would create files owned by the wrong user and without an atomic rename. Windows cannot follow Linux links through that path either, so the distribution is asked where they lead.
5. The `claude` binary in a distribution is located once through a login shell (so the user's `PATH` applies) and then called by absolute path with `--exec`, never through a shell string.
6. `wsl.exe` output is decoded as UTF-8 with `WSL_UTF8=1`, falling back to UTF-16 for older versions. Utility distributions (Docker's and similar) are filtered out.

## Alternatives

- **Run a helper inside each distribution.** More capable, but it means installing and updating a second binary on the user's Linux side.
- **Network path for writes as well.** Simpler; rejected for the ownership and atomicity reasons above.

## Consequences

- Every feature works for WSL with no feature-specific code.
- A write into WSL starts one process; it is still slower than a host write.
- A stopped distribution is started by the first probe. The interface says so.
- Discovery from Windows into WSL has been run on a real machine. Writes and links in WSL are tested against a real distribution on request (see the testing strategy).
