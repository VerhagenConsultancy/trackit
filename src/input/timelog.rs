//! Parsing of time log list items such as `2026-10-09 2h30 @bart rate=80 Implemented parser`.

use chrono::{NaiveDate, NaiveTime};

use super::duration::{parse_duration, parse_range};
use crate::model::Minutes;

/// A parsed time log line.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeLogLine {
    pub date: NaiveDate,
    pub minutes: Minutes,
    /// Start and end of day when the line gave a time range instead of a duration.
    pub range: Option<(NaiveTime, NaiveTime)>,
    pub person: Option<String>,
    /// Euros per hour, overriding the person's rate.
    pub rate: Option<f64>,
    /// `None` when the line does not say.
    pub billable: Option<bool>,
    /// Raw Markdown, trimmed.
    pub description: String,
    /// `key=value` tokens with unknown keys, in order of appearance.
    pub unknown_tokens: Vec<String>,
}

/// Outcome of parsing one list item.
#[derive(Debug, Clone, PartialEq)]
pub enum TimeLogParse {
    /// The first token is not shaped like a date; the item is ordinary prose.
    NotATimeLog,
    /// The item starts with a date-shaped token but is malformed; carries a
    /// diagnostic message.
    Invalid(String),
    Log(TimeLogLine),
}

/// Parses the first paragraph of a list item, without its list marker and
/// with its lines joined by a space.
pub fn parse_timelog(text: &str) -> TimeLogParse {
    match parse(text) {
        Ok(Some(line)) => TimeLogParse::Log(line),
        Ok(None) => TimeLogParse::NotATimeLog,
        Err(msg) => TimeLogParse::Invalid(msg),
    }
}

fn parse(text: &str) -> Result<Option<TimeLogLine>, String> {
    let (date_token, rest) = next_token(text);
    if !is_date_shaped(date_token) {
        return Ok(None);
    }
    let date = parse_date(date_token).ok_or_else(|| format!("invalid date `{date_token}`"))?;

    let (when, mut rest) = next_token(rest);
    if when.is_empty() {
        return Err("missing duration or time range".into());
    }
    let (minutes, range) = match (parse_range(when), parse_duration(when)) {
        (Some((start, end, minutes)), _) => (minutes, Some((start, end))),
        (None, Some(minutes)) => (minutes, None),
        (None, None) => return Err(format!("`{when}` is neither a duration nor a time range")),
    };

    let mut line = TimeLogLine {
        date,
        minutes,
        range,
        person: None,
        rate: None,
        billable: None,
        description: String::new(),
        unknown_tokens: Vec::new(),
    };

    loop {
        let (token, after) = next_token(rest);
        if let Some(id) = token.strip_prefix('@') {
            if id.is_empty() {
                return Err("`@` without a person id".into());
            }
            if line.person.replace(id.to_owned()).is_some() {
                return Err("more than one `@person`".into());
            }
        } else if let Some((key, value)) = token.split_once('=') {
            match key {
                "rate" => {
                    let rate = value
                        .parse::<f64>()
                        .ok()
                        .filter(|r| r.is_finite() && *r >= 0.0)
                        .ok_or_else(|| format!("`rate={value}` is not a non-negative number"))?;
                    if line.rate.replace(rate).is_some() {
                        return Err("more than one `rate=`".into());
                    }
                }
                "billable" => {
                    let billable = match value {
                        "true" => true,
                        "false" => false,
                        _ => return Err(format!("`billable={value}` must be `true` or `false`")),
                    };
                    if line.billable.replace(billable).is_some() {
                        return Err("more than one `billable=`".into());
                    }
                }
                _ => line.unknown_tokens.push(token.to_owned()),
            }
        } else {
            break;
        }
        rest = after;
    }

    line.description = rest.trim().to_owned();
    Ok(Some(line))
}

/// Four digits, a dash, one or two digits, a dash, one or two digits: a token
/// meant as a date, valid or not.
fn is_date_shaped(token: &str) -> bool {
    let digits =
        |s: &str, lens: &[usize]| lens.contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts = token.split('-');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(y), Some(m), Some(d), None) => {
            digits(y, &[4]) && digits(m, &[1, 2]) && digits(d, &[1, 2])
        }
        _ => false,
    }
}

/// `YYYY-MM-DD` with zero-padded fields.
fn parse_date(token: &str) -> Option<NaiveDate> {
    if token.len() != 10 {
        return None;
    }
    NaiveDate::parse_from_str(token, "%Y-%m-%d").ok()
}

/// Splits the next whitespace-delimited token off `s`, returning it and the remainder.
/// The remainder keeps its inner spacing. An exhausted input yields an empty token.
fn next_token(s: &str) -> (&str, &str) {
    let s = s.trim_start();
    let end = s.find(char::is_whitespace).unwrap_or(s.len());
    s.split_at(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log(s: &str) -> TimeLogLine {
        match parse_timelog(s) {
            TimeLogParse::Log(l) => l,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn duration_form() {
        let l = log("2026-10-09 2h30 Implemented parser");
        assert_eq!(l.date, NaiveDate::from_ymd_opt(2026, 10, 9).unwrap());
        assert_eq!(
            (l.minutes, l.range, l.person, l.rate, l.billable),
            (150, None, None, None, None)
        );
        assert_eq!(l.description, "Implemented parser");
    }

    #[test]
    fn range_form_with_person_and_overrides() {
        let l = log("2026-10-09 09:00-11:30 @bart billable=false rate=0 Pairing session");
        assert_eq!(l.minutes, 150);
        assert!(l.range.is_some());
        assert_eq!(l.person.as_deref(), Some("bart"));
        assert_eq!((l.rate, l.billable), (Some(0.0), Some(false)));
        assert_eq!(l.description, "Pairing session");
    }

    #[test]
    fn empty_description_and_unknown_token() {
        let l = log("2026-10-10 45m color=red");
        assert_eq!(l.description, "");
        assert_eq!(l.unknown_tokens, vec!["color=red"]);
    }

    #[test]
    fn equals_inside_description_is_prose() {
        let l = log("2026-10-10 45m Fixed a=b bug");
        assert_eq!(l.description, "Fixed a=b bug");
        assert!(l.unknown_tokens.is_empty());
    }

    #[test]
    fn description_keeps_inner_spacing_and_markdown() {
        let l = log("2026-10-10  1h   @a  Did **bold**  work  ");
        assert_eq!(l.description, "Did **bold**  work");
    }

    #[test]
    fn not_a_time_log() {
        assert!(matches!(
            parse_timelog("Meeting notes"),
            TimeLogParse::NotATimeLog
        ));
        assert!(matches!(
            parse_timelog("2026-10-09x 2h x"),
            TimeLogParse::NotATimeLog
        ));
        assert!(matches!(
            parse_timelog("26-10-09 2h x"),
            TimeLogParse::NotATimeLog
        ));
        assert!(matches!(parse_timelog(""), TimeLogParse::NotATimeLog));
    }

    #[test]
    fn date_shaped_but_invalid() {
        for text in ["2026-09-31 2h x", "2026-13-01 2h x", "2026-9-3 2h x"] {
            assert!(
                matches!(parse_timelog(text), TimeLogParse::Invalid(ref m) if m.contains("invalid date")),
                "{text}"
            );
        }
    }

    #[test]
    fn invalid() {
        assert!(matches!(
            parse_timelog("2026-10-09 2hrs Bad"),
            TimeLogParse::Invalid(_)
        ));
        assert!(matches!(
            parse_timelog("2026-10-09"),
            TimeLogParse::Invalid(_)
        ));
        assert!(matches!(
            parse_timelog("2026-10-09 1h rate=abc"),
            TimeLogParse::Invalid(_)
        ));
        assert!(matches!(
            parse_timelog("2026-10-09 1h rate=-1"),
            TimeLogParse::Invalid(_)
        ));
        assert!(matches!(
            parse_timelog("2026-10-09 1h billable=no"),
            TimeLogParse::Invalid(_)
        ));
        assert!(matches!(
            parse_timelog("2026-10-09 1h @"),
            TimeLogParse::Invalid(_)
        ));
        assert!(matches!(
            parse_timelog("2026-10-09 1h @a @b"),
            TimeLogParse::Invalid(_)
        ));
        assert!(matches!(
            parse_timelog("2026-10-09 1h rate=1 rate=2"),
            TimeLogParse::Invalid(_)
        ));
        assert!(matches!(
            parse_timelog("2026-10-09 1h billable=true billable=false"),
            TimeLogParse::Invalid(_)
        ));
    }
}
