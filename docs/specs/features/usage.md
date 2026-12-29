# Usage

Status: describes the feature as built.

Code: `apps/desktop/src/features/usage` (`UsagePage.svelte`, `DayBars.svelte`), `lib/format.ts`; `crates/application/src/usage.rs`; `crates/domain/src/usage.rs`.

## Purpose

Show how much Claude Code has been used in an environment: tokens per day, per model and per project, with the number of responses and sessions. The figures come from the session transcripts Claude Code keeps on the machine. Nothing is sent anywhere, and the app computes no cost of its own.

## User stories

- As a user I can see how many tokens I used in the last 7, 30 or 90 days and on which days.
- As a user I can see which models answered and which project folders the usage belongs to.
- As a user I can read the day figures as a table instead of a chart.
- As a user I am told what the figures do and do not mean, including that a cost shown is an estimate and not a bill.

## Functional requirements

1. The page asks for a period of 7, 30 (default) or 90 days, kept in the address (`?days=`). The backend clamps the number of days to between 1 and 366.
2. The range ends today and starts `days - 1` days earlier. Dates are UTC and taken from the first ten characters of each record's timestamp.
3. Transcript files are found under the `projects` folder of the configuration directory: `<project folder>/<session>.jsonl`, and `<project folder>/<session>/subagents/*.jsonl`.
4. A file is read line by line. Only lines that hold a response record or a cost record are parsed; every other line is skipped unparsed. A response is counted when it has a message id, a usage object with a non-zero token total, and a dated timestamp.
5. Tokens are four counts: input, output, read from cache, written to cache.
6. The same response appears in a transcript once per content block: within a file the last record for a message id is kept. Across files a message id is counted once, so a resumed session does not double its earlier messages.
7. The summary holds totals, responses, sessions, one entry per day in the range (days without activity included), usage per model and per working folder (both largest first), and the count of files read and skipped.
8. Cost: a transcript may hold Claude Code's own running cost estimate for its session. The last such figure in a file is that session's total. The summary adds the totals of sessions that had activity in the range, counts how many sessions had one, and flags when any was marked as including a model without a known price. Per project, the cost of a session goes to the folder of its first counted message.
9. Notes are added in words: how long Claude Code keeps transcripts (the user settings' `cleanupPeriodDays`, else 30 days), that counts are as reported per response and days are UTC, that the cost is an estimate at list price and not a bill, that the estimate is incomplete or covers only some sessions, and how many files could not be read.
10. The page shows: the token total with its four parts; responses, sessions and active days; the cost with an "Estimate" label when present; tokens per day as bars or as a table; a bar per model; a row per project folder, with the project's name where it is registered; the notes; and how many files were read.
11. The bar chart labels a few days, shows a day's figures on hover or focus, and moves between days with the arrow keys.
12. A period with no responses shows an empty state.
13. The largest conversation size is the largest sum of input, cache read and cache write tokens of one response in the period, labelled as derived. It is absent when there are no responses.
14. "Export figures" saves the days, models and folders as a CSV file where the user chooses, with the cost estimate of each folder and, when there is one, a row for the period's total. A text field that a spreadsheet would run as a formula is written with a leading apostrophe.
15. A session has one recorded cost, for all of it, so a session with any activity in the period adds its whole cost, earlier spending included. The page says so in the notes under the figures and in the hint on "Estimate", and the exported file says so in a row of its own.

## Non-functional requirements

- Each file's digest is cached in memory by environment and path, together with the file's size and modification time (`FileStat.modified`, read the same way for the host and for WSL through its share). Digests of transcripts that are gone are dropped. A second request reads only files whose size or modification time changed. Where the file system gives no modification time, size alone decides.
- Up to four files are read at once. A file over 256 MiB is skipped.
- Message content is never kept: a digest holds ids, dates, model names, folders and token counts.
- The transcript format is internal to Claude Code and may change. Reading is defensive: unrecognised lines and records are skipped, not errors.
- The page keeps a result for 60 seconds before asking again.

## Inputs and outputs

| Input | Output |
|---|---|
| Environment, number of days | `UsageSummary` |

## Data contracts

| Command | Arguments | Result |
|---|---|---|
| `usage_summary` | `UsageQuery` (`environment`, `days`) | `UsageSummary` (`TokenTotals`, `UsageDay[]`, `UsageByModel[]`, `UsageByProject[]`, `recordedCostUsd`, `sessionsWithCost`, `costIncomplete`, `largestContext`, `filesRead`, `filesSkipped`, `notes`) |

## Dependencies

Environments (the configuration folder; a stopped WSL distribution is started if its folders are not yet known). The file port, read directly: transcripts are read-only under the file policy and nothing here writes.

## Edge cases

- A record without a session id takes the file name as its session.
- A record without a model is counted under "unknown"; one without a working folder under an empty path, shown as "(unknown folder)".
- A placeholder record with zero tokens is not counted.
- A file rewritten at the same size is read again, because its modification time changes. A rewrite that keeps both size and modification time is served from the cache until the app restarts.
- A file that holds nothing recognisable counts as read, not skipped.
- Transcripts Claude Code has already deleted are gone: a long period can show less than was used.
- The period ends on the UTC date, which can differ from the local date near midnight.

## Error handling

| Situation | Behaviour |
|---|---|
| Environment cannot be reached | `ENV_UNAVAILABLE`, error state with retry |
| A folder cannot be listed | Treated as empty |
| A file cannot be read, or is too large | Skipped and counted in `filesSkipped`, with a note |
| A line is not valid JSON | Skipped |

## Security implications

- Transcripts hold conversations. Only usage fields are taken from them, and only aggregates leave the backend.
- Project folder paths are shown. They are the user's own paths and stay on the machine.
- No network request is made.
- The cost figure is passed through from Claude Code and labelled as its estimate. The app has no price table.

## Acceptance criteria

1. Each response is counted once, however many records repeat it.
2. Placeholder and unrecognised records are skipped.
3. A summary groups by day, model and project, with empty days included and largest first.
4. With no recorded cost there is no cost figure.
5. Date arithmetic is right across month and year ends and leap days.
6. Usage is read from transcripts and subagent transcripts, out-of-range messages are left out, the retention note reflects the setting, and a file that grows, or is rewritten at the same size, is read again.
7. A request for zero days covers one day.
8. The page shows the total, the parts, the chart or table, models and projects for the chosen period.
9. Small numbers are shown whole and large ones shortened, whatever the reader's region.
10. A file over the size limit is skipped and reported.

## Testing

| Criterion | Covered by |
|---|---|
| 1 | `domain/src/usage.rs::counts_each_response_once` |
| 2 | `usage.rs::skips_placeholders_and_unrecognised_records` |
| 3 | `usage.rs::summarises_by_day_model_and_project` |
| 4 | `usage.rs::no_data_means_no_cost_claim` |
| 5 | `usage.rs::date_arithmetic` |
| 6, 7 | `feature_tests::usage_is_read_from_transcripts_and_cached` |
| 8 | Journey "Usage shows the period chosen, as a chart or a table, and the chart follows the arrow keys" |
| 9 | `lib/format.test.ts` ("count and compact") |
| 10 | `feature_tests::a_transcript_too_large_or_unreadable_is_left_out_and_said_so` |

The export and its sentence about the cost are covered by `features/usage/export.test.ts`; the sentence on the page by the journey named for criterion 8.

`feature_tests::usage_is_read_from_transcripts_and_cached` also rewrites a transcript at the same size and checks it is read again; `infrastructure/src/fs.rs` tests check that a real file reports its modification time.

## Not built

- A cost computed by the app, or prices of any kind.
- Limits, quotas or plan information.
- Usage per session, per hour, or per tool.
- Local-time days, and a custom date range.
- The cache columns in the per-day table: it shows total, input and output only.
