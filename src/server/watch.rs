//! Watches the tracked tree and swaps in a freshly parsed model whenever a
//! `.md` file changes or a file or directory appears or disappears.

use super::AppState;
use crate::{cli, input};
use notify::event::ModifyKind;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// Watches `root` recursively. Each batch of changes, coalesced over 200 ms,
/// re-parses the whole tree on the watcher's thread, prints its diagnostics
/// to stderr and replaces the model in `state` through `handle`, which
/// notifies open pages. Batches are handled one at a time, in order. Batches
/// that neither change a `.md` file nor create, remove or rename anything
/// outside hidden directories are ignored.
///
/// Watching stops when the returned debouncer is dropped.
pub fn watch(
    root: PathBuf,
    state: AppState,
    handle: tokio::runtime::Handle,
) -> anyhow::Result<Debouncer<RecommendedWatcher, RecommendedCache>> {
    let tree = root.clone();
    let mut debouncer = new_debouncer(
        Duration::from_millis(200),
        None,
        move |result: DebounceEventResult| match result {
            Ok(events) if events.iter().any(|e| relevant(&tree, e)) => {
                let model = input::load(&tree, cli::today());
                cli::print_diagnostics(&model);
                handle.block_on(state.replace(model));
            }
            Ok(_) => {}
            Err(errors) => errors
                .iter()
                .for_each(|e| eprintln!("watching {}: {e}", tree.display())),
        },
    )?;
    debouncer.watch(&root, RecursiveMode::Recursive)?;
    Ok(debouncer)
}

/// Whether `event` changes a `.md` file or creates, removes or renames
/// anything below `root`, ignoring paths inside hidden files or directories.
/// Opening, reading and closing a file is not a change: re-parsing the tree
/// reads every file in it.
fn relevant(root: &Path, event: &Event) -> bool {
    let appears_or_vanishes = matches!(
        event.kind,
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
    );
    !event.kind.is_access()
        && event
            .paths
            .iter()
            .filter(|p| !is_hidden(root, p))
            .any(|p| appears_or_vanishes || p.extension().is_some_and(|e| e == "md"))
}

/// Whether any component of `path` below `root` starts with `.`.
fn is_hidden(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .any(|c| matches!(c, Component::Normal(n) if n.to_string_lossy().starts_with('.')))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input;
    use crate::server::SiteConfig;
    use crate::web::SiteMode;
    use chrono::NaiveDate;
    use std::io::Write;
    use std::path::Path;
    use std::time::Duration;

    fn copy_dir(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_dir(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    /// A copy of `examples/` with its state, watched.
    fn watched() -> (
        tempfile::TempDir,
        AppState,
        Debouncer<RecommendedWatcher, RecommendedCache>,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().canonicalize().unwrap();
        copy_dir(Path::new("examples"), &dir);
        let today = NaiveDate::from_ymd_opt(2026, 10, 9).unwrap();
        let state = AppState::new(
            input::load(&dir, today),
            SiteConfig {
                base: "".into(),
                mode: SiteMode::Full,
                reload: true,
            },
        );
        let watcher = watch(dir, state.clone(), tokio::runtime::Handle::current()).unwrap();
        (tmp, state, watcher)
    }

    fn append_log(root: &Path) {
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(root.join("beta-shop/features/checkout.md"))
            .unwrap();
        f.write_all(b"- 2026-10-05 1h @bart Added by test\n")
            .unwrap();
    }

    async fn beta_minutes(state: &AppState) -> u32 {
        state
            .site()
            .await
            .model
            .project("beta-shop")
            .unwrap()
            .totals()
            .minutes
    }

    fn event(kind: EventKind, path: &str) -> Event {
        Event::new(kind).add_path(PathBuf::from("/data/.root").join(path))
    }

    #[test]
    fn relevance_filter() {
        use notify::event::{AccessKind, AccessMode, CreateKind, DataChange, RenameMode};
        let root = Path::new("/data/.root");
        let write = EventKind::Modify(ModifyKind::Data(DataChange::Content));
        let rename = EventKind::Modify(ModifyKind::Name(RenameMode::Both));
        assert!(relevant(root, &event(write, "acme/features/a.md")));
        for access in [
            AccessKind::Open(AccessMode::Any),
            AccessKind::Read,
            AccessKind::Close(AccessMode::Read),
            AccessKind::Close(AccessMode::Write),
        ] {
            assert!(!relevant(
                root,
                &event(EventKind::Access(access), "acme/features/a.md")
            ));
        }
        assert!(!relevant(root, &event(write, "acme/notes.txt")));
        assert!(!relevant(root, &event(write, ".git/objects/ab")));
        assert!(!relevant(root, &event(write, "acme/.drafts/a.md")));
        assert!(!relevant(root, &event(write, ".hidden.md")));
        assert!(relevant(root, &event(rename, "acme-renamed")));
        assert!(relevant(root, &event(rename, "acme/quote.pdf")));
        assert!(!relevant(root, &event(rename, ".git/refs")));
        assert!(relevant(
            root,
            &event(EventKind::Remove(notify::event::RemoveKind::Folder), "old")
        ));
        assert!(relevant(
            root,
            &event(EventKind::Create(CreateKind::File), "acme/quote.pdf")
        ));
        assert!(!relevant(
            root,
            &event(EventKind::Create(CreateKind::File), "acme/.quote.pdf.part")
        ));
        let swap = Event::new(rename)
            .add_path(root.join("acme/.a.md.swp"))
            .add_path(root.join("acme/a.md"));
        assert!(relevant(root, &swap));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn edit_replaces_model() {
        let (tmp, state, _watcher) = watched();
        assert_eq!(beta_minutes(&state).await, 420);
        append_log(tmp.path());
        let mut minutes = 0;
        for _ in 0..50 {
            minutes = beta_minutes(&state).await;
            if minutes == 480 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(minutes, 480);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn edit_notifies_pages() {
        let (tmp, state, _watcher) = watched();
        let mut rx = state.reload_tx.subscribe();
        append_log(tmp.path());
        let got = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await;
        assert!(matches!(got, Ok(Ok(()))), "{got:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn one_edit_notifies_once() {
        let (tmp, state, _watcher) = watched();
        let mut rx = state.reload_tx.subscribe();
        append_log(tmp.path());
        let first = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await;
        assert!(matches!(first, Ok(Ok(()))), "{first:?}");
        let second = tokio::time::timeout(Duration::from_secs(1), rx.recv()).await;
        assert!(second.is_err(), "{second:?}");
    }
}
