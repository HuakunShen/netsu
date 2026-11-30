//! The session store: the one GPUI entity that owns the control layer's state.
//!
//! `snapshot` is seeded from `Controller::snapshot()` and then advanced with
//! `Snapshot::apply`, the same reducer the controller and the web page use. When the
//! forwarder reports that the broadcast receiver lagged, the store replaces its
//! snapshot with a fresh one so the chart recovers instead of showing a stale run.
//!
//! Controller calls are synchronous; their outcomes (the run starting, intervals, the
//! summary) arrive afterwards as events. A rejected call is kept in `last_error`.

use std::path::PathBuf;

use gpui_kit::*;
use netsu::control::{
    ControlError, ControlEvent, Controller, HostSpec, RunRecord, RunSpec, Snapshot,
};
use smol::channel;
use tokio::sync::broadcast::error::RecvError;

use crate::bridge::HostRuntime;
use crate::history_store;
use crate::settings;

/// Capacity of the channel between the tokio forwarder and the GPUI loop. Matches the
/// controller's own broadcast capacity.
const FORWARD_CAPACITY: usize = 1024;

/// What views subscribe to: the store changed, re-read it.
pub enum StoreEvent {
    Changed,
}

pub struct SessionStore {
    pub snapshot: Snapshot,
    pub last_error: Option<String>,
    controller: Controller,
    /// Every saved run, newest first: the runs from earlier launches plus this session's.
    archive: Vec<RunRecord>,
    /// `history.json` beside the settings file; `None` when there is no config directory.
    history_path: Option<PathBuf>,
    _forwarder: Task<()>,
}

impl EventEmitter<StoreEvent> for SessionStore {}

impl SessionStore {
    pub fn new(controller: Controller, runtime: &HostRuntime, cx: &mut Context<Self>) -> Self {
        // Subscribe before reading the snapshot, so no event can fall in the gap.
        let mut receiver = controller.subscribe();
        let snapshot = controller.snapshot();
        let history_path = settings::current_settings_path()
            .and_then(|path| path.parent().map(|dir| dir.join("history.json")));
        let mut archive = history_path
            .as_deref()
            .map(history_store::load)
            .unwrap_or_default();
        history_store::merge(&mut archive, &snapshot.history);

        let (tx, rx) = channel::bounded::<Option<ControlEvent>>(FORWARD_CAPACITY);
        runtime.spawn(async move {
            loop {
                let message = match receiver.recv().await {
                    Ok(event) => Some(event),
                    Err(RecvError::Lagged(_)) => None,
                    Err(RecvError::Closed) => break,
                };
                if tx.send(message).await.is_err() {
                    break;
                }
            }
        });

        let forwarder = cx.spawn(async move |this, cx| {
            while let Ok(message) = rx.recv().await {
                let alive = this.update(cx, |this, cx| {
                    match message {
                        Some(event) => this.snapshot.apply(&event),
                        None => this.snapshot = this.controller.snapshot(),
                    }
                    this.changed(cx);
                });
                if alive.is_err() {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                this.last_error = Some("event stream stopped".into());
                this.changed(cx);
            })
            .ok();
        });

        Self {
            snapshot,
            last_error: None,
            controller,
            archive,
            history_path,
            _forwarder: forwarder,
        }
    }

    /// Every saved run, newest first.
    pub fn history(&self) -> &[RunRecord] {
        &self.archive
    }

    /// Adds runs that finished since the last change and saves the file when there are new
    /// ones. A failed save is reported on stderr; the runs stay in memory for this session.
    fn keep_history(&mut self) {
        if !history_store::merge(&mut self.archive, &self.snapshot.history) {
            return;
        }
        if let Some(path) = &self.history_path {
            if let Err(error) = history_store::save(path, &self.archive) {
                eprintln!("netsu-gpui: could not save history: {error}");
            }
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.keep_history();
        cx.emit(StoreEvent::Changed);
        cx.notify();
    }

    fn record(&mut self, outcome: Result<(), ControlError>, cx: &mut Context<Self>) {
        self.last_error = outcome.err().map(|error| error.message);
        self.changed(cx);
    }

    pub fn dismiss_error(&mut self, cx: &mut Context<Self>) {
        self.last_error = None;
        self.changed(cx);
    }

    /// Records a message from the UI itself, such as a form that did not parse.
    pub fn set_error(&mut self, message: String, cx: &mut Context<Self>) {
        self.last_error = Some(message);
        self.changed(cx);
    }

    pub fn start_run(&mut self, spec: RunSpec, cx: &mut Context<Self>) {
        let outcome = self.controller.start_run(spec).map(|_| ());
        self.record(outcome, cx);
    }

    pub fn cancel_run(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.snapshot.run.as_ref().map(|run| run.id) else {
            return;
        };
        let outcome = self.controller.cancel_run(id);
        self.record(outcome, cx);
    }

    pub fn start_host(&mut self, spec: HostSpec, cx: &mut Context<Self>) {
        let outcome = self.controller.start_host(spec);
        self.record(outcome, cx);
    }

    pub fn stop_host(&mut self, cx: &mut Context<Self>) {
        let outcome = self.controller.stop_host();
        self.record(outcome, cx);
    }
}
