//! Saved test history: every finished, failed or cancelled run, kept across restarts in
//! `history.json` beside the settings file. A damaged or missing file reads as empty, so
//! it never blocks startup.

use std::path::Path;

use netsu::control::RunRecord;

/// How many runs are kept. The oldest go first.
pub const HISTORY_LIMIT: usize = 200;

/// Reads the saved runs, newest first. A missing or malformed file gives none.
pub fn load(path: &Path) -> Vec<RunRecord> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<RunRecord>>(&text).ok())
        .unwrap_or_default()
}

/// Writes the runs through a temporary sibling, so a crash never leaves a half-written file.
pub fn save(path: &Path, records: &[RunRecord]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(records).map_err(std::io::Error::other)?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path)
}

/// Adds the runs in `incoming` that `archive` does not hold yet, keeps the list newest
/// first and within the limit. A run is the same run when its id and start time match, so
/// ids that restart at 1 in a new process do not collide. Returns whether anything changed.
pub fn merge(archive: &mut Vec<RunRecord>, incoming: &[RunRecord]) -> bool {
    let mut added = false;
    for record in incoming {
        let known = archive
            .iter()
            .any(|saved| saved.id == record.id && saved.started_at_ms == record.started_at_ms);
        if !known {
            archive.push(record.clone());
            added = true;
        }
    }
    if added {
        archive.sort_by_key(|record| std::cmp::Reverse(record.started_at_ms));
        archive.truncate(HISTORY_LIMIT);
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;
    use netsu::control::types::RunFailureKind;
    use netsu::control::{RunOutcome, RunSpec, TransportKind};

    fn record(id: u64, started_at_ms: u64) -> RunRecord {
        RunRecord {
            id,
            spec: RunSpec {
                transport: TransportKind::Tcp,
                target: format!("host-{id}"),
                port: 5201,
                duration_secs: 10,
                parallel: 1,
                reverse: false,
                bandwidth: None,
                len: None,
                signal_url: None,
                interface: None,
            },
            started_at_ms,
            outcome: RunOutcome::Failed {
                kind: RunFailureKind::Cancelled,
                message: "cancelled".into(),
            },
        }
    }

    #[test]
    fn merge_adds_new_runs_newest_first_and_skips_known_ones() {
        let mut archive = vec![record(1, 100)];
        let changed = merge(
            &mut archive,
            &[record(1, 100), record(2, 300), record(3, 200)],
        );
        assert!(changed);
        let ids: Vec<u64> = archive.iter().map(|r| r.id).collect();
        assert_eq!(ids, vec![2, 3, 1]);
        assert!(!merge(&mut archive, &[record(2, 300)]));
    }

    #[test]
    fn same_id_from_a_later_process_is_a_different_run() {
        let mut archive = vec![record(1, 100)];
        assert!(merge(&mut archive, &[record(1, 500)]));
        assert_eq!(archive.len(), 2);
    }

    #[test]
    fn merge_keeps_only_the_limit() {
        let mut archive = Vec::new();
        let incoming: Vec<RunRecord> = (0..(HISTORY_LIMIT as u64 + 5))
            .map(|i| record(i, i))
            .collect();
        merge(&mut archive, &incoming);
        assert_eq!(archive.len(), HISTORY_LIMIT);
        assert_eq!(archive[0].started_at_ms, HISTORY_LIMIT as u64 + 4);
    }

    #[test]
    fn save_then_load_round_trips_and_a_bad_file_reads_empty() {
        let dir = std::env::temp_dir().join(format!("netsu-history-{}", std::process::id()));
        let path = dir.join("history.json");
        let runs = vec![record(7, 42)];
        save(&path, &runs).expect("save");
        assert_eq!(load(&path), runs);
        std::fs::write(&path, "not json").unwrap();
        assert!(load(&path).is_empty());
        assert!(load(&dir.join("missing.json")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
