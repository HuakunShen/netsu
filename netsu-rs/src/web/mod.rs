//! `netsu web`: serve a token-protected HTTP API and the embedded web page.
//!
//! The page is a remote control. Every test runs in this process, never in the
//! browser: the handlers call the same [`Controller`] the desktop app uses and
//! stream its events over Server-Sent Events.

mod api;
mod assets;
mod auth;

use std::future::Future;

use axum::Router;
use axum::middleware;

use crate::control::Controller;

pub use api::sse_event;
pub use assets::mime_for;
pub use auth::generate_token;

/// Shared state for the API router and its auth middleware.
#[derive(Clone)]
pub(crate) struct WebState {
    controller: Controller,
    token: String,
}

/// Build the complete router: the token-guarded `/api/v1` nest plus static
/// files with an SPA fallback.
pub fn router(controller: Controller, token: String) -> Router {
    let state = WebState { controller, token };
    let api = api::routes().layer(middleware::from_fn_with_state(
        state.clone(),
        auth::require_token,
    ));
    Router::new()
        .nest("/api/v1", api)
        .fallback(assets::serve_static)
        .with_state(state)
}

/// Serve `router` on an already-bound listener. The caller binds so it can
/// print the real port before anything is announced. `shutdown` resolves on
/// Ctrl-C or SIGTERM; any active run and hosted server are stopped before this
/// returns.
pub async fn serve(
    controller: Controller,
    listener: tokio::net::TcpListener,
    token: String,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let app = router(controller.clone(), token);
    let result = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await;
    controller.shutdown();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_tokens_are_32_lowercase_hex_characters() {
        let token = generate_token();
        assert_eq!(token.len(), 32);
        assert!(
            token
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_ne!(token, generate_token());
    }
}
