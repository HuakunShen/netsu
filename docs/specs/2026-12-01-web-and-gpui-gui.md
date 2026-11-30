# netsu GUI: `netsu web` remote control and a GPUI desktop app

Date: 2026-12-01. Status: design approved by the owner in chat; not yet implemented.

## Goal

Two graphical front-ends for netsu that share one control layer:

1. **`netsu web`**: start the CLI on a machine (typically a server), it hosts a web page.
   The page is a remote control. Every speed test runs in the `netsu` process that
   serves the page, never in the browser.
2. **GPUI desktop app**: a native window that runs tests in its own process.

Both let the user do the two things the TUI calls Host and Join:

- **Host**: start a netsu test server on this machine and show how another machine
  reaches it (address or code, plus the exact `netsu client ...` command to run there).
- **Run**: run a client test from this machine against another netsu or iperf3 server,
  with a live throughput chart and a result summary.

The other computer always runs netsu itself (CLI, TUI, its own `netsu web`, or the
desktop app) or iperf3. No test endpoint runs inside a browser.

## Out of scope for this version

- Browser-as-endpoint tests, a Tauri shell, a kunkun plugin, and a wasm build.
- The mux lab and the keyboard/mouse demo.
- QUIC with certificate files, WebRTC STUN overrides, iroh `--direct-only`.
- TLS for the web page, user accounts, persisted history.
- Refactoring the CLI or the TUI onto the new control layer (only two helpers move).
- Packaging the desktop app as a signed `.app`, and Windows/Linux desktop builds.

## Architecture

```
netsu-rs/src/control/      new library module, always compiled
  Controller               owns at most one client run and one hosted server
  ControlEvent             broadcast stream of everything that happens
  Snapshot                 current state; Snapshot::apply(event) is the one reducer

netsu-rs/src/web/          feature "web": axum HTTP API + SSE + embedded static files
  netsu web                CLI subcommand that serves it

apps/web/                  SvelteKit static SPA, built into netsu-rs/web-dist/
apps/desktop-gpui/         GPUI app, own cargo workspace, links netsu and calls Controller in-process
```

The web page talks only to the HTTP API. The desktop app talks only to `Controller`.
Neither front-end contains test logic.

## Control layer contract (`netsu::control`)

All serde types use `snake_case` field names. Enums that carry data use
`#[serde(tag = "type", rename_all = "snake_case")]`; plain enums use
`#[serde(rename_all = "snake_case")]`.

```rust
pub enum TransportKind { Tcp, Udp, Ws, Quic, Iroh, Webrtc }

pub struct RunSpec {
    pub transport: TransportKind,
    /// Host name or IP for tcp/udp/ws/quic; rendez-key code or ticket for iroh;
    /// room code for webrtc.
    pub target: String,
    #[serde(default = "5201")] pub port: u16,
    #[serde(default = "10")]   pub duration_secs: u32,
    #[serde(default = "1")]    pub parallel: u32,
    #[serde(default)]          pub reverse: bool,
    /// iperf3 syntax, for example "5M". Parsed with `format::parse_bandwidth`.
    #[serde(default)]          pub bandwidth: Option<String>,
    /// iperf3 syntax, for example "128K". Parsed with `format::parse_len`.
    #[serde(default)]          pub len: Option<String>,
    /// webrtc only. Defaults to `control::defaults::signal_url()`.
    #[serde(default)]          pub signal_url: Option<String>,
}

pub struct HostSpec {
    pub transport: TransportKind,          // Udp is rejected: a tcp host already serves UDP tests
    #[serde(default = "5201")] pub port: u16,   // ignored for iroh and webrtc
    #[serde(default)]          pub signal_url: Option<String>,
}

pub struct Interval { pub start: f64, pub end: f64, pub bytes: u64, pub bits_per_second: f64 }

pub struct UdpSummary { pub jitter_ms: f64, pub lost: u64, pub packets: u64, pub lost_percent: f64 }

pub struct RunSummary {
    pub duration_seconds: f64,
    pub sent_bytes: u64,
    pub received_bytes: u64,
    pub send_bits_per_second: f64,
    pub receive_bits_per_second: f64,
    pub udp: Option<UdpSummary>,
    /// `client::connection_json` output, or null.
    pub connection: serde_json::Value,
}

pub struct HostInfo {
    pub transport: TransportKind,
    pub port: Option<u16>,            // None for iroh and webrtc
    pub addresses: Vec<String>,       // active non-loopback IPv4s; empty for iroh and webrtc
    pub code: Option<String>,         // iroh rendez-key code, or webrtc room code
    pub ticket: Option<String>,       // iroh only
    pub client_command: String,       // the full `netsu client ...` line for the other machine
}

pub enum RunFailureKind { Cancelled, Error }

pub enum ControlEvent {
    RunStarted { id: u64, spec: RunSpec, started_at_ms: u64 },
    RunInterval { id: u64, interval: Interval },
    RunFinished { id: u64, summary: RunSummary },
    RunFailed { id: u64, kind: RunFailureKind, message: String },
    HostStarting { spec: HostSpec },
    HostListening { info: HostInfo },
    HostInterval { interval: Interval },
    HostTestComplete { duration_seconds: f64, bytes: u64, bits_per_second: f64 },
    /// `reason` is None when the user stopped it, Some when it failed to start,
    /// failed later, or a one-shot webrtc room was used up.
    HostStopped { reason: Option<String> },
}

pub enum RunOutcome { Finished { summary: RunSummary }, Failed { kind: RunFailureKind, message: String } }
pub struct RunRecord { pub id: u64, pub spec: RunSpec, pub started_at_ms: u64, pub outcome: RunOutcome }
pub struct ActiveRun { pub id: u64, pub spec: RunSpec, pub started_at_ms: u64, pub intervals: Vec<Interval> }
pub enum HostPhase { Starting, Listening }
pub struct HostTest { pub duration_seconds: f64, pub bytes: u64, pub bits_per_second: f64 }
pub struct HostState {
    pub spec: HostSpec, pub phase: HostPhase, pub info: Option<HostInfo>,
    pub intervals: Vec<Interval>, pub last_test: Option<HostTest>,
}

pub struct Snapshot {
    pub version: String,                  // netsu::VERSION
    pub transports: Vec<TransportKind>,   // compiled-in transports, in enum order
    pub run: Option<ActiveRun>,
    pub host: Option<HostState>,
    pub host_stop_reason: Option<String>,
    pub history: Vec<RunRecord>,          // newest first
}

pub enum ErrorCode { InvalidSpec, UnsupportedTransport, RunActive, HostActive, NotFound }
pub struct ControlError { pub code: ErrorCode, pub message: String }
```

### Limits

- `RunSpec.target`: trimmed, 1 to 2048 bytes, no control characters.
- `duration_secs`: 1 to 3600. `parallel`: 1 to 32.
- `ActiveRun.intervals` keeps the newest 3600. `HostState.intervals` keeps the newest 300.
- `Snapshot.history` keeps the newest 50.
- Event broadcast channel capacity: 1024.

### `Snapshot::apply(&mut self, event: &ControlEvent)`

| Event | Effect |
|---|---|
| `RunStarted` | `run = Some(ActiveRun { intervals: [] , .. })` |
| `RunInterval` | pushed onto `run.intervals` when `id` matches; otherwise ignored |
| `RunFinished`, `RunFailed` | `run = None` when `id` matches; a `RunRecord` is inserted at `history[0]` |
| `HostStarting` | `host = Some(HostState { phase: Starting, .. })`, `host_stop_reason = None` |
| `HostListening` | `host.phase = Listening`, `host.info = Some(info)` |
| `HostInterval` | pushed onto `host.intervals` |
| `HostTestComplete` | `host.last_test = Some(..)` |
| `HostStopped` | `host = None`, `host_stop_reason = reason` |

The controller keeps its own state with this function, the desktop app uses it directly,
and the web app re-implements it in TypeScript against the same fixture.

### `Controller`

```rust
#[derive(Clone)] pub struct Controller { /* Arc inner */ }

impl Controller {
    /// All work is spawned on `handle`, so every method is synchronous and callable
    /// from any thread, including a non-tokio UI thread.
    pub fn new(handle: tokio::runtime::Handle) -> Self;
    pub fn snapshot(&self) -> Snapshot;
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<ControlEvent>;
    /// Validates, emits `RunStarted`, and returns the id. Everything after that
    /// (resolving a code, connecting, intervals, the result) arrives as events.
    pub fn start_run(&self, spec: RunSpec) -> Result<u64, ControlError>;   // RunActive if one is running
    pub fn cancel_run(&self, id: u64) -> Result<(), ControlError>;        // NotFound if not the active run
    pub fn start_host(&self, spec: HostSpec) -> Result<(), ControlError>; // HostActive if one exists
    pub fn stop_host(&self) -> Result<(), ControlError>;                  // NotFound if none
}
```

Mapping to the existing library:

- `Udp` runs use `Transport::Tcp` with `ClientOptions.udp = true`.
- `Quic` runs use `QuicClientOptions { insecure: true, ca_path: None }`; `Quic` hosts use
  `QuicServerOptions { self_signed: true, .. }`.
- `Iroh` runs resolve `target` with `p2p::addr::resolve_ticket(target, rendezkey::DEFAULT_BASE_URL)`.
  `Iroh` hosts publish the ticket with `rendezkey::store(DEFAULT_BASE_URL, token_from_env(), ticket,
  ANON_MAX_TTL_SECS, ANON_MAX_READS)`; when that fails, `code` is None and the UI shows the ticket.
  This is the CLI's convention, so `netsu client --iroh <code>` works against a GUI host.
- `Webrtc` uses `WebRtcOptions::new(signal_url, stun_urls, false)` with
  `control::defaults::signal_url()` and `control::defaults::stun_urls()`.
- A cancelled run aborts its task, emits `RunFailed { kind: Cancelled, message: "cancelled" }`.
- A host's `ServerEvent`s become `HostInterval` and `HostTestComplete`. When
  `NetsuServer::wait_terminal` returns, the host stops with a reason.

## `netsu web`

```
netsu web [--listen <ADDR:PORT>] [--token <TOKEN>]
```

- `--listen` defaults to `127.0.0.1:5280`.
- `--token` falls back to the `NETSU_WEB_TOKEN` environment variable, then to 32 random
  hex characters generated at start.
- On start it prints one line per reachable URL: `netsu web: http://<host>:<port>/?token=<token>`.
  For a wildcard listen address it prints one line per active IPv4 address.
- It stops on Ctrl-C, stopping any hosted server and active run first.

### Security model

The page can make the machine open connections to arbitrary hosts and listen on ports,
so the API is never open:

- Every `/api/v1/*` request needs the token, as `Authorization: Bearer <token>` or as a
  `token` query parameter. Comparison is constant-time. A wrong or missing token gets 401.
- Static files need no token.
- The default listen address is loopback. Listening on other interfaces is an explicit choice.
- The page is plain HTTP. On an untrusted network the token can be read in transit; the
  README says to use an SSH tunnel or a TLS reverse proxy there.
- The API accepts no file paths.

### HTTP API

| Method and path | Body | Success | Errors |
|---|---|---|---|
| `GET /api/v1/state` | | 200 `Snapshot` | |
| `POST /api/v1/runs` | `RunSpec` | 201 `{ "id": <u64> }` | 400, 409 |
| `DELETE /api/v1/runs/{id}` | | 204 | 404 |
| `POST /api/v1/host` | `HostSpec` | 202 | 400, 409 |
| `DELETE /api/v1/host` | | 204 | 404 |
| `GET /api/v1/events` | | 200 `text/event-stream` | |

Error body: `{ "error": { "code": "<snake_case ErrorCode or unauthorized>", "message": "..." } }`.
Status mapping: `invalid_spec` and `unsupported_transport` 400, `unauthorized` 401,
`not_found` 404, `run_active` and `host_active` 409. A body that is not valid JSON for the
type is `invalid_spec`.

Event stream: each `ControlEvent` is sent as `event: control` with the JSON as `data`.
When the subscriber lagged behind the broadcast channel, the server sends `event: resync`
with empty data; the client then fetches `/api/v1/state` again. A keep-alive comment is
sent every 15 seconds.

### Static files

`netsu-rs/build.rs` embeds `netsu-rs/web-dist/` when it contains `index.html`; otherwise it
embeds one placeholder page that says the UI was not built and names `bun run build:web`.
When `NETSU_REQUIRE_WEB_DIST=1` is set and `web-dist/index.html` is missing, the build fails.
Release builds set that variable. Unknown non-API paths serve `index.html`.

## Web UI (`apps/web`)

SvelteKit with `adapter-static`, Svelte 5, Tailwind 4, shadcn-svelte components, valibot
for parsing every API response. One page:

- Header: "netsu", the server's version, and a connection indicator for the event stream.
- **Run a test** card: transport, target, port, duration, parallel, reverse, bandwidth
  (shown for UDP), signal URL (shown for WebRTC), Start. While running: Cancel, the current
  Mbit/s as a large number, and a live line chart of interval throughput. After: the
  summary (send and receive rate, bytes, UDP jitter and loss, connection details).
- **Host a test** card: transport, port, signal URL (WebRTC), Start. While hosting: Stop,
  addresses, code or ticket, the client command with a copy button, the incoming
  throughput chart, and the last completed test.
- **History** table: time, transport, target, direction, rate, outcome.

Only transports listed in `Snapshot.transports` are offered. The token is read from the
`token` query parameter on first load, kept in `sessionStorage`, and removed from the
address bar. Without a token, or after a 401, the page shows a token field instead of the
cards. The API base URL is a parameter of the client (default: same origin).

The chart is a hand-written SVG component; no chart library.

## Desktop app (`apps/desktop-gpui`)

Follows `~/ExtDev/refyard/apps/desktop-gpui`: its own cargo workspace, `gpui-kit = "0.7"`,
one owned multi-thread tokio runtime, results bridged to GPUI over `smol` channels.
It depends on `netsu` by path with `default-features = false` and
`features = ["ws", "quic", "webrtc", "iroh"]`.

One window, 1100 by 760, titled "netsu", with the same three areas as the web page (Run,
Host, History) and the same fields. The chart uses `gpui_kit::component::chart`.
macOS is the supported platform for this version. Run with `cargo run --release`.
