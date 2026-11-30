import * as v from 'valibot'
import { describe, expect, it } from 'vitest'
import { fixture } from '../testing/fixtures'
import {
  ApiErrorSchema,
  ControlEventSchema,
  HostSpecSchema,
  RunSpecSchema,
  SnapshotSchema,
} from './schema'

describe('schema', () => {
  it('parses every event in events.json', () => {
    for (const e of fixture<unknown[]>('events.json')) {
      expect(() => v.parse(ControlEventSchema, e)).not.toThrow()
    }
  })

  it('parses snapshot.json, run_spec.json, host_spec.json', () => {
    expect(() => v.parse(SnapshotSchema, fixture('snapshot.json'))).not.toThrow()
    expect(() => v.parse(RunSpecSchema, fixture('run_spec.json'))).not.toThrow()
    expect(() => v.parse(HostSpecSchema, fixture('host_spec.json'))).not.toThrow()
  })

  it('parses the sequence fixture endpoints', () => {
    const seq = fixture<{ initial: unknown; final: unknown; events: unknown[] }>('sequence.json')
    expect(() => v.parse(SnapshotSchema, seq.initial)).not.toThrow()
    expect(() => v.parse(SnapshotSchema, seq.final)).not.toThrow()
    for (const e of seq.events) expect(() => v.parse(ControlEventSchema, e)).not.toThrow()
  })

  it('rejects an event with an unknown type', () => {
    expect(() => v.parse(ControlEventSchema, { type: 'nope' })).toThrow()
  })

  it('rejects a snapshot with a wrong field type', () => {
    const bad = { ...fixture<object>('snapshot.json'), transports: ['carrier_pigeon'] }
    expect(() => v.parse(SnapshotSchema, bad)).toThrow()
  })

  it('wraps the control error fixture in the HTTP error envelope', () => {
    const error = fixture('error.json')
    expect(v.parse(ApiErrorSchema, { error }).error.code).toBe('run_active')
    expect(() => v.parse(ApiErrorSchema, error)).toThrow()
  })
})
