//! The live-reload event stream at `<base>/__reload`.

use super::AppState;
use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::{Stream, StreamExt, stream};
use std::convert::Infallible;
use tokio::sync::broadcast::error::RecvError;

/// A server-sent event stream carrying one `reload` message each time the
/// model is replaced. Missed notifications collapse into one message. The
/// stream ends when the server shuts down, so an open page never holds up
/// the shutdown.
pub async fn events(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let changes = stream::unfold(state.reload_tx.subscribe(), |mut rx| async {
        match rx.recv().await {
            Ok(()) | Err(RecvError::Lagged(_)) => Some((Ok(Event::default().data("reload")), rx)),
            Err(RecvError::Closed) => None,
        }
    });
    let mut shutdown = state.shutdown.subscribe();
    let stopped = async move {
        shutdown.wait_for(|stop| *stop).await.ok();
    };
    Sse::new(changes.take_until(stopped)).keep_alive(KeepAlive::default())
}

#[cfg(test)]
mod tests {
    use crate::input;
    use crate::server::{AppState, SiteConfig, router};
    use crate::web::SiteMode;
    use axum::body::Body;
    use axum::http::{Request, header};
    use chrono::NaiveDate;
    use futures_util::StreamExt;
    use std::path::Path;
    use tower::ServiceExt;

    fn model() -> crate::model::Model {
        let today = NaiveDate::from_ymd_opt(2026, 10, 9).unwrap();
        input::load(Path::new("examples"), today)
    }

    #[tokio::test]
    async fn streams_reloads_until_shutdown() {
        let state = AppState::new(
            model(),
            SiteConfig {
                base: "".into(),
                mode: SiteMode::Full,
                reload: true,
            },
        );
        let request = Request::get("/__reload").body(Body::empty()).unwrap();
        let response = router(state.clone()).oneshot(request).await.unwrap();
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "text/event-stream"
        );
        let mut body = response.into_body().into_data_stream();

        state.replace(model()).await;
        let chunk = body.next().await.unwrap().unwrap();
        assert_eq!(&chunk[..], b"data: reload\n\n");

        state.shut_down();
        assert!(body.next().await.is_none());
    }
}
