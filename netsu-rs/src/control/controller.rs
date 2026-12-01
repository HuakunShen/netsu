//! `Controller` owns at most one client run (and, in the next task, one hosted
//! server) and publishes everything that happens as a [`ControlEvent`] stream.
//! Every method is synchronous and callable from any thread — including a
//! non-tokio UI thread — because all work is spawned on a caller-supplied
//! [`tokio::runtime::Handle`].

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::{broadcast, oneshot};
use tokio::task::AbortHandle;

use crate::client::{ClientOptions, TestResult, Transport, run_client};
use crate::control::defaults;
use crate::control::hint::{active_ipv4s, client_command_line};
use crate::control::snapshot::Snapshot;
use crate::control::types::{
    ControlError, ControlEvent, ErrorCode, HostInfo, HostSpec, Interval, RunFailureKind, RunSpec,
    RunSummary, TransportKind,
};
use crate::format::{parse_bandwidth, parse_len};
use crate::server::{NetsuServer, ServerEvent, ServerOptions, ServerReporter, start_server};
use crate::stats::IntervalReport;

/// Capacity of the event broadcast channel. A subscriber further behind than
/// this receives `Lagged` and must resync from `snapshot()`.
pub const EVENT_CAPACITY: usize = 1024;

struct State {
    snapshot: Snapshot,
    next_id: u64,
    /// The active run's id and abort handle.
    run_task: Option<(u64, AbortHandle)>,
    /// The hosted server's stop signal and abort handle.
    host_task: Option<HostHandle>,
}

struct HostHandle {
    stop: Option<oneshot::Sender<()>>,
    abort: AbortHandle,
}

impl State {
    fn run_is_active(&self, id: u64) -> bool {
        matches!(self.run_task, Some((active, _)) if active == id)
    }
}

struct Inner {
    state: Mutex<State>,
    events: broadcast::Sender<ControlEvent>,
    handle: tokio::runtime::Handle,
}

/// Cheaply cloneable handle to the shared control state.
#[derive(Clone)]
pub struct Controller {
    inner: Arc<Inner>,
}

impl Controller {
    /// `handle` runs every spawned task; the controller itself never blocks on
    /// it, so it can be constructed from a GUI thread.
    pub fn new(handle: tokio::runtime::Handle) -> Self {
        let (events, _) = broadcast::channel(EVENT_CAPACITY);
        Controller {
            inner: Arc::new(Inner {
                state: Mutex::new(State {
                    snapshot: Snapshot::new(),
                    next_id: 0,
                    run_task: None,
                    host_task: None,
                }),
                events,
                handle,
            }),
        }
    }

    /// The current state, reduced from every event so far.
    pub fn snapshot(&self) -> Snapshot {
        self.lock().snapshot.clone()
    }

    /// A stream of every event emitted from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<ControlEvent> {
        self.inner.events.subscribe()
    }

    /// Validates, emits `RunStarted`, and returns the id. Everything after that
    /// (resolving a code, connecting, intervals, the result) arrives as events.
    pub fn start_run(&self, spec: RunSpec) -> Result<u64, ControlError> {
        spec.validate()?;
        let mut state = self.lock();
        if state.run_task.is_some() {
            return Err(ControlError::new(
                ErrorCode::RunActive,
                "a run is already active",
            ));
        }
        state.next_id += 1;
        let id = state.next_id;
        apply_and_send(
            &mut state,
            &self.inner.events,
            ControlEvent::RunStarted {
                id,
                spec: spec.clone(),
                started_at_ms: now_ms(),
            },
        );
        let controller = self.clone();
        let task = self
            .inner
            .handle
            .spawn(async move { controller.execute_run(id, spec).await });
        state.run_task = Some((id, task.abort_handle()));
        Ok(id)
    }

    /// Cancels the active run. Its task is aborted, closing every socket it
    /// opened, and the run ends as `RunFailed { kind: Cancelled }`.
    pub fn cancel_run(&self, id: u64) -> Result<(), ControlError> {
        let mut state = self.lock();
        match state.run_task.take() {
            Some((active, handle)) if active == id => {
                handle.abort();
                apply_and_send(
                    &mut state,
                    &self.inner.events,
                    ControlEvent::RunFailed {
                        id,
                        kind: RunFailureKind::Cancelled,
                        message: "cancelled".into(),
                    },
                );
                Ok(())
            }
            Some((active, handle)) => {
                state.run_task = Some((active, handle));
                Err(not_found("that run is not active"))
            }
            None => Err(not_found("no run is active")),
        }
    }

    /// Validates, emits `HostStarting`, and spawns the hosted server. The
    /// listening information, per-test throughput and the eventual stop all
    /// arrive as events.
    pub fn start_host(&self, spec: HostSpec) -> Result<(), ControlError> {
        spec.validate()?;
        let mut state = self.lock();
        if state.host_task.is_some() {
            return Err(ControlError::new(
                ErrorCode::HostActive,
                "a host is already active",
            ));
        }
        apply_and_send(
            &mut state,
            &self.inner.events,
            ControlEvent::HostStarting { spec: spec.clone() },
        );
        let (stop, stop_rx) = oneshot::channel();
        let controller = self.clone();
        let task = self
            .inner
            .handle
            .spawn(async move { controller.execute_host(spec, stop_rx).await });
        state.host_task = Some(HostHandle {
            stop: Some(stop),
            abort: task.abort_handle(),
        });
        Ok(())
    }

    /// Stops the hosted server. `HostStopped { reason: None }` follows once the
    /// port is released.
    pub fn stop_host(&self) -> Result<(), ControlError> {
        let mut state = self.lock();
        let Some(host) = state.host_task.as_mut() else {
            return Err(not_found("no host is active"));
        };
        let Some(stop) = host.stop.take() else {
            return Err(not_found("the host is already stopping"));
        };
        let _ = stop.send(());
        Ok(())
    }

    /// Cancels the active run and stops the hosted server, for `netsu web` on
    /// Ctrl-C and the desktop app on quit.
    pub fn shutdown(&self) {
        let mut state = self.lock();
        if let Some((id, handle)) = state.run_task.take() {
            handle.abort();
            apply_and_send(
                &mut state,
                &self.inner.events,
                ControlEvent::RunFailed {
                    id,
                    kind: RunFailureKind::Cancelled,
                    message: "cancelled".into(),
                },
            );
        }
        if let Some(host) = state.host_task.take() {
            if let Some(stop) = host.stop {
                let _ = stop.send(());
            }
            host.abort.abort();
            apply_and_send(
                &mut state,
                &self.inner.events,
                ControlEvent::HostStopped { reason: None },
            );
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Emits one interval for the run, ignoring it once that run is no longer
    /// active (cancelled, finished, or superseded).
    fn emit_interval(&self, id: u64, interval: Interval) {
        let mut state = self.lock();
        if !state.run_is_active(id) {
            return;
        }
        apply_and_send(
            &mut state,
            &self.inner.events,
            ControlEvent::RunInterval { id, interval },
        );
    }

    /// Emits a terminal run event exactly once, and only for the active run.
    /// A cancelled run's task may still reach here after the abort; the id
    /// check makes that a no-op.
    fn finish_run(&self, id: u64, event: ControlEvent) {
        let mut state = self.lock();
        if !state.run_is_active(id) {
            return;
        }
        state.run_task = None;
        apply_and_send(&mut state, &self.inner.events, event);
    }

    async fn execute_run(&self, id: u64, spec: RunSpec) {
        let controller = self.clone();
        let on_interval: Box<dyn FnMut(IntervalReport) + Send> = Box::new(move |report| {
            controller.emit_interval(id, Interval::from(report));
        });
        match run_spec(&spec, on_interval).await {
            Ok(result) => self.finish_run(
                id,
                ControlEvent::RunFinished {
                    id,
                    summary: RunSummary::from(&result),
                },
            ),
            Err(error) => self.finish_run(
                id,
                ControlEvent::RunFailed {
                    id,
                    kind: RunFailureKind::Error,
                    message: format!("{error:#}"),
                },
            ),
        }
    }

    /// Emits one interval of an incoming test, ignoring anything that arrives
    /// after the host stopped.
    fn emit_host_interval(&self, interval: Interval) {
        let mut state = self.lock();
        if state.host_task.is_none() {
            return;
        }
        apply_and_send(
            &mut state,
            &self.inner.events,
            ControlEvent::HostInterval { interval },
        );
    }

    fn emit_host_complete(&self, duration_seconds: f64, bytes: u64, bits_per_second: f64) {
        let mut state = self.lock();
        if state.host_task.is_none() {
            return;
        }
        apply_and_send(
            &mut state,
            &self.inner.events,
            ControlEvent::HostTestComplete {
                duration_seconds,
                bytes,
                bits_per_second,
            },
        );
    }

    /// Ends the hosted server exactly once and frees the slot.
    fn finish_host(&self, reason: Option<String>) {
        let mut state = self.lock();
        state.host_task = None;
        apply_and_send(
            &mut state,
            &self.inner.events,
            ControlEvent::HostStopped { reason },
        );
    }

    async fn execute_host(&self, spec: HostSpec, mut stop: oneshot::Receiver<()>) {
        let controller = self.clone();
        let reporter: ServerReporter = Arc::new(move |event| match event {
            ServerEvent::Interval(report) => {
                controller.emit_host_interval(Interval::from(&report));
            }
            ServerEvent::Complete {
                duration_seconds,
                bytes,
                bits_per_second,
            } => controller.emit_host_complete(duration_seconds, bytes, bits_per_second),
        });

        let options = match host_options(&spec, reporter) {
            Ok(options) => options,
            Err(error) => {
                self.finish_host(Some(format!("{error:#}")));
                return;
            }
        };
        let mut server = match start_server(options).await {
            Ok(server) => server,
            Err(error) => {
                self.finish_host(Some(format!("{error:#}")));
                return;
            }
        };

        let info = build_host_info(&spec, &server).await;
        let announced = {
            let mut state = self.lock();
            if state.host_task.is_none() {
                false
            } else {
                apply_and_send(
                    &mut state,
                    &self.inner.events,
                    ControlEvent::HostListening { info },
                );
                true
            }
        };
        if !announced {
            // A stop raced the bind; do not advertise a server that is already
            // on its way out.
            server.close().await;
            return;
        }

        // A WebRTC room is one-shot, so its terminal session result also ends
        // the host. Every other transport serves until stopped.
        let reason = if spec.transport == TransportKind::Webrtc {
            tokio::select! {
                _ = &mut stop => None,
                terminal = server.wait_terminal() => match terminal {
                    Some(Err(error)) => Some(format!("{error:#}")),
                    _ => None,
                },
            }
        } else {
            let _ = stop.await;
            None
        };

        server.close().await;
        self.finish_host(reason);
    }
}

fn not_found(message: &str) -> ControlError {
    ControlError::new(ErrorCode::NotFound, message)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn apply_and_send(
    state: &mut State,
    events: &broadcast::Sender<ControlEvent>,
    event: ControlEvent,
) {
    state.snapshot.apply(&event);
    let _ = events.send(event);
}

/// Translate a [`RunSpec`] into the library's client options and run it.
async fn run_spec(
    spec: &RunSpec,
    on_interval: Box<dyn FnMut(IntervalReport) + Send>,
) -> anyhow::Result<TestResult> {
    #[allow(unused_mut)]
    let mut options = ClientOptions {
        port: spec.port,
        transport: client_transport(spec.transport),
        udp: spec.transport == crate::control::types::TransportKind::Udp,
        reverse: spec.reverse,
        duration: spec.duration_secs,
        parallel: spec.parallel,
        len: spec.len.as_deref().map(parse_len).transpose()?,
        bandwidth: spec.bandwidth.as_deref().map(parse_bandwidth).transpose()?,
        interface: spec.interface.clone(),
        ..ClientOptions::default()
    };

    #[cfg(feature = "quic")]
    if spec.transport == crate::control::types::TransportKind::Quic {
        options.quic = Some(crate::client::QuicClientOptions {
            insecure: true,
            ca_path: None,
        });
    }

    #[cfg(feature = "webrtc")]
    if spec.transport == crate::control::types::TransportKind::Webrtc {
        let signal_url = spec.signal_url.clone().unwrap_or_else(defaults::signal_url);
        options.webrtc = Some(crate::transport::webrtc::WebRtcOptions::new(
            &signal_url,
            defaults::stun_urls(),
            false,
        )?);
    }

    let target = resolve_target(spec).await?;
    Ok(run_client(&target, options, Some(on_interval)).await?)
}

fn client_transport(kind: TransportKind) -> Transport {
    match kind {
        TransportKind::Tcp | TransportKind::Udp => Transport::Tcp,
        #[cfg(feature = "ws")]
        TransportKind::Ws => Transport::Ws,
        #[cfg(feature = "quic")]
        TransportKind::Quic => Transport::Quic,
        #[cfg(feature = "iroh")]
        TransportKind::Iroh => Transport::Iroh,
        #[cfg(feature = "webrtc")]
        TransportKind::Webrtc => Transport::WebRtc,
        // Validation rejects a transport that is not compiled in, so these
        // arms are unreachable; mapping them to TCP keeps the match total on
        // a `--no-default-features` build.
        #[allow(unreachable_patterns)]
        other => {
            debug_assert!(false, "uncompiled transport reached run_spec: {other}");
            Transport::Tcp
        }
    }
}

async fn resolve_target(spec: &RunSpec) -> anyhow::Result<String> {
    #[cfg(feature = "iroh")]
    if spec.transport == crate::control::types::TransportKind::Iroh {
        use crate::p2p::{addr, rendezkey};
        return addr::resolve_ticket(&spec.target, rendezkey::DEFAULT_BASE_URL)
            .await
            .map_err(|error| anyhow::anyhow!("{error:#}"));
    }
    Ok(spec.target.trim().to_string())
}

/// Translate a [`HostSpec`] into the library's server options, wiring the
/// per-test reporter that becomes `HostInterval`/`HostTestComplete`.
fn host_options(spec: &HostSpec, reporter: ServerReporter) -> anyhow::Result<ServerOptions> {
    #[allow(unused_mut)]
    let mut options = ServerOptions {
        port: spec.port,
        transport: client_transport(spec.transport),
        on_event: Some(reporter),
        ..ServerOptions::default()
    };
    #[cfg(feature = "quic")]
    if spec.transport == TransportKind::Quic {
        options.quic = Some(crate::server::QuicServerOptions {
            self_signed: true,
            cert_path: None,
            key_path: None,
        });
    }
    #[cfg(feature = "webrtc")]
    if spec.transport == TransportKind::Webrtc {
        let signal_url = spec.signal_url.clone().unwrap_or_else(defaults::signal_url);
        options.webrtc = Some(crate::transport::webrtc::WebRtcOptions::new(
            &signal_url,
            defaults::stun_urls(),
            false,
        )?);
    }
    Ok(options)
}

/// What a peer needs to reach the running server, and the exact command to
/// paste there.
async fn build_host_info(spec: &HostSpec, server: &NetsuServer) -> HostInfo {
    match spec.transport {
        TransportKind::Iroh => {
            let ticket = server.endpoint_ticket.clone().unwrap_or_default();
            let code = publish_iroh_code(&ticket).await;
            let peer = code.clone().unwrap_or_else(|| ticket.clone());
            HostInfo {
                transport: TransportKind::Iroh,
                port: None,
                addresses: Vec::new(),
                code,
                ticket: Some(ticket),
                client_command: client_command_line("iroh", 0, &peer, None, None, None),
            }
        }
        TransportKind::Webrtc => {
            let code = server.endpoint_ticket.clone().unwrap_or_default();
            let signal_url = spec.signal_url.clone().unwrap_or_else(defaults::signal_url);
            HostInfo {
                transport: TransportKind::Webrtc,
                port: None,
                addresses: Vec::new(),
                code: Some(code.clone()),
                ticket: None,
                client_command: webrtc_host_command(&signal_url, &code),
            }
        }
        transport => {
            let addresses = active_ipv4s();
            let peer = addresses
                .first()
                .cloned()
                .unwrap_or_else(|| "<server-ip>".into());
            // GUI-hosted QUIC always uses an ephemeral self-signed certificate.
            let quic_trust = (transport == TransportKind::Quic).then_some("--quic-insecure");
            HostInfo {
                transport,
                port: Some(server.port),
                addresses,
                code: None,
                ticket: None,
                client_command: client_command_line(
                    transport.as_str(),
                    server.port,
                    &peer,
                    quic_trust,
                    None,
                    None,
                ),
            }
        }
    }
}

/// The `netsu client --webrtc ...` line for a hosted room, including the STUN
/// arguments the host itself is using (a peer with the same list can connect).
fn webrtc_host_command(signal_url: &str, code: &str) -> String {
    let command = client_command_line("webrtc", 0, code, None, Some(signal_url), None);
    #[cfg(feature = "webrtc")]
    let command = format!(
        "{command}{}",
        crate::control::hint::webrtc_stun_args(&defaults::stun_urls())
    );
    command
}

/// Best-effort rendez-key publication, so `netsu client --iroh <code>` works
/// against a GUI host. `None` means the ticket must be shared directly.
async fn publish_iroh_code(ticket: &str) -> Option<String> {
    #[cfg(feature = "iroh")]
    {
        use crate::p2p::rendezkey;
        let token = rendezkey::token_from_env();
        return rendezkey::store(
            rendezkey::DEFAULT_BASE_URL,
            token.as_deref(),
            ticket,
            rendezkey::ANON_MAX_TTL_SECS,
            rendezkey::ANON_MAX_READS,
        )
        .await
        .ok();
    }
    #[cfg(not(feature = "iroh"))]
    {
        let _ = ticket;
        None
    }
}

#[cfg(all(test, feature = "webrtc"))]
mod tests {
    use super::*;

    #[test]
    fn signal_url_with_shell_metacharacters_is_quoted_in_client_command() {
        let signal = "https://example.com/v1/signal?a=b&c=$(id)";
        let command = webrtc_host_command(signal, "ABCD-1234");
        assert!(
            command.contains("'https://example.com/v1/signal?a=b&c=$(id)'"),
            "signal URL is single-quoted: {command}"
        );
        assert!(command.starts_with("netsu client --webrtc ABCD-1234 --signal-url "));
        assert!(command.contains(" --stun stun:stun.cloudflare.com:3478"));
    }
}
