//! Embedded static files. `build.rs` generates `ASSETS` from `web-dist/`, or a
//! single placeholder page when the UI was not built.

use axum::body::Body;
use axum::http::{StatusCode, Uri, header};
use axum::response::Response;

include!(concat!(env!("OUT_DIR"), "/web_assets.rs"));

/// Serve an exact asset, or `index.html` for any unknown path so client-side
/// routes survive a reload.
pub(super) async fn serve_static(uri: Uri) -> Response {
    let requested = uri.path().trim_start_matches('/');
    let requested = if requested.is_empty() {
        "index.html"
    } else {
        requested
    };
    let (name, bytes) = find(requested)
        .or_else(|| find("index.html"))
        .unwrap_or(("index.html", b"netsu web UI is missing"));
    asset(name, bytes)
}

fn find(path: &str) -> Option<(&'static str, &'static [u8])> {
    ASSETS
        .iter()
        .find(|(name, _)| *name == path)
        .map(|(name, bytes)| (*name, *bytes))
}

fn asset(name: &str, bytes: &'static [u8]) -> Response {
    // The entry document must revalidate so a rebuilt UI is picked up; hashed
    // asset names never change content.
    let cache_control = if name == "index.html" {
        "no-cache"
    } else {
        "public, max-age=31536000, immutable"
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime_for(name))
        .header(header::CACHE_CONTROL, cache_control)
        .body(Body::from(bytes))
        .expect("static response builds")
}

/// Content type by extension. Anything unknown is served as bytes.
pub fn mime_for(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("txt") => "text/plain; charset=utf-8",
        Some("map") => "application/json",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_content_types() {
        assert_eq!(mime_for("a.js"), "text/javascript; charset=utf-8");
        assert_eq!(mime_for("a.css"), "text/css; charset=utf-8");
        assert_eq!(mime_for("a.svg"), "image/svg+xml");
        assert_eq!(mime_for("index.html"), "text/html; charset=utf-8");
        assert_eq!(mime_for("a.json"), "application/json");
        assert_eq!(mime_for("a.png"), "image/png");
        assert_eq!(mime_for("a.woff2"), "font/woff2");
        assert_eq!(mime_for("a.unknown"), "application/octet-stream");
        assert_eq!(mime_for("LICENSE"), "application/octet-stream");
    }

    #[test]
    fn index_html_is_always_embedded() {
        assert!(find("index.html").is_some());
    }
}
