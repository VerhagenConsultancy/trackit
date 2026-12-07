#![cfg(feature = "ssr")]

use chrono::NaiveDate;
use std::path::Path;
use trackit::model::burndown::{budget_burndown, to_percent, work_burndown};
use trackit::model::timesheet::{monthly, months, weekly, weeks};
use trackit::model::{Billing, Model, Month};

fn d(y: i32, m: u32, dd: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, dd).unwrap()
}

fn model() -> Model {
    trackit::input::load(
        Path::new("examples"),
        NaiveDate::from_ymd_opt(2026, 10, 9).unwrap(),
    )
}

#[test]
fn examples_are_clean() {
    let m = model();
    assert!(m.all_diagnostics().is_empty(), "{:?}", m.all_diagnostics());
}

#[test]
fn projects_found() {
    let m = model();
    assert_eq!(
        m.projects.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["acme-import", "beta-shop", "gamma-docs"]
    );
    assert_eq!(m.project("acme-import").unwrap().name, "Acme import module");
    assert_eq!(m.project("beta-shop").unwrap().name, "beta-shop");
}

#[test]
fn acme_tree() {
    let p = model().project("acme-import").unwrap().clone();
    assert_eq!(p.features.len(), 2);
    let parser = &p.features[0];
    assert_eq!(parser.title, "Parser");
    assert_eq!(parser.logs.len(), 1);
    assert_eq!(
        parser
            .children
            .iter()
            .map(|c| c.title.as_str())
            .collect::<Vec<_>>(),
        ["Tokeniser", "Customer wants XML too"]
    );
    assert_eq!(parser.children[0].children[0].title, "Encoding detection");
    assert!(parser.children[1].out_of_scope);
    assert!(parser.children[1].logs[0].out_of_scope);
    assert!(parser.children[1].body_html.contains("kick-off"));
    let reporting = &p.features[1];
    assert_eq!(reporting.children[0].logs[1].minutes, 150); // 22:30-01:00
    assert_eq!(reporting.children[1].logs[1].rate, 50.0);
}

#[test]
fn beta_people() {
    let p = model().project("beta-shop").unwrap().clone();
    assert_eq!(p.people.len(), 2);
    assert!(p.customer.hide_rates && p.customer.hide_amounts && p.customer.hide_non_billable);
    assert!(!p.features[0].children[1].logs[1].billable);
}

#[test]
fn missing_root_is_a_diagnostic_not_a_panic() {
    let m = trackit::input::load(
        Path::new("does-not-exist"),
        NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
    );
    assert!(m.projects.is_empty());
    assert_eq!(m.diagnostics.len(), 1);
}

#[test]
fn empty_dir_has_no_projects_and_no_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let m = trackit::input::load(dir.path(), NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
    assert!(m.projects.is_empty() && m.diagnostics.is_empty());
}

#[test]
fn acme_totals() {
    let p = model().project("acme-import").unwrap().clone();
    let t = p.totals();
    assert_eq!(
        (t.minutes, t.billable_minutes, t.non_billable_minutes()),
        (1245, 1170, 75)
    );
    assert_eq!(
        (t.amount, t.in_scope_amount, t.out_of_scope_amount),
        (1807.5, 1522.5, 285.0)
    );
    assert_eq!(p.remaining(), 10192.5);
    assert_eq!(p.consumed_percent().map(|x| x.round()), Some(15.0));
    assert_eq!(p.estimated(), Some(1020));
    assert_eq!(p.features[0].totals().estimate, Some(480)); // Tokeniser's own 8h, children not summed
    assert_eq!(p.features[1].totals().estimate, Some(540));
    assert!(p.features[0].children[0].is_done());
    assert!(!p.features[0].is_done());
    assert_eq!(p.logs().len(), 9);
}

#[test]
fn beta_totals() {
    let p = model().project("beta-shop").unwrap().clone();
    let t = p.totals();
    assert_eq!((t.minutes, t.billable_minutes, t.amount), (420, 390, 515.0));
    assert_eq!(p.remaining(), 3485.0);
    assert_eq!(p.estimated(), Some(600));
}

#[test]
fn gamma_tree_and_totals() {
    let p = model().project("gamma-docs").unwrap().clone();
    assert_eq!(p.billing, Billing::Fixed);
    assert!(p.customer.hide_rates && p.customer.hide_amounts);
    let titles: Vec<_> = p.features.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(titles, ["api-reference", "Translations"]);
    let api = &p.features[0];
    assert_eq!(api.logs.len(), 1);
    assert_eq!(api.logs[0].minutes, 90); // 1.5h
    assert!(
        api.body_html.contains("plain Markdown"),
        "{}",
        api.body_html
    );
    assert!(api.children[0].body_html.contains("Webhooks"));
    assert_eq!(api.children[0].logs[0].minutes, 150); // 2h30m
    assert_eq!(api.children[1].logs[1].rate, 0.0);
    let translations = &p.features[1];
    assert_eq!(translations.estimate, Some(240));
    assert!(translations.out_of_scope && translations.children[0].logs[0].out_of_scope);

    let t = p.totals();
    assert_eq!((t.minutes, t.billable_minutes), (615, 615));
    assert_eq!(
        (t.amount, t.in_scope_amount, t.out_of_scope_amount),
        (740.0, 500.0, 240.0)
    );
    assert_eq!((t.in_scope_minutes(), t.out_of_scope_minutes), (435, 180));
    assert_eq!(t.estimate, Some(660));
    assert_eq!(api.totals().estimate, Some(420));
    assert_eq!(p.logs().len(), 7);
}

#[test]
fn fixed_price_counts_in_scope_work_only() {
    let mut p = model().project("gamma-docs").unwrap().clone();
    assert_eq!(p.spent(), 500.0);
    assert_eq!(p.remaining(), 2500.0);
    assert_eq!(p.consumed_percent(), Some(500.0 / 3000.0 * 100.0));
    assert_eq!(p.estimated(), Some(420));
    let today = d(2026, 10, 9);
    let budget = budget_burndown(&p, today).unwrap();
    assert_eq!(budget.last().unwrap().with_extra, Some(2260.0));
    assert_eq!(budget.first().unwrap().with_extra, Some(3000.0));
    assert_eq!(budget.last().unwrap().actual, Some(2500.0));
    let work = work_burndown(&p, today).unwrap();
    assert_eq!(work.first().unwrap().actual, Some(7.0));
    assert_eq!(work.last().unwrap().actual, Some(5.0));

    p.billing = Billing::Hourly;
    assert_eq!(p.spent(), 740.0);
    assert_eq!(p.remaining(), 2260.0);
    assert_eq!(p.estimated(), Some(660));
    let budget = budget_burndown(&p, today).unwrap();
    assert_eq!(budget.last().unwrap().actual, Some(2260.0));
    assert!(budget.iter().all(|p| p.with_extra.is_none()));
    let work = work_burndown(&p, today).unwrap();
    assert_eq!(work.first().unwrap().actual, Some(11.0));
}

#[test]
fn zero_budget_has_no_percentage() {
    let mut p = model().project("beta-shop").unwrap().clone();
    p.budget = 0.0;
    assert_eq!(p.consumed_percent(), None);
}

#[test]
fn acme_budget_burndown() {
    let p = model().project("acme-import").unwrap().clone();
    let pts = budget_burndown(&p, d(2026, 10, 9)).unwrap();
    assert_eq!(pts.first().unwrap().date, d(2026, 9, 1));
    assert_eq!(pts.last().unwrap().date, d(2026, 12, 31));
    assert_eq!(pts.len(), 122);
    assert_eq!(pts[0].actual, Some(12000.0));
    assert_eq!(pts[1].actual, Some(11905.0)); // 1h on 09-02
    let oct9 = pts.iter().find(|p| p.date == d(2026, 10, 9)).unwrap();
    assert_eq!(oct9.actual, Some(10192.5));
    assert!(
        pts.iter()
            .find(|p| p.date == d(2026, 10, 10))
            .unwrap()
            .actual
            .is_none()
    );
    assert_eq!(pts[0].ideal, Some(12000.0));
    assert_eq!(pts.last().unwrap().ideal, Some(0.0));
    assert!((pts[1].ideal.unwrap() - 12000.0 * (1.0 - 1.0 / 121.0)).abs() < 1e-6);
}
#[test]
fn acme_work_burndown() {
    let p = model().project("acme-import").unwrap().clone();
    let pts = work_burndown(&p, d(2026, 10, 9)).unwrap();
    let at = |y, m, dd| {
        pts.iter()
            .find(|p| p.date == d(y, m, dd))
            .unwrap()
            .actual
            .unwrap()
    };
    assert_eq!(at(2026, 9, 4), 17.0);
    assert_eq!(at(2026, 9, 5), 9.0);
    assert_eq!(at(2026, 9, 26), 6.0);
}
#[test]
fn beta_burndown_without_dates() {
    let p = model().project("beta-shop").unwrap().clone();
    let pts = budget_burndown(&p, d(2026, 10, 9)).unwrap();
    assert_eq!(
        (pts.first().unwrap().date, pts.last().unwrap().date),
        (d(2026, 10, 1), d(2026, 10, 9))
    );
    assert!(pts.iter().all(|p| p.ideal.is_none()));
    assert_eq!(pts.last().unwrap().actual, Some(3485.0));
    let pct = to_percent(&pts, p.budget);
    assert!((pct.last().unwrap().actual.unwrap() - 87.125).abs() < 1e-9);
    assert!(to_percent(&pts, 0.0).iter().all(|p| p.actual.is_none()));
}
#[test]
fn no_logs_no_dates_no_burndown() {
    let mut p = model().project("beta-shop").unwrap().clone();
    p.features.clear();
    assert!(budget_burndown(&p, d(2026, 10, 9)).is_none());
    assert!(work_burndown(&p, d(2026, 10, 9)).is_none());
}

#[test]
fn acme_months_and_weeks() {
    let m = model();
    let p = m.project("acme-import").unwrap();
    assert_eq!(
        months(p),
        vec![Month {
            year: 2026,
            month: 9
        }]
    );
    assert_eq!(
        weeks(&m).iter().map(|w| w.to_string()).collect::<Vec<_>>(),
        ["2026-W41", "2026-W40", "2026-W39", "2026-W38", "2026-W36"]
    );
}

#[test]
fn acme_first_half_sheet() {
    let m = model();
    let p = m.project("acme-import").unwrap();
    let s = monthly(
        p,
        Month {
            year: 2026,
            month: 9,
        },
    );
    assert_eq!(s.rows.len(), 9);
    assert_eq!(s.days().len(), 9); // 02, 03, 04, 05, 20, 22, 23, 25, 26
    let days = s.days();
    assert_eq!(days[2].rows.len(), 1);
    assert_eq!(
        (days[2].totals.minutes, days[2].totals.amount),
        (150, 237.5)
    ); // 09-04 2h30
    assert_eq!(s.totals().minutes, 1245);
    assert!(
        monthly(
            p,
            Month {
                year: 2026,
                month: 10
            }
        )
        .rows
        .is_empty()
    );
}

#[test]
fn week_40_spans_projects() {
    let m = model();
    let s = weekly(&m, "2026-W40".parse().unwrap());
    assert_eq!(s.rows.len(), 4);
    assert!(s.rows.iter().all(|r| r.project.id == "beta-shop"));
    assert_eq!(s.totals().amount, 515.0);
}

#[test]
fn future_start_has_no_burndown() {
    let mut p = model().project("gamma-docs").unwrap().clone();
    p.features.retain(|f| f.title == "Translations");
    p.features[0].children.clear();
    p.start = Some(d(2026, 11, 2));
    assert!(budget_burndown(&p, d(2026, 10, 9)).is_none());
    assert!(work_burndown(&p, d(2026, 10, 9)).is_none());
    p.end = Some(d(2026, 11, 30));
    assert_eq!(budget_burndown(&p, d(2026, 10, 9)).unwrap().len(), 29);
}

#[test]
fn invoicing() {
    let acme = model().project("acme-import").unwrap().clone();
    let first_half: f64 = acme
        .logs()
        .iter()
        .filter(|l| l.date <= d(2026, 9, 15))
        .map(|l| l.amount())
        .sum();
    assert!(first_half > 0.0 && first_half < acme.totals().amount);
    assert_eq!(acme.invoiced(), first_half);
    assert_eq!(acme.not_invoiced(), acme.totals().amount - first_half);
    assert_eq!(acme.to_invoice_in_total(), None);

    let mut later = acme.clone();
    let mut second = later.invoices[0].clone();
    second.billed = trackit::model::Billed::Through(d(2026, 12, 31));
    later.invoices.insert(0, second.clone());
    later.invoices.push(second);
    let amounts: Vec<f64> = later.invoice_amounts().iter().map(|(_, a)| *a).collect();
    assert_eq!(amounts, [acme.totals().amount - first_half, first_half, 0.0]);

    let gamma = model().project("gamma-docs").unwrap().clone();
    assert_eq!(gamma.invoiced(), 1500.0);
    assert_eq!(gamma.billable(), 740.0);
    assert_eq!(gamma.not_invoiced(), -760.0);
    assert_eq!(gamma.to_invoice_in_total(), Some(1740.0));
    let mut small = gamma.clone();
    small.budget = 300.0;
    assert_eq!(small.billable(), 540.0);
}
