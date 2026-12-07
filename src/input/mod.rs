pub mod duration;
pub mod feature;
pub mod fields;
pub mod markdown;
pub mod project;
pub mod timelog;

pub use crate::model::Minutes;
pub use duration::{parse_duration, parse_range};
pub use feature::parse_feature;
pub use project::parse_project;
pub use timelog::{TimeLogLine, TimeLogParse, parse_timelog};

use crate::model::{Diagnostic, Document, Model, Project};
use chrono::NaiveDate;
use std::fs;
use std::path::{Path, PathBuf};

/// Reads every project below `root` into a [`Model`].
///
/// A directory holding `project.md` is a project; its `features/*.md` files
/// are parsed in file-name order and everything else in it is ignored.
/// `root` itself may be a project, whose id is the root directory's name.
/// Directories starting with `.` are skipped. Problems never abort loading:
/// they become diagnostics on the model (root-level) or on the project.
/// All paths in the model are relative to `root`.
pub fn load(root: &Path, today: NaiveDate) -> Model {
    let mut model = Model {
        root: root.to_path_buf(),
        projects: Vec::new(),
        diagnostics: Vec::new(),
        today,
    };
    if !root.is_dir() {
        model.diagnostics.push(Diagnostic {
            file: root.to_path_buf(),
            line: None,
            message: "not a directory".into(),
        });
        return model;
    }
    walk(root, Path::new(""), &mut model);
    model
}

/// Entries of `root/rel` sorted by file name. A missing directory yields
/// none; any other read error yields none and a root diagnostic.
fn sorted_entries(root: &Path, rel: &Path, model: &mut Model) -> Vec<fs::DirEntry> {
    let mut entries: Vec<_> = match fs::read_dir(root.join(rel)) {
        Ok(rd) => rd.flatten().collect(),
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                let file = if rel.as_os_str().is_empty() {
                    root
                } else {
                    rel
                };
                model.diagnostics.push(Diagnostic {
                    file: file.to_path_buf(),
                    line: None,
                    message: e.to_string(),
                });
            }
            Vec::new()
        }
    };
    entries.sort_by_key(|e| e.file_name());
    entries
}

fn walk(root: &Path, rel: &Path, model: &mut Model) {
    let abs = root.join(rel);
    if abs.join("project.md").is_file() {
        load_project(root, rel, model);
        return;
    }
    for entry in sorted_entries(root, rel, model) {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') || !entry.path().is_dir() {
            continue;
        }
        walk(root, &rel.join(name), model);
    }
}

fn load_project(root: &Path, rel: &Path, model: &mut Model) {
    let project_file = rel.join("project.md");
    let text = match fs::read_to_string(root.join(&project_file)) {
        Ok(text) => text,
        Err(e) => {
            model.diagnostics.push(Diagnostic {
                file: project_file,
                line: None,
                message: e.to_string(),
            });
            return;
        }
    };
    let id = match rel.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => root_id(root),
    };
    let mut project = match parse_project(rel, &id, &text) {
        Ok(project) => project,
        Err(d) => {
            model.diagnostics.push(d);
            return;
        }
    };
    if let Some(first) = model.projects.iter().find(|p| p.id == project.id) {
        model.diagnostics.push(Diagnostic {
            file: project_file,
            line: None,
            message: format!(
                "duplicate project id \"{}\" in {}; keeping {}",
                project.id,
                rel.display(),
                first.dir.display()
            ),
        });
        return;
    }
    drop_missing_documents(root, rel, &mut project);
    load_features(root, rel, &mut project, model);
    model.projects.push(project);
}

/// Removes the quote and the documents that name no file, with a diagnostic each.
fn drop_missing_documents(root: &Path, rel: &Path, project: &mut Project) {
    let dir = root.join(rel);
    let diagnostics = &mut project.diagnostics;
    let mut exists = |d: &Document| {
        let found = dir.join(&d.path).is_file();
        if !found {
            diagnostics.push(Diagnostic {
                file: rel.join("project.md"),
                line: None,
                message: format!("{}: no such file", d.path),
            });
        }
        found
    };
    project.quote = project.quote.take().filter(&mut exists);
    project.documents.retain(&mut exists);
}

/// The id of a project at the root itself: the root directory's name.
fn root_id(root: &Path) -> String {
    root.canonicalize()
        .ok()
        .and_then(|abs| abs.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "project".to_owned())
}

fn load_features(root: &Path, rel: &Path, project: &mut Project, model: &mut Model) {
    let features_rel = rel.join("features");
    let files: Vec<PathBuf> = sorted_entries(root, &features_rel, model)
        .into_iter()
        .filter(|e| e.path().is_file() && e.path().extension().is_some_and(|x| x == "md"))
        .map(|e| features_rel.join(e.file_name()))
        .collect();
    for file in files {
        match fs::read_to_string(root.join(&file)) {
            Ok(text) => {
                let mut diags = std::mem::take(&mut project.diagnostics);
                let node = parse_feature(project, &file, &text, &mut diags);
                project.diagnostics = diags;
                project.features.push(node);
            }
            Err(e) => {
                project.diagnostics.push(Diagnostic {
                    file,
                    line: None,
                    message: e.to_string(),
                });
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 10, 9).unwrap()
    }

    pub(crate) fn copy_dir(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_dir(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_directory_is_a_root_diagnostic() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let locked = tmp.path().join("locked");
        copy_dir(Path::new("examples/beta-shop"), &locked);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let readable = fs::read_dir(&locked).is_ok();
        let model = (!readable).then(|| load(tmp.path(), today()));
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        let Some(model) = model else {
            eprintln!("skipped: permissions are not enforced for this user");
            return;
        };
        assert!(model.projects.is_empty(), "{:?}", model.projects);
        assert_eq!(model.diagnostics.len(), 1, "{:?}", model.diagnostics);
        assert_eq!(model.diagnostics[0].file, Path::new("locked"));
        assert_eq!(model.diagnostics[0].line, None);
    }

    #[test]
    fn missing_documents_are_dropped_with_a_diagnostic() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("project.md"),
            "---\nbudget: 1\npeople:\n  al:\n    rate: 1\nquote: quote.pdf\n\
             documents:\n  Plan: docs/plan.pdf\n  Lost: lost.pdf\n---\n",
        )
        .unwrap();
        fs::write(tmp.path().join("quote.pdf"), "%PDF").unwrap();
        fs::create_dir(tmp.path().join("docs")).unwrap();
        fs::write(tmp.path().join("docs/plan.pdf"), "%PDF").unwrap();
        let model = load(tmp.path(), today());
        assert_eq!(model.root, tmp.path());
        let p = &model.projects[0];
        let paths: Vec<_> = p.attachments().map(|d| d.path.as_str()).collect();
        assert_eq!(paths, ["quote.pdf", "docs/plan.pdf"]);
        let messages: Vec<_> = p.diagnostics.iter().map(ToString::to_string).collect();
        assert_eq!(
            messages,
            ["project.md: lost.pdf: no such file"]
        );
        fs::remove_file(tmp.path().join("quote.pdf")).unwrap();
        let model = load(tmp.path(), today());
        assert!(model.projects[0].quote.is_none());
        assert_eq!(model.projects[0].diagnostics.len(), 2);
    }

    #[test]
    fn missing_features_directory_is_silent() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("project.md"),
            "---\nbudget: 1\npeople:\n  al:\n    rate: 1\n---\n",
        )
        .unwrap();
        assert!(load(tmp.path(), today()).all_diagnostics().is_empty());
    }

    #[test]
    fn root_may_be_a_project() {
        let tmp = tempfile::tempdir().unwrap();
        copy_dir(Path::new("examples/acme-import"), tmp.path());
        fs::create_dir_all(tmp.path().join("nested")).unwrap();
        copy_dir(
            Path::new("examples/beta-shop"),
            &tmp.path().join("nested/beta"),
        );
        let model = load(tmp.path(), today());
        assert!(
            model.all_diagnostics().is_empty(),
            "{:?}",
            model.all_diagnostics()
        );
        let name = tmp.path().canonicalize().unwrap();
        let name = name.file_name().unwrap().to_string_lossy();
        let ids: Vec<_> = model.projects.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, [name.as_ref()]);
        assert_eq!(model.projects[0].dir, Path::new(""));
        assert_eq!(model.projects[0].name, "Acme import module");
        assert_eq!(model.projects[0].totals().minutes, 1245);
    }
}
