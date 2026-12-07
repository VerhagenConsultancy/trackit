//! Per-day burn-down series for the budget and the estimated work.

use super::{Billing, Minutes, Node, NodeKind, Project};
use crate::charts::BurnDownPoint;
use chrono::NaiveDate;

/// Budget remaining in euros per day, counting what [`Project::spent`]
/// counts. A fixed-price project with out-of-scope time logs also gets
/// `with_extra`: the remaining budget had those counted too. `None` when the project has neither a
/// start date nor any time log, or when the axis would be empty because the
/// start lies after today, the latest log and the end.
pub fn budget_burndown(project: &Project, today: NaiveDate) -> Option<Vec<BurnDownPoint>> {
    let logs = project.logs();
    let in_scope_only = project.billing == Billing::Fixed;
    let spent: Vec<(NaiveDate, f64)> = logs
        .iter()
        .filter(|l| !(in_scope_only && l.out_of_scope))
        .map(|l| (l.date, l.amount()))
        .collect();
    let mut points = series(project, today, project.budget, |day| {
        project.budget
            - spent
                .iter()
                .filter(|(d, _)| *d <= day)
                .map(|(_, a)| a)
                .sum::<f64>()
    })?;
    let extra: Vec<(NaiveDate, f64)> = logs
        .iter()
        .filter(|l| in_scope_only && l.out_of_scope)
        .map(|l| (l.date, l.amount()))
        .collect();
    if !extra.is_empty() {
        for point in &mut points {
            let through: f64 = extra
                .iter()
                .filter(|(d, _)| *d <= point.date)
                .map(|(_, a)| a)
                .sum();
            point.with_extra = point.actual.map(|actual| actual - through);
        }
    }
    Some(points)
}

/// Estimated work remaining in hours per day; `None` when nothing in the
/// project carries an estimate or the axis is empty or has no start.
///
/// The work is split into estimate-carrying units: walking down from each
/// feature, the first node with its own estimate is a unit and its children
/// are not visited; nodes without one are descended. A task unit is done on
/// its `done` date. A feature unit is done, once all its tasks are, on the
/// latest of their `done` dates. On a fixed-price project out-of-scope nodes
/// are no units, matching [`Project::estimated`].
pub fn work_burndown(project: &Project, today: NaiveDate) -> Option<Vec<BurnDownPoint>> {
    let total = hours(project.estimated()?);
    let mut units = Vec::new();
    let in_scope_only = project.billing == Billing::Fixed;
    project
        .features
        .iter()
        .for_each(|f| collect_units(f, in_scope_only, &mut units));
    series(project, today, total, |day| {
        total
            - units
                .iter()
                .filter(|(d, _)| d.is_some_and(|d| d <= day))
                .map(|(_, h)| h)
                .sum::<f64>()
    })
}

/// Every value as a percentage of `total`; all `None` when `total <= 0`.
pub fn to_percent(points: &[BurnDownPoint], total: f64) -> Vec<BurnDownPoint> {
    let pct = |v: Option<f64>| v.filter(|_| total > 0.0).map(|v| v / total * 100.0);
    points
        .iter()
        .map(|p| BurnDownPoint {
            date: p.date,
            actual: pct(p.actual),
            ideal: pct(p.ideal),
            with_extra: pct(p.with_extra),
        })
        .collect()
}

fn hours(minutes: Minutes) -> f64 {
    f64::from(minutes) / 60.0
}

/// Pushes `(done date, estimate in hours)` for each unit under `node`,
/// skipping out-of-scope nodes when `in_scope_only`.
fn collect_units(node: &Node, in_scope_only: bool, units: &mut Vec<(Option<NaiveDate>, f64)>) {
    if in_scope_only && node.out_of_scope {
        return;
    }
    match node.estimate {
        Some(estimate) => units.push((done_date(node), hours(estimate))),
        None => node
            .children
            .iter()
            .for_each(|c| collect_units(c, in_scope_only, units)),
    }
}

fn done_date(node: &Node) -> Option<NaiveDate> {
    match node.kind {
        NodeKind::Task => node.done,
        NodeKind::Feature => node.is_done().then(|| latest_done(node)).flatten(),
    }
}

fn latest_done(node: &Node) -> Option<NaiveDate> {
    node.children
        .iter()
        .flat_map(|c| c.done.into_iter().chain(latest_done(c)))
        .max()
}

/// One point per day over the axis, `None` when the axis is empty;
/// `actual(day)` is evaluated through the later of today and the latest log,
/// and the ideal line runs from `total` at `start` to zero at `end` when both
/// are set.
fn series(
    project: &Project,
    today: NaiveDate,
    total: f64,
    actual: impl Fn(NaiveDate) -> f64,
) -> Option<Vec<BurnDownPoint>> {
    let logs = project.logs();
    let latest_log = logs.iter().map(|l| l.date).max();
    let first = project
        .start
        .or_else(|| logs.iter().map(|l| l.date).min())?;
    let actual_end = latest_log.map_or(today, |l| l.max(today));
    let last = project.end.map_or(actual_end, |e| e.max(actual_end));
    if first > last {
        return None;
    }
    let ideal = |day: NaiveDate| {
        let (start, end) = (project.start?, project.end?);
        if day < start || day > end {
            return None;
        }
        let span = (end - start).num_days();
        if span == 0 {
            return Some(total);
        }
        Some(total * (1.0 - (day - start).num_days() as f64 / span as f64))
    };
    Some(
        first
            .iter_days()
            .take_while(|day| *day <= last)
            .map(|date| BurnDownPoint {
                date,
                actual: (date <= actual_end).then(|| actual(date)),
                ideal: ideal(date),
                with_extra: None,
            })
            .collect(),
    )
}
