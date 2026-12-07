//! The computed model: projects, their feature/task trees and time logs.

use chrono::{NaiveDate, NaiveTime};
use serde::Deserialize;
use std::fmt;
use std::path::PathBuf;

pub mod burndown;
pub mod timesheet;
pub mod totals;
pub use timesheet::{Month, Sheet, SheetDay, SheetRow, Week};
pub use totals::Totals;

/// A duration in whole minutes.
pub type Minutes = u32;

/// A problem found while reading the data files. `line` is absent when the
/// file or directory as a whole is at fault.
#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub file: PathBuf,
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = self.file.display();
        match self.line {
            Some(line) => write!(f, "{file}:{line}: {}", self.message),
            None => write!(f, "{file}: {}", self.message),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub rate: f64,
}

/// How the customer pays for a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Billing {
    /// Every billable hour is invoiced; all of it counts against the budget.
    #[default]
    Hourly,
    /// The budget is the price. Only in-scope work counts against it and
    /// out-of-scope work is invoiced on top.
    Fixed,
}

/// What a customer build conceals.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CustomerFlags {
    pub hide_rates: bool,
    pub hide_amounts: bool,
    pub hide_non_billable: bool,
    pub hide_documents: bool,
}

impl CustomerFlags {
    /// What is concealed when `project.md` does not say: rates and documents
    /// always, amounts on a fixed-price project.
    pub fn defaults(billing: Billing) -> Self {
        Self {
            hide_rates: true,
            hide_amounts: billing == Billing::Fixed,
            hide_non_billable: false,
            hide_documents: true,
        }
    }
}

impl Default for CustomerFlags {
    fn default() -> Self {
        Self::defaults(Billing::default())
    }
}

/// A file attached to a project. `path` is relative to the project directory,
/// with `/` separators, and never leaves it.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub label: String,
    pub path: String,
}

/// What an invoice bills.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Billed {
    /// This many euros.
    Amount(f64),
    /// The time logs up to and including this day that no earlier period
    /// covers. Only on hourly projects.
    Through(NaiveDate),
}

/// An invoice sent for a project.
#[derive(Debug, Clone, PartialEq)]
pub struct Invoice {
    pub number: String,
    pub date: NaiveDate,
    pub billed: Billed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimeLog {
    pub date: NaiveDate,
    pub minutes: Minutes,
    pub range: Option<(NaiveTime, NaiveTime)>,
    pub person: String,
    pub rate: f64,
    pub billable: bool,
    pub out_of_scope: bool,
    pub description_html: String,
    pub path: Vec<String>,
    pub file: PathBuf,
    pub line: usize,
}

impl TimeLog {
    /// Euros earned by this log; zero when not billable.
    pub fn amount(&self) -> f64 {
        if self.billable {
            f64::from(self.minutes) / 60.0 * self.rate
        } else {
            0.0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Feature,
    Task,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub kind: NodeKind,
    pub title: String,
    pub estimate: Option<Minutes>,
    pub done: Option<NaiveDate>,
    pub out_of_scope: bool,
    pub body_html: String,
    pub logs: Vec<TimeLog>,
    pub children: Vec<Node>,
    pub file: PathBuf,
    pub line: usize,
}

impl Node {
    fn retain_billable(&mut self) {
        self.logs.retain(|l| l.billable);
        self.children.iter_mut().for_each(Node::retain_billable);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub dir: PathBuf,
    pub budget: f64,
    pub billing: Billing,
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
    pub people: Vec<Person>,
    pub customer: CustomerFlags,
    pub scope_html: String,
    pub quote: Option<Document>,
    pub documents: Vec<Document>,
    pub invoices: Vec<Invoice>,
    pub features: Vec<Node>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Project {
    /// The quote first, then the other documents.
    pub fn attachments(&self) -> impl Iterator<Item = &Document> {
        self.quote.iter().chain(&self.documents)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    /// The directory the tree was read from. Every other path in the model
    /// is relative to it.
    pub root: PathBuf,
    pub projects: Vec<Project>,
    pub diagnostics: Vec<Diagnostic>,
    /// The date the tree was read on; a static build's today.
    pub today: NaiveDate,
}

impl Model {
    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    /// Root diagnostics first, then each project's in project order.
    pub fn all_diagnostics(&self) -> Vec<&Diagnostic> {
        self.diagnostics
            .iter()
            .chain(self.projects.iter().flat_map(|p| &p.diagnostics))
            .collect()
    }

    /// The model as a customer build sees it: only project `id`, no
    /// diagnostics, and neither non-billable logs nor documents when the
    /// project hides them. `None` when the id is unknown.
    pub fn customer_view(&self, id: &str) -> Option<Model> {
        let mut project = self.project(id)?.clone();
        project.diagnostics.clear();
        if project.customer.hide_non_billable {
            project.features.iter_mut().for_each(Node::retain_billable);
        }
        if project.customer.hide_documents {
            project.documents.clear();
        }
        Some(Model {
            root: self.root.clone(),
            projects: vec![project],
            diagnostics: vec![],
            today: self.today,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, day).unwrap()
    }

    fn log(billable: bool) -> TimeLog {
        TimeLog {
            date: d(9),
            minutes: 90,
            range: None,
            person: "al".into(),
            rate: 95.0,
            billable,
            out_of_scope: false,
            description_html: String::new(),
            path: vec![],
            file: PathBuf::from("a/b.md"),
            line: 3,
        }
    }

    fn node(kind: NodeKind, logs: Vec<TimeLog>, children: Vec<Node>) -> Node {
        Node {
            kind,
            title: "n".into(),
            estimate: None,
            done: None,
            out_of_scope: false,
            body_html: String::new(),
            logs,
            children,
            file: PathBuf::new(),
            line: 1,
        }
    }

    fn document(path: &str) -> Document {
        Document {
            label: path.into(),
            path: path.into(),
        }
    }

    fn project(id: &str, hide_non_billable: bool) -> Project {
        let task = node(NodeKind::Task, vec![log(true), log(false)], vec![]);
        let feature = node(NodeKind::Feature, vec![log(false)], vec![task]);
        Project {
            id: id.into(),
            name: id.into(),
            dir: PathBuf::from(id),
            budget: 1000.0,
            billing: Billing::Hourly,
            start: None,
            end: None,
            people: vec![],
            customer: CustomerFlags {
                hide_non_billable,
                ..CustomerFlags::default()
            },
            scope_html: String::new(),
            quote: Some(document("quote.pdf")),
            documents: vec![document("plan.pdf")],
            invoices: vec![],
            features: vec![feature],
            diagnostics: vec![Diagnostic {
                file: PathBuf::from(id),
                line: None,
                message: "p".into(),
            }],
        }
    }

    fn model(hide: bool) -> Model {
        Model {
            root: PathBuf::from("/data"),
            projects: vec![project("a", hide), project("b", hide)],
            diagnostics: vec![Diagnostic {
                file: PathBuf::from("root"),
                line: Some(1),
                message: "r".into(),
            }],
            today: d(9),
        }
    }

    #[test]
    fn amount() {
        assert_eq!(log(true).amount(), 142.5);
        assert_eq!(log(false).amount(), 0.0);
    }

    #[test]
    fn diagnostic_display() {
        let with = Diagnostic {
            file: PathBuf::from("a/b.md"),
            line: Some(7),
            message: "bad".into(),
        };
        let without = Diagnostic {
            file: PathBuf::from("a/b.md"),
            line: None,
            message: "bad".into(),
        };
        assert_eq!(with.to_string(), "a/b.md:7: bad");
        assert_eq!(without.to_string(), "a/b.md: bad");
    }

    #[test]
    fn flags_default() {
        let f = CustomerFlags::default();
        assert!(f.hide_rates && !f.hide_amounts && !f.hide_non_billable);
        assert!(f.hide_documents);
        assert_eq!(CustomerFlags::defaults(Billing::Hourly), f);
        let fixed = CustomerFlags::defaults(Billing::Fixed);
        assert_eq!(
            fixed,
            CustomerFlags {
                hide_amounts: true,
                ..f
            }
        );
    }

    #[test]
    fn all_diagnostics_order() {
        let m = model(false);
        let msgs: Vec<_> = m
            .all_diagnostics()
            .iter()
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(msgs, ["r", "p", "p"]);
    }

    #[test]
    fn customer_view_keeps_the_quote_and_hides_documents_unless_shown() {
        let hidden = model(false).customer_view("a").unwrap();
        assert_eq!(hidden.root, PathBuf::from("/data"));
        let paths: Vec<_> = hidden.projects[0].attachments().map(|d| &d.path).collect();
        assert_eq!(paths, ["quote.pdf"]);

        let mut shown = model(false);
        shown.projects[0].customer.hide_documents = false;
        let shown = shown.customer_view("a").unwrap();
        let paths: Vec<_> = shown.projects[0].attachments().map(|d| &d.path).collect();
        assert_eq!(paths, ["quote.pdf", "plan.pdf"]);
    }

    #[test]
    fn customer_view_hides_non_billable() {
        let v = model(true).customer_view("a").unwrap();
        assert_eq!(v.projects.len(), 1);
        assert_eq!(v.projects[0].id, "a");
        assert!(v.diagnostics.is_empty() && v.projects[0].diagnostics.is_empty());
        assert_eq!(v.today, d(9));
        let f = &v.projects[0].features[0];
        assert!(f.logs.is_empty());
        assert_eq!(f.children[0].logs.len(), 1);
        assert!(f.children[0].logs[0].billable);
    }

    #[test]
    fn customer_view_keeps_non_billable_when_not_hidden() {
        let v = model(false).customer_view("b").unwrap();
        assert_eq!(v.projects[0].features[0].logs.len(), 1);
        assert_eq!(v.projects[0].features[0].children[0].logs.len(), 2);
        assert!(model(false).customer_view("zz").is_none());
    }
}
