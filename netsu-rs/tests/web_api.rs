//! Router-level tests for `netsu web`: token auth on every API route, status
//! mapping, the event stream, and the static SPA fallback. Requests go through
//! `tower::ServiceExt::oneshot`, so no port is bound.
#![cfg(feature = "web")]

use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use netsu::control::{Controller, HostSpec, Snapshot, TransportKind};
use netsu::server::{ServerOptions, start_server};
use tower::ServiceExt;

const TOKEN: &str = "t0ken";

fn test_app(controller: Controller) -> Router {
    netsu::web::router(controller, TOKEN.to_string())
}

fn controller() -> Controller {
    Controller::new(tokio::runtime::Handle::current())
}

async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<&str>,
) -> (StatusCode, HeaderMap, Bytes) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let request = builder
        .body(Body::from(body.unwrap_or_default().to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, headers, bytes)
}

fn json(bytes: &Bytes) -> serde_json::Value {
    serde_json::from_slice(bytes).expect("body is JSON")
}

#[tokio::test]
async fn state_requires_token() {
    let app = test_app(controller());

    let (status, _, body) = send(&app, Method::GET, "/api/v1/state", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        json(&body),
        serde_json::json!({
            "error": { "code": "unauthorized", "message": "missing or invalid token" }
        })
    );

    let (status, _, body) = send(&app, Method::GET, "/api/v1/state", Some("wrong"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!String::from_utf8_lossy(&body).contains(TOKEN));

    let (status, _, _) = send(&app, Method::GET, "/api/v1/state", Some(TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, _) = send(
        &app,
        Method::GET,
        &format!("/api/v1/state?token={TOKEN}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn every_api_route_rejects_a_missing_token() {
    let app = test_app(controller());
    let routes = [
        (Method::GET, "/api/v1/state"),
        (Method::POST, "/api/v1/runs"),
        (Method::DELETE, "/api/v1/runs/1"),
        (Method::POST, "/api/v1/host"),
        (Method::DELETE, "/api/v1/host"),
        (Method::GET, "/api/v1/events"),
    ];
    for (method, uri) in routes {
        let (status, _, _) = send(&app, method.clone(), uri, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
}

#[tokio::test]
async fn state_returns_a_snapshot() {
    let app = test_app(controller());
    let (status, _, body) = send(&app, Method::GET, "/api/v1/state", Some(TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    let snapshot: Snapshot = serde_json::from_slice(&body).unwrap();
    assert_eq!(snapshot.version, netsu::VERSION);
    assert!(snapshot.transports.contains(&TransportKind::Tcp));
    assert!(snapshot.run.is_none());
}

#[tokio::test]
async fn post_run_validates() {
    let app = test_app(controller());

    let (status, _, body) = send(
        &app,
        Method::POST,
        "/api/v1/runs",
        Some(TOKEN),
        Some(r#"{"transport":"tcp","target":""}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json(&body)["error"]["code"], "invalid_spec");

    let (status, _, body) = send(
        &app,
        Method::POST,
        "/api/v1/runs",
        Some(TOKEN),
        Some("not json"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json(&body)["error"]["code"], "invalid_spec");
}

#[tokio::test(flavor = "multi_thread")]
async fn post_run_starts_and_conflicts() {
    let server = start_server(ServerOptions {
        port: 0,
        ..ServerOptions::default()
    })
    .await
    .expect("server starts");
    let controller = controller();
    let app = test_app(controller.clone());

    let spec = serde_json::json!({
        "transport": "tcp",
        "target": "127.0.0.1",
        "port": server.port,
        "duration_secs": 30,
    })
    .to_string();
    let (status, _, body) =
        send(&app, Method::POST, "/api/v1/runs", Some(TOKEN), Some(&spec)).await;
    assert_eq!(status, StatusCode::CREATED);
    let id = json(&body)["id"].as_u64().expect("id is a number");

    let (status, _, body) =
        send(&app, Method::POST, "/api/v1/runs", Some(TOKEN), Some(&spec)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["code"], "run_active");

    let uri = format!("/api/v1/runs/{id}");
    let (status, _, _) = send(&app, Method::DELETE, &uri, Some(TOKEN), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _, body) = send(&app, Method::DELETE, &uri, Some(TOKEN), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json(&body)["error"]["code"], "not_found");

    controller.shutdown();
    server.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn host_lifecycle() {
    let controller = controller();
    let app = test_app(controller.clone());
    let spec = serde_json::json!({ "transport": "tcp", "port": 0 }).to_string();

    let (status, _, _) = send(&app, Method::POST, "/api/v1/host", Some(TOKEN), Some(&spec)).await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let (status, _, body) =
        send(&app, Method::POST, "/api/v1/host", Some(TOKEN), Some(&spec)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"]["code"], "host_active");

    // Wait for the port to be released before asserting on the second DELETE,
    // because stopping is asynchronous.
    controller.stop_host().expect("stop succeeds");
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while controller.snapshot().host.is_some() && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let (status, _, body) = send(&app, Method::DELETE, "/api/v1/host", Some(TOKEN), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json(&body)["error"]["code"], "not_found");
}

#[tokio::test(flavor = "multi_thread")]
async fn events_stream_delivers_control_events() {
    let controller = controller();
    let app = test_app(controller.clone());

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/events?token={TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(content_type.starts_with("text/event-stream"));

    let mut body = response.into_body();
    controller
        .start_host(HostSpec {
            transport: TransportKind::Tcp,
            port: 0,
            signal_url: None,
        })
        .expect("host starts");

    let mut text = String::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        let frame = tokio::time::timeout(Duration::from_secs(5), body.frame())
            .await
            .expect("frame arrives")
            .expect("body is still open")
            .expect("frame is valid");
        if let Ok(data) = frame.into_data() {
            text.push_str(&String::from_utf8_lossy(&data));
        }
        if text.contains("event: control") && text.contains("\"type\":\"host_starting\"") {
            break;
        }
    }
    assert!(text.contains("event: control"), "stream body: {text}");
    assert!(
        text.contains("\"type\":\"host_starting\""),
        "stream body: {text}"
    );

    controller.shutdown();
}

#[tokio::test]
async fn lagging_subscriber_gets_resync() {
    use std::convert::Infallible;

    use axum::response::{IntoResponse, Sse};
    use tokio_stream::wrappers::errors::BroadcastStreamRecvError;

    let event = netsu::web::sse_event(Err(BroadcastStreamRecvError::Lagged(3)));
    let response = Sse::new(tokio_stream::once(Ok::<_, Infallible>(event))).into_response();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("event: resync"), "stream body: {text}");
}

#[tokio::test]
async fn index_and_spa_fallback() {
    let app = test_app(controller());

    let (status, headers, index) = send(&app, Method::GET, "/", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    assert_eq!(headers[header::CACHE_CONTROL], "no-cache");

    let (status, _, deep) = send(&app, Method::GET, "/some/client/route", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deep, index, "unknown paths serve index.html");

    let (status, _, body) = send(
        &app,
        Method::GET,
        &format!("/api/v1/nope?token={TOKEN}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json(&body)["error"]["code"], "not_found");
}

#[tokio::test]
async fn asset_content_types() {
    assert_eq!(
        netsu::web::mime_for("a.js"),
        "text/javascript; charset=utf-8"
    );
    assert_eq!(netsu::web::mime_for("a.css"), "text/css; charset=utf-8");
    assert_eq!(netsu::web::mime_for("a.svg"), "image/svg+xml");
    assert_eq!(
        netsu::web::mime_for("index.html"),
        "text/html; charset=utf-8"
    );
    assert_eq!(netsu::web::mime_for("a.json"), "application/json");
    assert_eq!(netsu::web::mime_for("a.png"), "image/png");
    assert_eq!(netsu::web::mime_for("a.woff2"), "font/woff2");
    assert_eq!(
        netsu::web::mime_for("a.unknown"),
        "application/octet-stream"
    );
}
