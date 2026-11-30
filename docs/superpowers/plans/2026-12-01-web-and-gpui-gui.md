# netsu Web Remote Control and GPUI Desktop Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add `netsu web` (the CLI hosts a web page that remote-controls speed tests run by that process) and a GPUI desktop app, both on one shared control layer.

**Architecture:** A new always-compiled library module `netsu::control` owns the state machine: a `Controller` with at most one client run and one hosted server, a broadcast stream of `ControlEvent`s, and a `Snapshot` reduced by `Snapshot::apply`. A `web` cargo feature adds an axum HTTP/SSE API plus embedded static files and the `netsu web` subcommand. `apps/web` is a SvelteKit static SPA that only calls that API. `apps/desktop-gpui` is a separate cargo workspace that links `netsu` and calls `Controller` in-process.

**Tech Stack:** Rust 2024 (tokio, axum 0.8, tokio-stream, serde), SvelteKit + Svelte 5 + Tailwind 4 + shadcn-svelte + valibot + vitest (bun workspace), gpui-kit 0.7.

**Spec:** `docs/specs/2026-12-01-web-and-gpui-gui.md`. It holds every type definition, limit, route, status code and UI field. Read it in full before any task; tasks below refer to its sections instead of repeating them.

## Global Constraints

- Phases A, B and C each end in working software. Do them in order A, B, C; C needs only Phase A.
- Do not change the behaviour or output of `netsu server`, `netsu client`, `netsu mux` or `netsu tui`. Task 1 moves a few helpers; nothing else in `main.rs`/`tui.rs` is refactored.
- No test logic in a front-end: the web app calls only the HTTP API; the desktop app calls only `netsu::control`.
- Serde naming, limits (target 1 to 2048 bytes, duration 1 to 3600 s, parallel 1 to 32, 3600 run intervals, 300 host intervals, 50 history records, broadcast capacity 1024), routes and status codes are exactly those in the spec.
- `netsu web` defaults: listen `127.0.0.1:5280`; token from `--token`, then `NETSU_WEB_TOKEN`, then 32 random hex characters. Every `/api/v1/*` request requires the token.
- The API accepts no file paths.
- Rust gates, run from `netsu-rs/`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo clippy --all-targets --no-default-features -- -D warnings` must pass at the end of every Rust task. Run one cargo command at a time on a target directory. Never run `cargo clean`.
- `cargo audit --deny warnings --ignore RUSTSEC-2024-0436 --ignore RUSTSEC-2026-0543` must still pass after dependencies are added (Task 5). A new advisory is a stop-and-report, not a new `--ignore`.
- JavaScript uses bun (`packageManager: bun@1.3.14`); the root `overrides` in `package.json` pin vite, vitest and others, do not loosen them. `bun audit --audit-level=low` must pass.
- Do not bump the crate version, tag, publish, or push. Releasing is the owner's step.
- Commit after every task with a conventional-commit message.

## Review Focus

1. **A slow event-stream reader.** A browser tab that falls more than 1024 events behind must get `event: resync` and recover a correct chart by refetching state; it must not hang or show a stale run as live. Pinned in Task 5 (server) and Task 7 (client reducer).
2. **Cancel, then run again at once.** Cancelling a run and immediately starting another against the same server must succeed: the first run's sockets and tasks are gone and the server's single-test lock is released. Pinned in Task 3.
3. **Opening the page mid-run.** `GET /api/v1/state` during a run returns the active run with the intervals so far, so a reload redraws the chart instead of starting empty. Pinned in Task 3 and Task 8.
4. **Missing or wrong token, and exposure beyond loopback.** 401 with the `unauthorized` code for every API route including the event stream; the token never appears in an error body. Pinned in Task 5.
5. **Hostile or sloppy target strings.** Empty, whitespace-only, 10 kB, or containing newlines or shell metacharacters: rejected with `invalid_spec` or, where accepted, shell-quoted in `client_command`; never a panic. Pinned in Tasks 2 and 4.

Also covered by a test although not in the top five: a host port already in use ends as `HostStopped { reason: Some(..) }` with `host = None` (Task 4).

## File Structure

```
netsu-rs/
  Cargo.toml                    modify: `web` feature, deps, `build`, `include`
  build.rs                      create: generates $OUT_DIR/web_assets.rs
  web-dist/                     build output of apps/web (git-ignored)
  src/lib.rs                    modify: `pub mod control;` and `#[cfg(feature = "web")] pub mod web;`
  src/control/mod.rs            re-exports
  src/control/defaults.rs       DEFAULT_SIGNAL_URL, DEFAULT_STUN_URL, env-aware getters
  src/control/hint.rs           client_command_line, shell_arg, webrtc_stun_args, active_ipv4s (moved from main.rs)
  src/control/types.rs          every serde type in the spec + validation
  src/control/snapshot.rs       Snapshot::new, Snapshot::apply
  src/control/controller.rs     Controller
  src/web/mod.rs                WebOptions, router(), serve()
  src/web/auth.rs               token middleware, generate_token()
  src/web/api.rs                route handlers, error mapping, SSE
  src/web/assets.rs             embedded files + SPA fallback
  src/main.rs                   modify: import moved helpers; add `Cmd::Web`
  src/tui.rs                    modify: import moved constants only
  tests/control_contract.rs     golden fixtures
  tests/control_controller.rs   loopback runs and hosts
  tests/web_api.rs              router tests (feature web)
  tests/fixtures/control/*.json shared with apps/web
apps/web/                       SvelteKit SPA (see Task 7)
apps/desktop-gpui/              GPUI app (see Task 10)
.github/workflows/ci.yml, publish.yml   modify (Task 9)
skills/netsu/SKILL.md, README.md, netsu-rs/README.md   modify (Tasks 6, 9, 12)
```

---

# Phase A: control layer and `netsu web` (Rust)

### Task 1: Move the client-command helpers and WebRTC defaults into the library

**Files:**
- Create: `netsu-rs/src/control/mod.rs`, `netsu-rs/src/control/hint.rs`, `netsu-rs/src/control/defaults.rs`
- Modify: `netsu-rs/src/lib.rs`, `netsu-rs/src/main.rs` (`DEFAULT_STUN_URL` at :27, `parse_stun_urls` :30, `active_ipv4s` near :505, `shell_arg` :526, `webrtc_stun_args` :539, `client_command_line` :555, tests from :1131), `netsu-rs/src/tui.rs` (`DEFAULT_SIGNAL_URL` :64, `webrtc_defaults_with` :66, `use super::{...}` :20)

**Interfaces:**
- Produces, in `netsu::control::hint`: `pub fn active_ipv4s() -> Vec<String>`, `pub fn shell_arg(value: &str) -> String`, `pub fn webrtc_stun_args(urls: &[String]) -> String`, `pub fn client_command_line(...) -> String` with the exact parameter list it has today in `main.rs`.
- Produces, in `netsu::control::defaults`: `pub const DEFAULT_SIGNAL_URL: &str = "https://rendez-key.xc.huakun.tech/v1/signal";`, `pub const DEFAULT_STUN_URL: &str = "stun:stun.cloudflare.com:3478";`, `pub fn parse_stun_urls(value: &str) -> Vec<String>`, `pub fn signal_url() -> String` (env `NETSU_SIGNAL_URL`, else the constant), `pub fn stun_urls() -> Vec<String>` (env `NETSU_STUN_URLS` parsed with `parse_stun_urls`, else the constant; an empty value means no STUN).

- [ ] **Step 1:** Create the three files and move the functions, constants and their unit tests (`client_command_lines_match_transport`, `active_ipv4s_are_non_loopback`, `webrtc_hint_quotes_ipv6_stun_urls_for_the_shell`) verbatim. Keep the `#[cfg(feature = ...)]` gates they carry today. `hint.rs` and `defaults.rs` compile with `--no-default-features`.
- [ ] **Step 2:** In `main.rs` and `tui.rs`, delete the originals and import from `netsu::control`. `tui.rs`'s `webrtc_defaults_with` keeps its own lookup-injection signature but reads the constants from `defaults`.
- [ ] **Step 3:** Add to `defaults.rs` tests `signal_url_prefers_environment` and `empty_stun_environment_disables_stun`. Because they set process environment, give `signal_url`/`stun_urls` private `_with(lookup: impl Fn(&str) -> Option<String>)` variants and test those.
- [ ] **Step 4:** Run `cargo test --lib control` and `cargo test --bin netsu`. Expected: all pass, and the three moved tests now appear under `control::hint`.
- [ ] **Step 5:** Run the Rust gates from Global Constraints. Commit: `refactor: move client-command hints and webrtc defaults into netsu::control`.

### Task 2: Control types, validation, the snapshot reducer and contract fixtures

**Files:**
- Create: `netsu-rs/src/control/types.rs`, `netsu-rs/src/control/snapshot.rs`, `netsu-rs/tests/control_contract.rs`, `netsu-rs/tests/fixtures/control/{run_spec,host_spec,events,snapshot,sequence,error}.json`
- Modify: `netsu-rs/src/control/mod.rs`

**Interfaces:**
- Produces: every type in the spec's "Control layer contract" section, all `Debug + Clone + PartialEq + Serialize + Deserialize`, re-exported from `netsu::control`.
- Produces: `impl RunSpec { pub fn validate(&self) -> Result<(), ControlError> }`, `impl HostSpec { pub fn validate(&self) -> Result<(), ControlError> }`, `impl TransportKind { pub fn compiled() -> Vec<TransportKind> }`, `impl Snapshot { pub fn new() -> Self; pub fn apply(&mut self, event: &ControlEvent) }`, `impl std::fmt::Display for ControlError`, `impl std::error::Error for ControlError`.
- Produces: `impl From<&crate::client::TestResult> for RunSummary` and `impl From<&crate::stats::IntervalReport> for Interval`. `UdpSummary.jitter_ms` is `UdpStats.jitter_secs * 1000.0`.

- [ ] **Step 1: Write failing validation tests** in `types.rs`:

```rust
#[test] fn run_spec_defaults_fill_in() {
    let spec: RunSpec = serde_json::from_str(r#"{"transport":"tcp","target":"10.0.0.2"}"#).unwrap();
    assert_eq!((spec.port, spec.duration_secs, spec.parallel, spec.reverse), (5201, 10, 1, false));
    assert!(spec.validate().is_ok());
}
#[test] fn run_spec_rejects_bad_targets() {
    for target in ["", "   ", "a\nb", &"x".repeat(2049)] {
        let err = RunSpec { target: target.into(), ..sample_run() }.validate().unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidSpec);
    }
}
#[test] fn run_spec_rejects_out_of_range_numbers() { /* duration 0 and 3601, parallel 0 and 33 → InvalidSpec */ }
#[test] fn run_spec_rejects_unparseable_bandwidth_and_len() { /* "fast", "12Q" → InvalidSpec */ }
#[test] fn host_spec_rejects_udp() { /* InvalidSpec, message mentions tcp */ }
#[test] fn uncompiled_transport_is_unsupported() { /* cfg(not(feature = "quic")): Quic → UnsupportedTransport */ }
```

- [ ] **Step 2:** Run `cargo test --lib control::types`. Expected: compile failure, types undefined.
- [ ] **Step 3:** Implement the types and `validate`. `RunSpec.target` is validated on its trimmed value. `validate` also rejects a transport missing from `TransportKind::compiled()` with `UnsupportedTransport`. `Tcp` and `Udp` are always compiled.
- [ ] **Step 4:** Run `cargo test --lib control::types`. Expected: PASS.
- [ ] **Step 5: Write failing reducer tests** in `snapshot.rs`, one per row of the spec's `Snapshot::apply` table, plus:

```rust
#[test] fn interval_for_another_run_is_ignored() { /* RunStarted id 1, RunInterval id 2 → run.intervals empty */ }
#[test] fn run_intervals_keep_newest_3600() { /* push 3601, len == 3600, first.start == 1.0 */ }
#[test] fn host_intervals_keep_newest_300() {}
#[test] fn history_keeps_newest_50_newest_first() { /* 51 finished runs, len 50, history[0].id == 51 */ }
#[test] fn host_starting_clears_previous_stop_reason() {}
```

- [ ] **Step 6:** Implement `Snapshot::new` (`version = crate::VERSION`, `transports = TransportKind::compiled()`) and `apply`. Run `cargo test --lib control::snapshot`. Expected: PASS.
- [ ] **Step 7: Write the contract test** `tests/control_contract.rs`. A helper `fn check(name: &str, value: serde_json::Value)` compares against `tests/fixtures/control/<name>.json` and, when `NETSU_UPDATE_FIXTURES=1`, writes the pretty-printed file instead. Tests:
  - `run_spec_fixture`, `host_spec_fixture`.
  - `error_fixture`: a bare `ControlError`, `{"code":"run_active","message":"a run is already active"}`. Task 5 wraps it as `{"error": ...}` on the wire.
  - `events_fixture`: a JSON array with exactly one of every `ControlEvent` variant, including a `RunFinished` with `udp: Some(..)` and a non-null `connection`, and a `RunFailed` of each kind.
  - `snapshot_fixture`: a snapshot with an active run, a listening host and two history records. Set `version` to `"0.0.0-fixture"` and `transports` to all six so the fixture does not depend on features or the crate version.
  - `sequence_fixture`: `{ "initial": Snapshot, "events": [...], "final": Snapshot }` covering every reducer row; the test also asserts that applying `events` to `initial` equals `final`.
- [ ] **Step 8:** Run `NETSU_UPDATE_FIXTURES=1 cargo test --test control_contract`, read each generated file once to confirm the names match the spec (`run_started`, `bits_per_second`, `host_stop_reason`, ...), then run `cargo test --test control_contract` without the variable. Expected: PASS.
- [ ] **Step 9:** Run the Rust gates. Commit: `feat(control): add control types, snapshot reducer and contract fixtures`.

### Task 3: `Controller` client runs and cancellation

**Files:**
- Create: `netsu-rs/src/control/controller.rs`, `netsu-rs/tests/control_controller.rs`
- Modify: `netsu-rs/src/control/mod.rs`

**Interfaces:**
- Consumes: Task 2 types; `client::{run_client, ClientOptions, Transport, QuicClientOptions}`; `format::{parse_bandwidth, parse_len}`; `p2p::addr::resolve_ticket`; `transport::webrtc::WebRtcOptions`; `control::defaults`.
- Produces: `Controller::{new, snapshot, subscribe, start_run, cancel_run}` exactly as in the spec. `start_host`/`stop_host` come in Task 4.

- [ ] **Step 1: Write failing tests** in `tests/control_controller.rs` (`#[tokio::test(flavor = "multi_thread")]`, each starts a real server with `netsu::server::start_server(ServerOptions { port: 0, ..Default::default() })` and dials `127.0.0.1`):

```rust
async fn tcp_run_emits_started_intervals_finished() {
    // duration_secs 2 → events in order: RunStarted{id}, >=1 RunInterval{id}, RunFinished{id}
    // summary.received_bytes or sent_bytes > 0; snapshot().run is None; snapshot().history[0].id == id
}
async fn second_run_while_active_is_rejected() { /* ErrorCode::RunActive */ }
async fn snapshot_during_run_carries_intervals() {
    // duration 3; after the second RunInterval event, snapshot().run.unwrap().intervals.len() >= 2
}
async fn cancel_then_run_again_succeeds() {
    // duration 30; wait for first RunInterval; cancel_run(id) → Ok
    // next event for id is RunFailed{kind: Cancelled, message: "cancelled"}
    // immediately start_run a 1 s run against the SAME server → finishes with RunFinished within 15 s
}
async fn cancel_unknown_run_is_not_found() {}
async fn unreachable_target_fails_with_error_kind() {
    // port of a closed listener → RunStarted then RunFailed{kind: Error}, message non-empty; run slot is free afterwards
}
async fn udp_run_reports_udp_summary() { /* transport Udp, bandwidth "1M", duration 1 → summary.udp.is_some() */ }
async fn invalid_spec_starts_nothing() { /* target "" → Err(InvalidSpec), no event within 200 ms */ }
```

  Add a helper that reads the broadcast receiver with a 20 s `tokio::time::timeout` per event so a hang fails the test.
- [ ] **Step 2:** Run `cargo test --test control_controller`. Expected: compile failure, `Controller` undefined.
- [ ] **Step 3: Implement.** Inner state is `Arc<Inner>` with `std::sync::Mutex<State>` (`snapshot: Snapshot`, `next_id: u64`, `run_task: Option<(u64, tokio::task::AbortHandle)>`), `events: broadcast::Sender<ControlEvent>` and `handle: tokio::runtime::Handle`. One private `emit(&self, event)` takes the lock, calls `snapshot.apply(&event)`, then sends; nothing else mutates the snapshot, and nothing else sends. `start_run` validates, takes the id, emits `RunStarted`, spawns the run task on `handle`. The task builds `ClientOptions` per the spec's mapping (iroh `resolve_ticket` runs inside the task), calls `run_client` with an `on_interval` closure that emits `RunInterval`, then emits `RunFinished` or `RunFailed { kind: Error, message: err.to_string() }`. `cancel_run` aborts the handle and emits `RunFailed { kind: Cancelled, message: "cancelled".into() }`; the task's own completion path must not emit a second terminal event for that id (check the id is still the active run under the lock before emitting). `started_at_ms` is Unix milliseconds.
- [ ] **Step 4:** Run `cargo test --test control_controller`. Expected: PASS. If `cancel_then_run_again_succeeds` fails because the aborted run left the server's test lock held, find which sockets or tasks `run_client` leaves behind when its future is dropped and fix that in `client.rs` so dropping the future closes them; do not work around it with a sleep in the controller.
- [ ] **Step 5:** Run the Rust gates. Commit: `feat(control): add Controller client runs and cancellation`.

### Task 4: `Controller` hosting

**Files:**
- Modify: `netsu-rs/src/control/controller.rs`, `netsu-rs/tests/control_controller.rs`

**Interfaces:**
- Consumes: `server::{start_server, ServerOptions, ServerEvent, ServerReporter, QuicServerOptions, NetsuServer}`; `p2p::rendezkey`; `control::hint`.
- Produces: `Controller::{start_host, stop_host}` and `Controller::shutdown(&self)` (cancels the active run and stops the host; used by `netsu web` on Ctrl-C and by the desktop app on quit).

- [ ] **Step 1: Write failing tests:**

```rust
async fn tcp_host_reports_listening_info() {
    // HostSpec{transport: Tcp, port: 0} → HostStarting, then HostListening{info}
    // info.port == Some(nonzero); info.code and info.ticket are None
    // info.client_command starts with "netsu client " and contains the port
}
async fn run_against_own_host_produces_host_events() {
    // host tcp port 0; start_run 127.0.0.1:<port> duration 2
    // observe >=1 HostInterval and one HostTestComplete with bytes > 0; snapshot().host.last_test.is_some()
}
async fn second_host_is_rejected() { /* HostActive */ }
async fn stop_host_frees_the_port() {
    // stop_host → HostStopped{reason: None}; snapshot().host is None; binding a TcpListener on that port now succeeds
}
async fn stop_without_host_is_not_found() {}
async fn port_in_use_stops_with_reason() {
    // bind a std TcpListener first; start_host on that port → Ok(()), then HostStarting, HostStopped{reason: Some(non-empty)}
    // snapshot().host is None and host_stop_reason is Some
}
async fn udp_host_is_invalid() {}
```

- [ ] **Step 2:** Run `cargo test --test control_controller`. Expected: the new tests fail to compile.
- [ ] **Step 3: Implement.** `start_host` validates, emits `HostStarting`, spawns a task that builds `ServerOptions` per the spec (with a `ServerReporter` that emits `HostInterval`/`HostTestComplete`), awaits `start_server`, builds `HostInfo`, emits `HostListening`, then waits on whichever comes first: a stop signal (`tokio::sync::oneshot`) or `server.wait_terminal()` when the transport is one-shot. On either it calls `server.close().await` and emits `HostStopped`. For `HostInfo`, follow `run_server` in `main.rs` (the part that prints the client command, around :583 to :770): socket transports use `hint::active_ipv4s()` for `addresses` and the first address (or `<host>` when there is none) as the peer in `hint::client_command_line`; iroh uses the rendez-key code when publishing succeeded, else the ticket; webrtc uses the room code from `NetsuServer::endpoint_ticket`. The signal URL passed to the command line goes through the same quoting the CLI uses.
- [ ] **Step 4:** Add the Review Focus test `signal_url_with_shell_metacharacters_is_quoted_in_client_command` under `#[cfg(feature = "webrtc")]` as a unit test of the private `HostInfo` builder (no network): a signal URL `https://example.com/v1/signal?a=b&c=$(id)` appears in `client_command` only inside single quotes.
- [ ] **Step 5:** Run `cargo test --test control_controller` and `cargo test --lib control`. Expected: PASS.
- [ ] **Step 6:** Run the Rust gates. Commit: `feat(control): add Controller hosting`.

### Task 5: The `web` feature: embedded assets, token auth, HTTP API and event stream

**Files:**
- Create: `netsu-rs/build.rs`, `netsu-rs/src/web/{mod,auth,api,assets}.rs`, `netsu-rs/tests/web_api.rs`
- Modify: `netsu-rs/Cargo.toml`, `netsu-rs/src/lib.rs`, `netsu-rs/.gitignore` (add `/web-dist`)

**Interfaces:**
- Consumes: `Controller`, all control types.
- Produces: `pub fn router(controller: Controller, token: String) -> axum::Router`; `pub async fn serve(controller: Controller, listener: tokio::net::TcpListener, token: String, shutdown: impl Future<Output = ()> + Send + 'static) -> std::io::Result<()>` (the caller binds, so it knows the real port before anything is printed); `pub fn generate_token() -> String` (32 lowercase hex characters from `rand`).

- [ ] **Step 1: Cargo manifest.** Add `web = ["dep:axum", "dep:tokio-stream"]`, add `"web"` to both `default` and `all`, add `axum = { version = "0.8", optional = true, default-features = false, features = ["http1", "json", "query", "tokio"] }` and `tokio-stream = { version = "0.1", optional = true, features = ["sync"] }`, `build = "build.rs"`, and dev-dependencies `tower = { version = "0.5", features = ["util"] }` and `http-body-util = "0.1"`. Run `cargo audit --deny warnings --ignore RUSTSEC-2024-0436 --ignore RUSTSEC-2026-0543`. Expected: no findings. If axum's default-feature set above does not compile the SSE response type, add only the missing axum feature.
- [ ] **Step 2: `build.rs`.** When `CARGO_FEATURE_WEB` is unset it writes an empty table. Otherwise it walks `$CARGO_MANIFEST_DIR/web-dist` recursively (when `web-dist/index.html` exists) and writes `$OUT_DIR/web_assets.rs` containing `pub static ASSETS: &[(&str, &[u8])] = &[("index.html", include_bytes!("<absolute path>")), ...];` with forward-slash relative paths sorted by name. When `index.html` is missing it writes a placeholder `index.html` into `$OUT_DIR` and embeds that one file; the placeholder text is `netsu web UI was not built. Run "bun run build:web" at the repository root and rebuild.` When `NETSU_REQUIRE_WEB_DIST=1` and `index.html` is missing, it panics with that same sentence. It prints `cargo:rerun-if-changed=web-dist`, `cargo:rerun-if-env-changed=NETSU_REQUIRE_WEB_DIST`.
- [ ] **Step 3: Write failing router tests** in `tests/web_api.rs` (`#![cfg(feature = "web")]`, requests through `tower::ServiceExt::oneshot`, token `"t0ken"`):

```rust
async fn state_requires_token() {
    // no token → 401 and body == {"error":{"code":"unauthorized","message":"missing or invalid token"}}
    // wrong bearer → 401; body does not contain "t0ken"
    // Authorization: Bearer t0ken → 200; ?token=t0ken → 200
}
async fn every_api_route_rejects_a_missing_token() { /* GET state, POST runs, DELETE runs/1, POST host, DELETE host, GET events → 401 */ }
async fn state_returns_a_snapshot() { /* body deserializes into Snapshot; version == netsu::VERSION */ }
async fn post_run_validates() {
    // {"transport":"tcp","target":""} → 400 code invalid_spec
    // body "not json" → 400 code invalid_spec
}
async fn post_run_starts_and_conflicts() {
    // real server on port 0; POST a 30 s run → 201 {"id":N}; POST again → 409 code run_active
    // DELETE /api/v1/runs/N → 204; DELETE again → 404 code not_found
}
async fn host_lifecycle() { /* POST host tcp port 0 → 202; POST again → 409 host_active; DELETE → 204; DELETE → 404 */ }
async fn events_stream_delivers_control_events() {
    // open GET /api/v1/events?token=t0ken; content-type starts with text/event-stream
    // start a host; read body frames until one contains "event: control" and "\"type\":\"host_starting\""
}
async fn lagging_subscriber_gets_resync() {
    // unit test of the private stream adapter: a BroadcastStream item Err(Lagged(_)) maps to an SSE event named "resync"
}
async fn index_and_spa_fallback() {
    // GET / → 200 text/html; GET /some/client/route → 200 text/html (same body)
    // GET /api/v1/nope?token=t0ken → 404 JSON code not_found (not the SPA page)
}
async fn asset_content_types() { /* unit test: mime_for("a.js") == "text/javascript", .css, .svg, .html, .json, .png, .woff2, unknown → application/octet-stream */ }
```

- [ ] **Step 4:** Run `cargo test --test web_api`. Expected: compile failure.
- [ ] **Step 5: Implement.** `auth.rs`: an axum middleware over the `/api/v1` nest that accepts `Authorization: Bearer <token>` or the `token` query parameter and compares in constant time (fold XOR over equal-length byte slices; unequal lengths fail). `api.rs`: handlers call the `Controller` method and map `ControlError` to the status codes in the spec; request bodies are read as bytes and parsed with `serde_json` so a malformed body becomes `invalid_spec` instead of axum's default rejection. The event handler wraps `controller.subscribe()` in `tokio_stream::wrappers::BroadcastStream`, maps `Ok(event)` to `Event::default().event("control").json_data(event)` and `Err(Lagged)` to `Event::default().event("resync").data("")`, with `KeepAlive::new().interval(15 s)`. `assets.rs`: `include!(concat!(env!("OUT_DIR"), "/web_assets.rs"));` plus a fallback handler: exact path match, else `index.html`; `index.html` is served with `Cache-Control: no-cache`, other files with `Cache-Control: public, max-age=31536000, immutable`. `serve` serves `router(..)` on the given listener with graceful shutdown on `shutdown`, then calls `controller.shutdown()`.
- [ ] **Step 6:** Run `cargo test --test web_api`. Expected: PASS.
- [ ] **Step 7:** Run the Rust gates, plus `cargo clippy --all-targets --no-default-features --features web -- -D warnings`. Commit: `feat(web): add token-protected HTTP API, event stream and embedded assets`.

### Task 6: The `netsu web` subcommand

**Files:**
- Modify: `netsu-rs/src/main.rs`, `netsu-rs/tests/cli.rs`, `netsu-rs/README.md`, `README.md`

**Interfaces:**
- Consumes: `netsu::web::{serve, generate_token}`, `Controller::new(tokio::runtime::Handle::current())`, the existing `wait_for_shutdown()` in `main.rs`.
- Produces: `Cmd::Web(WebArgs)` behind `#[cfg(feature = "web")]`, with `--listen <SocketAddr>` (default `127.0.0.1:5280`) and `--token <String>` (`env = "NETSU_WEB_TOKEN"`; add clap's `env` feature).

- [ ] **Step 1: Write failing CLI tests** in `tests/cli.rs`, following the process-spawning style already there:

```rust
fn web_prints_a_tokenized_url_and_serves_state() {
    // spawn `netsu web --listen 127.0.0.1:0 --token abc123`
    // first stdout line matches ^netsu web: http://127\.0\.0\.1:(\d+)/\?token=abc123$
    // GET http://127.0.0.1:<port>/api/v1/state with "Authorization: Bearer abc123" over a raw TcpStream → status line contains "200"
    // same request without the header → "401"; then kill the child
}
fn web_generates_a_32_hex_token_when_none_is_given() { /* token in the printed URL matches ^[0-9a-f]{32}$ ; run with NETSU_WEB_TOKEN removed from the child env */ }
fn web_reports_a_port_in_use() { /* bind a listener, start on that port → exit code 1, stderr starts with "netsu web: " */ }
```

- [ ] **Step 2:** Run `cargo test --test cli web_`. Expected: FAIL, unknown subcommand.
- [ ] **Step 3: Implement `run_web(args) -> i32`.** It binds a `tokio::net::TcpListener` first, prints the URLs using the listener's real port, then calls `serve`. Printed lines: for a loopback or specific address, one line `netsu web: http://<addr>:<port>/?token=<token>`; for an unspecified address, one line per `hint::active_ipv4s()` entry plus one for `127.0.0.1`. IPv6 addresses are bracketed. Stdout is flushed after printing. Errors go to stderr as `netsu web: <message>` with exit code 1.
- [ ] **Step 4:** Run `cargo test --test cli web_`. Expected: PASS.
- [ ] **Step 5: Document.** In `netsu-rs/README.md` and the root `README.md`, add a "Web UI" section: the command, the default address, the token rule, how to expose it (`--listen 0.0.0.0:5280`), and this warning verbatim: "The page is served over plain HTTP. Anyone who can read the traffic can read the token and then make this machine open connections and listen on ports. On a network you do not control, keep the default loopback address and use an SSH tunnel (`ssh -L 5280:127.0.0.1:5280 host`) or put a TLS reverse proxy in front."
- [ ] **Step 6:** Run the Rust gates. Commit: `feat(cli): add netsu web`.

**Phase A is done when** `cargo run -- web` prints a URL, that URL shows the placeholder page, and `curl -H "Authorization: Bearer <token>" http://127.0.0.1:5280/api/v1/state` returns a snapshot.

---

# Phase B: the web UI

### Task 7: Scaffold `apps/web`, the API schema, the client and the reducer

**Files:**
- Create: `apps/web/{package.json,svelte.config.js,vite.config.ts,tsconfig.json,components.json}`, `apps/web/src/{app.html,app.css,app.d.ts}`, `apps/web/src/routes/{+layout.ts,+layout.svelte,+page.svelte}`, `apps/web/src/lib/api/{schema.ts,client.ts}`, `apps/web/src/lib/state/reduce.ts`, `apps/web/src/lib/format.ts`, and `*.test.ts` beside `schema.ts`, `client.ts`, `reduce.ts`, `format.ts`
- Create: `scripts/copy-web-dist.ts`
- Modify: root `package.json` (script `"build:web": "bun run --cwd apps/web build"`), `turbo.json` (add `"build/**"` to the `build` task's `outputs`), `bun.lockb`

**Interfaces:**
- Consumes: the HTTP API and fixtures from Phase A.
- Produces, `schema.ts`: valibot schemas `TransportKindSchema`, `RunSpecSchema`, `HostSpecSchema`, `IntervalSchema`, `RunSummarySchema`, `HostInfoSchema`, `ControlEventSchema` (a `v.variant('type', [...])`), `SnapshotSchema`, `ApiErrorSchema`, and the inferred types `TransportKind`, `RunSpec`, `HostSpec`, `Interval`, `RunSummary`, `HostInfo`, `ControlEvent`, `Snapshot`.
- Produces, `client.ts`: `class ApiError extends Error { code: string; status: number }` and

```ts
export interface NetsuClient {
  getState(): Promise<Snapshot>
  startRun(spec: RunSpec): Promise<number>
  cancelRun(id: number): Promise<void>
  startHost(spec: HostSpec): Promise<void>
  stopHost(): Promise<void>
  /** Returns a function that closes the stream. */
  subscribe(handlers: { onEvent(e: ControlEvent): void; onResync(): void; onStatus(s: 'open' | 'reconnecting'): void }): () => void
}
export function createClient(options: { baseUrl?: string; token: string; fetch?: typeof fetch; EventSource?: typeof EventSource }): NetsuClient
```

- Produces, `reduce.ts`: `export function applyEvent(snapshot: Snapshot, event: ControlEvent): Snapshot` (pure, returns a new object).
- Produces, `format.ts`: `formatBits(bitsPerSecond: number): string` and `formatBytes(n: number): string`, matching `netsu-rs/src/format.rs` `format_bits`/`format_bytes` output for the same inputs.

- [ ] **Step 1: Scaffold.** Package `@netsu/web`, private. SvelteKit with `@sveltejs/adapter-static` (`fallback: 'index.html'`, `strict: true`), Svelte 5, `@tailwindcss/vite`, shadcn-svelte initialised with the `button`, `card`, `input`, `label`, `select`, `switch`, `table`, `badge` components, `valibot`, `vitest`. Use `~/ExtDev/space-lens/apps/web` (`package.json`, `svelte.config.js`, `vite.config.ts`) as the reference for versions and layout. `+layout.ts` exports `ssr = false` and `prerender = false`. The adapter writes to `apps/web/build`; the `build` script is `vite build && bun ../../scripts/copy-web-dist.ts`, where the new `scripts/copy-web-dist.ts` deletes `netsu-rs/web-dist` and copies `apps/web/build` into it. `vite.config.ts` proxies `/api` to `http://127.0.0.1:5280` in dev. Scripts: `dev`, `build`, `check` (`svelte-kit sync && svelte-check`), `test` (`vitest --run`). Run `bun install` at the root, then `bun audit --audit-level=low`. Expected: no findings.
- [ ] **Step 2: Write failing schema tests.** `schema.test.ts` reads the fixtures from `../../netsu-rs/tests/fixtures/control/` relative to the package root:

```ts
it('parses every event in events.json', () => { for (const e of events) expect(() => v.parse(ControlEventSchema, e)).not.toThrow() })
it('parses snapshot.json, run_spec.json, host_spec.json')
it('rejects an event with an unknown type', () => expect(() => v.parse(ControlEventSchema, { type: 'nope' })).toThrow())
```

- [ ] **Step 3:** Run `bun run --cwd apps/web test`. Expected: FAIL, schema missing. Implement `schema.ts` from the spec. Run again. Expected: PASS.
- [ ] **Step 4: Write failing reducer tests.** `reduce.test.ts`:

```ts
it('reproduces sequence.json', () => {
  const { initial, events, final } = sequence
  expect(events.reduce(applyEvent, initial)).toEqual(final)
})
it('does not mutate its input')            // deep-freeze initial, apply all events, no throw
it('keeps the newest 3600 run intervals')
```

  Implement `applyEvent` from the spec's table. Expected: PASS.
- [ ] **Step 5: Write failing client tests** with an injected `fetch` and a fake `EventSource`:

```ts
it('sends the bearer token on every request')
it('getState parses the body with SnapshotSchema and throws on a malformed body')
it('maps an error body to ApiError with code and status')         // 409 run_active
it('maps a non-JSON error response to ApiError code "http_error"')
it('subscribes to <baseUrl>/api/v1/events?token=<urlencoded token>')
it('calls onEvent for "control" events and onResync for "resync"')
it('skips a control event that fails schema parsing and calls onResync instead')
it('reports reconnecting on EventSource error and open on reopen, and calls onResync after a reopen')
```

  Implement `client.ts`. Expected: PASS.
- [ ] **Step 6:** `format.test.ts`: assert `formatBits` and `formatBytes` against at least five values each copied from the existing Rust tests in `netsu-rs/src/format.rs`. Implement. Run `bun run --cwd apps/web test` and `bun run --cwd apps/web check`. Expected: PASS, no type errors.
- [ ] **Step 7:** Commit: `feat(web-ui): scaffold SvelteKit app with typed API client and reducer`.

### Task 8: The page

**Files:**
- Create: `apps/web/src/lib/state/session.svelte.ts`, `apps/web/src/lib/state/token.ts` (+ test), `apps/web/src/lib/components/{RunPanel,HostPanel,HistoryTable,ThroughputChart,TokenGate,CopyButton}.svelte`, `apps/web/src/lib/chart.ts` (+ test)
- Modify: `apps/web/src/routes/+page.svelte`, `apps/web/src/routes/+layout.svelte`

**Interfaces:**
- Consumes: `createClient`, `applyEvent`, schema types, `formatBits`, `formatBytes`.
- Produces, `token.ts`: `takeToken(location: Location, history: History, storage: Storage): string | null` reads `?token=`, stores it under the key `netsu.token`, replaces the URL without the parameter, and otherwise returns the stored value; `clearToken(storage)`.
- Produces, `chart.ts`: `chartPath(intervals: Interval[], width: number, height: number): { path: string; maxBitsPerSecond: number }`. X is `interval.end` scaled to the last interval's `end`; Y is `bits_per_second` scaled to the maximum, with a floor of 1 so an all-zero series draws a flat line at the bottom instead of dividing by zero.
- Produces, `session.svelte.ts`: `createSession(client: NetsuClient)` returning an object with reactive `snapshot: Snapshot | null`, `status: 'loading' | 'open' | 'reconnecting' | 'unauthorized'`, `lastError: string | null`, and methods `startRun`, `cancelRun`, `startHost`, `stopHost`, `destroy`. It loads state, subscribes, applies events with `applyEvent`, and reloads state on `onResync`. An `ApiError` with status 401 sets `status = 'unauthorized'`. Any other `ApiError` sets `lastError` to its message.

- [ ] **Step 1: Write failing tests** for `token.ts` (reads and strips the parameter, keeps other parameters, falls back to storage, returns null when neither exists, survives a storage that throws) and `chart.ts` (empty input → empty path; one interval → a single move command; all-zero series → no `NaN` in the path; three known points → the exact expected path string for a 300 by 100 box).
- [ ] **Step 2:** Implement both. Run `bun run --cwd apps/web test`. Expected: PASS.
- [ ] **Step 3: Build the components** to the spec's "Web UI" section. Rules the spec leaves to this step:
  - `RunPanel` and `HostPanel` offer only `snapshot.transports` (the host list omits `udp`). Fields that do not apply to the chosen transport are not rendered: port is hidden for iroh and webrtc; bandwidth shows only for udp; signal URL only for webrtc. The target field's label is "Host" for tcp/udp/ws/quic, "Code or ticket" for iroh, "Room code" for webrtc.
  - Start is disabled while a run (or host) is active or the form is incomplete. A quic run shows the note "Server certificate is not verified."
  - The big number is the latest interval's rate via `formatBits`; before the first interval it reads "Connecting…".
  - After a run ends, the panel shows the newest history record if its id is the one this page started or saw running; a failed run shows its message in the destructive colour.
  - `HostPanel` shows `host_stop_reason` when the host is gone and the reason is set.
  - The header indicator reads "Live" or "Reconnecting…" from `status`.
  - `TokenGate` is shown for `unauthorized` or a null token; submitting stores the token and recreates the session.
  - `lastError` renders as a dismissible line above the cards.
  - Layout: Run and Host side by side from 900 px, stacked below; History full width underneath; no horizontal page scroll at 360 px.
  - Light and dark follow `prefers-color-scheme` through the shadcn-svelte theme tokens.
- [ ] **Step 4: Verify in the real app.** Run `bun run build:web`, then from `netsu-rs/`: `cargo run -- web --token dev`. In a browser at `http://127.0.0.1:5280/?token=dev` confirm, and record the result of each in the commit body:
  1. The token leaves the address bar and a reload stays signed in.
  2. Host tcp on port 5201 → the client command appears; run that command in a terminal → the host chart moves and "last test" fills in.
  3. With the host still up, Run tcp against `127.0.0.1` for 5 s → live number and chart, then a summary and a history row.
  4. Start a 30 s run, reload the page mid-run → the chart shows the intervals so far and keeps growing (Review Focus 3).
  5. Cancel a run → it ends as "cancelled"; start another immediately → it works.
  6. Open `http://127.0.0.1:5280/` in a private window → the token field, not the cards.
  7. Stop `netsu web` → the indicator reads "Reconnecting…"; start it again with the same token → it returns to "Live" with correct state.
- [ ] **Step 5:** Run `bun run --cwd apps/web check` and `bun run --cwd apps/web test`. Commit: `feat(web-ui): add run, host and history panels`.

### Task 9: Build, CI and release wiring

**Files:**
- Modify: `netsu-rs/Cargo.toml` (`include`), `.github/workflows/ci.yml`, `.github/workflows/publish.yml`, `skills/netsu/SKILL.md`, `docs/dependency-security-policy.md` (only if a new exception was needed, which Global Constraints forbid without stopping)

- [ ] **Step 1: Package contents.** From `netsu-rs/`, save `cargo package --list --allow-dirty` output to a scratch file. Replace `exclude = ["tests/", "/target"]` with an `include` list that keeps every currently listed path and adds `build.rs` and `web-dist/**`. Build the web UI, run `cargo package --list --allow-dirty` again and diff: the only additions are `build.rs` and `web-dist/...`, and nothing is removed. Then run `NETSU_REQUIRE_WEB_DIST=1 cargo publish --dry-run --allow-dirty`. Expected: it verifies. If `web-dist` files are missing from the list because git ignores them, stop and report; do not commit build output.
- [ ] **Step 2: `ci.yml`.** In the JavaScript job add `bun run --cwd apps/web check`, `bun run --cwd apps/web test` and `bun run build:web`. In the Rust job add `bun run build:web` before the first cargo step and set `NETSU_REQUIRE_WEB_DIST: "1"` for that job. Add one step `cargo clippy --locked --all-targets --no-default-features --features web -- -D warnings`.
- [ ] **Step 3: `publish.yml`.** In the crate-publish job and in every matrix entry of the release-binary job, install bun, run `bun install --frozen-lockfile` and `bun run build:web` before cargo runs, with `NETSU_REQUIRE_WEB_DIST: "1"`. Read how each matrix target is built first; if a target builds inside a container, confirm the repository directory (and so `netsu-rs/web-dist`) is mounted into it.
- [ ] **Step 4: Debug skill.** Add to `skills/netsu/SKILL.md` entries in that file's existing format (symptom, cause, read-only check, fix) under "Report and troubleshoot" for: the placeholder page ("netsu web UI was not built"); 401 or the token field after a restart (a new random token was generated; use `--token` or `NETSU_WEB_TOKEN`); the page not reachable from another machine (default listen address is loopback); "Reconnecting…" that never recovers behind a reverse proxy (the proxy buffers `text/event-stream`).
- [ ] **Step 5:** Run the Rust gates and `bun run test` at the root. Commit: `ci: build and embed the web UI in checks and releases`.

**Phase B is done when** a binary built with `NETSU_REQUIRE_WEB_DIST=1 cargo build --release` passes the seven checks of Task 8 Step 4.

---

# Phase C: the GPUI desktop app

Read `~/ExtDev/refyard/apps/desktop-gpui/README.md`, `src/main.rs`, `src/bridge.rs` and `src/app_state.rs` first. This app copies that structure. The first build compiles the whole GPUI stack and takes minutes.

### Task 10: Scaffold the app, the tokio bridge and the session store

**Files:**
- Create: `apps/desktop-gpui/Cargo.toml`, `apps/desktop-gpui/src/{main.rs,bridge.rs,store.rs,form.rs}`, `apps/desktop-gpui/.gitignore` (`/target`), `apps/desktop-gpui/README.md`

**Interfaces:**
- Consumes: `netsu::control::{Controller, ControlEvent, Snapshot, RunSpec, HostSpec, TransportKind, ControlError}`.
- Produces, `bridge.rs`: `pub struct HostRuntime` with `new() -> Result<Self, String>`, `handle(&self) -> tokio::runtime::Handle`, `spawn(&self, future)`.
- Produces, `store.rs`: `pub struct SessionStore { pub snapshot: Snapshot, pub last_error: Option<String>, controller: Controller }`, `pub enum StoreEvent { Changed }`, `impl EventEmitter<StoreEvent> for SessionStore`, and methods `new(controller, runtime: &HostRuntime, cx: &mut Context<Self>) -> Self`, `start_run(&mut self, spec: RunSpec, cx)`, `cancel_run(&mut self, cx)`, `start_host(&mut self, spec: HostSpec, cx)`, `stop_host(&mut self, cx)`. A `ControlError` from the controller is stored in `last_error` (its `message`) and emits `Changed`.
- Produces, `form.rs` (no GPUI types, so it is unit-testable): `pub struct RunForm { pub transport: TransportKind, pub target: String, pub port: String, pub duration_secs: String, pub parallel: String, pub reverse: bool, pub bandwidth: String, pub len: String, pub signal_url: String }` holding the raw text of each field (`Default`: tcp, port "5201", duration "10", parallel "1", the rest empty or false), `impl RunForm { pub fn to_spec(&self) -> Result<RunSpec, String>; pub fn shows_port(&self) -> bool; pub fn shows_bandwidth(&self) -> bool; pub fn shows_signal_url(&self) -> bool; pub fn target_label(&self) -> &'static str }`, and `pub struct HostForm { pub transport: TransportKind, pub port: String, pub signal_url: String }` with `to_spec(&self) -> Result<HostSpec, String>`, `shows_port` and `shows_signal_url`. `to_spec` parses the numeric fields (error text names the field, for example `"Port must be a number from 1 to 65535"`), treats blank optional fields as `None`, then calls `RunSpec::validate` and returns its message on failure.

- [ ] **Step 1: Manifest.** Own `[workspace]`, package `netsu-desktop-gpui`, binary `netsu-gpui`, edition 2021, `gpui-kit = "0.7"`, `netsu = { path = "../../netsu-rs", default-features = false, features = ["ws", "quic", "webrtc", "iroh"] }`, `tokio` (`rt-multi-thread`, `sync`, `time`), `smol = "2"`. Copy the header comment from refyard's manifest explaining why this is its own workspace. Confirm `bun install` at the repository root still succeeds with this directory present under `apps/`.
- [ ] **Step 2: Write failing `form.rs` tests:** defaults produce a valid tcp spec once a target is set; blank target → error; port `"abc"` → the port message above; iroh hides the port and labels the target "Code or ticket"; udp shows bandwidth; a blank bandwidth becomes `None`; `HostForm` never offers udp.
- [ ] **Step 3:** Run `cargo test` in `apps/desktop-gpui`. Expected: FAIL. Implement `form.rs`. Expected: PASS.
- [ ] **Step 4: Bridge and store.** `store.rs` seeds `snapshot` from `controller.snapshot()`. A task on the tokio runtime forwards `controller.subscribe()` into a `smol::channel::bounded::<Option<ControlEvent>>(1024)`, sending `None` when the broadcast receiver reports `Lagged`. A `cx.spawn` loop reads it: `Some(event)` → `snapshot.apply(&event)`; `None` → `snapshot = controller.snapshot()`; both emit `StoreEvent::Changed` and call `cx.notify()`. A closed channel sets `last_error = Some("event stream stopped".into())`. Controller calls are synchronous and are made directly from the store's methods.
- [ ] **Step 5: `main.rs`.** Build `HostRuntime` (exit 1 with `netsu-gpui: <message>` on failure), `Controller::new(runtime.handle())`, start the application with the kit's default assets, `init(cx)`, bind `cmd-q` to quit, call `controller.shutdown()` on quit, and open one window (1100 by 760, minimum 820 by 560, title "netsu") whose content is a placeholder root view that renders `snapshot.version` and the list of `snapshot.transports` from the store.
- [ ] **Step 6:** Run `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo run` in `apps/desktop-gpui`. Expected: tests pass and a window opens showing the version and transports. Commit: `feat(desktop): scaffold GPUI app with controller bridge and session store`.

### Task 11: Run, Host and History views

**Files:**
- Create: `apps/desktop-gpui/src/app_state.rs`, `apps/desktop-gpui/src/views/{mod,run_panel,host_panel,history,chart}.rs`, `apps/desktop-gpui/src/present.rs`
- Modify: `apps/desktop-gpui/src/main.rs`

**Interfaces:**
- Consumes: `SessionStore`, `StoreEvent`, `RunForm`, `HostForm`, `netsu::format::{format_bits, format_bytes}`.
- Produces, `present.rs` (no GPUI types): `pub fn run_headline(snapshot: &Snapshot) -> String` ("Connecting…" before the first interval, else the latest rate), `pub fn history_row(record: &RunRecord) -> HistoryRow { time, transport, target, direction, rate, outcome }`, `pub fn chart_points(intervals: &[Interval]) -> Vec<ChartPoint { seconds: f64, mbps: f64 }>`.

- [ ] **Step 1: Write failing `present.rs` tests:** headline before and after the first interval; a finished upload row uses the send rate and "Upload", a reverse run uses the receive rate and "Download"; a cancelled run's outcome is "Cancelled" and a failed one carries its message; `chart_points` converts bits per second to Mbit/s and uses `interval.end` as seconds.
- [ ] **Step 2:** Implement `present.rs`. Run `cargo test`. Expected: PASS.
- [ ] **Step 3: Build the views.** `AppState` is the root: it owns `Entity<SessionStore>` and the three child views, and holds the `Subscription`s (a dropped subscription unsubscribes, as refyard's `app_state.rs` notes). Each view subscribes to `StoreEvent::Changed` and re-renders. Layout and behaviour are the web page's (spec "Web UI" and Task 8 Step 3 rules): Run and Host side by side, History below; the same conditional fields through `RunForm`/`HostForm`; Start disabled while active; the quic note; `host_stop_reason`; `last_error` as a dismissible line. Use gpui-kit components (`button`, `input`, `select`, `switch`, `table`, `group_box`). The chart is `gpui_kit::component::chart::AreaChart` over `chart_points`, x = seconds, y = Mbit/s; look at `chart/area_chart.rs` in the `gpui-component` version that `gpui-kit 0.7` resolves to for the builder methods. The client command has a Copy button that writes to the clipboard through GPUI.
- [ ] **Step 4: Verify in the real app.** `cargo run --release` in `apps/desktop-gpui`, then confirm and record in the commit body:
  1. Host tcp on 5201 → the command appears and Copy puts it on the clipboard; running it in a terminal moves the host chart.
  2. Run tcp against `127.0.0.1` for 5 s → live number, chart, summary, history row.
  3. Cancel a 30 s run, then start a new one at once → it works.
  4. Host on a port already in use → the stop reason is shown and Start is enabled again.
  5. Switching transport hides and shows the right fields; an invalid port shows the field message and starts nothing.
  6. Quit with a host running → the process exits and the port is free (`lsof -i :5201` prints nothing).
- [ ] **Step 5:** Run `cargo test` and `cargo clippy --all-targets -- -D warnings`. Commit: `feat(desktop): add run, host and history views`.

### Task 12: Desktop docs and CI

**Files:**
- Modify: `apps/desktop-gpui/README.md`, `README.md`, `.github/workflows/ci.yml`

- [ ] **Step 1:** `apps/desktop-gpui/README.md`: what it is, `cargo run --release`, the macOS-only status, the layout of `src/`, and that it shares `netsu::control` with `netsu web`. Root `README.md`: a "Desktop app" section linking to it.
- [ ] **Step 2:** Add a `desktop-gpui` job to `ci.yml` on `macos-latest` that runs only when `apps/desktop-gpui/**` or `netsu-rs/src/control/**` changed, with `Swatinem/rust-cache@v2` keyed on `apps/desktop-gpui`, running `cargo test --locked` and `cargo clippy --locked --all-targets -- -D warnings` in `apps/desktop-gpui`. Commit `apps/desktop-gpui/Cargo.lock`.
- [ ] **Step 3:** Commit: `docs(desktop): document the GPUI app and add its CI job`.

---

## Final check before handing back

- [ ] From `netsu-rs/`: the Rust gates, then `cargo test` (the full suite), then `cargo audit` with the two existing ignores.
- [ ] At the root: `bun run test`, `bun audit --audit-level=low`.
- [ ] `git status` is clean, `netsu-rs/web-dist` is not tracked, and no version was bumped.
- [ ] Report: which tasks are done, the recorded results of Task 8 Step 4 and Task 11 Step 4, and anything that was stopped and reported instead of worked around.
