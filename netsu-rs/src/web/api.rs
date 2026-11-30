//! HTTP API and event stream. Every handler is a thin adapter over
//! [`Controller`]; no test logic lives here.

use std::convert::Infallible;
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;

use crate::control::{ControlError, ControlEvent, ErrorCode, HostSpec, RunSpec, Snapshot};
use crate::web::WebState;

/// Keep-alive comment interval for the event stream.
const KEEP_ALIVE: Duration = Duration::from_secs(15);

pub(super) fn routes() -> Router<WebState> {
    Router::new()
        .route("/state", get(get_state))
        .route("/runs", post(post_run))
        .route("/runs/{id}", delete(delete_run))
        .route("/host", post(post_host).delete(delete_host))
        .route("/events", get(get_events))
        .fallback(not_found_route)
}

async fn get_state(State(state): State<WebState>) -> Json<Snapshot> {
    Json(state.controller.snapshot())
}

async fn post_run(State(state): State<WebState>, body: Bytes) -> Response {
    let spec: RunSpec = match serde_json::from_slice(&body) {
        Ok(spec) => spec,
        Err(error) => {
            return error_body(
                StatusCode::BAD_REQUEST,
                ErrorCode::InvalidSpec.as_str(),
                &format!("invalid run spec: {error}"),
            );
        }
    };
    match state.controller.start_run(spec) {
        Ok(id) => (StatusCode::CREATED, Json(serde_json::json!({ "id": id }))).into_response(),
        Err(error) => control_error(error),
    }
}

async fn delete_run(State(state): State<WebState>, Path(id): Path<u64>) -> Response {
    match state.controller.cancel_run(id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => control_error(error),
    }
}

async fn post_host(State(state): State<WebState>, body: Bytes) -> Response {
    let spec: HostSpec = match serde_json::from_slice(&body) {
        Ok(spec) => spec,
        Err(error) => {
            return error_body(
                StatusCode::BAD_REQUEST,
                ErrorCode::InvalidSpec.as_str(),
                &format!("invalid host spec: {error}"),
            );
        }
    };
    match state.controller.start_host(spec) {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(error) => control_error(error),
    }
}

async fn delete_host(State(state): State<WebState>) -> Response {
    match state.controller.stop_host() {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => control_error(error),
    }
}

async fn get_events(
    State(state): State<WebState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    let stream = BroadcastStream::new(state.controller.subscribe())
        .map(|item| Ok::<_, Infallible>(sse_event(item)));
    Sse::new(stream).keep_alive(KeepAlive::new().interval(KEEP_ALIVE))
}

/// Map one broadcast item to an SSE event. A subscriber that lagged behind the
/// 1024-event channel gets `resync` and refetches state, rather than a silently
/// incomplete chart.
pub fn sse_event(item: Result<ControlEvent, BroadcastStreamRecvError>) -> Event {
    match item {
        Ok(event) => Event::default()
            .event("control")
            .json_data(event)
            .unwrap_or_else(|_| resync_event()),
        Err(BroadcastStreamRecvError::Lagged(_)) => resync_event(),
    }
}

fn resync_event() -> Event {
    Event::default().event("resync").data("")
}

async fn not_found_route() -> Response {
    error_body(
        StatusCode::NOT_FOUND,
        ErrorCode::NotFound.as_str(),
        "no such route",
    )
}

fn control_error(error: ControlError) -> Response {
    let status = match error.code {
        ErrorCode::InvalidSpec | ErrorCode::UnsupportedTransport => StatusCode::BAD_REQUEST,
        ErrorCode::NotFound => StatusCode::NOT_FOUND,
        ErrorCode::RunActive | ErrorCode::HostActive => StatusCode::CONFLICT,
    };
    error_body(status, error.code.as_str(), &error.message)
}

fn error_body(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({
            "error": { "code": code, "message": message }
        })),
    )
        .into_response()
}
