//! Monthly and weekly time sheets: the time logs of one month of a project, or
//! of one ISO week across all projects.

use super::{Model, Project, TimeLog, Totals};
use chrono::{Datelike, Days, NaiveDate, Weekday};
use std::fmt;
use std::str::FromStr;

/// A calendar month. Displays and parses as `YYYY-MM`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Month {
    pub year: i32,
    pub month: u32,
}

impl Month {
    pub fn of(d: NaiveDate) -> Self {
        Self {
            year: d.year(),
            month: d.month(),
        }
    }

    pub fn first_day(self) -> NaiveDate {
        NaiveDate::from_ymd_opt(self.year, self.month, 1).expect("a month has a first day")
    }

    pub fn last_day(self) -> NaiveDate {
        let next = self.next().first_day();
        next.pred_opt().expect("a month has a last day")
    }

    pub fn prev(self) -> Self {
        if self.month == 1 {
            Self {
                year: self.year - 1,
                month: 12,
            }
        } else {
            Self {
                year: self.year,
                month: self.month - 1,
            }
        }
    }

    pub fn next(self) -> Self {
        if self.month == 12 {
            Self {
                year: self.year + 1,
                month: 1,
            }
        } else {
            Self {
                year: self.year,
                month: self.month + 1,
            }
        }
    }
}

impl fmt::Display for Month {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.year, self.month)
    }
}

/// Splits `s` at the first `-` into a year from 1 to 9999 and the rest.
fn split_year(s: &str) -> Option<(i32, &str)> {
    let (year, rest) = s.split_once('-')?;
    if year.is_empty() || !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year = year.parse().ok().filter(|y| (1..=9999).contains(y))?;
    Some((year, rest))
}

fn two_digits(s: &str) -> Option<u32> {
    (s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

impl FromStr for Month {
    type Err = String;

    /// Strict `YYYY-MM`: a year from 1 to 9999 and a two-digit month from 01 to 12.
    fn from_str(s: &str) -> Result<Self, String> {
        let err = || format!("invalid month `{s}`, expected YYYY-MM");
        let (year, rest) = split_year(s).ok_or_else(err)?;
        let month = two_digits(rest)
            .filter(|m| (1..=12).contains(m))
            .ok_or_else(err)?;
        Ok(Self { year, month })
    }
}

/// An ISO week (Monday to Sunday), numbered within its ISO year. Displays and
/// parses as `YYYY-Www`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Week {
    pub year: i32,
    pub week: u32,
}

impl Week {
    pub fn of(d: NaiveDate) -> Self {
        let w = d.iso_week();
        Self {
            year: w.year(),
            week: w.week(),
        }
    }

    pub fn monday(self) -> NaiveDate {
        NaiveDate::from_isoywd_opt(self.year, self.week, Weekday::Mon)
            .expect("a Week always names an existing ISO week")
    }

    pub fn sunday(self) -> NaiveDate {
        self.monday() + Days::new(6)
    }

    pub fn prev(self) -> Self {
        Self::of(self.monday() - Days::new(7))
    }

    pub fn next(self) -> Self {
        Self::of(self.monday() + Days::new(7))
    }
}

impl fmt::Display for Week {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-W{:02}", self.year, self.week)
    }
}

impl FromStr for Week {
    type Err = String;

    /// Strict `YYYY-Www`: a year from 1 to 9999 and a two-digit week that exists
    /// in that ISO year.
    fn from_str(s: &str) -> Result<Self, String> {
        let err = || format!("invalid week `{s}`, expected YYYY-Www");
        let (year, rest) = split_year(s).ok_or_else(err)?;
        let week = rest
            .strip_prefix('W')
            .and_then(two_digits)
            .ok_or_else(err)?;
        NaiveDate::from_isoywd_opt(year, week, Weekday::Mon).ok_or_else(err)?;
        Ok(Self { year, week })
    }
}

/// One time log together with the project it belongs to.
pub struct SheetRow<'a> {
    pub project: &'a Project,
    pub log: &'a TimeLog,
}

/// The rows of a time sheet, ordered by date and, within a date, by position in the files.
pub struct Sheet<'a> {
    pub rows: Vec<SheetRow<'a>>,
}

impl SheetRow<'_> {
    /// The amount of the log when it is billed by the hour, otherwise nothing.
    pub fn billed_amount(&self) -> Option<f64> {
        self.project
            .bills_by_hour(self.log)
            .then(|| self.log.amount())
    }
}

/// The rows of one day of a sheet with their totals (no estimate) and the
/// sum of their billed amounts.
pub struct SheetDay<'s, 'a> {
    pub date: NaiveDate,
    pub totals: Totals,
    pub billed_amount: f64,
    pub rows: Vec<&'s SheetRow<'a>>,
}

impl<'a> Sheet<'a> {
    /// Rows grouped by date, ascending.
    pub fn days(&self) -> Vec<SheetDay<'_, 'a>> {
        let mut days: Vec<SheetDay<'_, 'a>> = Vec::new();
        for row in &self.rows {
            let day = match days.last_mut() {
                Some(day) if day.date == row.log.date => day,
                _ => {
                    days.push(SheetDay {
                        date: row.log.date,
                        totals: Totals::default(),
                        billed_amount: 0.0,
                        rows: Vec::new(),
                    });
                    days.last_mut().expect("just pushed")
                }
            };
            day.totals.add_log(row.log);
            day.billed_amount += row.billed_amount().unwrap_or(0.0);
            day.rows.push(row);
        }
        days
    }

    /// The sum of the billed amounts of all rows.
    pub fn billed_amount(&self) -> f64 {
        self.rows.iter().filter_map(SheetRow::billed_amount).sum()
    }

    /// Minutes, billable minutes, amount and scope split over all rows; no estimate.
    pub fn totals(&self) -> Totals {
        let mut t = Totals::default();
        self.rows.iter().for_each(|r| t.add_log(r.log));
        t
    }
}

/// Sorted descending and deduplicated.
fn distinct_descending<T: Ord>(mut values: Vec<T>) -> Vec<T> {
    values.sort_unstable_by(|a, b| b.cmp(a));
    values.dedup();
    values
}

/// Months in which the project has time logs, most recent first.
pub fn months(project: &Project) -> Vec<Month> {
    distinct_descending(
        project
            .logs()
            .into_iter()
            .map(|l| Month::of(l.date))
            .collect(),
    )
}

/// Weeks in which any project has time logs, most recent first.
pub fn weeks(model: &Model) -> Vec<Week> {
    distinct_descending(
        model
            .projects
            .iter()
            .flat_map(Project::logs)
            .map(|l| Week::of(l.date))
            .collect(),
    )
}

fn sheet<'a>(rows: impl Iterator<Item = SheetRow<'a>>) -> Sheet<'a> {
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by_key(|r| r.log.date);
    Sheet { rows }
}

/// The project's time logs within `month`.
pub fn monthly(project: &Project, month: Month) -> Sheet<'_> {
    sheet(
        project
            .logs()
            .into_iter()
            .filter(|l| Month::of(l.date) == month)
            .map(|log| SheetRow { project, log }),
    )
}

/// All projects' time logs within `week`.
pub fn weekly(model: &Model, week: Week) -> Sheet<'_> {
    sheet(model.projects.iter().flat_map(|project| {
        project
            .logs()
            .into_iter()
            .filter(move |l| Week::of(l.date) == week)
            .map(move |log| SheetRow { project, log })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, dd: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, dd).unwrap()
    }

    #[test]
    fn week_of_date() {
        assert_eq!(
            Week::of(d(2026, 9, 20)),
            Week {
                year: 2026,
                week: 38
            }
        );
        assert_eq!(
            Week::of(d(2026, 1, 1)),
            Week {
                year: 2026,
                week: 1
            }
        );
        assert_eq!(
            Week::of(d(2027, 1, 1)),
            Week {
                year: 2026,
                week: 53
            }
        );
    }

    #[test]
    fn week_bounds_and_navigation() {
        let w: Week = "2026-W41".parse().unwrap();
        assert_eq!(w.monday(), d(2026, 10, 5));
        assert_eq!(w.sunday(), d(2026, 10, 11));
        assert_eq!(w.to_string(), "2026-W41");
        assert_eq!(
            Week {
                year: 2026,
                week: 53
            }
            .next(),
            Week {
                year: 2027,
                week: 1
            }
        );
        assert_eq!(
            Week {
                year: 2027,
                week: 1
            }
            .prev(),
            Week {
                year: 2026,
                week: 53
            }
        );
    }

    #[test]
    fn week_parsing_is_strict() {
        assert!("2026-W60".parse::<Week>().is_err());
        assert!("2027-W53".parse::<Week>().is_err());
        assert!("2026-W53".parse::<Week>().is_ok());
        assert!("2026-W1".parse::<Week>().is_err());
        assert!("2026-41".parse::<Week>().is_err());
    }

    #[test]
    fn week_year_is_bounded() {
        assert!("0001-W01".parse::<Week>().is_ok());
        assert!("9999-W01".parse::<Week>().is_ok());
        assert!("0000-W01".parse::<Week>().is_err());
        assert!("10000-W01".parse::<Week>().is_err());
        assert!("262142-W52".parse::<Week>().is_err());
    }

    #[test]
    fn month_parsing_is_strict() {
        assert_eq!("2026-10".parse::<Month>().unwrap().to_string(), "2026-10");
        assert!("2026-13".parse::<Month>().is_err());
        assert!("2026-00".parse::<Month>().is_err());
        assert!("2026-1".parse::<Month>().is_err());
        assert!("2026-+1".parse::<Month>().is_err());
    }

    #[test]
    fn month_year_is_bounded() {
        assert!("0001-01".parse::<Month>().is_ok());
        assert!("9999-12".parse::<Month>().is_ok());
        assert!("0000-01".parse::<Month>().is_err());
        assert!("10000-01".parse::<Month>().is_err());
        assert!("262142-12".parse::<Month>().is_err());
    }

    #[test]
    fn month_navigation_wraps_year() {
        assert_eq!(
            Month {
                year: 2026,
                month: 12
            }
            .next(),
            Month {
                year: 2027,
                month: 1
            }
        );
        assert_eq!(
            Month {
                year: 2026,
                month: 1
            }
            .prev(),
            Month {
                year: 2025,
                month: 12
            }
        );
    }
}
