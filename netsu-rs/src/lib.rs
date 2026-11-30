//! netsu — an iperf3-compatible network speed test.
//!
//! The wire protocol is documented in `PROTOCOL.md` at the repository root and
//! is shared with the TypeScript implementation in `packages/netsu`.

pub mod client;
pub mod control;
#[cfg(any(feature = "iroh", feature = "webrtc"))]
mod crypto;
#[cfg(feature = "input-demo")]
pub mod demo;
pub mod error;
pub mod format;
#[cfg(feature = "iroh")]
pub mod mux;
#[cfg(feature = "iroh")]
pub mod p2p;
pub mod protocol;
pub mod server;
pub mod stats;
pub mod streams;
pub mod transport;
pub mod update;
#[cfg(feature = "web")]
pub mod web;

/// Crate version, sent on the wire as `client_version` during PARAM_EXCHANGE.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
