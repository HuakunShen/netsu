//! Loopback tests for `netsu::control::Controller` client runs. Each test
//! starts a real netsu server on an ephemeral port and drives it through the
//! controller, so cancellation, interval delivery and the run slot are
//! exercised the way a front-end uses them.

use std::time::Duration;

use netsu::control::{
    ControlError, ControlEvent, Controller, ErrorCode, HostInfo, HostPhase, HostSpec,
    RunFailureKind, RunSpec, TransportKind,
};
use netsu::server::{ServerOptions, start_server};
use tokio::sync::broadcast;

const EVENT_TIMEOUT: Duration = Duration::from_secs(20);

fn spec(transport: TransportKind, port: u16, duration_secs: u32) -> RunSpec {
    RunSpec {
        transport,
        target: "127.0.0.1".into(),
        port,
        duration_secs,
        parallel: 1,
        reverse: false,
        bandwidth: None,
        len: None,
        signal_url: None,
        interface: None,
    }
}

async fn next_event(rx: &mut broadcast::Receiver<ControlEvent>) -> ControlEvent {
    tokio::time::timeout(EVENT_TIMEOUT, rx.recv())
        .await
        .expect("timed out waiting for a control event")
        .expect("control event channel closed")
}

/// Reads events until one matches, failing the test on timeout.
async fn wait_for(
    rx: &mut broadcast::Receiver<ControlEvent>,
    predicate: impl Fn(&ControlEvent) -> bool,
) -> ControlEvent {
    loop {
        let event = next_event(rx).await;
        if predicate(&event) {
            return event;
        }
    }
}

async fn start_test_server() -> netsu::server::NetsuServer {
    start_server(ServerOptions {
        port: 0,
        ..ServerOptions::default()
    })
    .await
    .expect("server starts on an ephemeral port")
}

#[tokio::test(flavor = "multi_thread")]
async fn tcp_run_emits_started_intervals_finished() {
    let server = start_test_server().await;
    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    let id = controller
        .start_run(spec(TransportKind::Tcp, server.port, 2))
        .expect("run starts");

    let started = wait_for(
        &mut events,
        |event| matches!(event, ControlEvent::RunStarted { id: started, .. } if *started == id),
    )
    .await;
    assert!(matches!(started, ControlEvent::RunStarted { .. }));

    wait_for(
        &mut events,
        |event| matches!(event, ControlEvent::RunInterval { id: interval, .. } if *interval == id),
    )
    .await;

    let finished = wait_for(
        &mut events,
        |event| matches!(event, ControlEvent::RunFinished { id: finished, .. } if *finished == id),
    )
    .await;
    let ControlEvent::RunFinished { summary, .. } = finished else {
        unreachable!()
    };
    assert!(summary.sent_bytes > 0 || summary.received_bytes > 0);
    assert!(summary.duration_seconds > 0.0);

    let snapshot = controller.snapshot();
    assert!(snapshot.run.is_none());
    assert_eq!(snapshot.history[0].id, id);

    server.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn second_run_while_active_is_rejected() {
    let server = start_test_server().await;
    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    let id = controller
        .start_run(spec(TransportKind::Tcp, server.port, 30))
        .expect("run starts");
    wait_for(
        &mut events,
        |event| matches!(event, ControlEvent::RunStarted { id: started, .. } if *started == id),
    )
    .await;

    let error = controller
        .start_run(spec(TransportKind::Tcp, server.port, 1))
        .expect_err("a second run is rejected");
    assert_eq!(error.code, ErrorCode::RunActive);

    controller.cancel_run(id).expect("cancel succeeds");
    server.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn snapshot_during_run_carries_intervals() {
    let server = start_test_server().await;
    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    let id = controller
        .start_run(spec(TransportKind::Tcp, server.port, 3))
        .expect("run starts");

    // Wait for the second interval so the first one is definitely recorded.
    wait_for(
        &mut events,
        |event| matches!(event, ControlEvent::RunInterval { id: interval, .. } if *interval == id),
    )
    .await;
    wait_for(
        &mut events,
        |event| matches!(event, ControlEvent::RunInterval { id: interval, .. } if *interval == id),
    )
    .await;

    let run = controller.snapshot().run.expect("run is active");
    assert_eq!(run.id, id);
    assert!(run.intervals.len() >= 2);

    controller.cancel_run(id).expect("cancel succeeds");
    server.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_then_run_again_succeeds() {
    let server = start_test_server().await;
    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    let id = controller
        .start_run(spec(TransportKind::Tcp, server.port, 30))
        .expect("long run starts");
    wait_for(
        &mut events,
        |event| matches!(event, ControlEvent::RunInterval { id: interval, .. } if *interval == id),
    )
    .await;

    controller.cancel_run(id).expect("cancel succeeds");
    let failed = wait_for(
        &mut events,
        |event| matches!(event, ControlEvent::RunFailed { id: failed, .. } if *failed == id),
    )
    .await;
    let ControlEvent::RunFailed { kind, message, .. } = failed else {
        unreachable!()
    };
    assert_eq!(kind, RunFailureKind::Cancelled);
    assert_eq!(message, "cancelled");

    // Immediately dial the same server again: the cancelled run's sockets and
    // the server's single-test lock must already be released.
    let second = controller
        .start_run(spec(TransportKind::Tcp, server.port, 1))
        .expect("second run starts");
    let finished = wait_for(&mut events, |event| {
        matches!(event, ControlEvent::RunFinished { id: finished, .. } if *finished == second)
    })
    .await;
    assert!(matches!(finished, ControlEvent::RunFinished { .. }));

    server.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_unknown_run_is_not_found() {
    let controller = Controller::new(tokio::runtime::Handle::current());
    let error = controller.cancel_run(999).expect_err("no such run");
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[tokio::test(flavor = "multi_thread")]
async fn unreachable_target_fails_with_error_kind() {
    // Bind and drop, so the port is closed but was recently in use.
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };

    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    let id = controller
        .start_run(spec(TransportKind::Tcp, port, 1))
        .expect("run starts");
    let failed = wait_for(
        &mut events,
        |event| matches!(event, ControlEvent::RunFailed { id: failed, .. } if *failed == id),
    )
    .await;
    let ControlEvent::RunFailed { kind, message, .. } = failed else {
        unreachable!()
    };
    assert_eq!(kind, RunFailureKind::Error);
    assert!(!message.is_empty());
    assert!(controller.snapshot().run.is_none());

    // The run slot is free again.
    let next = controller
        .start_run(spec(TransportKind::Tcp, port, 1))
        .expect("slot is free");
    wait_for(
        &mut events,
        |event| matches!(event, ControlEvent::RunFailed { id: failed, .. } if *failed == next),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn udp_run_reports_udp_summary() {
    let server = start_test_server().await;
    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    let mut udp_spec = spec(TransportKind::Udp, server.port, 1);
    udp_spec.bandwidth = Some("1M".into());
    let id = controller.start_run(udp_spec).expect("udp run starts");

    let finished = wait_for(
        &mut events,
        |event| matches!(event, ControlEvent::RunFinished { id: finished, .. } if *finished == id),
    )
    .await;
    let ControlEvent::RunFinished { summary, .. } = finished else {
        unreachable!()
    };
    let udp = summary.udp.expect("udp summary present");
    assert!(udp.packets > 0);
    assert!(udp.jitter_ms >= 0.0);

    server.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_spec_starts_nothing() {
    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    let mut invalid = spec(TransportKind::Tcp, 5201, 1);
    invalid.target = String::new();
    let error: ControlError = controller
        .start_run(invalid)
        .expect_err("empty target rejected");
    assert_eq!(error.code, ErrorCode::InvalidSpec);

    let quiet = tokio::time::timeout(Duration::from_millis(200), events.recv()).await;
    assert!(quiet.is_err(), "no event is emitted for a rejected spec");
}

fn host_spec(transport: TransportKind, port: u16) -> HostSpec {
    HostSpec {
        transport,
        port,
        signal_url: None,
    }
}

async fn wait_for_listening(rx: &mut broadcast::Receiver<ControlEvent>) -> HostInfo {
    let event = wait_for(rx, |event| {
        matches!(event, ControlEvent::HostListening { .. })
    })
    .await;
    let ControlEvent::HostListening { info } = event else {
        unreachable!()
    };
    info
}

#[tokio::test(flavor = "multi_thread")]
async fn tcp_host_reports_listening_info() {
    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    controller
        .start_host(host_spec(TransportKind::Tcp, 0))
        .expect("host starts");
    wait_for(&mut events, |event| {
        matches!(event, ControlEvent::HostStarting { .. })
    })
    .await;
    let info = wait_for_listening(&mut events).await;

    let port = info.port.expect("socket hosts report a port");
    assert_ne!(port, 0);
    assert!(info.code.is_none());
    assert!(info.ticket.is_none());
    assert!(info.client_command.starts_with("netsu client "));
    assert!(info.client_command.contains(&port.to_string()));
    assert!(info.addresses.iter().all(|address| !address.is_empty()));

    let snapshot = controller.snapshot();
    let host = snapshot.host.expect("host is present");
    assert_eq!(host.phase, HostPhase::Listening);

    controller.stop_host().expect("stop succeeds");
    let stopped = wait_for(&mut events, |event| {
        matches!(event, ControlEvent::HostStopped { .. })
    })
    .await;
    assert_eq!(stopped, ControlEvent::HostStopped { reason: None });
}

#[tokio::test(flavor = "multi_thread")]
async fn run_against_own_host_produces_host_events() {
    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    controller
        .start_host(host_spec(TransportKind::Tcp, 0))
        .expect("host starts");
    let info = wait_for_listening(&mut events).await;
    let port = info.port.expect("socket host has a port");

    controller
        .start_run(spec(TransportKind::Tcp, port, 2))
        .expect("run starts");

    wait_for(&mut events, |event| {
        matches!(event, ControlEvent::HostInterval { .. })
    })
    .await;
    let complete = wait_for(&mut events, |event| {
        matches!(event, ControlEvent::HostTestComplete { .. })
    })
    .await;
    let ControlEvent::HostTestComplete {
        duration_seconds,
        bytes,
        ..
    } = complete
    else {
        unreachable!()
    };
    assert!(duration_seconds > 0.0);
    assert!(bytes > 0);

    assert!(controller.snapshot().host.unwrap().last_test.is_some());

    controller.stop_host().expect("stop succeeds");
    wait_for(&mut events, |event| {
        matches!(event, ControlEvent::HostStopped { .. })
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn second_host_is_rejected() {
    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    controller
        .start_host(host_spec(TransportKind::Tcp, 0))
        .expect("host starts");
    wait_for_listening(&mut events).await;

    let error = controller
        .start_host(host_spec(TransportKind::Tcp, 0))
        .expect_err("second host is rejected");
    assert_eq!(error.code, ErrorCode::HostActive);

    controller.stop_host().expect("stop succeeds");
    wait_for(&mut events, |event| {
        matches!(event, ControlEvent::HostStopped { .. })
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_host_frees_the_port() {
    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    controller
        .start_host(host_spec(TransportKind::Tcp, 0))
        .expect("host starts");
    let port = wait_for_listening(&mut events)
        .await
        .port
        .expect("socket host has a port");

    controller.stop_host().expect("stop succeeds");
    wait_for(&mut events, |event| {
        matches!(event, ControlEvent::HostStopped { .. })
    })
    .await;

    assert!(controller.snapshot().host.is_none());
    std::net::TcpListener::bind(("0.0.0.0", port)).expect("the port is free after stop");
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_without_host_is_not_found() {
    let controller = Controller::new(tokio::runtime::Handle::current());
    let error = controller.stop_host().expect_err("no host");
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[tokio::test(flavor = "multi_thread")]
async fn port_in_use_stops_with_reason() {
    let occupied = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let port = occupied.local_addr().unwrap().port();

    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    controller
        .start_host(host_spec(TransportKind::Tcp, port))
        .expect("start_host accepts the request");
    wait_for(&mut events, |event| {
        matches!(event, ControlEvent::HostStarting { .. })
    })
    .await;
    let stopped = wait_for(&mut events, |event| {
        matches!(event, ControlEvent::HostStopped { .. })
    })
    .await;
    let ControlEvent::HostStopped { reason } = stopped else {
        unreachable!()
    };
    assert!(reason.is_some_and(|reason| !reason.is_empty()));

    let snapshot = controller.snapshot();
    assert!(snapshot.host.is_none());
    assert!(snapshot.host_stop_reason.is_some());
    drop(occupied);
}

#[tokio::test(flavor = "multi_thread")]
async fn udp_host_is_invalid() {
    let controller = Controller::new(tokio::runtime::Handle::current());
    let error = controller
        .start_host(host_spec(TransportKind::Udp, 5201))
        .expect_err("udp host is rejected");
    assert_eq!(error.code, ErrorCode::InvalidSpec);
}

#[tokio::test(flavor = "multi_thread")]
async fn shutdown_stops_run_and_host() {
    let controller = Controller::new(tokio::runtime::Handle::current());
    let mut events = controller.subscribe();

    controller
        .start_host(host_spec(TransportKind::Tcp, 0))
        .expect("host starts");
    let port = wait_for_listening(&mut events)
        .await
        .port
        .expect("socket host has a port");
    let id = controller
        .start_run(spec(TransportKind::Tcp, port, 30))
        .expect("run starts");
    wait_for(
        &mut events,
        |event| matches!(event, ControlEvent::RunStarted { id: started, .. } if *started == id),
    )
    .await;

    controller.shutdown();

    let snapshot = controller.snapshot();
    assert!(snapshot.run.is_none());
    assert!(snapshot.host.is_none());
    assert_eq!(snapshot.history[0].id, id);
}
