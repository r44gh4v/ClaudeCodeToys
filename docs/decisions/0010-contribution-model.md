# 0010. Contribution model: Developer Certificate of Origin

Status: accepted. Date: 2026-11-17.

## Context

A project that accepts outside contributions needs contributors to confirm they have the right to submit their work under the project's license. The two usual ways are a Developer Certificate of Origin (DCO) and a Contributor License Agreement (CLA).

| | DCO | CLA |
|---|---|---|
| What the contributor does | Adds a `Signed-off-by` line to each commit (`git commit -s`) | Signs an agreement once, usually through a bot |
| What it gives the project | A statement that the contributor may submit the work under the project's license | The same, plus whatever extra rights the agreement grants, often the right to relicense |
| Friction | Low. No account, no document | Higher. Some contributors and employers will not sign |
| Upkeep | A check that every commit is signed off | An agreement text, a signing service, a record of signatures, and legal review of the text |
| Lets the project change license later | Only with every contributor's consent | Yes, if the agreement says so |

## Decision

Use the DCO, version 1.1. Contributions are accepted under the project's license ("inbound equals outbound"), and each commit carries a sign-off.

## Why

The simpler option is preferred unless there is a concrete legal or governance reason for the other. There is none: the project has no plan to sell a proprietary edition or to relicense, which are the cases a CLA exists for. A CLA would also need a lawyer to draft and a service to run.

## Consequences

- `CONTRIBUTING.md` explains the sign-off in three lines.
- CI gains a check that pull-request commits are signed off, when pull requests exist.
- Changing the license later needs agreement from every contributor whose work remains. If the maintainer wants to keep that option open, this decision must be revisited **before** the first outside contribution is merged.
