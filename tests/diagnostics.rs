#![cfg(feature = "ssr")]

use chrono::NaiveDate;
use std::path::Path;
use trackit::model::Model;

fn fixture() -> Model {
    trackit::input::load(
        Path::new("tests/fixtures/diagnostics"),
        NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
    )
}

#[test]
fn projects_loaded_despite_errors() {
    let m = fixture();
    assert_eq!(
        m.projects.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["broken", "multi", "same"]
    );
    assert_eq!(m.project("same").unwrap().dir, Path::new("one/same"));
}

#[test]
fn root_diagnostics() {
    let m = fixture();
    assert_eq!(m.diagnostics.len(), 2);
    assert!(
        m.diagnostics
            .iter()
            .any(|d| d.file == Path::new("badyaml/project.md"))
    );
    assert!(m.diagnostics.iter().any(|d| d.message.contains("two/same")));
}

#[test]
fn broken_feature_diagnostics_and_counts() {
    let m = fixture();
    let p = m.project("broken").unwrap();
    assert_eq!(
        p.diagnostics.iter().map(|d| d.line).collect::<Vec<_>>(),
        [
            Some(3),
            Some(6),
            Some(8),
            Some(9),
            Some(10),
            Some(11),
            Some(13),
            Some(15)
        ]
    );
    assert_eq!(p.totals().minutes, 120);
    let f = &p.features[0];
    assert_eq!((f.estimate, f.done), (Some(60), None));
    assert_eq!(
        f.children
            .iter()
            .map(|c| c.title.as_str())
            .collect::<Vec<_>>(),
        ["T", "Second title"]
    );
    assert_eq!(f.children[0].children[0].title, "Too deep");
}

#[test]
fn several_people_need_explicit_person() {
    let m = fixture();
    let p = m.project("multi").unwrap();
    assert_eq!(p.diagnostics.len(), 1);
    assert!(p.logs().is_empty());
}
