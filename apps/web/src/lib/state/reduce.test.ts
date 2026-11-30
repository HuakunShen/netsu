import { describe, expect, it } from 'vitest'
import type { ControlEvent, Interval, RunSpec, Snapshot } from '../api/schema'
import { fixture } from '../testing/fixtures'
import { applyEvent } from './reduce'

const sequence = fixture<{ initial: Snapshot; events: ControlEvent[]; final: Snapshot }>(
  'sequence.json',
)

function deepFreeze<T>(value: T): T {
  if (value && typeof value === 'object') {
    for (const child of Object.values(value)) deepFreeze(child)
    Object.freeze(value)
  }
  return value
}

const spec: RunSpec = {
  transport: 'tcp',
  target: '127.0.0.1',
  port: 5201,
  duration_secs: 10,
  parallel: 1,
  reverse: false,
}

const interval = (n: number): Interval => ({
  start: n,
  end: n + 1,
  bytes: n,
  bits_per_second: n,
})

describe('applyEvent', () => {
  it('reproduces sequence.json', () => {
    const { initial, events, final } = sequence
    expect(events.reduce(applyEvent, initial)).toEqual(final)
  })

  it('does not mutate its input', () => {
    const initial = deepFreeze(structuredClone(sequence.initial))
    const events = deepFreeze(structuredClone(sequence.events))
    expect(() => events.reduce(applyEvent, initial)).not.toThrow()
    expect(initial).toEqual(sequence.initial)
  })

  it('keeps the newest 3600 run intervals', () => {
    let s = applyEvent(sequence.initial, {
      type: 'run_started',
      id: 1,
      spec,
      started_at_ms: 0,
    })
    for (let i = 0; i < 3605; i++) s = applyEvent(s, { type: 'run_interval', id: 1, interval: interval(i) })
    expect(s.run?.intervals).toHaveLength(3600)
    expect(s.run?.intervals[0]?.start).toBe(5)
    expect(s.run?.intervals.at(-1)?.start).toBe(3604)
  })

  it('keeps the newest 300 host intervals', () => {
    let s = applyEvent(sequence.initial, { type: 'host_starting', spec: { transport: 'tcp', port: 5201 } })
    for (let i = 0; i < 305; i++) s = applyEvent(s, { type: 'host_interval', interval: interval(i) })
    expect(s.host?.intervals).toHaveLength(300)
    expect(s.host?.intervals[0]?.start).toBe(5)
  })

  it('keeps the newest 50 history records, newest first', () => {
    let s = sequence.initial
    for (let id = 1; id <= 52; id++) {
      s = applyEvent(s, { type: 'run_started', id, spec, started_at_ms: id })
      s = applyEvent(s, { type: 'run_failed', id, kind: 'error', message: 'x' })
    }
    expect(s.history).toHaveLength(50)
    expect(s.history[0]?.id).toBe(52)
    expect(s.history.at(-1)?.id).toBe(3)
  })

  it('ignores interval and terminal events for a run that is not active', () => {
    const started = applyEvent(sequence.initial, { type: 'run_started', id: 2, spec, started_at_ms: 0 })
    const a = applyEvent(started, { type: 'run_interval', id: 1, interval: interval(1) })
    expect(a.run?.intervals).toHaveLength(0)
    const b = applyEvent(started, { type: 'run_failed', id: 1, kind: 'error', message: 'x' })
    expect(b.run?.id).toBe(2)
    expect(b.history).toHaveLength(0)
  })

  it('clears a stale stop reason when a new host starts', () => {
    let s = applyEvent(sequence.initial, { type: 'host_stopped', reason: 'address already in use' })
    expect(s.host_stop_reason).toBe('address already in use')
    s = applyEvent(s, { type: 'host_starting', spec: { transport: 'tcp', port: 5201 } })
    expect(s.host_stop_reason).toBeNull()
    expect(s.host?.phase).toBe('starting')
  })
})
