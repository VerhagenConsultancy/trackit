//! The monthly and weekly time sheets: one table grouped by day.

use super::{Site, Visibility, person_name, range_text};
use crate::format::{date, hours, money};
use crate::model::timesheet::{Sheet, SheetDay, SheetRow, monthly, months, weekly, weeks};
use crate::model::{Month, Project, Week};
use chrono::{Datelike, NaiveDate};
use leptos::prelude::*;
use std::collections::BTreeMap;

/// The monthly time sheet of `project`, showing what `site.visibility(project)` allows.
/// Links to the previous and next month only when the project has logs there.
pub fn monthly_page(site: &Site, project: &Project, month: Month) -> AnyView {
    let available = months(project);
    let link = |m: Month, text: String| {
        available
            .contains(&m)
            .then(|| view! { <a href=site.href(&site.monthly_path(&project.id, m))>{text}</a> })
    };
    let nav = view! { <nav class="sheet-nav">{link(month.prev(), format!("← {}", month.prev()))}{link(month.next(), format!("{} →", month.next()))}</nav> };
    let sheet = monthly(project, month);
    view! {
        <h1>{format!("{} — {month}", project.name)}</h1>
        {nav}
        {calendar(&sheet, month.first_day(), month.last_day(), false)}
        {sheet_table(site, &sheet, site.visibility(project), false)}
    }
    .into_any()
}

/// The weekly time sheet across all projects, with full visibility.
/// Links to the previous and next week only when any project has logs there.
pub fn weekly_page(site: &Site, week: Week) -> AnyView {
    let available = weeks(&site.model);
    let link = |w: Week, text: String| {
        available
            .contains(&w)
            .then(|| view! { <a href=site.href(&site.weekly_path(w))>{text}</a> })
    };
    let nav = view! { <nav class="sheet-nav">{link(week.prev(), format!("← {}", week.prev()))}{link(week.next(), format!("{} →", week.next()))}</nav> };
    let sheet = weekly(&site.model, week);
    let vis = Visibility {
        rates: true,
        amounts: true,
        diagnostics: true,
    };
    view! {
        <h1>{format!("Week {week}")}</h1>
        {nav}
        {calendar(&sheet, week.monday(), week.sunday(), true)}
        {sheet_table(site, &sheet, vis, true)}
    }
    .into_any()
}

/// The sheet as a calendar from `first` to `last`: one row per week, Monday
/// to Sunday, with the days outside that range left blank. A day holding time
/// logs shows its hours, links to its rows in the table and lists each log
/// as its time (the range, otherwise the hours) and a label: the project when
/// `with_project`, otherwise the task. Logs with a range come first, in start
/// order.
fn calendar(sheet: &Sheet, first: NaiveDate, last: NaiveDate, with_project: bool) -> impl IntoView {
    let days: BTreeMap<NaiveDate, SheetDay> =
        sheet.days().into_iter().map(|d| (d.date, d)).collect();
    let monday = first - chrono::Days::new(u64::from(first.weekday().num_days_from_monday()));
    let weeks = monday
        .iter_weeks()
        .take_while(|week| *week <= last)
        .map(|week| {
            let cells = week
                .iter_days()
                .take(7)
                .map(|day| {
                    if day < first || day > last {
                        return view! { <td class="outside"></td> }.into_any();
                    }
                    match days.get(&day) {
                        Some(logged) => day_cell(logged, with_project).into_any(),
                        None => view! { <td><span class="day">{day.day()}</span></td> }.into_any(),
                    }
                })
                .collect_view();
            view! { <tr>{cells}</tr> }
        })
        .collect_view();
    let weekdays = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
        .map(|name| view! { <th>{name}</th> })
        .collect_view();
    view! {
        <table class="calendar">
            <thead><tr>{weekdays}</tr></thead>
            <tbody>{weeks}</tbody>
        </table>
    }
}

/// A calendar day holding time logs.
fn day_cell(day: &SheetDay, with_project: bool) -> impl IntoView {
    let mut rows = day.rows.clone();
    // Logs with a range in start order, then the ones without.
    rows.sort_by_key(|row| (row.log.range.is_none(), row.log.range.map(|(start, _)| start)));
    let entries = rows
        .into_iter()
        .map(|row| {
            let log = row.log;
            let time = match log.range {
                Some(_) => range_text(log),
                None => hours(log.minutes),
            };
            let label = if with_project {
                row.project.name.clone()
            } else {
                log.path.last().cloned().unwrap_or_default()
            };
            view! {
                <li class:out-of-scope=log.out_of_scope title=label.clone()>
                    <span class="time">{time}</span>" "{label.clone()}
                </li>
            }
        })
        .collect_view();
    view! {
        <td class="logged">
            <a class="day" href=format!("#{}", date(day.date))>{day.date.day()}</a>
            <span class="num">{hours(day.totals.minutes)}</span>
            <ul>{entries}</ul>
        </td>
    }
}

/// The table: per day a day row, which a calendar day links to by its date,
/// followed by its logs, then the total row.
/// The project column appears when `with_project`, the rate column when
/// `vis.rates` and the amount column when `vis.amounts`. A log row shows its
/// rate and amount only when it is billed by the hour and `vis.rates`; the
/// totals sum the billed amounts.
fn sheet_table(site: &Site, sheet: &Sheet, vis: Visibility, with_project: bool) -> AnyView {
    let project_header = with_project.then(|| view! { <th>Project</th> });
    let rate_header = vis.rates.then(|| view! { <th class="num">Rate</th> });
    let amount_header = vis.amounts.then(|| view! { <th class="num">Amount</th> });
    let body = sheet
        .days()
        .into_iter()
        .map(|day| {
            let day_amount = vis.amounts.then(|| money(day.billed_amount));
            let rate_cell = vis.rates.then(|| view! { <td></td> });
            let amount_cell = vis
                .amounts
                .then(|| view! { <td class="num">{day_amount}</td> });
            let lead = 4 + usize::from(with_project);
            let log_rows = day
                .rows
                .into_iter()
                .map(|r| log_row(site, r, vis, with_project))
                .collect_view();
            view! {
                <tr class="day" id=date(day.date)>
                    <td colspan=lead - 3>{date(day.date)}</td>
                    <td colspan="3"></td>
                    <td class="num">{hours(day.totals.minutes)}</td>
                    {rate_cell}
                    {amount_cell}
                    <td colspan="3"></td>
                </tr>
                {log_rows}
            }
        })
        .collect_view();
    let t = sheet.totals();
    let total_amount = vis.amounts.then(|| money(sheet.billed_amount()));
    let total_rate_cell = vis.rates.then(|| view! { <td></td> });
    let total_amount_cell = vis
        .amounts
        .then(|| view! { <td class="num">{total_amount}</td> });
    view! {
        <table class="timesheet">
            <thead>
                <tr>
                    <th>Date</th>
                    {project_header}
                    <th>Task</th>
                    <th>Person</th>
                    <th>Time</th>
                    <th class="num">Hours</th>
                    {rate_header}
                    {amount_header}
                    <th>Billable</th>
                    <th>Scope</th>
                    <th>Description</th>
                </tr>
            </thead>
            <tbody>{body}</tbody>
            <tfoot>
                <tr class="total">
                    <td colspan=4 + usize::from(with_project)>Total</td>
                    <td class="num">{hours(t.minutes)}</td>
                    {total_rate_cell}
                    {total_amount_cell}
                    <td colspan="3">{format!("{} billable", hours(t.billable_minutes))}</td>
                </tr>
            </tfoot>
        </table>
    }
    .into_any()
}

fn log_row(site: &Site, row: &SheetRow, vis: Visibility, with_project: bool) -> impl IntoView {
    let log = row.log;
    let person = person_name(row.project, log).to_owned();
    let range = range_text(log);
    let project_cell = with_project.then(|| {
        view! { <td><a href=site.href(&site.project_path(&row.project.id))>{row.project.name.clone()}</a></td> }
    });
    let billed = row.billed_amount().filter(|_| vis.rates);
    let rate_cell = vis
        .rates
        .then(|| view! { <td class="num">{billed.map(|_| money(log.rate))}</td> });
    let amount_cell = vis
        .amounts
        .then(|| view! { <td class="num">{billed.map(money)}</td> });
    view! {
        <tr>
            <td>{date(log.date)}</td>
            {project_cell}
            <td>{log.path.join(" / ")}</td>
            <td>{person}</td>
            <td class="time">{range}</td>
            <td class="num">{hours(log.minutes)}</td>
            {rate_cell}
            {amount_cell}
            <td>{(!log.billable).then_some("no")}</td>
            <td>{log.out_of_scope.then_some("out")}</td>
            <td inner_html=log.description_html.clone()></td>
        </tr>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::SiteMode;
    use crate::web::tests::{examples, render, site};

    fn assert_contains(html: &str, needles: &[&str]) {
        for needle in needles {
            assert!(html.contains(needle), "missing {needle} in {html}");
        }
    }

    fn assert_absent(html: &str, needles: &[&str]) {
        for needle in needles {
            assert!(!html.contains(needle), "unexpected {needle} in {html}");
        }
    }

    fn september() -> Month {
        Month {
            year: 2026,
            month: 9,
        }
    }

    #[test]
    fn monthly_acme() {
        let s = site(examples(), SiteMode::Full, "");
        let project = s.model.project("acme-import").unwrap().clone();
        let html = render(|| monthly_page(&s, &project, september()));
        assert_contains(
            &html,
            &[
                "2026-09-23",
                "22:30",
                "01:00",
                "2h30",
                "€ 50,00",
                "Reporting / Operator documentation",
                "20h45",
            ],
        );
        assert_absent(&html, &["2026-08\"", "2026-10\""]);
    }

    #[test]
    fn weekly_full() {
        let s = site(examples(), SiteMode::Full, "");
        let html = render(|| {
            weekly_page(
                &s,
                Week {
                    year: 2026,
                    week: 40,
                },
            )
        });
        assert_contains(
            &html,
            &[
                "beta-shop",
                "Ann Peeters",
                "€ 515,00",
                r#"href="/timesheet/2026-W39""#,
                r#"href="/timesheet/2026-W41""#,
            ],
        );
        assert_absent(&html, &["Gamma documentation"]);
        let html = render(|| {
            weekly_page(
                &s,
                Week {
                    year: 2026,
                    week: 41,
                },
            )
        });
        assert_contains(&html, &["Gamma documentation", "€ 240,00"]);
        // In-scope lines of the fixed-price project show neither rate nor amount.
        assert_eq!(html.matches("<td class=\"num\"><!></td>").count(), 10, "{html}");
        assert_absent(&html, &["2026-W42"]);
    }

    #[test]
    fn weekly_shows_project_name_and_time() {
        let s = site(examples(), SiteMode::Full, "");
        let html = render(|| {
            weekly_page(
                &s,
                Week {
                    year: 2026,
                    week: 39,
                },
            )
        });
        assert_contains(
            &html,
            &[
                r#"<a href="/projects/acme-import">Acme import module</a>"#,
                r#"<td class="time">22:30–01:00</td>"#,
            ],
        );
    }

    #[test]
    fn monthly_customer_hides_rates_keeps_totals() {
        let model = examples().customer_view("acme-import").unwrap();
        let s = site(model, SiteMode::Customer, "");
        let project = s.model.project("acme-import").unwrap().clone();
        let html = render(|| monthly_page(&s, &project, september()));
        let total = &html[html.find(r#"class="total""#).expect("total row")..];
        assert_contains(total, &["€ 1.807,50"]);
        assert_contains(&html, &["Amount"]);
        assert_absent(&html, &["Rate"]);
        // Euro figures only on the day rows and the total row, none on log rows.
        let day_rows = html.matches("<tr id=").count();
        assert_eq!(html.matches('€').count(), day_rows + 1, "{html}");
    }

    #[test]
    fn calendar_covers_the_month_and_links_its_days() {
        let s = site(examples(), SiteMode::Full, "");
        let project = s.model.project("acme-import").unwrap().clone();
        let html = render(|| monthly_page(&s, &project, september()));
        let calendar = &html[html.find(r#"<table class="calendar">"#).expect("calendar")..];
        let calendar = &calendar[..calendar.find("</table>").unwrap()];
        // September 2026 starts on a Tuesday and ends on a Wednesday.
        assert_eq!(calendar.matches("<tr>").count(), 1 + 5, "{calendar}");
        assert_eq!(calendar.matches(r#"class="outside""#).count(), 1 + 4);
        assert_contains(
            calendar,
            &[r##"href="#2026-09-03""##, "09:00–12:30", "Tokeniser", "3h30"],
        );
        assert_contains(&html, &[r#"<tr id="2026-09-03" class="day">"#]);
    }

    #[test]
    fn weekly_calendar_is_one_week_labelled_by_project() {
        let s = site(examples(), SiteMode::Full, "");
        let html = render(|| weekly_page(&s, "2026-W40".parse().unwrap()));
        let calendar = &html[html.find(r#"<table class="calendar">"#).expect("calendar")..];
        let calendar = &calendar[..calendar.find("</table>").unwrap()];
        assert_eq!(calendar.matches("<tr>").count(), 2, "{calendar}");
        assert_absent(calendar, &[r#"class="outside""#]);
        assert_contains(calendar, &["beta-shop", r##"href="#2026-10-01""##]);
    }

    #[test]
    fn monthly_customer_beta() {
        let model = examples().customer_view("beta-shop").unwrap();
        let s = site(model, SiteMode::Customer, "");
        let project = s.model.project("beta-shop").unwrap().clone();
        let html = render(|| {
            monthly_page(
                &s,
                &project,
                Month {
                    year: 2026,
                    month: 10,
                },
            )
        });
        assert_contains(&html, &["6h30"]);
        assert_absent(&html, &["€", "Review"]);
    }
}
