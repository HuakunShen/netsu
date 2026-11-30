import { describe, expect, it, vi } from 'vitest'
import { fixture } from '../testing/fixtures'
import type { ControlEvent, RunSpec, Snapshot } from './schema'
import { ApiError, createClient } from './client'

type Listener = (event: { data?: string }) => void

class FakeEventSource {
  static instances: FakeEventSource[] = []
  readyState = 0
  closed = false
  private listeners = new Map<string, Listener[]>()
  constructor(public url: string) {
    FakeEventSource.instances.push(this)
  }
  addEventListener(type: string, listener: Listener) {
    this.listeners.set(type, [...(this.listeners.get(type) ?? []), listener])
  }
  close() {
    this.closed = true
    this.readyState = 2
  }
  emit(type: string, data?: string) {
    for (const l of this.listeners.get(type) ?? []) l({ data })
  }
}

function setup(fetchImpl?: typeof fetch, baseUrl?: string) {
  FakeEventSource.instances = []
  const fetchMock = vi.fn(
    fetchImpl ?? (async () => new Response(JSON.stringify(fixture('snapshot.json')), { status: 200 })),
  )
  const client = createClient({
    baseUrl,
    token: 'a b&c',
    fetch: fetchMock as unknown as typeof fetch,
    EventSource: FakeEventSource as unknown as typeof EventSource,
  })
  return { client, fetchMock }
}

const spec: RunSpec = {
  transport: 'tcp',
  target: '127.0.0.1',
  port: 5201,
  duration_secs: 5,
  parallel: 1,
  reverse: false,
}

function handlers() {
  return {
    onEvent: vi.fn<(e: ControlEvent) => void>(),
    onResync: vi.fn(),
    onStatus: vi.fn<(s: 'open' | 'reconnecting') => void>(),
  }
}

describe('client requests', () => {
  it('sends the bearer token on every request', async () => {
    const { client, fetchMock } = setup(async (input, init) => {
      const url = String(input)
      if (init?.method === 'POST' && url.endsWith('/runs')) return new Response('{"id":3}', { status: 201 })
      if (init?.method === 'POST') return new Response(null, { status: 202 })
      if (init?.method === 'DELETE') return new Response(null, { status: 204 })
      return new Response(JSON.stringify(fixture('snapshot.json')), { status: 200 })
    })
    await client.getState()
    await client.startRun(spec)
    await client.cancelRun(3)
    await client.startHost({ transport: 'tcp', port: 5201 })
    await client.stopHost()
    expect(fetchMock).toHaveBeenCalledTimes(5)
    for (const [, init] of fetchMock.mock.calls) {
      expect(new Headers(init?.headers).get('authorization')).toBe('Bearer a b&c')
    }
    const calls = fetchMock.mock.calls.map(([url, init]) => `${init?.method ?? 'GET'} ${String(url)}`)
    expect(calls).toEqual([
      'GET /api/v1/state',
      'POST /api/v1/runs',
      'DELETE /api/v1/runs/3',
      'POST /api/v1/host',
      'DELETE /api/v1/host',
    ])
  })

  it('startRun posts the spec as JSON and returns the id', async () => {
    const { client, fetchMock } = setup(async () => new Response('{"id":42}', { status: 201 }))
    await expect(client.startRun(spec)).resolves.toBe(42)
    const init = fetchMock.mock.calls[0]?.[1]
    expect(new Headers(init?.headers).get('content-type')).toBe('application/json')
    expect(JSON.parse(String(init?.body))).toEqual(spec)
  })

  it('prefixes the base URL', async () => {
    const { client, fetchMock } = setup(undefined, 'http://example.test:5280/')
    await client.getState()
    expect(fetchMock.mock.calls[0]?.[0]).toBe('http://example.test:5280/api/v1/state')
  })

  it('getState parses the body with SnapshotSchema and returns it', async () => {
    const { client } = setup()
    const snapshot: Snapshot = await client.getState()
    expect(snapshot.version).toBe('0.0.0-fixture')
  })

  it('getState throws on a malformed body', async () => {
    const { client } = setup(async () => new Response('{"version":1}', { status: 200 }))
    await expect(client.getState()).rejects.toThrow()
  })

  it('maps an error body to ApiError with code and status', async () => {
    const body = { error: fixture('error.json') }
    const { client } = setup(async () => new Response(JSON.stringify(body), { status: 409 }))
    const err = await client.startRun(spec).catch((e: unknown) => e)
    expect(err).toBeInstanceOf(ApiError)
    expect(err).toMatchObject({ code: 'run_active', status: 409, message: 'a run is already active' })
  })

  it('maps a non-JSON error response to ApiError code "http_error"', async () => {
    const { client } = setup(async () => new Response('<html>bad gateway</html>', { status: 502 }))
    const err = await client.getState().catch((e: unknown) => e)
    expect(err).toBeInstanceOf(ApiError)
    expect(err).toMatchObject({ code: 'http_error', status: 502 })
  })

  it('maps a network failure to ApiError code "network_error"', async () => {
    const { client } = setup(async () => {
      throw new TypeError('Failed to fetch')
    })
    await expect(client.getState()).rejects.toMatchObject({ code: 'network_error', status: 0 })
  })
})

describe('client event stream', () => {
  it('subscribes to <baseUrl>/api/v1/events?token=<urlencoded token>', () => {
    const { client } = setup(undefined, 'http://h:1')
    client.subscribe(handlers())
    expect(FakeEventSource.instances[0]?.url).toBe('http://h:1/api/v1/events?token=a%20b%26c')
  })

  it('calls onEvent for "control" events and onResync for "resync"', () => {
    const { client } = setup()
    const h = handlers()
    client.subscribe(h)
    const es = FakeEventSource.instances[0]!
    const events = fixture<ControlEvent[]>('events.json')
    es.emit('control', JSON.stringify(events[0]))
    expect(h.onEvent).toHaveBeenCalledWith(events[0])
    es.emit('resync', '')
    expect(h.onResync).toHaveBeenCalledTimes(1)
  })

  it('skips a control event that fails schema parsing and calls onResync instead', () => {
    const { client } = setup()
    const h = handlers()
    client.subscribe(h)
    const es = FakeEventSource.instances[0]!
    es.emit('control', JSON.stringify({ type: 'nope' }))
    es.emit('control', 'not json')
    expect(h.onEvent).not.toHaveBeenCalled()
    expect(h.onResync).toHaveBeenCalledTimes(2)
  })

  it('reports reconnecting on error and open on reopen, and calls onResync after a reopen', () => {
    const { client } = setup()
    const h = handlers()
    client.subscribe(h)
    const es = FakeEventSource.instances[0]!
    es.emit('open')
    expect(h.onStatus).toHaveBeenLastCalledWith('open')
    expect(h.onResync).not.toHaveBeenCalled()
    es.emit('error')
    expect(h.onStatus).toHaveBeenLastCalledWith('reconnecting')
    es.emit('open')
    expect(h.onStatus).toHaveBeenLastCalledWith('open')
    expect(h.onResync).toHaveBeenCalledTimes(1)
  })

  it('recreates a source the browser gave up on, and stops after close', () => {
    vi.useFakeTimers()
    try {
      const { client } = setup()
      const h = handlers()
      const close = client.subscribe(h)
      const first = FakeEventSource.instances[0]!
      first.readyState = 2
      first.emit('error')
      vi.advanceTimersByTime(2500)
      expect(FakeEventSource.instances).toHaveLength(2)
      FakeEventSource.instances[1]!.emit('open')
      expect(h.onResync).toHaveBeenCalledTimes(1)
      close()
      expect(FakeEventSource.instances[1]!.closed).toBe(true)
      FakeEventSource.instances[1]!.readyState = 2
      FakeEventSource.instances[1]!.emit('error')
      vi.advanceTimersByTime(5000)
      expect(FakeEventSource.instances).toHaveLength(2)
    } finally {
      vi.useRealTimers()
    }
  })
})
