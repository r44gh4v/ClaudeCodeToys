//! Usage figures from Claude Code's session transcripts.
//!
//! Token counts are what the API reported for each response. One response
//! is written to the transcript as several records that repeat the same
//! usage, so counts are taken once per message id. Cost is not computed
//! here: the only cost figure is the estimate Claude Code itself recorded
//! for each session, passed through and labelled as such.
//!
//! The transcript format is internal to Claude Code and changes between
//! versions, so reading is defensive: anything unrecognised is skipped.

use std::borrow::Borrow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::Json;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TokenTotals {
    pub input: u64,
    pub output: u64,
    /// Input read from the prompt cache.
    pub cache_read: u64,
    /// Input written to the prompt cache.
    pub cache_write: u64,
}

impl TokenTotals {
    pub fn add(&mut self, other: &TokenTotals) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
    }

    pub fn total(&self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct UsageDay {
    /// `YYYY-MM-DD`, in UTC.
    pub date: String,
    pub tokens: TokenTotals,
    pub messages: u32,
    pub sessions: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct UsageByModel {
    pub model: String,
    pub tokens: TokenTotals,
    pub messages: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct UsageByProject {
    /// Working directory the sessions ran in.
    pub path: String,
    pub tokens: TokenTotals,
    pub messages: u32,
    pub sessions: u32,
    /// Sum of Claude Code's own cost estimates for these sessions.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub recorded_cost_usd: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct UsageSummary {
    /// First and last day included, `YYYY-MM-DD` in UTC.
    pub from: String,
    pub to: String,
    pub totals: TokenTotals,
    pub messages: u32,
    pub sessions: u32,
    /// One entry per day in the range, including days with no activity.
    pub days: Vec<UsageDay>,
    pub models: Vec<UsageByModel>,
    pub projects: Vec<UsageByProject>,
    /// Sum of the cost estimates Claude Code recorded for sessions in the
    /// range. An estimate at list price, not a bill.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub recorded_cost_usd: Option<f64>,
    /// The most input one response was sent, cached parts included: how full
    /// the context got. Derived from the token counts, not reported as such.
    #[cfg_attr(feature = "ts", ts(optional = nullable))]
    pub largest_context: Option<u64>,
    /// Sessions in the range that carry a recorded estimate.
    pub sessions_with_cost: u32,
    /// Some session used a model Claude Code had no price for.
    pub cost_incomplete: bool,
    pub files_read: u32,
    /// Files that could not be read or held nothing recognisable.
    pub files_skipped: u32,
    /// Plain-language caveats about the figures.
    pub notes: Vec<String>,
}

/// Usage of one API response. A year of use is hundreds of thousands of these
/// kept in memory, so the values that repeat are shared within a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageUsage {
    pub id: String,
    pub session: Arc<str>,
    /// `YYYY-MM-DD` taken from the record's UTC timestamp.
    pub date: Arc<str>,
    pub model: Arc<str>,
    pub cwd: Arc<str>,
    pub tokens: TokenTotals,
}

/// The cost estimate Claude Code recorded for a session.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionCost {
    pub session: String,
    pub total_usd: f64,
    pub unknown_model_cost: bool,
}

/// What one transcript file contributes. Small enough to cache.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TranscriptDigest {
    pub messages: Vec<MessageUsage>,
    pub cost: Option<SessionCost>,
}

fn u64_at(value: &Json, key: &str) -> u64 {
    value.get(key).and_then(Json::as_u64).unwrap_or(0)
}

/// The one shared copy of `value`.
fn shared(seen: &mut HashSet<Arc<str>>, value: &str) -> Arc<str> {
    if let Some(known) = seen.get(value) {
        return known.clone();
    }
    let new: Arc<str> = value.into();
    seen.insert(new.clone());
    new
}

/// Reads one transcript. Lines that are not usage records are skipped
/// without being parsed, which keeps large transcripts cheap.
pub fn digest_transcript(text: &str, fallback_session: &str) -> TranscriptDigest {
    let mut by_id: HashMap<String, usize> = HashMap::new();
    let mut digest = TranscriptDigest::default();
    let mut seen = HashSet::new();

    for line in text.lines() {
        let is_assistant = line.contains("\"type\":\"assistant\"");
        let is_cost = line.contains("\"type\":\"cost-state\"");
        if !is_assistant && !is_cost {
            continue;
        }
        let Ok(record) = serde_json::from_str::<Json>(line) else {
            continue;
        };
        let kind = record.get("type").and_then(Json::as_str).unwrap_or_default();
        let session = record.get("sessionId").and_then(Json::as_str).unwrap_or(fallback_session).to_owned();

        if kind == "cost-state" {
            if let Some(total) = record.get("totalCostUSD").and_then(Json::as_f64) {
                // The figure is cumulative: the last record is the session total.
                digest.cost = Some(SessionCost {
                    session,
                    total_usd: total,
                    unknown_model_cost: record.get("hasUnknownModelCost").and_then(Json::as_bool).unwrap_or(false),
                });
            }
            continue;
        }
        if kind != "assistant" {
            continue;
        }
        let Some(message) = record.get("message") else { continue };
        let (Some(id), Some(usage)) = (message.get("id").and_then(Json::as_str), message.get("usage")) else {
            continue;
        };
        let tokens = TokenTotals {
            input: u64_at(usage, "input_tokens"),
            output: u64_at(usage, "output_tokens"),
            cache_read: u64_at(usage, "cache_read_input_tokens"),
            cache_write: u64_at(usage, "cache_creation_input_tokens"),
        };
        if tokens.total() == 0 {
            continue; // placeholder messages written by the client itself
        }
        let date: String = record.get("timestamp").and_then(Json::as_str).unwrap_or_default().chars().take(10).collect();
        if date.len() != 10 {
            continue;
        }
        let usage = MessageUsage {
            id: id.to_owned(),
            session: shared(&mut seen, &session),
            date: shared(&mut seen, &date),
            model: shared(&mut seen, message.get("model").and_then(Json::as_str).unwrap_or("unknown")),
            cwd: shared(&mut seen, record.get("cwd").and_then(Json::as_str).unwrap_or_default()),
            tokens,
        };
        // The same response appears once per content block. Keep one.
        match by_id.get(id) {
            Some(index) => digest.messages[*index] = usage,
            None => {
                by_id.insert(id.to_owned(), digest.messages.len());
                digest.messages.push(usage);
            }
        }
    }
    digest
}

/// Every date from `from` to `to` inclusive (`YYYY-MM-DD`).
fn date_range(from: &str, to: &str) -> Vec<String> {
    fn parse(date: &str) -> Option<(i32, u32, u32)> {
        let mut parts = date.split('-');
        Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
    }
    fn days_in(year: i32, month: u32) -> u32 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            _ if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
            _ => 28,
        }
    }
    let (Some(mut current), Some(end)) = (parse(from), parse(to)) else {
        return Vec::new();
    };
    let mut dates = Vec::new();
    while current <= end && dates.len() < 800 {
        dates.push(format!("{:04}-{:02}-{:02}", current.0, current.1, current.2));
        current.2 += 1;
        if current.2 > days_in(current.0, current.1) {
            current.2 = 1;
            current.1 += 1;
            if current.1 > 12 {
                current.1 = 1;
                current.0 += 1;
            }
        }
    }
    dates
}

/// The date `days` before `date` (`YYYY-MM-DD`), for range starts.
pub fn days_before(date: &str, days: u32) -> String {
    let mut parts = date.split('-').filter_map(|p| p.parse::<i64>().ok());
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return date.to_owned();
    };
    // Civil-from-days arithmetic (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let z = era * 146_097 + doe - 719_468 - i64::from(days);
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Combines transcript digests into a summary for a date range.
/// Takes the digests as they are held, so that a cache is summed without a copy.
pub fn summarise<D: Borrow<TranscriptDigest>>(digests: &[D], from: &str, to: &str) -> UsageSummary {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut by_day: BTreeMap<&str, (TokenTotals, u32, HashSet<&str>)> = BTreeMap::new();
    let mut by_model: HashMap<&str, (TokenTotals, u32)> = HashMap::new();
    let mut by_project: HashMap<&str, (TokenTotals, u32, HashSet<&str>)> = HashMap::new();
    let mut sessions: HashSet<&str> = HashSet::new();
    let mut session_cwd: HashMap<&str, &str> = HashMap::new();
    let mut summary = UsageSummary { from: from.to_owned(), to: to.to_owned(), ..UsageSummary::default() };

    for digest in digests {
        for message in &digest.borrow().messages {
            if &*message.date < from || &*message.date > to {
                continue;
            }
            // A resumed session can repeat earlier messages in a new file.
            if !seen.insert(message.id.as_str()) {
                continue;
            }
            summary.totals.add(&message.tokens);
            let context = message.tokens.input + message.tokens.cache_read + message.tokens.cache_write;
            summary.largest_context = summary.largest_context.max(Some(context));
            summary.messages += 1;
            sessions.insert(&*message.session);
            session_cwd.entry(&*message.session).or_insert(&*message.cwd);

            let day = by_day.entry(&*message.date).or_default();
            day.0.add(&message.tokens);
            day.1 += 1;
            day.2.insert(&*message.session);

            let model = by_model.entry(&*message.model).or_default();
            model.0.add(&message.tokens);
            model.1 += 1;

            let project = by_project.entry(&*message.cwd).or_default();
            project.0.add(&message.tokens);
            project.1 += 1;
            project.2.insert(&*message.session);
        }
    }
    summary.sessions = sessions.len() as u32;

    // Recorded cost: only for sessions with activity in the range.
    let mut cost_by_project: HashMap<&str, f64> = HashMap::new();
    let mut counted: HashSet<&str> = HashSet::new();
    let mut total_cost = 0.0;
    for cost in digests.iter().filter_map(|digest| digest.borrow().cost.as_ref()) {
        if !sessions.contains(cost.session.as_str()) || !counted.insert(cost.session.as_str()) {
            continue;
        }
        total_cost += cost.total_usd;
        summary.sessions_with_cost += 1;
        summary.cost_incomplete |= cost.unknown_model_cost;
        if let Some(cwd) = session_cwd.get(cost.session.as_str()) {
            *cost_by_project.entry(cwd).or_default() += cost.total_usd;
        }
    }
    summary.recorded_cost_usd = (summary.sessions_with_cost > 0).then_some(total_cost);

    summary.days = date_range(from, to)
        .into_iter()
        .map(|date| match by_day.get(date.as_str()) {
            Some((tokens, messages, day_sessions)) => UsageDay { date, tokens: *tokens, messages: *messages, sessions: day_sessions.len() as u32 },
            None => UsageDay { date, tokens: TokenTotals::default(), messages: 0, sessions: 0 },
        })
        .collect();

    summary.models = by_model.into_iter().map(|(model, (tokens, messages))| UsageByModel { model: model.to_owned(), tokens, messages }).collect();
    summary.models.sort_by(|a, b| b.tokens.total().cmp(&a.tokens.total()).then_with(|| a.model.cmp(&b.model)));

    summary.projects = by_project
        .into_iter()
        .map(|(path, (tokens, messages, project_sessions))| UsageByProject {
            path: path.to_owned(),
            tokens,
            messages,
            sessions: project_sessions.len() as u32,
            recorded_cost_usd: cost_by_project.get(path).copied(),
        })
        .collect();
    summary.projects.sort_by(|a, b| b.tokens.total().cmp(&a.tokens.total()).then_with(|| a.path.cmp(&b.path)));
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assistant(id: &str, session: &str, day: &str, model: &str, cwd: &str, input: u64, output: u64) -> String {
        format!(
            r#"{{"type":"assistant","sessionId":"{session}","timestamp":"{day}T10:00:00.000Z","cwd":"{cwd}","message":{{"id":"{id}","model":"{model}","usage":{{"input_tokens":{input},"output_tokens":{output},"cache_read_input_tokens":100,"cache_creation_input_tokens":10}}}}}}"#
        )
    }

    #[test]
    fn counts_each_response_once() {
        let text = [
            assistant("msg_1", "s1", "2026-11-10", "claude-opus-5-5", "/work/app", 5, 20),
            // Same response written again for a second content block.
            assistant("msg_1", "s1", "2026-11-10", "claude-opus-5-5", "/work/app", 5, 20),
            assistant("msg_1", "s1", "2026-11-10", "claude-opus-5-5", "/work/app", 5, 20),
            assistant("msg_2", "s1", "2026-11-10", "claude-opus-5-5", "/work/app", 7, 30),
            r#"{"type":"user","message":{"role":"user","content":"\"type\":\"assistant\" appears in text"}}"#.to_owned(),
            "not json at all \"type\":\"assistant\"".to_owned(),
            r#"{"type":"cost-state","sessionId":"s1","totalCostUSD":0.5}"#.to_owned(),
            r#"{"type":"cost-state","sessionId":"s1","totalCostUSD":1.25,"hasUnknownModelCost":true}"#.to_owned(),
        ]
        .join("\n");
        let digest = digest_transcript(&text, "fallback");
        assert_eq!(digest.messages.len(), 2);
        assert_eq!(digest.messages[0].tokens, TokenTotals { input: 5, output: 20, cache_read: 100, cache_write: 10 });
        assert_eq!(digest.cost, Some(SessionCost { session: "s1".into(), total_usd: 1.25, unknown_model_cost: true }));
    }

    #[test]
    fn repeated_values_are_held_once() {
        let text = [assistant("a", "s1", "2026-11-10", "m", "/work/app", 1, 1), assistant("b", "s1", "2026-11-10", "m", "/work/app", 1, 1)].join("\n");
        let messages = digest_transcript(&text, "s1").messages;
        let pairs = [
            (&messages[0].session, &messages[1].session),
            (&messages[0].date, &messages[1].date),
            (&messages[0].model, &messages[1].model),
            (&messages[0].cwd, &messages[1].cwd),
        ];
        assert!(pairs.iter().all(|(one, two)| Arc::ptr_eq(one, two)));
    }

    #[test]
    fn skips_placeholders_and_unrecognised_records() {
        let text = [
            r#"{"type":"assistant","sessionId":"s","timestamp":"2026-11-10T00:00:00Z","message":{"id":"m","model":"<synthetic>","usage":{"input_tokens":0,"output_tokens":0}}}"#,
            r#"{"type":"assistant","sessionId":"s","timestamp":"2026-11-10T00:00:00Z","message":{"model":"x","usage":{"input_tokens":3}}}"#,
            r#"{"type":"assistant","sessionId":"s","message":{"id":"m2","usage":{"input_tokens":3}}}"#,
            r#"{"type":"some-future-record","payload":{}}"#,
        ]
        .join("\n");
        assert_eq!(digest_transcript(&text, "s"), TranscriptDigest::default());
    }

    #[test]
    fn summarises_by_day_model_and_project() {
        let one = digest_transcript(
            &[
                assistant("a", "s1", "2026-11-10", "claude-opus-5-5", "/work/app", 10, 100),
                assistant("b", "s1", "2026-11-12", "claude-sonnet-5-5", "/work/app", 20, 200),
                r#"{"type":"cost-state","sessionId":"s1","totalCostUSD":2.0}"#.to_owned(),
            ]
            .join("\n"),
            "s1",
        );
        let two = digest_transcript(
            &[
                // Resumed session repeats message `b`, then adds `c` elsewhere.
                assistant("b", "s2", "2026-11-12", "claude-sonnet-5-5", "/work/app", 20, 200),
                assistant("c", "s2", "2026-11-12", "claude-opus-5-5", "/work/site", 1, 1),
                assistant("old", "s2", "2026-10-01", "claude-opus-5-5", "/work/site", 999, 999),
                r#"{"type":"cost-state","sessionId":"s2","totalCostUSD":0.5}"#.to_owned(),
            ]
            .join("\n"),
            "s2",
        );
        let summary = summarise(&[one, two], "2026-11-10", "2026-11-12");

        assert_eq!(summary.messages, 3, "the repeated message counts once and the old one is out of range");
        assert_eq!(summary.sessions, 2);
        assert_eq!(summary.totals.input, 31);
        assert_eq!(summary.totals.output, 301);
        // Input, cache read and cache write of the fullest response.
        assert_eq!(summary.largest_context, Some(20 + 100 + 10));
        assert_eq!(
            summary.days.iter().map(|d| (d.date.as_str(), d.messages)).collect::<Vec<_>>(),
            vec![("2026-11-10", 1), ("2026-11-11", 0), ("2026-11-12", 2)]
        );
        // Opus: two messages (332 tokens with cache); Sonnet: one (330).
        assert_eq!(summary.models.iter().map(|m| (m.model.as_str(), m.messages)).collect::<Vec<_>>(), vec![("claude-opus-5-5", 2), ("claude-sonnet-5-5", 1)]);
        assert_eq!(summary.projects[0].path, "/work/app");
        assert_eq!(summary.projects[0].sessions, 1);
        assert_eq!(summary.recorded_cost_usd, Some(2.5));
        assert_eq!(summary.sessions_with_cost, 2);
        assert!(!summary.cost_incomplete);
    }

    #[test]
    fn no_data_means_no_cost_claim() {
        let summary = summarise::<TranscriptDigest>(&[], "2026-11-01", "2026-11-03");
        assert_eq!(summary.recorded_cost_usd, None);
        assert_eq!(summary.largest_context, None);
        assert_eq!(summary.days.len(), 3);
        assert_eq!(summary.messages, 0);
    }

    #[test]
    fn date_arithmetic() {
        assert_eq!(days_before("2026-11-17", 0), "2026-11-17");
        assert_eq!(days_before("2026-11-17", 17), "2026-10-31");
        assert_eq!(days_before("2026-03-01", 1), "2026-02-28");
        assert_eq!(days_before("2024-03-01", 1), "2024-02-29");
        assert_eq!(days_before("2026-01-01", 1), "2025-12-31");
        assert_eq!(date_range("2026-12-30", "2027-01-02"), vec!["2026-12-30", "2026-12-31", "2027-01-01", "2027-01-02"]);
        assert!(date_range("bad", "2026-01-01").is_empty());
    }
}
