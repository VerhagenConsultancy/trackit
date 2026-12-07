#![cfg(feature = "ssr")]

use chrono::NaiveDate;
use std::fs;
use std::path::Path;
use trackit::model::Model;
use trackit::server::SiteConfig;
use trackit::server::static_site::build;
use trackit::web::SiteMode;

fn load(dir: &Path) -> Model {
    trackit::input::load(dir, NaiveDate::from_ymd_opt(2026, 10, 9).unwrap())
}

fn examples() -> Model {
    load(Path::new("examples"))
}

fn config(base: &str, mode: SiteMode) -> SiteConfig {
    // `reload: true` checks that a static build never carries the reload client.
    SiteConfig {
        base: base.into(),
        mode,
        reload: true,
    }
}

/// Every file under `dir`, as paths relative to it with `/` separators.
fn files(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap();
                out.push(
                    rel.components()
                        .map(|c| c.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn read(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn pages(dir: &Path) -> Vec<String> {
    files(dir)
        .into_iter()
        .filter(|f| !f.starts_with("pkg/"))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn full_build() {
    let out = tempfile::tempdir().unwrap();
    let n = build(examples(), config("", SiteMode::Full), out.path())
        .await
        .unwrap();
    let all = files(out.path());
    assert_eq!(n, all.len(), "{all:?}");
    for f in [
        "index.html",
        "projects/acme-import/index.html",
        "projects/acme-import/files/quote.pdf",
        "projects/acme-import/timesheet/2026-09/index.html",
        "projects/beta-shop/index.html",
        "timesheet/2026-W36/index.html",
    ] {
        assert!(all.iter().any(|a| a == f), "{f} missing in {all:?}");
    }
    let index = read(out.path(), "index.html");
    assert!(index.contains("€ 1.807,50"), "{index}");
    assert!(index.contains(r#"href="/projects/acme-import""#), "{index}");
    let acme = read(out.path(), "projects/acme-import/index.html");
    assert!(acme.contains("20h45"), "{acme}");
    assert!(acme.contains("Built 2026-10-09"), "{acme}");
    assert_eq!(
        fs::read(out.path().join("projects/acme-import/files/quote.pdf")).unwrap(),
        fs::read("examples/acme-import/quote.pdf").unwrap()
    );
    for f in &all {
        let bytes = fs::read(out.path().join(f)).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("__reload"), "{f}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn base_path() {
    let out = tempfile::tempdir().unwrap();
    let n = build(examples(), config("/trackit", SiteMode::Full), out.path())
        .await
        .unwrap();
    assert_eq!(n, files(out.path()).len());
    let index = read(out.path(), "index.html");
    assert!(
        index.contains(r#"href="/trackit/projects/acme-import""#),
        "{index}"
    );
    assert!(index.contains("/trackit/pkg/app.css"), "{index}");
}

#[tokio::test(flavor = "multi_thread")]
async fn customer_build() {
    let out = tempfile::tempdir().unwrap();
    let model = examples().customer_view("beta-shop").unwrap();
    let n = build(model, config("", SiteMode::Customer), out.path())
        .await
        .unwrap();
    assert_eq!(n, files(out.path()).len());
    assert_eq!(
        pages(out.path()),
        ["index.html", "timesheet/2026-10/index.html"]
    );
    let index = read(out.path(), "index.html");
    assert!(index.contains("6h30"), "{index}");
    for absent in ["€", "Review", "Diagnostics", "acme"] {
        assert!(!index.contains(absent), "{absent}: {index}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn customer_build_without_billable_logs() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("internal");
    fs::create_dir_all(project.join("features")).unwrap();
    fs::write(
        project.join("project.md"),
        "---\nbudget: 1000\npeople:\n  al:\n    rate: 80\ncustomer:\n  hide_non_billable: true\n---\n",
    )
    .unwrap();
    fs::write(
        project.join("features/work.md"),
        "# Work\n\n- 2026-10-01 2h @al billable=false Setup\n",
    )
    .unwrap();
    let model = load(dir.path());
    assert!(
        model.all_diagnostics().is_empty(),
        "{:?}",
        model.all_diagnostics()
    );
    let out = tempfile::tempdir().unwrap();
    let n = build(
        model.customer_view("internal").unwrap(),
        config("", SiteMode::Customer),
        out.path(),
    )
    .await
    .unwrap();
    assert_eq!(n, files(out.path()).len());
    assert!(read(out.path(), "index.html").contains("0h"));
    assert!(!out.path().join("timesheet").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn project_id_with_space() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("my client");
    fs::create_dir(&project).unwrap();
    fs::write(
        project.join("project.md"),
        "---\nbudget: 1\npeople:\n  al:\n    rate: 1\n---\n",
    )
    .unwrap();
    let out = tempfile::tempdir().unwrap();
    let n = build(load(dir.path()), config("", SiteMode::Full), out.path())
        .await
        .unwrap();
    assert_eq!(n, files(out.path()).len());
    assert!(
        out.path().join("projects/my client/index.html").is_file(),
        "{:?}",
        files(out.path())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn leaves_other_files_alone() {
    let out = tempfile::tempdir().unwrap();
    fs::write(out.path().join("CNAME"), "example.org").unwrap();
    build(examples(), config("", SiteMode::Full), out.path())
        .await
        .unwrap();
    assert_eq!(read(out.path(), "CNAME"), "example.org");
}

#[tokio::test(flavor = "multi_thread")]
async fn project_id_with_dot() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("acme.com");
    fs::create_dir_all(project.join("features")).unwrap();
    fs::write(
        project.join("project.md"),
        "---\nbudget: 1000\npeople:\n  al:\n    rate: 80\n---\n",
    )
    .unwrap();
    fs::write(
        project.join("features/work.md"),
        "# Work\n\n- 2026-09-02 2h @al Setup\n",
    )
    .unwrap();
    let model = load(dir.path());
    assert!(
        model.all_diagnostics().is_empty(),
        "{:?}",
        model.all_diagnostics()
    );
    let out = tempfile::tempdir().unwrap();
    let n = build(model, config("", SiteMode::Full), out.path())
        .await
        .unwrap();
    assert_eq!(n, files(out.path()).len());
    assert!(
        out.path().join("projects/acme.com/index.html").is_file(),
        "{:?}",
        files(out.path())
    );
    assert!(
        out.path()
            .join("projects/acme.com/timesheet/2026-09/index.html")
            .is_file(),
        "{:?}",
        files(out.path())
    );
    let index = read(out.path(), "index.html");
    assert!(index.contains(r#"href="/projects/acme.com""#), "{index}");
}
