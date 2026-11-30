// Reactive page state: one snapshot kept current by the event stream.
//
// The stream carries no sequence numbers, so after any gap (first connect,
// reconnect, a `resync` from a lagged reader, an unparseable event) the only
// correct move is to refetch the whole snapshot. `reload` does that and
// converges: an event that arrives while a fetch is in flight may or may not be
// part of the response, so it is dropped and the fetch is repeated once more.
import { ApiError, type NetsuClient } from '../api/client'
import type { HostSpec, RunSpec, Snapshot } from '../api/schema'
import { applyEvent } from './reduce'

export type SessionStatus = 'loading' | 'open' | 'reconnecting' | 'unauthorized'

export function createSession(client: NetsuClient) {
  let snapshot = $state<Snapshot | null>(null)
  let status = $state<SessionStatus>('loading')
  let lastError = $state<string | null>(null)
  /** The run this page started or saw running; the run panel shows its outcome. */
  let watchedRunId = $state<number | null>(null)

  let destroyed = false
  let fetching = false
  let again = false

  function noteRun(next: Snapshot | null) {
    if (next?.run) watchedRunId = next.run.id
  }

  function fail(error: unknown) {
    if (error instanceof ApiError) {
      if (error.status === 401) {
        status = 'unauthorized'
        closeStream()
        return
      }
      if (error.code === 'network_error') {
        if (status !== 'unauthorized') status = 'reconnecting'
        return
      }
      lastError = error.message
      return
    }
    lastError = 'netsu sent a response this page does not understand.'
  }

  async function reload(): Promise<void> {
    if (fetching) {
      again = true
      return
    }
    fetching = true
    try {
      do {
        again = false
        const next = await client.getState()
        if (destroyed) return
        snapshot = next
        noteRun(next)
      } while (again && !destroyed)
    } catch (error) {
      if (!destroyed) fail(error)
    } finally {
      fetching = false
    }
  }

  const closeStream = client.subscribe({
    onEvent(event) {
      if (destroyed) return
      if (fetching) {
        // Unknown whether the in-flight response already includes this event.
        again = true
        return
      }
      if (!snapshot) return
      snapshot = applyEvent(snapshot, event)
      noteRun(snapshot)
    },
    onResync() {
      void reload()
    },
    onStatus(next) {
      if (destroyed || status === 'unauthorized') return
      const wasOpen = status === 'open'
      status = next
      // The first connect is not a reconnect, so the client does not ask for a
      // resync; fetch here so nothing between the first fetch and the stream
      // opening is missed.
      if (next === 'open' && !wasOpen) void reload()
    },
  })

  void reload()

  async function act(work: () => Promise<void>): Promise<void> {
    lastError = null
    try {
      await work()
      if (status !== 'open') void reload()
    } catch (error) {
      fail(error)
    }
  }

  return {
    get snapshot() {
      return snapshot
    },
    get status() {
      return status
    },
    get lastError() {
      return lastError
    },
    get watchedRunId() {
      return watchedRunId
    },
    dismissError() {
      lastError = null
    },
    startRun: (spec: RunSpec) =>
      act(async () => {
        watchedRunId = await client.startRun(spec)
      }),
    cancelRun: (id: number) => act(() => client.cancelRun(id)),
    startHost: (spec: HostSpec) => act(() => client.startHost(spec)),
    stopHost: () => act(() => client.stopHost()),
    destroy() {
      destroyed = true
      closeStream()
    },
  }
}

export type Session = ReturnType<typeof createSession>
