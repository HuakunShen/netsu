//! The shared control layer for netsu's graphical front-ends.
//!
//! `netsu web` and the GPUI desktop app both need the same two operations the
//! TUI calls Host and Join: start a server on this machine and show how a peer
//! reaches it, or run one client test and report live throughput. Neither
//! front-end contains test logic — the CLI's web page talks to the HTTP API in
//! [`crate::web`], the desktop app calls [`controller::Controller`] directly,
//! and both consume the same [`types::ControlEvent`] stream and
//! [`snapshot::Snapshot`] state.
//!
//! This module is always compiled, so the control contract (types, limits,
//! reducer) is testable without any optional feature.

pub mod controller;
pub mod defaults;
pub mod hint;
pub mod snapshot;
pub mod types;

pub use crate::transport::iface::{InterfaceChoice, list_interfaces as interfaces};
pub use controller::{Controller, EVENT_CAPACITY};
pub use defaults::{DEFAULT_SIGNAL_URL, DEFAULT_STUN_URL, parse_stun_urls, signal_url, stun_urls};
#[cfg(feature = "webrtc")]
pub use hint::webrtc_stun_args;
pub use hint::{active_ipv4s, client_command_line, shell_arg};
pub use snapshot::Snapshot;
pub use types::{
    ActiveRun, ControlError, ControlEvent, ErrorCode, HostInfo, HostPhase, HostSpec, HostState,
    HostTest, Interval, RunFailureKind, RunOutcome, RunRecord, RunSpec, RunSummary, TransportKind,
    UdpSummary,
};
