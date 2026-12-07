//! Duration and time-range parsing for time log lines.

use chrono::{NaiveTime, Timelike};

use crate::model::Minutes;

const MINUTES_PER_DAY: Minutes = 24 * 60;

/// Parses a duration: `2h`, `2h30`, `2h30m`, `45m`, `90m` or a fractional hour such as `1.5h`.
///
/// Returns `None` for zero, negative, empty or otherwise malformed input, including
/// minutes of 60 or more after hours (`2h75`). Fractions of a minute round to the
/// nearest minute.
pub fn parse_duration(s: &str) -> Option<Minutes> {
    let (hours, rest) = take_number(s)?;
    let minutes = match rest.strip_prefix('h') {
        Some(after_h) => {
            let hours_part = match hours {
                Number::Whole(h) => h.checked_mul(60)?,
                Number::Fraction(h) => (h * 60.0).round() as u64,
            };
            let extra = match (after_h, hours) {
                ("", _) => 0,
                (_, Number::Fraction(_)) => return None,
                (tail, Number::Whole(_)) => {
                    let tail = tail.strip_suffix('m').unwrap_or(tail);
                    match take_number(tail)? {
                        (Number::Whole(m), "") if m < 60 => m,
                        _ => return None,
                    }
                }
            };
            hours_part.checked_add(extra)?
        }
        None => match (hours, rest) {
            (Number::Whole(m), "m") => m,
            _ => return None,
        },
    };
    Minutes::try_from(minutes).ok().filter(|&m| m > 0)
}

/// Parses `HH:MM-HH:MM` on a 24-hour clock into start, end and the minutes between them.
///
/// An end at or before the start crosses midnight, so `12:00-12:00` is 24 hours.
pub fn parse_range(s: &str) -> Option<(NaiveTime, NaiveTime, Minutes)> {
    let (start, end) = s.split_once('-')?;
    let (start, end) = (parse_clock(start)?, parse_clock(end)?);
    let (from, to) = (minutes_of_day(start), minutes_of_day(end));
    let span = if to > from {
        to - from
    } else {
        to + MINUTES_PER_DAY - from
    };
    Some((start, end, span))
}

fn minutes_of_day(t: NaiveTime) -> Minutes {
    t.hour() * 60 + t.minute()
}

/// Strict two-digit `HH:MM`.
fn parse_clock(s: &str) -> Option<NaiveTime> {
    let b = s.as_bytes();
    if b.len() != 5 || b[2] != b':' || ![0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit()) {
        return None;
    }
    NaiveTime::from_hms_opt(s[0..2].parse().ok()?, s[3..5].parse().ok()?, 0)
}

#[derive(Clone, Copy)]
enum Number {
    Whole(u64),
    Fraction(f64),
}

/// Splits a leading `digits` or `digits.digits` number off `s`.
fn take_number(s: &str) -> Option<(Number, &str)> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let int_len = digits(s);
    if int_len == 0 {
        return None;
    }
    let after_int = &s[int_len..];
    if let Some(frac) = after_int.strip_prefix('.') {
        let frac_len = digits(frac);
        if frac_len == 0 {
            return None;
        }
        let end = int_len + 1 + frac_len;
        return Some((Number::Fraction(s[..end].parse().ok()?), &s[end..]));
    }
    Some((Number::Whole(s[..int_len].parse().ok()?), after_int))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike;

    #[test]
    fn durations() {
        assert_eq!(parse_duration("2h"), Some(120));
        assert_eq!(parse_duration("2h30"), Some(150));
        assert_eq!(parse_duration("2h30m"), Some(150));
        assert_eq!(parse_duration("45m"), Some(45));
        assert_eq!(parse_duration("1.5h"), Some(90));
        assert_eq!(parse_duration("0h"), None);
        assert_eq!(parse_duration("2hrs"), None);
        assert_eq!(parse_duration(""), None);
        assert_eq!(parse_duration("h30"), None);
    }

    #[test]
    fn duration_edge_cases() {
        assert_eq!(parse_duration("90m"), Some(90));
        assert_eq!(parse_duration("0.01h"), Some(1));
        assert_eq!(parse_duration("0.001h"), None);
        assert_eq!(parse_duration("1.5h30"), None);
        assert_eq!(parse_duration("1.5h30m"), None);
        assert_eq!(parse_duration("1.h"), None);
        assert_eq!(parse_duration(".5h"), None);
        assert_eq!(parse_duration("-2h"), None);
        assert_eq!(parse_duration("2h0"), Some(120));
        assert_eq!(parse_duration("0h0m"), None);
        assert_eq!(parse_duration("2h30mm"), None);
        assert_eq!(parse_duration("2h59"), Some(179));
        assert_eq!(parse_duration("2h60"), None);
        assert_eq!(parse_duration("2h75"), None);
        assert_eq!(parse_duration("2h75m"), None);
        assert_eq!(parse_duration("99999999999999999999h"), None);
    }

    #[test]
    fn ranges() {
        let (s, e, m) = parse_range("09:00-11:30").unwrap();
        assert_eq!(
            (s.hour(), s.minute(), e.hour(), e.minute(), m),
            (9, 0, 11, 30, 150)
        );
        assert_eq!(parse_range("22:30-01:00").unwrap().2, 150);
        assert_eq!(parse_range("12:00-12:00").unwrap().2, 1440);
        assert_eq!(parse_range("9:00-11:30"), None);
        assert_eq!(parse_range("09:00-24:00"), None);
        assert_eq!(parse_range("09:60-10:00"), None);
        assert_eq!(parse_range("09:00"), None);
    }
}
