//! `Snapshot` is the whole control state and `Snapshot::apply` is its one
//! reducer. The controller keeps its state with it, the desktop app calls it
//! directly, and the web UI re-implements the same table in TypeScript against
//! the shared `sequence.json` fixture.

use serde::{Deserialize, Serialize};

use crate::control::types::{
    ActiveRun, ControlEvent, HostPhase, HostState, HostTest, RunOutcome, RunRecord, TransportKind,
};

/// Newest run intervals kept for the live chart.
pub const MAX_RUN_INTERVALS: usize = 3600;
/// Newest host intervals kept for the live chart.
pub const MAX_HOST_INTERVALS: usize = 300;
/// Newest finished runs kept in history.
pub const MAX_HISTORY: usize = 50;

/// Current state of the control layer. Serialized as-is by
/// `GET /api/v1/state`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// `netsu::VERSION` of the process that produced it.
    pub version: String,
    /// Compiled-in transports, in enum order.
    pub transports: Vec<TransportKind>,
    pub run: Option<ActiveRun>,
    pub host: Option<HostState>,
    pub host_stop_reason: Option<String>,
    /// Newest first.
    pub history: Vec<RunRecord>,
}

impl Snapshot {
    pub fn new() -> Self {
        Snapshot {
            version: crate::VERSION.to_string(),
            transports: TransportKind::compiled(),
            run: None,
            host: None,
            host_stop_reason: None,
            history: Vec::new(),
        }
    }

    /// Apply one event. This is the only place snapshot state changes.
    pub fn apply(&mut self, event: &ControlEvent) {
        match event {
            ControlEvent::RunStarted {
                id,
                spec,
                started_at_ms,
            } => {
                self.run = Some(ActiveRun {
                    id: *id,
                    spec: spec.clone(),
                    started_at_ms: *started_at_ms,
                    intervals: Vec::new(),
                });
            }
            ControlEvent::RunInterval { id, interval } => {
                if let Some(run) = &mut self.run
                    && run.id == *id
                {
                    run.intervals.push(interval.clone());
                    truncate_keep_newest(&mut run.intervals, MAX_RUN_INTERVALS);
                }
            }
            ControlEvent::RunFinished { id, summary } => {
                self.finish_run(
                    *id,
                    RunOutcome::Finished {
                        summary: summary.clone(),
                    },
                );
            }
            ControlEvent::RunFailed { id, kind, message } => {
                self.finish_run(
                    *id,
                    RunOutcome::Failed {
                        kind: *kind,
                        message: message.clone(),
                    },
                );
            }
            ControlEvent::HostStarting { spec } => {
                self.host = Some(HostState {
                    spec: spec.clone(),
                    phase: HostPhase::Starting,
                    info: None,
                    intervals: Vec::new(),
                    last_test: None,
                });
                self.host_stop_reason = None;
            }
            ControlEvent::HostListening { info } => {
                if let Some(host) = &mut self.host {
                    host.phase = HostPhase::Listening;
                    host.info = Some(info.clone());
                }
            }
            ControlEvent::HostInterval { interval } => {
                if let Some(host) = &mut self.host {
                    host.intervals.push(interval.clone());
                    truncate_keep_newest(&mut host.intervals, MAX_HOST_INTERVALS);
                }
            }
            ControlEvent::HostTestComplete {
                duration_seconds,
                bytes,
                bits_per_second,
            } => {
                if let Some(host) = &mut self.host {
                    host.last_test = Some(HostTest {
                        duration_seconds: *duration_seconds,
                        bytes: *bytes,
                        bits_per_second: *bits_per_second,
                    });
                }
            }
            ControlEvent::HostStopped { reason } => {
                self.host = None;
                self.host_stop_reason = reason.clone();
            }
        }
    }

    /// Terminal run event: clears the active run and records it, but only when
    /// the event belongs to the run that is actually active.
    fn finish_run(&mut self, id: u64, outcome: RunOutcome) {
        let Some(run) = self.run.take_if(|run| run.id == id) else {
            return;
        };
        self.history.insert(
            0,
            RunRecord {
                id,
                spec: run.spec,
                started_at_ms: run.started_at_ms,
                outcome,
            },
        );
        // History is newest-first, so the oldest record is at the end.
        self.history.truncate(MAX_HISTORY);
    }
}

impl Default for Snapshot {
    fn default() -> Self {
        Self::new()
    }
}

fn truncate_keep_newest<T>(items: &mut Vec<T>, limit: usize) {
    if items.len() > limit {
        items.drain(0..items.len() - limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::types::{
        ErrorCode, HostInfo, HostSpec, Interval, RunFailureKind, RunSpec, RunSummary,
    };

    fn spec() -> RunSpec {
        RunSpec {
            transport: TransportKind::Tcp,
            target: "127.0.0.1".into(),
            port: 5201,
            duration_secs: 1,
            parallel: 1,
            reverse: false,
            bandwidth: None,
            len: None,
            signal_url: None,
            interface: None,
        }
    }

    fn host_spec() -> HostSpec {
        HostSpec {
            transport: TransportKind::Tcp,
            port: 5201,
            signal_url: None,
        }
    }

    fn interval(end: f64) -> Interval {
        Interval {
            start: end - 1.0,
            end,
            bytes: 1_000,
            bits_per_second: 8_000.0,
        }
    }

    fn summary() -> RunSummary {
        RunSummary {
            duration_seconds: 1.0,
            sent_bytes: 1_000,
            received_bytes: 1_000,
            send_bits_per_second: 8_000.0,
            receive_bits_per_second: 8_000.0,
            udp: None,
            connection: serde_json::Value::Null,
        }
    }

    fn started(id: u64) -> ControlEvent {
        ControlEvent::RunStarted {
            id,
            spec: spec(),
            started_at_ms: 1_700_000_000_000,
        }
    }

    fn info() -> HostInfo {
        HostInfo {
            transport: TransportKind::Tcp,
            port: Some(5201),
            addresses: vec!["192.168.1.5".into()],
            code: None,
            ticket: None,
            client_command: "netsu client 192.168.1.5 -p 5201".into(),
        }
    }

    #[test]
    fn new_snapshot_names_the_version_and_compiled_transports() {
        let snapshot = Snapshot::new();
        assert_eq!(snapshot.version, crate::VERSION);
        assert_eq!(snapshot.transports, TransportKind::compiled());
        assert!(snapshot.run.is_none());
        assert!(snapshot.host.is_none());
        assert!(snapshot.history.is_empty());
    }

    #[test]
    fn run_started_opens_an_active_run() {
        let mut snapshot = Snapshot::new();
        snapshot.apply(&started(1));
        let run = snapshot.run.unwrap();
        assert_eq!(run.id, 1);
        assert_eq!(run.started_at_ms, 1_700_000_000_000);
        assert!(run.intervals.is_empty());
    }

    #[test]
    fn run_interval_is_pushed_for_the_active_run() {
        let mut snapshot = Snapshot::new();
        snapshot.apply(&started(1));
        snapshot.apply(&ControlEvent::RunInterval {
            id: 1,
            interval: interval(1.0),
        });
        assert_eq!(snapshot.run.unwrap().intervals, vec![interval(1.0)]);
    }

    #[test]
    fn interval_for_another_run_is_ignored() {
        let mut snapshot = Snapshot::new();
        snapshot.apply(&started(1));
        snapshot.apply(&ControlEvent::RunInterval {
            id: 2,
            interval: interval(1.0),
        });
        assert!(snapshot.run.unwrap().intervals.is_empty());
    }

    #[test]
    fn run_finished_closes_the_run_and_records_history() {
        let mut snapshot = Snapshot::new();
        snapshot.apply(&started(1));
        snapshot.apply(&ControlEvent::RunFinished {
            id: 1,
            summary: summary(),
        });
        assert!(snapshot.run.is_none());
        assert_eq!(snapshot.history.len(), 1);
        assert_eq!(snapshot.history[0].id, 1);
        assert_eq!(
            snapshot.history[0].outcome,
            RunOutcome::Finished { summary: summary() }
        );
    }

    #[test]
    fn run_failed_closes_the_run_and_records_the_failure() {
        let mut snapshot = Snapshot::new();
        snapshot.apply(&started(1));
        snapshot.apply(&ControlEvent::RunFailed {
            id: 1,
            kind: RunFailureKind::Cancelled,
            message: "cancelled".into(),
        });
        assert!(snapshot.run.is_none());
        assert_eq!(
            snapshot.history[0].outcome,
            RunOutcome::Failed {
                kind: RunFailureKind::Cancelled,
                message: "cancelled".into()
            }
        );
    }

    #[test]
    fn terminal_event_for_another_run_is_ignored() {
        let mut snapshot = Snapshot::new();
        snapshot.apply(&started(1));
        snapshot.apply(&ControlEvent::RunFinished {
            id: 2,
            summary: summary(),
        });
        assert!(snapshot.run.is_some());
        assert!(snapshot.history.is_empty());
    }

    #[test]
    fn run_intervals_keep_newest_3600() {
        let mut snapshot = Snapshot::new();
        snapshot.apply(&started(1));
        for i in 1..=MAX_RUN_INTERVALS + 1 {
            snapshot.apply(&ControlEvent::RunInterval {
                id: 1,
                interval: interval(i as f64),
            });
        }
        let intervals = snapshot.run.unwrap().intervals;
        assert_eq!(intervals.len(), MAX_RUN_INTERVALS);
        assert_eq!(intervals[0].start, 1.0);
    }

    #[test]
    fn host_starting_clears_previous_stop_reason() {
        let mut snapshot = Snapshot::new();
        snapshot.apply(&ControlEvent::HostStopped {
            reason: Some("port in use".into()),
        });
        assert_eq!(snapshot.host_stop_reason.as_deref(), Some("port in use"));
        snapshot.apply(&ControlEvent::HostStarting { spec: host_spec() });
        assert!(snapshot.host_stop_reason.is_none());
        assert_eq!(snapshot.host.unwrap().phase, HostPhase::Starting);
    }

    #[test]
    fn host_listening_sets_phase_and_info() {
        let mut snapshot = Snapshot::new();
        snapshot.apply(&ControlEvent::HostStarting { spec: host_spec() });
        snapshot.apply(&ControlEvent::HostListening { info: info() });
        let host = snapshot.host.unwrap();
        assert_eq!(host.phase, HostPhase::Listening);
        assert_eq!(host.info, Some(info()));
    }

    #[test]
    fn host_events_fill_intervals_and_last_test() {
        let mut snapshot = Snapshot::new();
        snapshot.apply(&ControlEvent::HostStarting { spec: host_spec() });
        snapshot.apply(&ControlEvent::HostInterval {
            interval: interval(1.0),
        });
        snapshot.apply(&ControlEvent::HostTestComplete {
            duration_seconds: 1.0,
            bytes: 1_000,
            bits_per_second: 8_000.0,
        });
        let host = snapshot.host.unwrap();
        assert_eq!(host.intervals, vec![interval(1.0)]);
        assert_eq!(
            host.last_test,
            Some(HostTest {
                duration_seconds: 1.0,
                bytes: 1_000,
                bits_per_second: 8_000.0
            })
        );
    }

    #[test]
    fn host_intervals_keep_newest_300() {
        let mut snapshot = Snapshot::new();
        snapshot.apply(&ControlEvent::HostStarting { spec: host_spec() });
        for i in 1..=MAX_HOST_INTERVALS + 1 {
            snapshot.apply(&ControlEvent::HostInterval {
                interval: interval(i as f64),
            });
        }
        let intervals = snapshot.host.unwrap().intervals;
        assert_eq!(intervals.len(), MAX_HOST_INTERVALS);
        assert_eq!(intervals[0].start, 1.0);
    }

    #[test]
    fn host_stopped_clears_the_host_and_keeps_the_reason() {
        let mut snapshot = Snapshot::new();
        snapshot.apply(&ControlEvent::HostStarting { spec: host_spec() });
        snapshot.apply(&ControlEvent::HostStopped { reason: None });
        assert!(snapshot.host.is_none());
        assert!(snapshot.host_stop_reason.is_none());
    }

    #[test]
    fn history_keeps_newest_50_newest_first() {
        let mut snapshot = Snapshot::new();
        for id in 1..=MAX_HISTORY as u64 + 1 {
            snapshot.apply(&started(id));
            snapshot.apply(&ControlEvent::RunFinished {
                id,
                summary: summary(),
            });
        }
        assert_eq!(snapshot.history.len(), MAX_HISTORY);
        assert_eq!(snapshot.history[0].id, MAX_HISTORY as u64 + 1);
        assert_eq!(snapshot.history[MAX_HISTORY - 1].id, 2);
    }

    #[test]
    fn control_error_codes_serialize_snake_case() {
        let value = serde_json::to_value(crate::control::types::ControlError::new(
            ErrorCode::RunActive,
            "a run is already active",
        ))
        .unwrap();
        assert_eq!(value["code"], "run_active");
    }
}
