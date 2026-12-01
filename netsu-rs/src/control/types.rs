//! The control contract: every type a front-end exchanges with the control
//! layer, plus validation. Field names and limits are fixed by
//! `docs/specs/2026-12-01-web-and-gpui-gui.md`; the web UI's TypeScript schema
//! and reducer mirror these definitions and are tested against the same
//! fixtures (`tests/fixtures/control/`).

use serde::{Deserialize, Serialize};

use crate::client::TestResult;
use crate::format::{parse_bandwidth, parse_len};
use crate::stats::IntervalReport;

/// Longest accepted `target`, in bytes.
pub const MAX_TARGET_BYTES: usize = 2048;
/// Shortest and longest accepted run duration, in seconds.
pub const MIN_DURATION_SECS: u32 = 1;
pub const MAX_DURATION_SECS: u32 = 3600;
/// Shortest and longest accepted parallel stream count.
pub const MIN_PARALLEL: u32 = 1;
pub const MAX_PARALLEL: u32 = 32;

/// A transport a run or host can use. Mirrors `client::Transport`, but stays
/// representable even when its feature is not compiled in, so a front-end can
/// name it and receive `unsupported_transport` instead of a parse error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransportKind {
    Tcp,
    Udp,
    Ws,
    Quic,
    Iroh,
    Webrtc,
}

impl TransportKind {
    /// Every transport compiled into this build, in enum order. `Tcp` and `Udp`
    /// are always present: UDP tests ride the TCP control channel.
    pub fn compiled() -> Vec<TransportKind> {
        #[allow(unused_mut)]
        let mut kinds = vec![TransportKind::Tcp, TransportKind::Udp];
        #[cfg(feature = "ws")]
        kinds.push(TransportKind::Ws);
        #[cfg(feature = "quic")]
        kinds.push(TransportKind::Quic);
        #[cfg(feature = "iroh")]
        kinds.push(TransportKind::Iroh);
        #[cfg(feature = "webrtc")]
        kinds.push(TransportKind::Webrtc);
        kinds
    }

    /// Whether this build can run this transport.
    pub fn is_compiled(self) -> bool {
        TransportKind::compiled().contains(&self)
    }

    /// The lowercase name used in client commands and messages.
    pub fn as_str(self) -> &'static str {
        match self {
            TransportKind::Tcp => "tcp",
            TransportKind::Udp => "udp",
            TransportKind::Ws => "ws",
            TransportKind::Quic => "quic",
            TransportKind::Iroh => "iroh",
            TransportKind::Webrtc => "webrtc",
        }
    }

    /// Whether a peer is addressed by a code/ticket rather than host:port.
    pub fn is_code_addressed(self) -> bool {
        matches!(self, TransportKind::Iroh | TransportKind::Webrtc)
    }
}

impl std::fmt::Display for TransportKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

fn default_port() -> u16 {
    5201
}

fn default_duration() -> u32 {
    10
}

fn default_parallel() -> u32 {
    1
}

/// One client test request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunSpec {
    pub transport: TransportKind,
    /// Host name or IP for tcp/udp/ws/quic; rendez-key code or ticket for iroh;
    /// room code for webrtc.
    pub target: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_duration")]
    pub duration_secs: u32,
    #[serde(default = "default_parallel")]
    pub parallel: u32,
    #[serde(default)]
    pub reverse: bool,
    /// iperf3 syntax, for example `"5M"`. Parsed with
    /// [`crate::format::parse_bandwidth`].
    #[serde(default)]
    pub bandwidth: Option<String>,
    /// iperf3 syntax, for example `"128K"`. Parsed with
    /// [`crate::format::parse_len`].
    #[serde(default)]
    pub len: Option<String>,
    /// webrtc only. Defaults to [`super::defaults::signal_url`].
    #[serde(default)]
    pub signal_url: Option<String>,
    /// Network interface to run over, for example `en7`. `None` lets the OS pick the route.
    /// Not supported by iroh or webrtc. See [`crate::transport::iface`].
    #[serde(default)]
    pub interface: Option<String>,
}

impl RunSpec {
    /// Rejects a spec the control layer cannot execute, before any I/O.
    pub fn validate(&self) -> Result<(), ControlError> {
        validate_target(&self.target)?;
        if let Some(name) = &self.interface {
            if name.trim().is_empty() {
                return Err(ControlError::invalid_spec("interface name is empty"));
            }
            if matches!(self.transport, TransportKind::Iroh | TransportKind::Webrtc) {
                return Err(ControlError::invalid_spec(
                    "interface selection is not supported for iroh or webrtc",
                ));
            }
        }
        if !(MIN_DURATION_SECS..=MAX_DURATION_SECS).contains(&self.duration_secs) {
            return Err(ControlError::invalid_spec(format!(
                "duration must be {MIN_DURATION_SECS} to {MAX_DURATION_SECS} seconds"
            )));
        }
        if !(MIN_PARALLEL..=MAX_PARALLEL).contains(&self.parallel) {
            return Err(ControlError::invalid_spec(format!(
                "parallel must be {MIN_PARALLEL} to {MAX_PARALLEL}"
            )));
        }
        if let Some(value) = &self.bandwidth {
            parse_bandwidth(value).map_err(|error| {
                ControlError::invalid_spec(format!("invalid bandwidth: {error}"))
            })?;
        }
        if let Some(value) = &self.len {
            parse_len(value)
                .map_err(|error| ControlError::invalid_spec(format!("invalid len: {error}")))?;
        }
        require_compiled(self.transport)
    }
}

/// One hosted-server request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostSpec {
    /// `Udp` is rejected: a TCP host already serves UDP tests.
    pub transport: TransportKind,
    /// Ignored for iroh and webrtc.
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub signal_url: Option<String>,
}

impl HostSpec {
    /// Rejects a spec the control layer cannot host, before any I/O.
    pub fn validate(&self) -> Result<(), ControlError> {
        if self.transport == TransportKind::Udp {
            return Err(ControlError::invalid_spec(
                "a tcp host already serves UDP tests; host tcp instead of udp".to_string(),
            ));
        }
        require_compiled(self.transport)
    }
}

fn validate_target(target: &str) -> Result<(), ControlError> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err(ControlError::invalid_spec("target is empty".to_string()));
    }
    if trimmed.len() > MAX_TARGET_BYTES {
        return Err(ControlError::invalid_spec(format!(
            "target is longer than {MAX_TARGET_BYTES} bytes"
        )));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(ControlError::invalid_spec(
            "target contains control characters".to_string(),
        ));
    }
    Ok(())
}

fn require_compiled(transport: TransportKind) -> Result<(), ControlError> {
    if transport.is_compiled() {
        return Ok(());
    }
    Err(ControlError::new(
        ErrorCode::UnsupportedTransport,
        format!("{transport} support is not compiled in"),
    ))
}

/// One reporting interval of throughput.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Interval {
    pub start: f64,
    pub end: f64,
    pub bytes: u64,
    pub bits_per_second: f64,
}

impl From<&IntervalReport> for Interval {
    fn from(report: &IntervalReport) -> Self {
        Interval {
            start: report.start,
            end: report.end,
            bytes: report.bytes,
            bits_per_second: report.bits_per_second,
        }
    }
}

impl From<IntervalReport> for Interval {
    fn from(report: IntervalReport) -> Self {
        Interval::from(&report)
    }
}

/// UDP-only loss and jitter summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UdpSummary {
    pub jitter_ms: f64,
    pub lost: u64,
    pub packets: u64,
    pub lost_percent: f64,
}

/// A finished run's totals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunSummary {
    pub duration_seconds: f64,
    pub sent_bytes: u64,
    pub received_bytes: u64,
    pub send_bits_per_second: f64,
    pub receive_bits_per_second: f64,
    pub udp: Option<UdpSummary>,
    /// [`crate::client::connection_json`] output, or null.
    pub connection: serde_json::Value,
}

impl From<&TestResult> for RunSummary {
    fn from(result: &TestResult) -> Self {
        RunSummary {
            duration_seconds: result.duration_seconds,
            sent_bytes: result.sent_bytes,
            received_bytes: result.received_bytes,
            send_bits_per_second: result.send_bits_per_second,
            receive_bits_per_second: result.receive_bits_per_second,
            udp: result.udp_stats.as_ref().map(|stats| UdpSummary {
                jitter_ms: stats.jitter_secs * 1000.0,
                lost: stats.lost,
                packets: stats.packets,
                lost_percent: stats.lost_percent,
            }),
            connection: result
                .connection
                .as_ref()
                .map(crate::client::connection_json)
                .unwrap_or(serde_json::Value::Null),
        }
    }
}

/// Everything a peer needs to reach a hosted server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostInfo {
    pub transport: TransportKind,
    /// `None` for iroh and webrtc.
    pub port: Option<u16>,
    /// Active non-loopback IPv4 addresses; empty for iroh and webrtc.
    pub addresses: Vec<String>,
    /// iroh rendez-key code, or webrtc room code.
    pub code: Option<String>,
    /// iroh only.
    pub ticket: Option<String>,
    /// The full `netsu client ...` line for the other machine.
    pub client_command: String,
}

/// Why a run ended without a summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunFailureKind {
    Cancelled,
    Error,
}

/// One thing that happened in the control layer. `snapshot::Snapshot::apply`
/// is the single reducer over this stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlEvent {
    RunStarted {
        id: u64,
        spec: RunSpec,
        started_at_ms: u64,
    },
    RunInterval {
        id: u64,
        interval: Interval,
    },
    RunFinished {
        id: u64,
        summary: RunSummary,
    },
    RunFailed {
        id: u64,
        kind: RunFailureKind,
        message: String,
    },
    HostStarting {
        spec: HostSpec,
    },
    HostListening {
        info: HostInfo,
    },
    HostInterval {
        interval: Interval,
    },
    HostTestComplete {
        duration_seconds: f64,
        bytes: u64,
        bits_per_second: f64,
    },
    /// `reason` is `None` when the user stopped it, `Some` when it failed to
    /// start, failed later, or a one-shot webrtc room was used up.
    HostStopped {
        reason: Option<String>,
    },
}

/// A finished or failed run, as kept in `Snapshot::history`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RunOutcome {
    Finished {
        summary: RunSummary,
    },
    Failed {
        kind: RunFailureKind,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    pub id: u64,
    pub spec: RunSpec,
    pub started_at_ms: u64,
    pub outcome: RunOutcome,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveRun {
    pub id: u64,
    pub spec: RunSpec,
    pub started_at_ms: u64,
    pub intervals: Vec<Interval>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostPhase {
    Starting,
    Listening,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostTest {
    pub duration_seconds: f64,
    pub bytes: u64,
    pub bits_per_second: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostState {
    pub spec: HostSpec,
    pub phase: HostPhase,
    pub info: Option<HostInfo>,
    pub intervals: Vec<Interval>,
    pub last_test: Option<HostTest>,
}

/// Stable machine-readable failure codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidSpec,
    UnsupportedTransport,
    RunActive,
    HostActive,
    NotFound,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::InvalidSpec => "invalid_spec",
            ErrorCode::UnsupportedTransport => "unsupported_transport",
            ErrorCode::RunActive => "run_active",
            ErrorCode::HostActive => "host_active",
            ErrorCode::NotFound => "not_found",
        }
    }
}

/// A rejected control request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControlError {
    pub code: ErrorCode,
    pub message: String,
}

impl ControlError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        ControlError {
            code,
            message: message.into(),
        }
    }

    pub fn invalid_spec(message: impl Into<String>) -> Self {
        ControlError::new(ErrorCode::InvalidSpec, message)
    }
}

impl std::fmt::Display for ControlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ControlError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_run() -> RunSpec {
        RunSpec {
            transport: TransportKind::Tcp,
            target: "10.0.0.2".into(),
            port: 5201,
            duration_secs: 10,
            parallel: 1,
            reverse: false,
            bandwidth: None,
            len: None,
            signal_url: None,
            interface: None,
        }
    }

    #[test]
    fn interface_is_accepted_for_socket_transports_and_refused_otherwise() {
        let mut spec = sample_run();
        spec.interface = Some("en7".into());
        assert!(spec.validate().is_ok());
        spec.transport = TransportKind::Udp;
        assert!(spec.validate().is_ok());
        spec.transport = TransportKind::Iroh;
        let error = spec.validate().unwrap_err().to_string();
        assert!(error.contains("interface"), "{error}");
        spec.transport = TransportKind::Webrtc;
        assert!(spec.validate().is_err());
    }

    #[test]
    fn run_spec_defaults_fill_in() {
        let spec: RunSpec =
            serde_json::from_str(r#"{"transport":"tcp","target":"10.0.0.2"}"#).unwrap();
        assert_eq!(
            (spec.port, spec.duration_secs, spec.parallel, spec.reverse),
            (5201, 10, 1, false)
        );
        assert!(spec.validate().is_ok());
    }

    #[test]
    fn run_spec_rejects_bad_targets() {
        for target in ["", "   ", "a\nb", &"x".repeat(MAX_TARGET_BYTES + 1)] {
            let err = RunSpec {
                target: target.into(),
                ..sample_run()
            }
            .validate()
            .unwrap_err();
            assert_eq!(err.code, ErrorCode::InvalidSpec, "target {target:?}");
        }
    }

    #[test]
    fn run_spec_rejects_out_of_range_numbers() {
        for duration_secs in [0, MAX_DURATION_SECS + 1] {
            let err = RunSpec {
                duration_secs,
                ..sample_run()
            }
            .validate()
            .unwrap_err();
            assert_eq!(err.code, ErrorCode::InvalidSpec);
        }
        for parallel in [0, MAX_PARALLEL + 1] {
            let err = RunSpec {
                parallel,
                ..sample_run()
            }
            .validate()
            .unwrap_err();
            assert_eq!(err.code, ErrorCode::InvalidSpec);
        }
    }

    #[test]
    fn run_spec_rejects_unparseable_bandwidth_and_len() {
        for (bandwidth, len) in [
            (Some("fast".to_string()), None),
            (Some("12Q".to_string()), None),
            (None, Some("big".to_string())),
            (None, Some("0".to_string())),
        ] {
            let err = RunSpec {
                bandwidth,
                len,
                ..sample_run()
            }
            .validate()
            .unwrap_err();
            assert_eq!(err.code, ErrorCode::InvalidSpec);
        }
    }

    #[test]
    fn run_spec_accepts_iperf3_bandwidth_and_len_syntax() {
        let spec = RunSpec {
            bandwidth: Some("5M".into()),
            len: Some("128K".into()),
            ..sample_run()
        };
        assert!(spec.validate().is_ok());
    }

    #[test]
    fn host_spec_rejects_udp() {
        let err = HostSpec {
            transport: TransportKind::Udp,
            port: 5201,
            signal_url: None,
        }
        .validate()
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidSpec);
        assert!(err.message.contains("tcp"));
    }

    #[cfg(not(feature = "quic"))]
    #[test]
    fn uncompiled_transport_is_unsupported() {
        let err = RunSpec {
            transport: TransportKind::Quic,
            ..sample_run()
        }
        .validate()
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::UnsupportedTransport);
    }

    #[test]
    fn compiled_transports_match_feature_flags() {
        let compiled = TransportKind::compiled();
        assert!(compiled.contains(&TransportKind::Tcp));
        assert!(compiled.contains(&TransportKind::Udp));
        assert_eq!(
            compiled.contains(&TransportKind::Quic),
            cfg!(feature = "quic")
        );
        assert_eq!(
            compiled.contains(&TransportKind::Webrtc),
            cfg!(feature = "webrtc")
        );
        for kind in compiled {
            assert!(kind.is_compiled());
        }
    }

    #[test]
    fn error_display_is_the_message() {
        let error = ControlError::new(ErrorCode::RunActive, "a run is already active");
        assert_eq!(error.to_string(), "a run is already active");
    }
}
