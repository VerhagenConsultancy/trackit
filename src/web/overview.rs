//! The overview page: every project's budget figures and the weeks with time logs.

use super::project::{billing_name, meter};
use super::{Site, diagnostics_panel};
use crate::format::{hours, money, percent};
use crate::model::{Billing, Project};
use crate::model::timesheet::weeks;
use leptos::prelude::*;

/// The overview of all projects, followed by the weeks holding time logs and
/// the root diagnostics.
pub fn page(site: &Site) -> AnyView {
    let rows = site
        .model
        .projects
        .iter()
        .map(|p| row(site, p))
        .collect_view();
    let weeks = weeks(&site.model)
        .into_iter()
        .map(|w| view! { <li><a href=site.href(&site.weekly_path(w))>{w.to_string()}</a></li> })
        .collect_view();
    let diagnostics: Vec<_> = site.model.diagnostics.iter().collect();
    view! {
        <h1>Projects</h1>
        <table class="overview">
            <thead>
                <tr>
                    <th>Project</th>
                    <th>Billing</th>
                    <th class="num">Budget</th>
                    <th class="num">Spent</th>
                    <th class="num">Remaining</th>
                    <th class="num">Consumed</th>
                    <th class="num">Out of scope</th>
                    <th class="num">Hours</th>
                </tr>
            </thead>
            <tbody>{rows}</tbody>
        </table>
        <h2>Weeks</h2>
        <ul class="weeks">{weeks}</ul>
        {diagnostics_panel(&diagnostics)}
    }
    .into_any()
}

fn row(site: &Site, p: &Project) -> impl IntoView {
    let t = p.totals();
    let remaining = p.remaining();
    let remaining_class = if remaining < 0.0 {
        "num negative"
    } else {
        "num"
    };
    // On a fixed-price project out-of-scope work is no part of what is spent.
    let out_of_scope = match p.billing {
        Billing::Hourly => money(t.out_of_scope_amount),
        Billing::Fixed => format!("{} extra", money(t.out_of_scope_amount)),
    };
    let billing_class = match p.billing {
        Billing::Hourly => "pill",
        Billing::Fixed => "pill fixed",
    };
    view! {
        <tr>
            <td><a href=site.href(&site.project_path(&p.id))>{p.name.clone()}</a></td>
            <td><span class=billing_class>{billing_name(p.billing)}</span></td>
            <td class="num">{money(p.budget)}</td>
            <td class="num">{money(p.spent())}</td>
            <td class=remaining_class>{money(remaining)}</td>
            <td class="num">
                <span class="share">{p.consumed_percent().map(meter)}{percent(p.consumed_percent())}</span>
            </td>
            <td class="num">{out_of_scope}</td>
            <td class="num">{hours(t.minutes)}</td>
        </tr>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;
    use crate::web::SiteMode;
    use crate::web::tests::{examples, render, site};
    use chrono::NaiveDate;

    #[test]
    fn renders_examples() {
        let s = site(examples(), SiteMode::Full, "");
        let html = render(|| page(&s));
        for needle in [
            "Acme import module",
            "Hourly",
            "Fixed price",
            "€ 240,00 extra",
            "€ 1.807,50",
            "20h45",
            "15%",
            r#"href="/projects/acme-import""#,
            "2026-W36",
            "Diagnostics (0)",
        ] {
            assert!(html.contains(needle), "missing {needle} in {html}");
        }
    }

    #[test]
    fn renders_empty_model() {
        let model = Model {
            root: Default::default(),
            projects: vec![],
            diagnostics: vec![],
            today: NaiveDate::from_ymd_opt(2026, 10, 9).unwrap(),
        };
        let s = site(model, SiteMode::Full, "");
        let html = render(|| page(&s));
        assert!(html.contains("<table"), "{html}");
        assert!(html.contains("Diagnostics (0)"), "{html}");
    }
}
