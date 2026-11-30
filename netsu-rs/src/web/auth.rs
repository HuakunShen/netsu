//! Token authentication for `/api/v1/*`.
//!
//! The page can make this machine open connections and listen on ports, so
//! every API request needs the token — as `Authorization: Bearer <token>` or
//! as a `token` query parameter (the browser's `EventSource` cannot set
//! headers). Comparison is constant-time. Static files need no token.

use axum::Json;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use rand::RngCore;

use crate::web::WebState;

/// The message used for every rejected token, so the response never hints at
/// the expected value.
pub const UNAUTHORIZED_MESSAGE: &str = "missing or invalid token";

/// A fresh 32-character lowercase hex token.
pub fn generate_token() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    let mut token = String::with_capacity(32);
    for byte in bytes {
        token.push_str(&format!("{byte:02x}"));
    }
    token
}

/// Middleware for the `/api/v1` nest.
pub async fn require_token(
    State(state): State<WebState>,
    request: Request,
    next: Next,
) -> Response {
    if token_matches(&state.token, &request) {
        next.run(request).await
    } else {
        unauthorized()
    }
}

pub(crate) fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(serde_json::json!({
            "error": { "code": "unauthorized", "message": UNAUTHORIZED_MESSAGE }
        })),
    )
        .into_response()
}

fn token_matches(expected: &str, request: &Request) -> bool {
    if let Some(value) = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        && let Some(token) = value.strip_prefix("Bearer ")
    {
        return constant_time_eq(expected, token.trim());
    }
    query_token(request.uri().query().unwrap_or(""))
        .is_some_and(|token| constant_time_eq(expected, &token))
}

fn query_token(query: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == "token").then(|| percent_decode(value))
    })
}

/// Decode `%XX` escapes; `+` is left alone because tokens never contain
/// spaces.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok();
            if let Some(byte) = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                decoded.push(byte);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Compare without an early exit, so timing does not reveal the shared prefix.
fn constant_time_eq(expected: &str, actual: &str) -> bool {
    let expected = expected.as_bytes();
    let actual = actual.as_bytes();
    if expected.len() != actual.len() {
        return false;
    }
    let mut difference = 0u8;
    for (left, right) in expected.iter().zip(actual) {
        difference |= left ^ right;
    }
    difference == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_eq_matches_only_identical_values() {
        assert!(constant_time_eq("abc", "abc"));
        assert!(!constant_time_eq("abc", "abd"));
        assert!(!constant_time_eq("abc", "ab"));
        assert!(!constant_time_eq("", "a"));
    }

    #[test]
    fn query_token_reads_and_decodes_the_parameter() {
        assert_eq!(query_token("token=abc123"), Some("abc123".into()));
        assert_eq!(query_token("a=1&token=abc%2D123"), Some("abc-123".into()));
        assert_eq!(query_token("a=1"), None);
    }
}
