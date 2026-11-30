// TypeScript twin of `Snapshot::apply` (netsu-rs/src/control/snapshot.rs).
// Pure: returns a new snapshot and never mutates its input. Checked against the
// same sequence.json fixture as the Rust reducer.
import type { ControlEvent, Interval, RunOutcome, Snapshot } from '../api/schema'

export const MAX_RUN_INTERVALS = 3600
export const MAX_HOST_INTERVALS = 300
export const MAX_HISTORY = 50

function pushNewest(items: Interval[], item: Interval, max: number): Interval[] {
  const next = [...items, item]
  return next.length > max ? next.slice(next.length - max) : next
}

function finishRun(snapshot: Snapshot, id: number, outcome: RunOutcome): Snapshot {
  const run = snapshot.run
  if (!run || run.id !== id) return snapshot
  const record = { id, spec: run.spec, started_at_ms: run.started_at_ms, outcome }
  return { ...snapshot, run: null, history: [record, ...snapshot.history].slice(0, MAX_HISTORY) }
}

export function applyEvent(snapshot: Snapshot, event: ControlEvent): Snapshot {
  switch (event.type) {
    case 'run_started':
      return {
        ...snapshot,
        run: { id: event.id, spec: event.spec, started_at_ms: event.started_at_ms, intervals: [] },
      }
    case 'run_interval': {
      const run = snapshot.run
      if (!run || run.id !== event.id) return snapshot
      return {
        ...snapshot,
        run: { ...run, intervals: pushNewest(run.intervals, event.interval, MAX_RUN_INTERVALS) },
      }
    }
    case 'run_finished':
      return finishRun(snapshot, event.id, { type: 'finished', summary: event.summary })
    case 'run_failed':
      return finishRun(snapshot, event.id, {
        type: 'failed',
        kind: event.kind,
        message: event.message,
      })
    case 'host_starting':
      return {
        ...snapshot,
        host: { spec: event.spec, phase: 'starting', info: null, intervals: [], last_test: null },
        host_stop_reason: null,
      }
    case 'host_listening': {
      if (!snapshot.host) return snapshot
      return { ...snapshot, host: { ...snapshot.host, phase: 'listening', info: event.info } }
    }
    case 'host_interval': {
      if (!snapshot.host) return snapshot
      return {
        ...snapshot,
        host: {
          ...snapshot.host,
          intervals: pushNewest(snapshot.host.intervals, event.interval, MAX_HOST_INTERVALS),
        },
      }
    }
    case 'host_test_complete': {
      if (!snapshot.host) return snapshot
      return {
        ...snapshot,
        host: {
          ...snapshot.host,
          last_test: {
            duration_seconds: event.duration_seconds,
            bytes: event.bytes,
            bits_per_second: event.bits_per_second,
          },
        },
      }
    }
    case 'host_stopped':
      return { ...snapshot, host: null, host_stop_reason: event.reason }
  }
}
