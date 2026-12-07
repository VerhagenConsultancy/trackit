//! The client bundle and stylesheet, embedded into the binary at compile time.

use axum::extract::Path;
use axum::extract::rejection::PathRejection;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

/// The contents of `site/pkg/` as built by `cargo leptos build`.
#[derive(rust_embed::Embed)]
#[folder = "site/pkg/"]
pub struct Pkg;

/// Serves the embedded file `path` with a content type by extension and
/// `Cache-Control: no-cache`. Missing files, names starting with `.` and paths
/// that are not UTF-8 are 404.
pub async fn asset(path: Result<Path<String>, PathRejection>) -> Response {
    let Ok(Path(path)) = path else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let file = (!path.starts_with('.')).then(|| Pkg::get(&path)).flatten();
    let Some(file) = file else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let headers = [
        (header::CONTENT_TYPE, content_type(&path)),
        (header::CACHE_CONTROL, "no-cache"),
    ];
    (headers, file.data).into_response()
}

/// `/pkg/<file>` for every embedded file whose name does not start with `.`.
pub fn asset_paths() -> Vec<String> {
    Pkg::iter()
        .filter(|p| !p.starts_with('.'))
        .map(|p| format!("/pkg/{p}"))
        .collect()
}

/// The content type for the extension of `path`, whatever its case.
pub(super) fn content_type(path: &str) -> &'static str {
    let extension = path.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase());
    match extension.as_deref() {
        Some("js") => "text/javascript",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css",
        Some("pdf") => "application/pdf",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_types() {
        assert_eq!(content_type("app.js"), "text/javascript");
        assert_eq!(content_type("app.wasm"), "application/wasm");
        assert_eq!(content_type("app.css"), "text/css");
        assert_eq!(content_type("Offer v1.PDF"), "application/pdf");
        assert_eq!(content_type("trackit.d.ts"), "application/octet-stream");
        assert_eq!(content_type("README"), "application/octet-stream");
    }

    #[test]
    fn paths_skip_hidden_files() {
        assert!(
            asset_paths()
                .iter()
                .all(|p| p.starts_with("/pkg/") && !p.starts_with("/pkg/."))
        );
    }
}
