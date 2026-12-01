//! Golden fixtures for the control contract. `apps/web`'s valibot schema and
//! reducer are tested against these same files, so a change here is a change
//! to the cross-language contract.
//!
//! Regenerate with `NETSU_UPDATE_FIXTURES=1 cargo test --test control_contract`
//! and read the diff before committing it.

use std::path::{Path, PathBuf};

use netsu::control::{
    ControlError, ControlEvent, ErrorCode, HostInfo, HostPhase, HostSpec, HostState, HostTest,
    Interval, RunFailureKind, RunOutcome, RunRecord, RunSpec, RunSummary, Snapshot, TransportKind,
    UdpSummary,
};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/control")
}

fn check(name: &str, value: serde_json::Value) {
    let path = fixtures_dir().join(format!("{name}.json"));
    let actual = serde_json::to_value(&value).expect("fixture value serializes");
    if std::env::var("NETSU_UPDATE_FIXTURES").as_deref() == Ok("1") {
        std::fs::create_dir_all(fixtures_dir()).unwrap();
        std::fs::write(
            &path,
            format!("{}\n", serde_json::to_string_pretty(&actual).unwrap()),
        )
        .unwrap();
        return;
    }
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("missing fixture {}: {error}", path.display()));
    let expected: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        actual, expected,
        "fixture {name}.json is stale; rerun with NETSU_UPDATE_FIXTURES=1"
    );
}

fn all_transports() -> Vec<TransportKind> {
    vec![
        TransportKind::Tcp,
        TransportKind::Udp,
        TransportKind::Ws,
        TransportKind::Quic,
        TransportKind::Iroh,
        TransportKind::Webrtc,
    ]
}

fn run_spec() -> RunSpec {
    RunSpec {
        transport: TransportKind::Udp,
        target: "10.0.0.2".into(),
        port: 5201,
        duration_secs: 10,
        parallel: 2,
        reverse: true,
        bandwidth: Some("5M".into()),
        len: Some("128K".into()),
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

fn interval(start: f64, end: f64, bytes: u64) -> Interval {
    Interval {
        start,
        end,
        bytes,
        bits_per_second: bytes as f64 * 8.0 / (end - start),
    }
}

fn summary() -> RunSummary {
    RunSummary {
        duration_seconds: 10.0,
        sent_bytes: 12_500_000,
        received_bytes: 12_400_000,
        send_bits_per_second: 10_000_000.0,
        receive_bits_per_second: 9_920_000.0,
        udp: Some(UdpSummary {
            jitter_ms: 0.42,
            lost: 3,
            packets: 1_000,
            lost_percent: 0.3,
        }),
        connection: serde_json::json!({
            "transport": "quic",
            "path": "direct",
            "handshake_ms": 12.5,
            "rtt_us": 900,
            "certificate_verification": "disabled",
            "lost_packets": 0,
            "congestion_events": 1,
        }),
    }
}

fn host_info() -> HostInfo {
    HostInfo {
        transport: TransportKind::Tcp,
        port: Some(5201),
        addresses: vec!["192.168.1.5".into()],
        code: None,
        ticket: None,
        client_command: "netsu client 192.168.1.5 -p 5201".into(),
    }
}

fn history_record(id: u64, outcome: RunOutcome) -> RunRecord {
    RunRecord {
        id,
        spec: run_spec(),
        started_at_ms: 1_700_000_000_000 + id,
        outcome,
    }
}

fn fixture_snapshot() -> Snapshot {
    Snapshot {
        version: "0.0.0-fixture".into(),
        transports: all_transports(),
        run: Some(netsu::control::ActiveRun {
            id: 7,
            spec: run_spec(),
            started_at_ms: 1_700_000_000_000,
            intervals: vec![interval(0.0, 1.0, 1_250_000), interval(1.0, 2.0, 1_240_000)],
        }),
        host: Some(HostState {
            spec: host_spec(),
            phase: HostPhase::Listening,
            info: Some(host_info()),
            intervals: vec![interval(0.0, 1.0, 900_000)],
            last_test: Some(HostTest {
                duration_seconds: 5.0,
                bytes: 6_000_000,
                bits_per_second: 9_600_000.0,
            }),
        }),
        host_stop_reason: None,
        history: vec![
            history_record(6, RunOutcome::Finished { summary: summary() }),
            history_record(
                5,
                RunOutcome::Failed {
                    kind: RunFailureKind::Cancelled,
                    message: "cancelled".into(),
                },
            ),
        ],
    }
}

#[test]
fn run_spec_fixture() {
    check("run_spec", serde_json::to_value(run_spec()).unwrap());
}

#[test]
fn host_spec_fixture() {
    check("host_spec", serde_json::to_value(host_spec()).unwrap());
}

#[test]
fn error_fixture() {
    let error = ControlError::new(ErrorCode::RunActive, "a run is already active");
    check("error", serde_json::to_value(error).unwrap());
}

#[test]
fn events_fixture() {
    let events = vec![
        ControlEvent::RunStarted {
            id: 1,
            spec: run_spec(),
            started_at_ms: 1_700_000_000_000,
        },
        ControlEvent::RunInterval {
            id: 1,
            interval: interval(0.0, 1.0, 1_250_000),
        },
        ControlEvent::RunFinished {
            id: 1,
            summary: summary(),
        },
        ControlEvent::RunFailed {
            id: 2,
            kind: RunFailureKind::Cancelled,
            message: "cancelled".into(),
        },
        ControlEvent::RunFailed {
            id: 3,
            kind: RunFailureKind::Error,
            message: "connection refused".into(),
        },
        ControlEvent::HostStarting { spec: host_spec() },
        ControlEvent::HostListening { info: host_info() },
        ControlEvent::HostInterval {
            interval: interval(0.0, 1.0, 900_000),
        },
        ControlEvent::HostTestComplete {
            duration_seconds: 5.0,
            bytes: 6_000_000,
            bits_per_second: 9_600_000.0,
        },
        ControlEvent::HostStopped {
            reason: Some("address already in use".into()),
        },
    ];
    check("events", serde_json::to_value(events).unwrap());
}

#[test]
fn snapshot_fixture() {
    check(
        "snapshot",
        serde_json::to_value(fixture_snapshot()).unwrap(),
    );
}

#[test]
fn sequence_fixture() {
    let initial = Snapshot {
        version: "0.0.0-fixture".into(),
        transports: all_transports(),
        run: None,
        host: None,
        host_stop_reason: None,
        history: Vec::new(),
    };
    let events = vec![
        ControlEvent::RunStarted {
            id: 7,
            spec: run_spec(),
            started_at_ms: 1_700_000_000_000,
        },
        ControlEvent::RunInterval {
            id: 7,
            interval: interval(0.0, 1.0, 1_250_000),
        },
        ControlEvent::RunInterval {
            id: 7,
            interval: interval(1.0, 2.0, 1_240_000),
        },
        ControlEvent::HostStarting { spec: host_spec() },
        ControlEvent::HostListening { info: host_info() },
        ControlEvent::HostInterval {
            interval: interval(0.0, 1.0, 900_000),
        },
        ControlEvent::HostTestComplete {
            duration_seconds: 5.0,
            bytes: 6_000_000,
            bits_per_second: 9_600_000.0,
        },
        ControlEvent::RunFinished {
            id: 7,
            summary: summary(),
        },
        ControlEvent::RunStarted {
            id: 8,
            spec: run_spec(),
            started_at_ms: 1_700_000_001_000,
        },
        ControlEvent::RunFailed {
            id: 8,
            kind: RunFailureKind::Cancelled,
            message: "cancelled".into(),
        },
        ControlEvent::HostStopped { reason: None },
    ];

    let mut reduced = initial.clone();
    for event in &events {
        reduced.apply(event);
    }
    check(
        "sequence",
        serde_json::json!({
            "initial": initial,
            "events": events,
            "final": reduced,
        }),
    );
}

#[test]
fn fixtures_round_trip_through_their_types() {
    let mut events = events_value();
    let encoded = serde_json::to_value(&events).unwrap();
    let decoded: Vec<ControlEvent> = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded.len(), events.len());
    events.clear();

    let snapshot: Snapshot =
        serde_json::from_value(serde_json::to_value(fixture_snapshot()).unwrap()).unwrap();
    assert_eq!(snapshot.version, "0.0.0-fixture");
}

fn events_value() -> Vec<ControlEvent> {
    vec![
        ControlEvent::RunStarted {
            id: 1,
            spec: run_spec(),
            started_at_ms: 1_700_000_000_000,
        },
        ControlEvent::RunInterval {
            id: 1,
            interval: interval(0.0, 1.0, 1_250_000),
        },
        ControlEvent::RunFinished {
            id: 1,
            summary: summary(),
        },
        ControlEvent::RunFailed {
            id: 2,
            kind: RunFailureKind::Cancelled,
            message: "cancelled".into(),
        },
        ControlEvent::RunFailed {
            id: 3,
            kind: RunFailureKind::Error,
            message: "connection refused".into(),
        },
        ControlEvent::HostStarting { spec: host_spec() },
        ControlEvent::HostListening { info: host_info() },
        ControlEvent::HostInterval {
            interval: interval(0.0, 1.0, 900_000),
        },
        ControlEvent::HostTestComplete {
            duration_seconds: 5.0,
            bytes: 6_000_000,
            bits_per_second: 9_600_000.0,
        },
        ControlEvent::HostStopped {
            reason: Some("address already in use".into()),
        },
    ]
}
