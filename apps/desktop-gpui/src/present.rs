//! How control-layer data reads on screen, with no GPUI types so the logic is
//! unit-tested without a window.

use netsu::control::{
    ActiveRun, HostTest, Interval, RunFailureKind, RunOutcome, RunRecord, RunSummary, Snapshot,
};
use netsu::format::{format_bits, format_bytes};

/// One row of the History table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    pub time: String,
    pub transport: String,
    pub target: String,
    pub direction: String,
    pub rate: String,
    pub outcome: String,
}

/// One chart sample: seconds since the test started, and Mbit/s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartPoint {
    pub seconds: f64,
    pub mbps: f64,
}

/// The big number of the Run panel: "Connecting…" until the first interval arrives,
/// then the latest interval's rate.
pub fn run_headline(snapshot: &Snapshot) -> String {
    match snapshot.run.as_ref() {
        None => "—".to_string(),
        Some(run) => match run.intervals.last() {
            None => "Connecting…".to_string(),
            Some(interval) => format_bits(interval.bits_per_second),
        },
    }
}

/// The rate of the newest interval of a host's incoming test, or "—" before one.
pub fn host_headline(intervals: &[Interval]) -> String {
    intervals
        .last()
        .map_or_else(|| "—".to_string(), |i| format_bits(i.bits_per_second))
}

/// `HH:MM:SS` in UTC for a Unix time in milliseconds.
pub fn format_time(ms: u64) -> String {
    let secs = ms / 1000 % 86_400;
    format!(
        "{:02}:{:02}:{:02} UTC",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

pub fn history_row(record: &RunRecord) -> HistoryRow {
    let (direction, rate_of): (&str, fn(&RunSummary) -> f64) = if record.spec.reverse {
        ("Download", |summary| summary.receive_bits_per_second)
    } else {
        ("Upload", |summary| summary.send_bits_per_second)
    };
    let (rate, outcome) = match &record.outcome {
        RunOutcome::Finished { summary } => (format_bits(rate_of(summary)), "Finished".to_string()),
        RunOutcome::Failed {
            kind: RunFailureKind::Cancelled,
            ..
        } => ("—".to_string(), "Cancelled".to_string()),
        RunOutcome::Failed {
            kind: RunFailureKind::Error,
            message,
        } => ("—".to_string(), format!("Failed: {message}")),
    };
    HistoryRow {
        time: format_time(record.started_at_ms),
        transport: record.spec.transport.to_string(),
        target: match &record.spec.interface {
            Some(name) => format!("{} via {name}", record.spec.target),
            None => record.spec.target.clone(),
        },
        direction: direction.to_string(),
        rate,
        outcome,
    }
}

/// Chart samples for a run or a host's incoming test: `interval.end` as seconds,
/// bits per second converted to Mbit/s.
pub fn chart_points(intervals: &[Interval]) -> Vec<ChartPoint> {
    intervals
        .iter()
        .map(|interval| ChartPoint {
            seconds: interval.end,
            mbps: interval.bits_per_second / 1_000_000.0,
        })
        .collect()
}

/// Share of the run's duration already measured, 0 to 100, for the progress bar.
pub fn run_progress_percent(run: &ActiveRun) -> f32 {
    let duration = f64::from(run.spec.duration_secs);
    if duration <= 0.0 {
        return 0.0;
    }
    let elapsed = run.intervals.last().map_or(0.0, |interval| interval.end);
    ((elapsed / duration) * 100.0).clamp(0.0, 100.0) as f32
}

/// The newest interval's rate in Mbit/s, or 0 before the first interval.
pub fn current_mbps(intervals: &[Interval]) -> f64 {
    intervals
        .last()
        .map_or(0.0, |interval| interval.bits_per_second / 1_000_000.0)
}

/// Full scale for a gauge: the smallest round value at least 10% above the peak
/// rate seen so far, and never below 10 Mbit/s.
pub fn gauge_max_mbps(intervals: &[Interval]) -> f64 {
    const SCALES: [f64; 13] = [
        10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1_000.0, 2_500.0, 5_000.0, 10_000.0, 25_000.0,
        50_000.0, 100_000.0,
    ];
    let peak = intervals
        .iter()
        .map(|interval| interval.bits_per_second / 1_000_000.0)
        .fold(0.0_f64, f64::max);
    let needed = peak * 1.1;
    SCALES
        .into_iter()
        .find(|scale| *scale >= needed)
        .unwrap_or(SCALES[SCALES.len() - 1])
}

/// Label and value pairs for a finished run's summary: rates, bytes, UDP jitter and
/// loss, and the connection details the transport reported.
pub fn summary_rows(summary: &RunSummary) -> Vec<(String, String)> {
    let mut rows = vec![
        (
            "Send rate".to_string(),
            format_bits(summary.send_bits_per_second),
        ),
        (
            "Receive rate".to_string(),
            format_bits(summary.receive_bits_per_second),
        ),
        ("Sent".to_string(), format_bytes(summary.sent_bytes)),
        ("Received".to_string(), format_bytes(summary.received_bytes)),
        (
            "Duration".to_string(),
            format!("{:.1} s", summary.duration_seconds),
        ),
    ];
    if let Some(udp) = &summary.udp {
        rows.push(("Jitter".to_string(), format!("{:.3} ms", udp.jitter_ms)));
        rows.push((
            "Lost".to_string(),
            format!("{} of {} ({:.2}%)", udp.lost, udp.packets, udp.lost_percent),
        ));
    }
    if let Some(object) = summary.connection.as_object() {
        for (key, value) in object {
            let text = match value {
                serde_json::Value::Null => continue,
                serde_json::Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            rows.push((key.replace('_', " "), text));
        }
    }
    rows
}

/// The one-line description of the last test a host served.
pub fn host_test_line(test: &HostTest) -> String {
    format!(
        "{} in {:.1} s, {}",
        format_bytes(test.bytes),
        test.duration_seconds,
        format_bits(test.bits_per_second)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use netsu::control::{ActiveRun, RunSpec, TransportKind, UdpSummary};

    fn mbps_at(end: f64, mbps: f64) -> Interval {
        interval(end, mbps * 1_000_000.0)
    }

    #[test]
    fn progress_follows_the_newest_interval_and_clamps() {
        let mut run = ActiveRun {
            id: 1,
            spec: RunSpec {
                duration_secs: 10,
                ..spec(false)
            },
            started_at_ms: 0,
            intervals: vec![],
        };
        assert_eq!(run_progress_percent(&run), 0.0);
        run.intervals = vec![mbps_at(1.0, 90.0), mbps_at(5.0, 90.0)];
        assert_eq!(run_progress_percent(&run), 50.0);
        run.intervals.push(mbps_at(40.0, 90.0));
        assert_eq!(run_progress_percent(&run), 100.0);
    }

    #[test]
    fn current_rate_is_the_newest_interval_in_mbit() {
        assert_eq!(current_mbps(&[]), 0.0);
        assert_eq!(
            current_mbps(&[mbps_at(1.0, 12.5), mbps_at(2.0, 40.0)]),
            40.0
        );
    }

    #[test]
    fn gauge_scale_is_the_next_round_value_above_the_peak() {
        assert_eq!(gauge_max_mbps(&[]), 10.0);
        assert_eq!(gauge_max_mbps(&[mbps_at(1.0, 9.0)]), 10.0);
        assert_eq!(gauge_max_mbps(&[mbps_at(1.0, 90.0)]), 100.0);
        assert_eq!(gauge_max_mbps(&[mbps_at(1.0, 950.0)]), 2_500.0);
        assert_eq!(gauge_max_mbps(&[mbps_at(1.0, 1.0e9)]), 100_000.0);
    }

    fn spec(reverse: bool) -> RunSpec {
        RunSpec {
            transport: TransportKind::Tcp,
            target: "192.0.2.1".into(),
            port: 5201,
            duration_secs: 10,
            parallel: 1,
            reverse,
            bandwidth: None,
            len: None,
            signal_url: None,
            interface: None,
        }
    }

    fn interval(end: f64, bits_per_second: f64) -> Interval {
        Interval {
            start: end - 1.0,
            end,
            bytes: 0,
            bits_per_second,
        }
    }

    fn summary() -> RunSummary {
        RunSummary {
            duration_seconds: 10.0,
            sent_bytes: 100,
            received_bytes: 90,
            send_bits_per_second: 2_000_000.0,
            receive_bits_per_second: 9_000_000.0,
            udp: None,
            connection: serde_json::Value::Null,
        }
    }

    fn record(reverse: bool, outcome: RunOutcome) -> RunRecord {
        RunRecord {
            id: 1,
            spec: spec(reverse),
            started_at_ms: 3_661_000,
            outcome,
        }
    }

    #[test]
    fn headline_before_and_after_the_first_interval() {
        let mut snapshot = Snapshot::new();
        assert_eq!(run_headline(&snapshot), "—");
        snapshot.run = Some(ActiveRun {
            id: 1,
            spec: spec(false),
            started_at_ms: 0,
            intervals: vec![],
        });
        assert_eq!(run_headline(&snapshot), "Connecting…");
        snapshot
            .run
            .as_mut()
            .unwrap()
            .intervals
            .push(interval(1.0, 1_500_000.0));
        snapshot
            .run
            .as_mut()
            .unwrap()
            .intervals
            .push(interval(2.0, 2_500_000.0));
        assert_eq!(run_headline(&snapshot), "2.50 Mbits/sec");
    }

    #[test]
    fn an_upload_row_uses_the_send_rate() {
        let row = history_row(&record(false, RunOutcome::Finished { summary: summary() }));
        assert_eq!(row.direction, "Upload");
        assert_eq!(row.rate, "2 Mbits/sec");
        assert_eq!(row.outcome, "Finished");
        assert_eq!(row.transport, "tcp");
        assert_eq!(row.target, "192.0.2.1");
        assert_eq!(row.time, "01:01:01 UTC");
    }

    #[test]
    fn a_reverse_row_uses_the_receive_rate() {
        let row = history_row(&record(true, RunOutcome::Finished { summary: summary() }));
        assert_eq!(row.direction, "Download");
        assert_eq!(row.rate, "9 Mbits/sec");
    }

    #[test]
    fn cancelled_and_failed_outcomes() {
        let cancelled = history_row(&record(
            false,
            RunOutcome::Failed {
                kind: RunFailureKind::Cancelled,
                message: "cancelled".into(),
            },
        ));
        assert_eq!(cancelled.outcome, "Cancelled");
        assert_eq!(cancelled.rate, "—");
        let failed = history_row(&record(
            false,
            RunOutcome::Failed {
                kind: RunFailureKind::Error,
                message: "connection refused".into(),
            },
        ));
        assert_eq!(failed.outcome, "Failed: connection refused");
    }

    #[test]
    fn chart_points_use_end_seconds_and_mbit_per_second() {
        let points = chart_points(&[interval(1.0, 5_000_000.0), interval(2.0, 250_000.0)]);
        assert_eq!(
            points,
            vec![
                ChartPoint {
                    seconds: 1.0,
                    mbps: 5.0
                },
                ChartPoint {
                    seconds: 2.0,
                    mbps: 0.25
                },
            ]
        );
        assert!(chart_points(&[]).is_empty());
    }

    #[test]
    fn summary_rows_include_udp_and_connection_details() {
        let mut s = summary();
        assert_eq!(summary_rows(&s).len(), 5);
        s.udp = Some(UdpSummary {
            jitter_ms: 0.5,
            lost: 2,
            packets: 100,
            lost_percent: 2.0,
        });
        s.connection = serde_json::json!({ "transport": "quic", "rtt_us": 120, "path": null });
        let rows = summary_rows(&s);
        assert!(rows.contains(&("Jitter".to_string(), "0.500 ms".to_string())));
        assert!(rows.contains(&("Lost".to_string(), "2 of 100 (2.00%)".to_string())));
        assert!(rows.contains(&("rtt us".to_string(), "120".to_string())));
        assert!(rows.contains(&("transport".to_string(), "quic".to_string())));
        assert!(!rows.iter().any(|(key, _)| key == "path"));
    }

    #[test]
    fn host_lines() {
        assert_eq!(host_headline(&[]), "—");
        assert_eq!(host_headline(&[interval(1.0, 1_000_000.0)]), "1 Mbits/sec");
        let line = host_test_line(&HostTest {
            duration_seconds: 5.0,
            bytes: 1_500_000,
            bits_per_second: 2_400_000.0,
        });
        assert_eq!(line, "1.43 MBytes in 5.0 s, 2.40 Mbits/sec");
    }
}
