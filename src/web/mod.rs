//! Server-rendered pages and the site context they share: base path, build
//! mode and the routes the site consists of.

use crate::model::timesheet::{months, weeks};
use crate::model::{Diagnostic, Model, Month, Project, TimeLog, Week};
use chrono::NaiveDate;
use leptos::prelude::*;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use std::sync::Arc;

pub mod not_found;
pub mod overview;
pub mod project;
pub mod shell;
pub mod timesheet;

/// Characters percent-encoded in a path segment: all but the unreserved ones.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

/// Whether the site shows every project or one project for its customer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SiteMode {
    Full,
    Customer,
}

/// What a page renders from. `base` is `""` or `"/prefix"` without a
/// trailing slash; `reload` adds the live-reload client to every page.
/// `today` is the date that date-dependent figures and the footer use.
#[derive(Clone)]
pub struct Site {
    pub model: Arc<Model>,
    pub base: String,
    pub mode: SiteMode,
    pub reload: bool,
    pub today: NaiveDate,
}

/// Which parts of a project page are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visibility {
    pub rates: bool,
    pub amounts: bool,
    pub diagnostics: bool,
}

impl Site {
    /// `path` (starting with `/`) prefixed with the base path. Every link goes
    /// through here.
    pub fn href(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    /// The project page; `/` in a customer build.
    pub fn project_path(&self, id: &str) -> String {
        match self.mode {
            SiteMode::Full => format!("/projects/{}", encode_segment(id)),
            SiteMode::Customer => "/".to_owned(),
        }
    }

    /// The monthly time sheet of project `id`.
    pub fn monthly_path(&self, id: &str, m: Month) -> String {
        match self.mode {
            SiteMode::Full => format!("/projects/{}/timesheet/{m}", encode_segment(id)),
            SiteMode::Customer => format!("/timesheet/{m}"),
        }
    }

    /// The attached file `path` of project `id`.
    pub fn file_path(&self, id: &str, path: &str) -> String {
        let path: Vec<_> = path.split('/').map(encode_segment).collect();
        let path = path.join("/");
        match self.mode {
            SiteMode::Full => format!("/projects/{}/files/{path}", encode_segment(id)),
            SiteMode::Customer => format!("/files/{path}"),
        }
    }

    /// The weekly time sheet across all projects.
    pub fn weekly_path(&self, w: Week) -> String {
        format!("/timesheet/{w}")
    }

    /// Everything in the full site; in a customer build what the project's
    /// customer flags leave visible, and never diagnostics.
    pub fn visibility(&self, project: &Project) -> Visibility {
        match self.mode {
            SiteMode::Full => Visibility {
                rates: true,
                amounts: true,
                diagnostics: true,
            },
            SiteMode::Customer => {
                let c = project.customer;
                Visibility {
                    rates: !(c.hide_rates || c.hide_amounts),
                    amounts: !c.hide_amounts,
                    diagnostics: false,
                }
            }
        }
    }

    /// Every page path without the base: the start page, then each project
    /// followed by its monthly time sheets, then the weekly time sheets.
    /// A customer build has the start page and the project's months.
    pub fn routes(&self) -> Vec<String> {
        let mut routes = vec!["/".to_owned()];
        match self.mode {
            SiteMode::Full => {
                for p in &self.model.projects {
                    routes.push(self.project_path(&p.id));
                    routes.extend(months(p).into_iter().map(|m| self.monthly_path(&p.id, m)));
                }
                routes.extend(weeks(&self.model).into_iter().map(|w| self.weekly_path(w)));
            }
            SiteMode::Customer => {
                for p in &self.model.projects {
                    routes.extend(months(p).into_iter().map(|m| self.monthly_path(&p.id, m)));
                }
            }
        }
        routes
    }

    /// The path, without the base, of every quote and document of every
    /// project.
    pub fn files(&self) -> Vec<String> {
        let projects = self.model.projects.iter();
        projects
            .flat_map(|p| p.attachments().map(|d| self.file_path(&p.id, &d.path)))
            .collect()
    }
}

/// Percent-encodes everything in `s` but unreserved characters.
pub fn encode_segment(s: &str) -> String {
    utf8_percent_encode(s, SEGMENT).to_string()
}

/// The display name of the log's person; the id when the project does not declare it.
pub(crate) fn person_name<'a>(project: &'a Project, log: &'a TimeLog) -> &'a str {
    project
        .people
        .iter()
        .find(|p| p.id == log.person)
        .map_or(&log.person, |p| &p.name)
}

/// `09:00–12:30` for a range line, empty otherwise.
pub(crate) fn range_text(log: &TimeLog) -> String {
    log.range
        .map(|(start, end)| format!("{}–{}", start.format("%H:%M"), end.format("%H:%M")))
        .unwrap_or_default()
}

/// The diagnostics panel: a count and one list item per diagnostic.
pub fn diagnostics_panel(diags: &[&Diagnostic]) -> AnyView {
    let items: Vec<String> = diags.iter().map(ToString::to_string).collect();
    view! {
        <section class="diagnostics">
            <h2>{format!("Diagnostics ({})", items.len())}</h2>
            <ul>{items.into_iter().map(|d| view! { <li>{d}</li> }).collect_view()}</ul>
        </section>
    }
    .into_any()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::Path;

    pub(crate) fn examples() -> Model {
        crate::input::load(
            Path::new("examples"),
            NaiveDate::from_ymd_opt(2026, 10, 9).unwrap(),
        )
    }

    pub(crate) fn site(model: Model, mode: SiteMode, base: &str) -> Site {
        Site {
            today: model.today,
            model: Arc::new(model),
            base: base.into(),
            mode,
            reload: false,
        }
    }

    /// Renders a view to HTML inside a reactive owner.
    pub(crate) fn render(f: impl FnOnce() -> AnyView) -> String {
        leptos::reactive::owner::Owner::new().with(|| f().to_html())
    }

    #[test]
    fn encode() {
        assert_eq!(encode_segment("my client"), "my%20client");
        assert_eq!(encode_segment("acme-import"), "acme-import");
        assert_eq!(encode_segment("é"), "%C3%A9");
    }

    #[test]
    fn href_applies_base() {
        let empty = site(
            Model {
                root: Default::default(),
                projects: vec![],
                diagnostics: vec![],
                today: NaiveDate::MIN,
            },
            SiteMode::Full,
            "",
        );
        assert_eq!(empty.href("/"), "/");
        assert_eq!(empty.href("/projects/a"), "/projects/a");
        let prefixed = Site {
            base: "/trackit".into(),
            ..empty
        };
        assert_eq!(prefixed.href("/"), "/trackit/");
        assert_eq!(prefixed.href("/projects/a"), "/trackit/projects/a");
    }

    #[test]
    fn full_routes() {
        assert_eq!(
            site(examples(), SiteMode::Full, "").routes(),
            [
                "/",
                "/projects/acme-import",
                "/projects/acme-import/timesheet/2026-09",
                "/projects/beta-shop",
                "/projects/beta-shop/timesheet/2026-10",
                "/projects/gamma-docs",
                "/projects/gamma-docs/timesheet/2026-10",
                "/timesheet/2026-W41",
                "/timesheet/2026-W40",
                "/timesheet/2026-W39",
                "/timesheet/2026-W38",
                "/timesheet/2026-W36",
            ]
        );
    }

    #[test]
    fn customer_routes() {
        let model = examples().customer_view("beta-shop").unwrap();
        assert_eq!(
            site(model, SiteMode::Customer, "").routes(),
            ["/", "/timesheet/2026-10"]
        );
    }

    #[test]
    fn customer_paths() {
        let s = site(examples(), SiteMode::Customer, "");
        let m = Month {
            year: 2026,
            month: 9,
        };
        assert_eq!(s.project_path("acme-import"), "/");
        assert_eq!(s.monthly_path("acme-import", m), "/timesheet/2026-09");
        let f = site(examples(), SiteMode::Full, "");
        assert_eq!(f.project_path("my client"), "/projects/my%20client");
        assert_eq!(
            f.monthly_path("acme-import", m),
            "/projects/acme-import/timesheet/2026-09"
        );
    }

    #[test]
    fn file_paths() {
        let f = site(examples(), SiteMode::Full, "");
        assert_eq!(
            f.file_path("my client", "sent/Offer v1.pdf"),
            "/projects/my%20client/files/sent/Offer%20v1.pdf"
        );
        assert_eq!(f.files(), ["/projects/acme-import/files/quote.pdf"]);
        let model = examples().customer_view("acme-import").unwrap();
        let c = site(model, SiteMode::Customer, "");
        assert_eq!(c.files(), ["/files/quote.pdf"]);
    }

    #[test]
    fn visibility() {
        let model = examples();
        let full = site(model.clone(), SiteMode::Full, "");
        let all = Visibility {
            rates: true,
            amounts: true,
            diagnostics: true,
        };
        assert_eq!(full.visibility(model.project("beta-shop").unwrap()), all);
        let customer = site(model.clone(), SiteMode::Customer, "");
        assert_eq!(
            customer.visibility(model.project("beta-shop").unwrap()),
            Visibility {
                rates: false,
                amounts: false,
                diagnostics: false
            }
        );
        assert_eq!(
            customer.visibility(model.project("acme-import").unwrap()),
            Visibility {
                rates: false,
                amounts: true,
                diagnostics: false
            }
        );
    }
}
