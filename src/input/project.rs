//! Reading `project.md`.

use super::markdown::{render_html, split_front_matter};
use crate::model::{
    Billed, Billing, CustomerFlags, Diagnostic, Document, Invoice, Person, Project,
};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_saphyr::{
    DefaultMessageFormatter, Localizer, Location, MessageFormatter, RenderOptions, SnippetMode,
};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Component, Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FrontMatter {
    name: Option<String>,
    budget: f64,
    #[serde(default)]
    billing: Billing,
    start: Option<NaiveDate>,
    end: Option<NaiveDate>,
    people: BTreeMap<String, PersonDef>,
    quote: Option<String>,
    #[serde(default)]
    documents: BTreeMap<String, String>,
    #[serde(default)]
    invoices: Vec<InvoiceDef>,
    #[serde(default)]
    customer: CustomerDef,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InvoiceDef {
    number: String,
    date: NaiveDate,
    amount: Option<f64>,
    through: Option<NaiveDate>,
}

impl InvoiceDef {
    /// What the invoice bills, or why it cannot be told.
    fn billed(&self, billing: Billing) -> Result<Billed, &'static str> {
        match (self.amount, self.through) {
            (Some(amount), None) => Ok(Billed::Amount(amount)),
            (None, Some(_)) if billing == Billing::Fixed => {
                Err("through needs hourly billing; give an amount")
            }
            (None, Some(day)) => Ok(Billed::Through(day)),
            _ => Err("give either amount or through"),
        }
    }
}

/// The `customer` flags as written; an absent one takes its default for the
/// project's billing.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct CustomerDef {
    hide_rates: Option<bool>,
    hide_amounts: Option<bool>,
    hide_non_billable: Option<bool>,
    hide_documents: Option<bool>,
}

impl CustomerDef {
    fn resolve(self, billing: Billing) -> CustomerFlags {
        let d = CustomerFlags::defaults(billing);
        CustomerFlags {
            hide_rates: self.hide_rates.unwrap_or(d.hide_rates),
            hide_amounts: self.hide_amounts.unwrap_or(d.hide_amounts),
            hide_non_billable: self.hide_non_billable.unwrap_or(d.hide_non_billable),
            hide_documents: self.hide_documents.unwrap_or(d.hide_documents),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PersonDef {
    name: Option<String>,
    rate: f64,
}

/// Renders YAML errors as one line without location; the location goes into
/// the diagnostic's line instead.
struct PlainMessage;

impl Localizer for PlainMessage {
    fn attach_location<'a>(&self, base: Cow<'a, str>, _loc: Location) -> Cow<'a, str> {
        base
    }
}

impl MessageFormatter for PlainMessage {
    fn localizer(&self) -> &dyn Localizer {
        self
    }

    fn format_message<'a>(&self, err: &'a serde_saphyr::Error) -> Cow<'a, str> {
        DefaultMessageFormatter.format_message(err)
    }
}

/// A front-matter error at its line in `project.md`, which is one below its
/// line within the front matter because of the opening `---`.
fn yaml_diagnostic(dir: &Path, err: &serde_saphyr::Error) -> Diagnostic {
    let mut options = RenderOptions::new(&PlainMessage);
    options.snippets = SnippetMode::Off;
    let line = err
        .location()
        .filter(|l| *l != Location::UNKNOWN)
        .map(|l| l.line() as usize + 1);
    Diagnostic {
        file: dir.join("project.md"),
        line,
        message: err.render_with_options(options),
    }
}

/// `path` with `/` separators when it is relative and stays inside the
/// directory it is relative to.
fn inside(path: &str) -> Option<String> {
    if path.contains('\\') {
        return None;
    }
    let parts: Option<Vec<&str>> = Path::new(path)
        .components()
        .filter(|c| *c != Component::CurDir)
        .map(|c| match c {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    parts.filter(|p| !p.is_empty()).map(|p| p.join("/"))
}

/// The file name of `path` without its extension.
fn stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map_or_else(|| path.to_owned(), |s| s.to_string_lossy().into_owned())
}

/// Parses the text of `<dir>/project.md` as project `id`. `dir` is the
/// project directory relative to the data root.
///
/// The quote or a document whose path leaves the project directory is dropped
/// with a diagnostic on the project, and so is an invoice that does not say
/// what it bills. Whether the files exist is not checked.
pub fn parse_project(dir: &Path, id: &str, text: &str) -> Result<Project, Diagnostic> {
    let fail = |message: String| Diagnostic {
        file: dir.join("project.md"),
        line: None,
        message,
    };

    let (yaml, body) = split_front_matter(text);
    let yaml = yaml.ok_or_else(|| fail("project.md has no front matter".into()))?;
    let front: FrontMatter = serde_saphyr::from_str(yaml).map_err(|e| yaml_diagnostic(dir, &e))?;

    if front.people.is_empty() {
        return Err(fail("people must declare at least one person".into()));
    }
    if front.budget < 0.0 {
        return Err(fail("budget must not be negative".into()));
    }
    if let (Some(start), Some(end)) = (front.start, front.end)
        && end < start
    {
        return Err(fail(format!("end {end} is before start {start}")));
    }

    let id = id.to_owned();
    let people = front
        .people
        .into_iter()
        .map(|(id, def)| Person {
            name: def.name.unwrap_or_else(|| id.clone()),
            id,
            rate: def.rate,
        })
        .collect();

    let mut diagnostics = Vec::new();
    let mut attach = |label: Option<String>, path: String| match inside(&path) {
        Some(path) => Some(Document {
            label: label.unwrap_or_else(|| stem(&path)),
            path,
        }),
        None => {
            diagnostics.push(fail(format!(
                "{path}: not a relative path inside the project directory"
            )));
            None
        }
    };
    let quote = front.quote.and_then(|path| attach(None, path));
    let documents = front
        .documents
        .into_iter()
        .filter_map(|(label, path)| attach(Some(label), path))
        .collect();

    let mut invoices = Vec::new();
    for def in front.invoices {
        match def.billed(front.billing) {
            Ok(billed) => invoices.push(Invoice {
                number: def.number,
                date: def.date,
                billed,
            }),
            Err(why) => diagnostics.push(fail(format!("invoice {}: {why}", def.number))),
        }
    }

    Ok(Project {
        name: front.name.unwrap_or_else(|| id.clone()),
        id,
        dir: dir.to_path_buf(),
        budget: front.budget,
        billing: front.billing,
        start: front.start,
        end: front.end,
        people,
        customer: front.customer.resolve(front.billing),
        scope_html: render_html(body),
        quote,
        documents,
        invoices,
        features: vec![],
        diagnostics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invoices() {
        let text = |billing: &str| {
            format!(
                "---\nbudget: 1\nbilling: {billing}\npeople:\n  al:\n    rate: 1\ninvoices:\n\
                 \x20 - number: A1\n    date: 2026-10-02\n    through: 2026-09-30\n\
                 \x20 - number: A2\n    date: 2026-11-02\n    amount: 250.5\n\
                 \x20 - number: A3\n    date: 2026-11-03\n\
                 \x20 - number: A4\n    date: 2026-11-04\n    amount: 1\n    through: 2026-10-31\n---\n"
            )
        };
        let day = |m, d| NaiveDate::from_ymd_opt(2026, m, d).unwrap();
        let p = parse_project(Path::new("p"), "p", &text("hourly")).unwrap();
        let billed: Vec<_> = p.invoices.iter().map(|i| (i.number.as_str(), i.billed)).collect();
        assert_eq!(
            billed,
            [
                ("A1", Billed::Through(day(9, 30))),
                ("A2", Billed::Amount(250.5))
            ]
        );
        assert_eq!(p.invoices[0].date, day(10, 2));
        let messages: Vec<_> = p.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "invoice A3: give either amount or through",
                "invoice A4: give either amount or through"
            ]
        );

        let p = parse_project(Path::new("p"), "p", &text("fixed")).unwrap();
        assert_eq!(p.invoices.len(), 1);
        assert_eq!(
            p.diagnostics[0].message,
            "invoice A1: through needs hourly billing; give an amount"
        );
    }

    const EXAMPLE: &str = "---
name: Acme import module
budget: 12000
start: 2026-09-01
end: 2026-12-31
people:
  bart:
    name: Bart Verhagen
    rate: 95
customer:
  hide_rates: true
  hide_amounts: false
  hide_non_billable: false
---

The customer buys an import module.
";

    fn parse(text: &str) -> Result<Project, Diagnostic> {
        parse_project(Path::new("acme"), "acme", text)
    }

    fn err(text: &str) -> String {
        parse(text).unwrap_err().message
    }

    #[test]
    fn example() {
        let p = parse(EXAMPLE).unwrap();
        assert_eq!(p.id, "acme");
        assert_eq!(p.name, "Acme import module");
        assert_eq!(p.budget, 12000.0);
        assert_eq!(p.start, NaiveDate::from_ymd_opt(2026, 9, 1));
        assert_eq!(p.end, NaiveDate::from_ymd_opt(2026, 12, 31));
        assert_eq!(
            p.people,
            [Person {
                id: "bart".into(),
                name: "Bart Verhagen".into(),
                rate: 95.0
            }]
        );
        let c = p.customer;
        assert_eq!(
            (c.hide_rates, c.hide_amounts, c.hide_non_billable),
            (true, false, false)
        );
        assert!(c.hide_documents);
        assert_eq!(p.billing, Billing::Hourly);
        assert!(p.quote.is_none() && p.documents.is_empty());
        assert!(p.scope_html.starts_with("<p>The customer buys"));
        assert!(p.features.is_empty() && p.diagnostics.is_empty());
    }

    #[test]
    fn defaults() {
        let p = parse("---\nbudget: 10\npeople:\n  al:\n    rate: 50\n---\n").unwrap();
        assert_eq!(p.name, "acme");
        assert_eq!(p.people[0].name, "al");
        assert_eq!(p.customer, CustomerFlags::default());
    }

    const MINIMAL: &str = "---\nbudget: 1\npeople:\n  a:\n    rate: 1\n";

    #[test]
    fn quote_and_documents() {
        let p = parse(&format!(
            "{MINIMAL}quote: ./sent/Offer v2.pdf\n\
             documents:\n  Planning: docs/plan.pdf\n  Contract: contract.pdf\n---\n"
        ))
        .unwrap();
        let pair = |d: &Document| (d.label.clone(), d.path.clone());
        assert_eq!(
            p.quote.as_ref().map(pair),
            Some(("Offer v2".into(), "sent/Offer v2.pdf".into()))
        );
        assert_eq!(
            p.documents.iter().map(pair).collect::<Vec<_>>(),
            [
                ("Contract".into(), "contract.pdf".into()),
                ("Planning".into(), "docs/plan.pdf".into())
            ]
        );
        assert!(p.diagnostics.is_empty());
    }

    #[test]
    fn one_quote_only() {
        let m = err(&format!("{MINIMAL}quote: [a.pdf, b.pdf]\n---\n"));
        assert!(!m.is_empty());
    }

    #[test]
    fn paths_leaving_the_project_are_dropped() {
        for path in ["../other/quote.pdf", "/etc/passwd", "'a\\b.pdf'"] {
            let p = parse(&format!("{MINIMAL}quote: {path}\n---\n")).unwrap();
            assert!(p.quote.is_none(), "{path}");
            assert_eq!(p.diagnostics.len(), 1, "{path}: {:?}", p.diagnostics);
            assert_eq!(p.diagnostics[0].file, Path::new("acme/project.md"));
        }
        let p = parse(&format!(
            "{MINIMAL}quote: ok.pdf\ndocuments:\n  Up: docs/../../x.pdf\n---\n"
        ))
        .unwrap();
        assert_eq!(p.quote.unwrap().path, "ok.pdf");
        assert!(p.documents.is_empty());
        let d = &p.diagnostics[0];
        assert!(d.message.starts_with("docs/../../x.pdf: "), "{d}");
    }

    #[test]
    fn billing() {
        let fixed = parse(&format!("{MINIMAL}billing: fixed\n---\n")).unwrap();
        assert_eq!(fixed.billing, Billing::Fixed);
        assert!(fixed.customer.hide_amounts && fixed.customer.hide_rates);

        let shown = parse(&format!(
            "{MINIMAL}billing: fixed\ncustomer:\n  hide_amounts: false\n---\n"
        ))
        .unwrap();
        assert!(!shown.customer.hide_amounts);

        let hourly = parse(&format!("{MINIMAL}billing: hourly\n---\n")).unwrap();
        assert_eq!(hourly.billing, Billing::Hourly);
        assert!(!hourly.customer.hide_amounts);

        let d = parse(&format!("{MINIMAL}billing: fixed-price\n---\n")).unwrap_err();
        assert!(d.message.contains("fixed-price"), "{}", d.message);
        assert_eq!(d.line, Some(6));
    }

    #[test]
    fn nested_dir_uses_last_component() {
        let p = parse_project(Path::new("a/b/acme"), "acme", EXAMPLE).unwrap();
        assert_eq!(p.id, "acme");
        assert_eq!(p.dir, Path::new("a/b/acme"));
    }

    #[test]
    fn diagnostic_location() {
        let d = parse("nothing").unwrap_err();
        assert_eq!(d.file, Path::new("acme/project.md"));
        assert_eq!(d.line, None);
    }

    #[test]
    fn typo_in_customer() {
        let d = parse(
            "---\nbudget: 1\npeople:\n  a:\n    rate: 1\ncustomer: { hide_rate: true }\n---\n",
        )
        .unwrap_err();
        assert!(d.message.contains("hide_rate"), "{}", d.message);
        assert!(!d.message.contains('\n'), "{}", d.message);
        assert!(!d.message.contains("line"), "{}", d.message);
        assert_eq!(d.line, Some(6));
    }

    #[test]
    fn yaml_error_is_one_line_at_its_file_line() {
        let d = parse("---\nbudget: lots\npeople:\n  a:\n    rate: 1\n---\n").unwrap_err();
        assert_eq!(d.message, "invalid floating point");
        assert_eq!(d.line, Some(2));
        assert_eq!(d.to_string(), "acme/project.md:2: invalid floating point");
    }

    #[test]
    fn missing_people() {
        err("---\nbudget: 1\n---\n");
    }

    #[test]
    fn empty_people() {
        assert!(err("---\nbudget: 1\npeople: {}\n---\n").contains("at least one"));
    }

    #[test]
    fn negative_budget() {
        assert!(err("---\nbudget: -1\npeople:\n  a:\n    rate: 1\n---\n").contains("negative"));
    }

    #[test]
    fn end_before_start() {
        let m = err(
            "---\nbudget: 1\nstart: 2026-02-01\nend: 2026-01-01\npeople:\n  a:\n    rate: 1\n---\n",
        );
        assert!(m.contains("before"), "{m}");
    }

    #[test]
    fn no_front_matter() {
        assert!(err("just text").contains("no front matter"));
    }
}
