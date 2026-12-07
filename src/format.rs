//! Display formatting for hours, money, percentages and dates.

use crate::model::Minutes;
use chrono::NaiveDate;

/// `12h30`; whole hours print as `12h`, minutes are zero-padded.
pub fn hours(m: Minutes) -> String {
    match m % 60 {
        0 => format!("{}h", m / 60),
        rest => format!("{}h{rest:02}", m / 60),
    }
}

/// `€ 1.234,56`, rounded to cents; negatives print as `-€ 1.234,56`.
/// A value that rounds to zero carries no sign.
pub fn money(euros: f64) -> String {
    let cents = (euros * 100.0).round() as i64;
    let digits = (cents.abs() / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(c);
    }
    let sign = if cents < 0 { "-" } else { "" };
    format!("{sign}€ {grouped},{:02}", cents.abs() % 100)
}

/// Whole-number percentage, or `—` when undefined.
pub fn percent(p: Option<f64>) -> String {
    p.map_or_else(|| "—".to_owned(), |p| format!("{}%", p.round()))
}

/// `2026-10-09`.
pub fn date(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn hours_forms() {
        assert_eq!(hours(750), "12h30");
        assert_eq!(hours(720), "12h");
        assert_eq!(hours(0), "0h");
        assert_eq!(hours(5), "0h05");
    }

    #[test]
    fn money_forms() {
        assert_eq!(money(1234.56), "€ 1.234,56");
        assert_eq!(money(1_000_000.0), "€ 1.000.000,00");
        assert_eq!(money(-1234.56), "-€ 1.234,56");
        assert_eq!(money(0.0), "€ 0,00");
        assert_eq!(money(-0.004), "€ 0,00");
        assert_eq!(money(0.5), "€ 0,50");
    }

    #[test]
    fn percent_forms() {
        assert_eq!(percent(Some(43.4)), "43%");
        assert_eq!(percent(Some(15.0625)), "15%");
        assert_eq!(percent(None), "—");
    }

    #[test]
    fn date_form() {
        assert_eq!(
            date(NaiveDate::from_ymd_opt(2026, 10, 9).unwrap()),
            "2026-10-09"
        );
    }
}
