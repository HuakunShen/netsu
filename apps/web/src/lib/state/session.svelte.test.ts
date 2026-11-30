import { describe, expect, it, vi } from 'vitest'
import { ApiError, type NetsuClient } from '../api/client'
import type { ControlEvent, Snapshot } from '../api/schema'
import { fixture } from '../testing/fixtures'
import { applyEvent } from './reduce'
import { createSession } from './session.svelte'

type Handlers = Parameters<NetsuClient['subscribe']>[0]

const sequence = fixture<{ initial: Snapshot; events: ControlEvent[]; final: Snapshot }>('sequence.json')

function setup(getState: () => Promise<Snapshot>) {
  let handlers!: Handlers
  const closeStream = vi.fn()
  const client: NetsuClient = {
    getState: vi.fn(getState),
    startRun: vi.fn(async () => 9),
    cancelRun: vi.fn(async () => {}),
    startHost: vi.fn(async () => {}),
    stopHost: vi.fn(async () => {}),
    subscribe(h) {
      handlers = h
      return closeStream
    },
  }
  return { client, closeStream, handlers: () => handlers }
}

const flush = () => new Promise((r) => setTimeout(r, 0))

describe('createSession', () => {
  it('loads state, then applies events with the reducer', async () => {
    const { client, handlers } = setup(async () => sequence.initial)
    const session = createSession(client)
    await flush()
    expect(session.snapshot).toEqual(sequence.initial)
    for (const e of sequence.events) handlers().onEvent(e)
    expect(session.snapshot).toEqual(sequence.final)
  })

  it('refetches on resync, so a lagged reader recovers and a stale run is not shown live', async () => {
    const live = applyEvent(sequence.initial, sequence.events[0]!) // a run_started
    const states = [live, sequence.initial]
    const { client, handlers } = setup(async () => states.shift() ?? sequence.initial)
    const session = createSession(client)
    await flush()
    expect(session.snapshot?.run).not.toBeNull()
    handlers().onResync()
    await flush()
    expect(session.snapshot?.run).toBeNull()
  })

  it('repeats the fetch when an event arrives while one is in flight', async () => {
    let release!: (s: Snapshot) => void
    const calls: Array<(s: Snapshot) => void> = []
    const { client, handlers } = setup(
      () =>
        new Promise<Snapshot>((resolve) => {
          release = resolve
          calls.push(resolve)
        }),
    )
    const session = createSession(client)
    expect(calls).toHaveLength(1)
    handlers().onEvent(sequence.events[0]!)
    release(sequence.initial)
    await flush()
    expect(calls).toHaveLength(2)
    calls[1]!(sequence.final)
    await flush()
    expect(session.snapshot).toEqual(sequence.final)
  })

  it('reports unauthorized on a 401 and closes the stream', async () => {
    const { client, closeStream } = setup(async () => {
      throw new ApiError('unauthorized', 'nope', 401)
    })
    const session = createSession(client)
    await flush()
    expect(session.status).toBe('unauthorized')
    expect(closeStream).toHaveBeenCalled()
  })

  it('surfaces other API errors as lastError and can dismiss them', async () => {
    const { client } = setup(async () => sequence.initial)
    ;(client.startRun as ReturnType<typeof vi.fn>).mockRejectedValueOnce(
      new ApiError('run_active', 'a run is already active', 409),
    )
    const session = createSession(client)
    await flush()
    await session.startRun({ transport: 'tcp', target: 'h', port: 1, duration_secs: 1, parallel: 1, reverse: false })
    expect(session.lastError).toBe('a run is already active')
    session.dismissError()
    expect(session.lastError).toBeNull()
  })

  it('remembers the id of the run it started', async () => {
    const { client } = setup(async () => sequence.initial)
    const session = createSession(client)
    await flush()
    await session.startRun({ transport: 'tcp', target: 'h', port: 1, duration_secs: 1, parallel: 1, reverse: false })
    expect(session.watchedRunId).toBe(9)
  })

  it('tracks the stream status', async () => {
    const { client, handlers } = setup(async () => sequence.initial)
    const session = createSession(client)
    await flush()
    handlers().onStatus('open')
    expect(session.status).toBe('open')
    handlers().onStatus('reconnecting')
    expect(session.status).toBe('reconnecting')
  })
})
