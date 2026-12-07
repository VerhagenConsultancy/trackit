//! The HTTP server: one Axum router that serves every page, the embedded
//! client bundle and the live-reload socket, for `serve` and `build` alike.

use crate::model::timesheet::{monthly, weekly};
use crate::model::{Model, Month, Project, Week};
use crate::web::shell::shell;
use crate::web::{Site, SiteMode, not_found, overview, project, timesheet};
use axum::Router;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use leptos::config::{Env, LeptosOptions};
use leptos::prelude::*;
use leptos_axum::ResponseOptions;
use leptos_meta::provide_meta_context;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::{RwLock, broadcast};

pub mod assets;
pub mod reload;
pub mod static_site;
pub mod watch;

/// How the site is served: base path (`""` or `"/prefix"`), full or customer
/// mode, and whether pages carry the live-reload client.
#[derive(Clone)]
pub struct SiteConfig {
    pub base: String,
    pub mode: SiteMode,
    pub reload: bool,
}

/// Shared server state. `model` is swapped as a whole on every re-parse;
/// `reload_tx` notifies open pages of each swap and `shutdown` turns `true`
/// when the server stops.
#[derive(Clone)]
pub struct AppState {
    pub model: Arc<RwLock<Arc<Model>>>,
    pub config: SiteConfig,
    pub reload_tx: broadcast::Sender<()>,
    pub shutdown: tokio::sync::watch::Sender<bool>,
    pub options: LeptosOptions,
}

impl AppState {
    pub fn new(model: Model, config: SiteConfig) -> Self {
        let (reload_tx, _) = broadcast::channel(16);
        Self {
            model: Arc::new(RwLock::new(Arc::new(model))),
            config,
            reload_tx,
            shutdown: tokio::sync::watch::Sender::new(false),
            options: leptos_options(),
        }
    }

    /// The current model with the site configuration, for rendering one page.
    /// Today is the wall-clock date while live reloading, otherwise the date
    /// the model was parsed on.
    pub async fn site(&self) -> Site {
        let model = self.model.read().await.clone();
        let today = if self.config.reload {
            crate::cli::today()
        } else {
            model.today
        };
        Site {
            model,
            base: self.config.base.clone(),
            mode: self.config.mode,
            reload: self.config.reload,
            today,
        }
    }

    /// Replaces the model and tells every open page to reload.
    pub async fn replace(&self, model: Model) {
        *self.model.write().await = Arc::new(model);
        self.reload_tx.send(()).ok();
    }

    /// Ends every live-reload stream. Call it when the server starts shutting
    /// down: a graceful shutdown waits for open responses to finish.
    pub fn shut_down(&self) {
        self.shutdown.send_replace(true);
    }
}

/// The Leptos options every page is rendered with: the bundle is
/// `<base>/pkg/trackit.{js,wasm,css}`.
pub fn leptos_options() -> LeptosOptions {
    LeptosOptions::builder()
        .output_name("app")
        .site_root("site")
        .site_pkg_dir("pkg")
        .env(Env::PROD)
        .build()
}

/// Every route of the site, each prefixed with `state.config.base` the way
/// `Site::href` prefixes links, so the start page is `<base>/`. Anything else,
/// and any route parameter naming no project, month or week with time logs,
/// renders the not-found page with status 404.
///
/// Needs a tokio runtime; installs it as the executor for page rendering.
pub fn router(state: AppState) -> Router {
    // Fails only when an executor is already installed, which is fine.
    let _ = any_spawner::Executor::init_tokio();
    let base = state.config.base.clone();
    let at = |path: &str| format!("{base}{path}");
    let router = match state.config.mode {
        SiteMode::Full => Router::new()
            .route(&at("/"), get(overview_page))
            .route(&at("/projects/{id}"), get(project_page))
            .route(&at("/projects/{id}/timesheet/{month}"), get(monthly_page))
            .route(&at("/projects/{id}/files/{*path}"), get(project_file))
            .route(&at("/timesheet/{week}"), get(weekly_page)),
        SiteMode::Customer => Router::new()
            .route(&at("/"), get(customer_project_page))
            .route(&at("/timesheet/{month}"), get(customer_monthly_page))
            .route(&at("/files/{*path}"), get(customer_file)),
    };
    router
        .route(&at("/pkg/{*path}"), get(assets::asset))
        .route(&at("/__reload"), get(reload::events))
        .fallback(not_found_page)
        .with_state(state)
}

/// Path parameters, or why they could not be extracted (such as percent-encoded
/// bytes that are not UTF-8); handlers answer the latter with the not-found page.
type Param<T> = Result<Path<T>, PathRejection>;

/// Renders `body` for `site` inside the document shell with `status`.
async fn render<F>(
    state: &AppState,
    site: Site,
    req: Request,
    status: StatusCode,
    title: String,
    body: F,
) -> Response
where
    F: FnOnce(&Site) -> AnyView + Send + 'static,
{
    let options = state.options.clone();
    // The renderer wants a reusable closure; the body is built exactly once.
    let body = Arc::new(Mutex::new(Some(body)));
    let handler = leptos_axum::render_app_async_with_context(
        || {},
        move || {
            provide_meta_context();
            expect_context::<ResponseOptions>().set_status(status);
            let build = body.lock().ok().and_then(|mut b| b.take());
            let view = build.map_or_else(|| ().into_any(), |f| f(&site));
            shell(site.clone(), options.clone(), title.clone(), view)
        },
    );
    handler(req).await
}

async fn page<F>(state: &AppState, site: Site, req: Request, title: String, body: F) -> Response
where
    F: FnOnce(&Site) -> AnyView + Send + 'static,
{
    render(state, site, req, StatusCode::OK, title, body).await
}

async fn missing(state: &AppState, site: Site, req: Request) -> Response {
    render(
        state,
        site,
        req,
        StatusCode::NOT_FOUND,
        "Not found".into(),
        not_found::page,
    )
    .await
}

async fn not_found_page(State(state): State<AppState>, req: Request) -> Response {
    let site = state.site().await;
    missing(&state, site, req).await
}

async fn overview_page(State(state): State<AppState>, req: Request) -> Response {
    let site = state.site().await;
    page(&state, site, req, "Overview".into(), overview::page).await
}

async fn project_page(State(state): State<AppState>, id: Param<String>, req: Request) -> Response {
    let site = state.site().await;
    let Some(p) = id
        .ok()
        .and_then(|Path(id)| site.model.project(&id).cloned())
    else {
        return missing(&state, site, req).await;
    };
    page(&state, site, req, p.name.clone(), move |site| {
        project::page(site, &p)
    })
    .await
}

async fn monthly_page(
    State(state): State<AppState>,
    params: Param<(String, String)>,
    req: Request,
) -> Response {
    let site = state.site().await;
    let found = params
        .ok()
        .and_then(|Path((id, month))| Some((site.model.project(&id).cloned()?, month)));
    let Some((p, month)) = found else {
        return missing(&state, site, req).await;
    };
    monthly_sheet(&state, site, p, &month, req).await
}

async fn weekly_page(State(state): State<AppState>, week: Param<String>, req: Request) -> Response {
    let site = state.site().await;
    let Some(week) = week
        .ok()
        .and_then(|Path(w)| w.parse::<Week>().ok())
        .filter(|w| !weekly(&site.model, *w).rows.is_empty())
    else {
        return missing(&state, site, req).await;
    };
    page(&state, site, req, format!("Week {week}"), move |site| {
        timesheet::weekly_page(site, week)
    })
    .await
}

async fn customer_project_page(State(state): State<AppState>, req: Request) -> Response {
    let site = state.site().await;
    let Some(p) = site.model.projects.first().cloned() else {
        return missing(&state, site, req).await;
    };
    page(&state, site, req, p.name.clone(), move |site| {
        project::page(site, &p)
    })
    .await
}

async fn customer_monthly_page(
    State(state): State<AppState>,
    month: Param<String>,
    req: Request,
) -> Response {
    let site = state.site().await;
    let found = month
        .ok()
        .and_then(|Path(m)| Some((site.model.projects.first().cloned()?, m)));
    let Some((p, month)) = found else {
        return missing(&state, site, req).await;
    };
    monthly_sheet(&state, site, p, &month, req).await
}

async fn project_file(
    State(state): State<AppState>,
    params: Param<(String, String)>,
    req: Request,
) -> Response {
    let site = state.site().await;
    let file = params
        .ok()
        .and_then(|Path((id, path))| attachment(&site, site.model.project(&id)?, &path));
    send_file(&state, site, file, req).await
}

async fn customer_file(
    State(state): State<AppState>,
    path: Param<String>,
    req: Request,
) -> Response {
    let site = state.site().await;
    let file = path
        .ok()
        .and_then(|Path(path)| attachment(&site, site.model.projects.first()?, &path));
    send_file(&state, site, file, req).await
}

/// Where the quote or document `path` of `project` is on disk; `None` unless
/// the project declares it.
fn attachment(site: &Site, project: &Project, path: &str) -> Option<PathBuf> {
    project
        .attachments()
        .any(|d| d.path == path)
        .then(|| site.model.root.join(&project.dir).join(path))
}

/// Serves `file` from disk with a content type by extension and
/// `Cache-Control: no-cache`; not found when it is `None` or unreadable.
async fn send_file(state: &AppState, site: Site, file: Option<PathBuf>, req: Request) -> Response {
    let Some(file) = file else {
        return missing(state, site, req).await;
    };
    let Ok(bytes) = tokio::fs::read(&file).await else {
        return missing(state, site, req).await;
    };
    let headers = [
        (
            header::CONTENT_TYPE,
            assets::content_type(&file.to_string_lossy()),
        ),
        (header::CACHE_CONTROL, "no-cache"),
    ];
    (headers, bytes).into_response()
}

/// The monthly time sheet of `project`; not found unless `month` parses and
/// holds time logs.
async fn monthly_sheet(
    state: &AppState,
    site: Site,
    project: Project,
    month: &str,
    req: Request,
) -> Response {
    let Some(month) = month
        .parse::<Month>()
        .ok()
        .filter(|m| !monthly(&project, *m).rows.is_empty())
    else {
        return missing(state, site, req).await;
    };
    let title = format!("{} — {month}", project.name);
    page(state, site, req, title, move |site| {
        timesheet::monthly_page(site, &project, month)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::tests::examples;
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode};
    use chrono::NaiveDate;
    use tower::ServiceExt;

    fn state(model: Model, mode: SiteMode, base: &str) -> AppState {
        AppState::new(
            model,
            SiteConfig {
                base: base.into(),
                mode,
                reload: false,
            },
        )
    }

    async fn get(state: AppState, uri: &str) -> (StatusCode, String) {
        let res = router(state)
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn full(uri: &str) -> (StatusCode, String) {
        get(state(examples(), SiteMode::Full, ""), uri).await
    }

    async fn file(state: AppState, uri: &str) -> (StatusCode, Option<String>, Vec<u8>) {
        let res = router(state)
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let kind = res.headers().get("content-type").cloned();
        let kind = kind.map(|v| v.to_str().unwrap().to_owned());
        let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        (status, kind, body.to_vec())
    }

    #[tokio::test]
    async fn quote_is_served_from_disk() {
        let on_disk = std::fs::read("examples/acme-import/quote.pdf").unwrap();
        let full = state(examples(), SiteMode::Full, "/t");
        let (status, kind, body) = file(full, "/t/projects/acme-import/files/quote.pdf").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(kind.as_deref(), Some("application/pdf"));
        assert_eq!(body, on_disk);

        let model = examples().customer_view("acme-import").unwrap();
        let customer = state(model, SiteMode::Customer, "");
        let (status, _, body) = file(customer, "/files/quote.pdf").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, on_disk);
    }

    #[tokio::test]
    async fn only_declared_files_are_served() {
        for uri in [
            "/projects/acme-import/files/project.md",
            "/projects/acme-import/files/features/parser.md",
            "/projects/acme-import/files/..%2Fbeta-shop%2Fproject.md",
            "/projects/beta-shop/files/quote.pdf",
            "/projects/nope/files/quote.pdf",
        ] {
            let (status, _, _) = file(state(examples(), SiteMode::Full, ""), uri).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        }
    }

    #[tokio::test]
    async fn project_page_links_its_quote() {
        let (_, body) = full("/projects/acme-import").await;
        assert!(
            body.contains(r#"href="/projects/acme-import/files/quote.pdf""#),
            "{body}"
        );
        let (_, body) = full("/projects/beta-shop").await;
        assert!(!body.contains(r#"class="documents""#), "{body}");
    }

    #[tokio::test]
    async fn overview() {
        let (status, body) = full("/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("Acme import module"), "{body}");
    }

    #[tokio::test]
    async fn project_page() {
        let (status, body) = full("/projects/acme-import").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("€ 1.807,50"), "{body}");
    }

    #[tokio::test]
    async fn monthly_sheet() {
        assert_eq!(
            full("/projects/acme-import/timesheet/2026-09").await.0,
            StatusCode::OK
        );
        assert_eq!(
            full("/projects/acme-import/timesheet/2026-13").await.0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            full("/projects/acme-import/timesheet/2026-10").await.0,
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn weekly_sheet() {
        assert_eq!(full("/timesheet/2026-W40").await.0, StatusCode::OK);
        assert_eq!(full("/timesheet/2026-W60").await.0, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn unknown_project() {
        let (status, body) = full("/projects/nope").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(body.contains("Not found"), "{body}");
    }

    #[tokio::test]
    async fn unknown_route() {
        let (status, body) = full("/no/such/page").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(body.contains("Not found"), "{body}");
    }

    #[tokio::test]
    async fn invalid_utf8_in_parameters() {
        let (status, body) = full("/projects/%FF").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(body.contains("Not found"), "{body}");
        let (status, body) = full("/projects/%FF/timesheet/2026-09").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(body.contains("Not found"), "{body}");
        let (status, body) = full("/timesheet/%C0").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(body.contains("Not found"), "{body}");
        assert_eq!(full("/pkg/%FF").await.0, StatusCode::NOT_FOUND);
        let customer = state(
            examples().customer_view("beta-shop").unwrap(),
            SiteMode::Customer,
            "",
        );
        assert_eq!(
            get(customer, "/timesheet/%C0").await.0,
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn project_id_with_space() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("my client");
        std::fs::create_dir(&project).unwrap();
        std::fs::write(
            project.join("project.md"),
            "---\nbudget: 1\npeople:\n  al:\n    rate: 1\n---\n",
        )
        .unwrap();
        let model = crate::input::load(dir.path(), NaiveDate::from_ymd_opt(2026, 10, 9).unwrap());
        assert!(
            model.all_diagnostics().is_empty(),
            "{:?}",
            model.all_diagnostics()
        );
        let (status, _) = get(state(model, SiteMode::Full, ""), "/projects/my%20client").await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn root_project_page() {
        let dir = tempfile::tempdir().unwrap();
        crate::input::tests::copy_dir(std::path::Path::new("examples/acme-import"), dir.path());
        let model = crate::input::load(dir.path(), NaiveDate::from_ymd_opt(2026, 10, 9).unwrap());
        let id = model.projects[0].id.clone();
        let s = state(model, SiteMode::Full, "");
        let uri = format!("/projects/{}", crate::web::encode_segment(&id));
        let (status, body) = get(s.clone(), &uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert!(body.contains("Acme import module"), "{body}");
        let (_, index) = get(s, "/").await;
        assert!(index.contains(&format!(r#"href="{uri}""#)), "{index}");
    }

    #[tokio::test]
    async fn base_path() {
        let s = state(examples(), SiteMode::Full, "/trackit");
        let (status, body) = get(s.clone(), "/trackit/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            body.contains(r#"href="/trackit/projects/acme-import""#),
            "{body}"
        );
        assert_eq!(get(s, "/").await.0, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn customer_mode() {
        let s = state(
            examples().customer_view("beta-shop").unwrap(),
            SiteMode::Customer,
            "",
        );
        let (status, body) = get(s.clone(), "/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("6h30"), "{body}");
        assert!(!body.contains('€'), "{body}");
        assert_eq!(get(s.clone(), "/timesheet/2026-10").await.0, StatusCode::OK);
        assert_eq!(get(s, "/projects/beta-shop").await.0, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn hidden_asset() {
        assert_eq!(full("/pkg/.gitkeep").await.0, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn embedded_assets_are_served() {
        for path in assets::asset_paths() {
            let res = router(state(examples(), SiteMode::Full, "/trackit"))
                .oneshot(
                    Request::get(format!("/trackit{path}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK, "{path}");
            assert_eq!(res.headers()["cache-control"], "no-cache", "{path}");
        }
    }
}
