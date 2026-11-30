//! The tokio-to-GPUI bridge.
//!
//! `netsu::control::Controller` runs every test on a tokio runtime that it is handed,
//! and exposes its events on a `tokio::sync::broadcast` channel. GPUI's executors can
//! drive neither. The app therefore owns one multi-thread tokio [`Runtime`], and this
//! module is the only place UI code touches it:
//!
//! 1. the controller is built with [`HostRuntime::handle`], so all its work runs here;
//! 2. a forwarder task is [`HostRuntime::spawn`]ed to copy broadcast events into a
//!    runtime-agnostic `smol::channel`;
//! 3. the session store reads that channel on GPUI's main-thread executor.
//!
//! Only `Send` data crosses the boundary, never an `Entity`, `Window` or `Context`.

use std::future::Future;

use tokio::runtime::{Handle, Runtime};

pub struct HostRuntime {
    runtime: Runtime,
}

impl HostRuntime {
    pub fn new() -> Result<Self, String> {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("netsu-runtime")
            .build()
            .map(|runtime| Self { runtime })
            .map_err(|error| format!("failed to start the runtime: {error}"))
    }

    /// The handle the controller spawns its tasks on.
    pub fn handle(&self) -> Handle {
        self.runtime.handle().clone()
    }

    /// Spawns a future that reports back through a channel the caller opened.
    pub fn spawn<F>(&self, future: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        self.runtime.spawn(future);
    }
}
