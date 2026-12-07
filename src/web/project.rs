//! The project page in three panes: budget figures; scope, the task tree,
//! burn-downs and the project's diagnostics; the quote, the documents, the
//! months with time sheets and the invoices.

use super::{Site, Visibility, diagnostics_panel, person_name, range_text};
use crate::charts::{BurnDown, BurnDownChart};
use crate::format::{date, hours, money, percent};
use crate::model::burndown::{budget_burndown, to_percent, work_burndown};
use crate::model::timesheet::months;
use crate::model::{Billed, Billing, Document, Node, NodeKind, Project, TimeLog};
use leptos::prelude::*;

/// The page of `project`, showing what `site.visibility(project)` allows.
pub fn page(site: &Site, project: &Project) -> AnyView {
    let vis = site.visibility(project);
    let today = site.today;
    let budget_chart = budget_burndown(project, today).map(|points| {
        let chart = if vis.amounts {
            BurnDownChart {
                points,
                y_label: "€ remaining".into(),
            }
        } else {
            BurnDownChart {
                points: to_percent(&points, project.budget),
                y_label: "% remaining".into(),
            }
        };
        chart_section("Budget burn-down", project.billing, chart)
    });
    let work_chart = work_burndown(project, today).map(|points| {
        chart_section(
            "Work burn-down",
            project.billing,
            BurnDownChart {
                points,
                y_label: "hours remaining".into(),
            },
        )
    });
    let nodes = project
        .features
        .iter()
        .map(|f| node_view(project, vis, f))
        .collect_view();
    let sheets = months(project)
        .into_iter()
        .map(|m| view! { <li><a href=site.href(&site.monthly_path(&project.id, m))>{m.to_string()}</a></li> })
        .collect_view();
    let diagnostics = vis.diagnostics.then(|| {
        let diags: Vec<_> = project.diagnostics.iter().collect();
        diagnostics_panel(&diags)
    });
    view! {
        <div class="project-header">
            <h1>{project.name.clone()}</h1>
            <p class="billing">{billing_name(project.billing)}</p>
            {period(project).map(|p| view! { <p class="period">{p}</p> })}
        </div>
        <div class="panes">
            <div class="pane">{budget_section(project, vis)}</div>
            <div class="pane">
                <section class="scope">
                    <h2>Scope</h2>
                    <div inner_html=project.scope_html.clone()></div>
                </section>
                <section class="breakdown">
                    <h2>Task breakdown</h2>
                    <script inner_html=SET_OPEN></script>
                    <p class="toggles">
                        <button type="button" onclick="trackitSetOpen(this.closest('section'), true)">
                            "Expand all"
                        </button>
                        <button type="button" onclick="trackitSetOpen(this.closest('section'), false)">
                            "Collapse all"
                        </button>
                    </p>
                    {nodes}
                </section>
                {budget_chart}
                {work_chart}
                {diagnostics}
            </div>
            <div class="pane">
                {document_links(site, project, "Quote", project.quote.as_slice())}
                {document_links(site, project, "Documents", &project.documents)}
                <section class="timesheets">
                    <h2>Time sheets</h2>
                    <ul>{sheets}</ul>
                </section>
                {vis.amounts.then(|| invoicing(project))}
            </div>
        </div>
    }
    .into_any()
}

/// How the billing type is named on pages.
pub(super) fn billing_name(billing: Billing) -> &'static str {
    match billing {
        Billing::Hourly => "Hourly",
        Billing::Fixed => "Fixed price",
    }
}

/// A section `heading` with a link to each of `documents`, opening in a new
/// tab; nothing when there are none.
fn document_links(
    site: &Site,
    project: &Project,
    heading: &'static str,
    documents: &[Document],
) -> Option<impl IntoView + use<>> {
    let links = documents
        .iter()
        .map(|d| {
            let href = site.href(&site.file_path(&project.id, &d.path));
            view! { <li><a href=href target="_blank" rel="noopener">{d.label.clone()}</a></li> }
        })
        .collect_view();
    (!documents.is_empty()).then(|| {
        view! {
            <section class="documents">
                <h2>{heading}</h2>
                <ul>{links}</ul>
            </section>
        }
    })
}

/// `start – end`, `from start` or `until end`; `None` when neither is set.
fn period(project: &Project) -> Option<String> {
    match (project.start, project.end) {
        (Some(start), Some(end)) => Some(format!("{} – {}", date(start), date(end))),
        (Some(start), None) => Some(format!("from {}", date(start))),
        (None, Some(end)) => Some(format!("until {}", date(end))),
        (None, None) => None,
    }
}

/// A bar filled to `share` percent: full and marked `over` beyond 100, marked
/// `warn` from 80.
pub(super) fn meter(share: f64) -> impl IntoView {
    let class = match share {
        s if s > 100.0 => "meter over",
        s if s >= 80.0 => "meter warn",
        _ => "meter",
    };
    let width = format!("width:{:.0}%", share.clamp(0.0, 100.0));
    view! { <div class=class aria-hidden="true"><span style=width></span></div> }
}

/// One labelled figure of a figure list.
fn figure(label: &'static str, value: String) -> impl IntoView {
    view! { <div class="figure"><dt>{label}</dt><dd>{value}</dd></div> }
}

/// The budget figures; euro figures only when `vis.amounts`. A fixed-price
/// project states that only in-scope work is counted and shows its
/// out-of-scope work as a block of its own; an hourly one lists the split of
/// what was spent. A bar repeats the consumed share, full when overspent.
fn budget_section(project: &Project, vis: Visibility) -> impl IntoView {
    let t = project.totals();
    let fixed = project.billing == Billing::Fixed;
    let remaining = project.remaining();
    let consumed = project.consumed_percent();
    let money_rows = vis.amounts.then(|| {
        let remaining_class = (remaining < 0.0).then_some("negative");
        view! {
            {figure("Budget", money(project.budget))}
            {figure("Spent", money(project.spent()))}
            <div class="figure">
                <dt>Remaining</dt><dd class=remaining_class>{money(remaining)}</dd>
            </div>
        }
    });
    let scope_rows = (vis.amounts && !fixed).then(|| {
        view! {
            {figure("In scope", money(t.in_scope_amount))}
            {figure("Out of scope", money(t.out_of_scope_amount))}
        }
    });
    let estimated = project.estimated().map(|e| figure("Estimated", hours(e)));
    let meter = consumed.map(meter);
    let note = fixed.then(|| view! { <p class="note">{IN_SCOPE_ONLY}</p> });
    let extra = fixed.then(|| {
        let amount = vis
            .amounts
            .then(|| figure("Amount", money(t.out_of_scope_amount)));
        view! {
            <div class="extra out-of-scope">
                <h3>"Extra work (out of scope)"</h3>
                <dl>
                    {figure("Hours", hours(t.out_of_scope_minutes))}
                    {amount}
                </dl>
            </div>
        }
    });
    view! {
        <section class="budget">
            <h2>Budget</h2>
            {note}
            <dl>
                {money_rows}
                {figure("Consumed", percent(consumed))}
                {scope_rows}
                {estimated}
            </dl>
            {meter}
            {extra}
            <h3>Hours</h3>
            <dl class="hours">
                {figure("In scope", hours(t.in_scope_minutes()))}
                {figure("Out of scope", hours(t.out_of_scope_minutes))}
                {figure("Total", hours(t.minutes))}
                {figure("Billable", hours(t.billable_minutes))}
                {figure("Non-billable", hours(t.non_billable_minutes()))}
            </dl>
        </section>
    }
}

/// What is invoiced and what is not, followed by the invoices. A fixed-price
/// project also says what is left to invoice in total.
fn invoicing(project: &Project) -> impl IntoView {
    let open = project.not_invoiced();
    let open_class = (open < 0.0).then_some("negative");
    let in_total = project
        .to_invoice_in_total()
        .map(|a| figure("Still to invoice in total", money(a)));
    let invoices = project.invoice_amounts();
    let rows = invoices
        .iter()
        .map(|(invoice, amount)| {
            let period = match invoice.billed {
                Billed::Through(day) => Some(format!("through {}", date(day))),
                Billed::Amount(_) => None,
            };
            view! {
                <tr>
                    <td>{invoice.number.clone()}</td>
                    <td>{date(invoice.date)}</td>
                    <td>{period}</td>
                    <td class="num">{money(*amount)}</td>
                </tr>
            }
        })
        .collect_view();
    let table = (!invoices.is_empty()).then(|| {
        view! {
            <table class="invoices">
                <thead>
                    <tr><th>Invoice</th><th>Date</th><th>Period</th><th class="num">Amount</th></tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
        }
    });
    view! {
        <section class="invoicing">
            <h2>Invoicing</h2>
            <dl>
                {figure("Invoiced", money(project.invoiced()))}
                <div class="figure">
                    <dt>Not yet invoiced</dt><dd class=open_class>{money(open)}</dd>
                </div>
                {in_total}
            </dl>
            {table}
        </section>
    }
}

/// What a fixed-price project says wherever it counts in-scope work alone.
const IN_SCOPE_ONLY: &str = "In-scope work only";

/// A burn-down chart under `title`; on a fixed-price project with the note
/// that it covers in-scope work only.
fn chart_section(title: &'static str, billing: Billing, chart: BurnDownChart) -> impl IntoView {
    let note = (billing == Billing::Fixed).then(|| view! { <p class="note">{IN_SCOPE_ONLY}</p> });
    view! {
        <section class="burndown">
            <h2>{title}</h2>
            {note}
            <BurnDown chart=chart/>
        </section>
    }
}

/// Opens or closes `root` when it is a `<details>`, and every `<details>`
/// inside it.
const SET_OPEN: &str = "function trackitSetOpen(root, open) {\n\
    if (root.tagName === 'DETAILS') root.open = open;\n\
    root.querySelectorAll('details').forEach((d) => { d.open = open; });\n\
    }";

/// A feature or task as a closed `<details>`: the summary line, its body, its
/// own time logs, then its children. A feature with tasks carries a button
/// that opens it and everything in it.
fn node_view(project: &Project, vis: Visibility, node: &Node) -> AnyView {
    let t = node.totals();
    let class = if node.out_of_scope {
        "node out-of-scope"
    } else {
        "node"
    };
    let amount = match project.billing {
        Billing::Hourly => Some(t.amount),
        Billing::Fixed => (t.out_of_scope_amount > 0.0).then_some(t.out_of_scope_amount),
    };
    let amount = amount
        .filter(|_| vis.amounts)
        .map(|a| view! { <span class="num">{money(a)}</span> });
    let estimate = t
        .estimate
        .map(|e| view! { <span class="estimate">{format!("est. {}", hours(e))}</span> });
    let done = node
        .is_done()
        .then(|| view! { <span class="done">"✓"</span> });
    let badge = node
        .out_of_scope
        .then(|| view! { <span class="badge">"out of scope"</span> });
    let expand = (node.kind == NodeKind::Feature && !node.children.is_empty()).then(|| {
        // Without `preventDefault` the click would also toggle the feature.
        view! {
            <button
                type="button"
                onclick="event.preventDefault(); trackitSetOpen(this.closest('details'), true)"
            >
                "Expand all"
            </button>
        }
    });
    let logs = (!node.logs.is_empty()).then(|| logs_table(project, vis, &node.logs));
    let children = node
        .children
        .iter()
        .map(|c| node_view(project, vis, c))
        .collect_view();
    view! {
        <details class=class>
            <summary>
                <span class="title">{node.title.clone()}</span>
                {expand}
                <span class="num">{hours(t.minutes)}</span>
                {amount}
                {estimate}
                {done}
                {badge}
            </summary>
            <div class="body" inner_html=node.body_html.clone()></div>
            {logs}
            {children}
        </details>
    }
    .into_any()
}

fn logs_table(project: &Project, vis: Visibility, logs: &[TimeLog]) -> impl IntoView {
    let rated = vis.rates && logs.iter().any(|l| project.bills_by_hour(l));
    let rows = logs
        .iter()
        .map(|l| log_row(project, rated, l))
        .collect_view();
    let rate_headers = rated
        .then(|| view! { <th class="num">Rate</th><th class="num">Amount</th> });
    view! {
        <table class="logs">
            <thead>
                <tr>
                    <th>Date</th>
                    <th>Person</th>
                    <th>Time</th>
                    <th class="num">Hours</th>
                    {rate_headers}
                    <th>Billable</th>
                    <th>Description</th>
                </tr>
            </thead>
            <tbody>{rows}</tbody>
        </table>
    }
}

/// A time log row. With `rated` it has a rate and an amount cell, filled only
/// when the log is billed by the hour.
fn log_row(project: &Project, rated: bool, log: &TimeLog) -> impl IntoView {
    let person = person_name(project, log).to_owned();
    let range = range_text(log);
    let rate_cells = rated.then(|| {
        let billed = project.bills_by_hour(log);
        let rate = billed.then(|| money(log.rate));
        let amount = billed.then(|| money(log.amount()));
        view! { <td class="num">{rate}</td><td class="num">{amount}</td> }
    });
    view! {
        <tr>
            <td>{date(log.date)}</td>
            <td>{person}</td>
            <td class="time">{range}</td>
            <td class="num">{hours(log.minutes)}</td>
            {rate_cells}
            <td>{(!log.billable).then_some("no")}</td>
            <td inner_html=log.description_html.clone()></td>
        </tr>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::SiteMode;
    use crate::web::tests::{examples, render, site};

    fn render_project(s: &crate::web::Site, id: &str) -> String {
        let project = s.model.project(id).unwrap().clone();
        render(|| page(s, &project))
    }

    fn assert_contains(html: &str, needles: &[&str]) {
        for needle in needles {
            assert!(html.contains(needle), "missing {needle} in {html}");
        }
    }

    #[test]
    fn full_acme() {
        let s = site(examples(), SiteMode::Full, "");
        let html = render_project(&s, "acme-import");
        assert_contains(
            &html,
            &[
                "€ 12.000,00",
                "€ 1.807,50",
                "€ 10.192,50",
                "€ 285,00",
                "20h45",
                "19h30",
                "1h15",
                "17h",
                "15%",
                "Tokeniser",
                "Encoding detection",
                "out of scope",
                "€ 95,00",
                r#"href="/projects/acme-import/timesheet/2026-09""#,
                "Diagnostics (0)",
            ],
        );
        assert_eq!(html.matches("<leptos-island").count(), 2, "{html}");
    }

    #[test]
    fn breakdown_shows_summed_estimate() {
        let s = site(examples(), SiteMode::Full, "");
        let html = render_project(&s, "acme-import");
        let start = html
            .find(r#"<span class="title">Reporting</span>"#)
            .unwrap();
        let summary = &html[start..start + html[start..].find("</summary>").unwrap()];
        assert!(summary.contains("est. 9h"), "{summary}");
    }

    #[test]
    fn burndown_runs_to_site_today() {
        let model = examples();
        let later = model.today.succ_opt().unwrap();
        let s = crate::web::Site {
            today: later,
            ..site(model, SiteMode::Full, "")
        };
        let html = render_project(&s, "beta-shop");
        let budget = &html[html.find("Budget burn-down").unwrap()..];
        let budget = &budget[..budget.find("</section>").unwrap()];
        assert!(budget.contains(&later.to_string()), "{budget}");
    }

    #[test]
    fn customer_beta() {
        let s = site(
            examples().customer_view("beta-shop").unwrap(),
            SiteMode::Customer,
            "",
        );
        let html = render_project(&s, "beta-shop");
        assert_contains(&html, &["6h30", "13%", "% remaining"]);
        for absent in ["€", "Review", "Diagnostics"] {
            assert!(!html.contains(absent), "unexpected {absent} in {html}");
        }
        assert_eq!(html.matches("<leptos-island").count(), 2, "{html}");
    }

    #[test]
    fn customer_acme_hides_rates() {
        let s = site(
            examples().customer_view("acme-import").unwrap(),
            SiteMode::Customer,
            "",
        );
        let html = render_project(&s, "acme-import");
        assert_contains(&html, &["€ 1.807,50"]);
        assert!(!html.contains("€ 95,00"), "{html}");
    }

    #[test]
    fn fixed_price_separates_extra_work() {
        let s = site(examples(), SiteMode::Full, "");
        let html = render_project(&s, "gamma-docs");
        assert_contains(
            &html,
            &[
                "Fixed price",
                "€ 3.000,00",
                "€ 500,00",
                "€ 2.500,00",
                "17%",
                "Extra work (out of scope)",
                "€ 240,00",
                "7h15",
                "10h15",
                "7h",
            ],
        );
        assert_eq!(html.matches("In-scope work only").count(), 3, "{html}");
        assert_eq!(html.matches("<dt>In scope</dt>").count(), 1, "{html}");

        let hourly = render_project(&s, "acme-import");
        assert_contains(&hourly, &["Hourly", "<h3>Hours</h3>"]);
        assert_eq!(hourly.matches("<dt>In scope</dt>").count(), 2, "{hourly}");
        for absent in ["Extra work", "In-scope work only"] {
            assert!(!hourly.contains(absent), "unexpected {absent} in {hourly}");
        }
    }

    #[test]
    fn fixed_price_breakdown_prices_extra_work_only() {
        let s = site(examples(), SiteMode::Full, "");
        let html = render_project(&s, "gamma-docs");
        let breakdown = html.split("Task breakdown").nth(1).unwrap();
        let breakdown = breakdown.split("Time sheets").next().unwrap();
        assert_eq!(breakdown.matches(">Rate</th>").count(), 1, "{breakdown}");
        assert_eq!(breakdown.matches("<span class=\"num\">€").count(), 2);
        assert_eq!(
            breakdown.matches("<span class=\"num\">€ 240,00").count(),
            2,
            "{breakdown}"
        );
    }

    #[test]
    fn invoicing_block() {
        let s = site(examples(), SiteMode::Full, "");
        let html = render_project(&s, "acme-import");
        assert_contains(
            &html,
            &[
                "<h2>Invoicing</h2>",
                "<dt>Invoiced</dt>",
                "<dt>Not yet invoiced</dt>",
                "2026-031",
                "through 2026-09-15",
            ],
        );
        assert!(!html.contains("Still to invoice in total"), "{html}");
        let html = render_project(&s, "gamma-docs");
        assert_contains(
            &html,
            &[
                "<dd>€ 1.500,00</dd>",
                r#"<dd class="negative">-€ 760,00</dd>"#,
                "Still to invoice in total",
                "€ 1.740,00",
            ],
        );
    }

    #[test]
    fn customer_of_fixed_price_sees_no_amounts_by_default() {
        let s = site(
            examples().customer_view("gamma-docs").unwrap(),
            SiteMode::Customer,
            "",
        );
        let html = render_project(&s, "gamma-docs");
        assert_contains(&html, &["Fixed price", "Extra work (out of scope)", "3h", "17%"]);
        for absent in ["€", "Amount"] {
            assert!(!html.contains(absent), "unexpected {absent} in {html}");
        }
    }

    #[test]
    fn breakdown_is_collapsed_with_expand_buttons() {
        let s = site(examples(), SiteMode::Full, "");
        let html = render_project(&s, "acme-import");
        assert!(!html.contains("<details open"), "{html}");
        assert!(!html.contains(r#"class="node" open"#), "{html}");
        assert_contains(
            &html,
            &[
                "function trackitSetOpen",
                "trackitSetOpen(this.closest('section'), true)",
                "trackitSetOpen(this.closest('section'), false)",
            ],
        );
        // One button per feature that has tasks: Parser and Reporting.
        let per_feature = "trackitSetOpen(this.closest('details'), true)";
        assert_eq!(html.matches(per_feature).count(), 2, "{html}");
    }

    #[test]
    fn zero_budget() {
        let mut model = examples();
        model
            .projects
            .iter_mut()
            .find(|p| p.id == "acme-import")
            .unwrap()
            .budget = 0.0;
        let s = site(model, SiteMode::Full, "");
        let html = render_project(&s, "acme-import");
        assert_contains(&html, &["—"]);
    }
}
