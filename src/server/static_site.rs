//! The static build: every route of the site rendered to files.

use super::assets::asset_paths;
use super::{AppState, SiteConfig, router};
use crate::model::Model;
use anyhow::{Context, bail};
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use percent_encoding::percent_decode_str;
use std::fs;
use std::path::{Path, PathBuf};
use tower::ServiceExt;

/// What a requested path is written as: a page into `<path>/index.html`, an
/// asset or attached file into `<path>` itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Page,
    Asset,
}

/// Writes every page of the site, every quote and document of its projects
/// and every embedded asset into `out` and returns the number of files written. Each request goes through the same
/// router `serve` uses, at `<base><path>`. Every route of the site lands in
/// `out/<route>/index.html` (`/` in `out/index.html`), every attached file
/// and asset at its own path. Files already in `out` that the site does not contain
/// are left alone.
///
/// The pages never carry the live-reload client, whatever `config.reload` says.
/// Fails on the first path that does not answer 200, that would leave `out`,
/// or that cannot be written.
pub async fn build(model: Model, config: SiteConfig, out: &Path) -> anyhow::Result<usize> {
    let base = config.base.clone();
    let state = AppState::new(
        model,
        SiteConfig {
            reload: false,
            ..config
        },
    );
    let site = state.site().await;
    let pages = site.routes().into_iter().map(|p| (p, Kind::Page));
    let files = site.files().into_iter().chain(asset_paths());
    let paths: Vec<_> = pages.chain(files.map(|p| (p, Kind::Asset))).collect();
    let router = router(state);
    let mut written = 0;
    for (path, kind) in paths {
        let request = Request::builder()
            .uri(format!("{base}{path}"))
            .body(Body::empty())?;
        let response = router.clone().oneshot(request).await?;
        let status = response.status();
        if status != StatusCode::OK {
            bail!("{path}: status {status}");
        }
        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .with_context(|| format!("{path}: cannot read body"))?;
        let file = destination(out, &path, kind)?;
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        fs::write(&file, &body).with_context(|| format!("cannot write {}", file.display()))?;
        written += 1;
    }
    Ok(written)
}

/// The file under `out` that the percent-encoded `path` is written to. Each
/// segment is decoded; one that is not UTF-8, is `.` or `..`, or contains a
/// path separator is an error.
fn destination(out: &Path, path: &str, kind: Kind) -> anyhow::Result<PathBuf> {
    let mut file = out.to_path_buf();
    for segment in path.split('/').filter(|s| !s.is_empty()) {
        let decoded = percent_decode_str(segment)
            .decode_utf8()
            .with_context(|| format!("{path}: not UTF-8"))?;
        if decoded == "." || decoded == ".." || decoded.contains(['/', '\\']) {
            bail!("{path}: segment {decoded:?} leaves the output directory");
        }
        file.push(decoded.as_ref());
    }
    if kind == Kind::Page {
        file.push("index.html");
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destinations() {
        let out = Path::new("out");
        let page = |p| destination(out, p, Kind::Page);
        assert_eq!(page("/").unwrap(), out.join("index.html"));
        assert_eq!(
            page("/projects/a").unwrap(),
            out.join("projects/a/index.html")
        );
        assert_eq!(
            page("/projects/my%20client").unwrap(),
            out.join("projects/my client/index.html")
        );
        assert_eq!(
            page("/projects/acme.com").unwrap(),
            out.join("projects/acme.com/index.html")
        );
        assert_eq!(
            destination(out, "/pkg/app.wasm", Kind::Asset).unwrap(),
            out.join("pkg/app.wasm")
        );
        assert!(page("/projects/%FF").is_err());
    }

    #[test]
    fn destinations_stay_inside_out() {
        let out = Path::new("out");
        for path in [
            "/projects/..",
            "/projects/%2E%2E",
            "/projects/.",
            "/projects/a%2Fb",
            "/projects/a%5Cb",
        ] {
            assert!(destination(out, path, Kind::Page).is_err(), "{path}");
        }
    }
}
