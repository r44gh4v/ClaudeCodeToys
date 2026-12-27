//! Rules for the change history: how long recorded changes are kept.
//!
//! The history is the app's own record of every change it made, with the
//! content needed to undo it. It keeps everything until the user deletes
//! it. A retention, when the user chooses one, removes what is older than
//! that each time the app starts.

use crate::Json;

/// The preference that holds the retention, as `{ "keepDays": 90 }`.
pub const RETENTION_PREF: &str = "history";

/// The most days that can be asked for: about ten years.
pub const MAX_DAYS: u32 = 3650;

/// Checks a number of days given by the user.
pub fn check_days(days: u32) -> Result<u32, String> {
    if (1..=MAX_DAYS).contains(&days) { Ok(days) } else { Err(format!("Choose a number of days from 1 to {MAX_DAYS}.")) }
}

/// Reads the retention preference. `Ok(None)` keeps everything, which is
/// also what a missing preference means. A value the app cannot use is an
/// error, so the caller can report it and keep everything.
pub fn retention_days(value: &Json) -> Result<Option<u32>, String> {
    let days = match value {
        Json::Null => return Ok(None),
        Json::Object(map) => match map.get("keepDays") {
            None | Some(Json::Null) => return Ok(None),
            Some(days) => days,
        },
        _ => return Err("the history preference is not an object".to_owned()),
    };
    days.as_u64()
        .and_then(|days| u32::try_from(days).ok())
        .filter(|days| (1..=MAX_DAYS).contains(days))
        .map(Some)
        .ok_or_else(|| format!("keepDays must be a whole number from 1 to {MAX_DAYS}"))
}

/// The moment `days` days before `now`, written exactly as `now` is apart
/// from the date, so that recorded times compare with it correctly as text.
/// `now` is an RFC 3339 time (`2026-12-01T10:00:00Z`); `None` when it is not
/// one.
pub fn days_before(now: &str, days: u32) -> Option<String> {
    let bytes = now.as_bytes();
    if bytes.len() < 11 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[10] != b'T' {
        return None;
    }
    let number = |range: std::ops::Range<usize>| now.get(range).filter(|text| text.bytes().all(|b| b.is_ascii_digit()))?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    let (year, month, day) = civil_from_days(days_from_civil(year, month, day) - i64::from(days));
    if !(0..=9999).contains(&year) {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{day:02}{}", &now[10..]))
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 of a date in the proleptic Gregorian calendar.
/// The well-known algorithm by Howard Hinnant ("chrono-compatible
/// low-level date algorithms").
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The inverse of [`days_from_civil`].
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn days_before_crosses_months_years_and_leap_days() {
        assert_eq!(days_before("2026-12-01T10:00:00Z", 30).as_deref(), Some("2026-11-01T10:00:00Z"));
        assert_eq!(days_before("2026-01-05T23:59:59Z", 10).as_deref(), Some("2025-12-26T23:59:59Z"));
        assert_eq!(days_before("2024-03-01T00:00:00Z", 1).as_deref(), Some("2024-02-29T00:00:00Z"), "2024 is a leap year");
        assert_eq!(days_before("2023-03-01T00:00:00Z", 1).as_deref(), Some("2023-02-28T00:00:00Z"));
        assert_eq!(days_before("2100-03-01T00:00:00Z", 1).as_deref(), Some("2100-02-28T00:00:00Z"), "a century is not a leap year");
        assert_eq!(days_before("2000-03-01T00:00:00Z", 1).as_deref(), Some("2000-02-29T00:00:00Z"), "unless it divides by 400");
        assert_eq!(days_before("2026-12-01T10:00:00Z", 3650).as_deref(), Some("2016-12-03T10:00:00Z"));
        assert_eq!(days_before("2026-12-01T10:00:00Z", 0).as_deref(), Some("2026-12-01T10:00:00Z"));
    }

    #[test]
    fn days_before_keeps_the_time_exactly_as_written() {
        assert_eq!(days_before("2026-12-01T10:00:00.250Z", 1).as_deref(), Some("2026-11-30T10:00:00.250Z"));
        assert_eq!(days_before("2026-12-01T10:00:00+02:00", 1).as_deref(), Some("2026-11-30T10:00:00+02:00"));
    }

    #[test]
    fn days_before_refuses_what_is_not_a_time() {
        for bad in ["", "2026-12-01", "2026/12/01T10:00:00Z", "2026-13-01T10:00:00Z", "2026-02-30T10:00:00Z", "20x6-12-01T10:00:00Z", "+026-12-01T10:00:00Z"] {
            assert_eq!(days_before(bad, 1), None, "{bad}");
        }
        assert_eq!(days_before("0000-01-01T00:00:00Z", 1), None, "before the year 0");
    }

    #[test]
    fn the_retention_preference_is_read_strictly() {
        assert_eq!(retention_days(&json!(null)), Ok(None));
        assert_eq!(retention_days(&json!({})), Ok(None), "absent keeps everything");
        assert_eq!(retention_days(&json!({ "keepDays": null })), Ok(None));
        assert_eq!(retention_days(&json!({ "keepDays": 90 })), Ok(Some(90)));
        assert_eq!(retention_days(&json!({ "keepDays": 90, "future": true })), Ok(Some(90)), "other keys are left for later versions");
        for bad in [
            json!({ "keepDays": 0 }),
            json!({ "keepDays": -3 }),
            json!({ "keepDays": 1.5 }),
            json!({ "keepDays": "90" }),
            json!({ "keepDays": 3651 }),
            json!(90),
        ] {
            assert!(retention_days(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn days_are_checked() {
        assert_eq!(check_days(1), Ok(1));
        assert_eq!(check_days(MAX_DAYS), Ok(MAX_DAYS));
        assert!(check_days(0).is_err());
        assert!(check_days(MAX_DAYS + 1).is_err());
    }
}
