// The only thing the page knows about the netsu process: this HTTP + SSE client.
// Every response and event is parsed with the valibot schemas before use.
import * as v from 'valibot'
import {
  ApiErrorSchema,
  ControlEventSchema,
  SnapshotSchema,
  type ControlEvent,
  type HostSpec,
  type RunSpec,
  type Snapshot,
} from './schema'

export class ApiError extends Error {
  readonly code: string
  readonly status: number
  constructor(code: string, message: string, status: number) {
    super(message)
    this.name = 'ApiError'
    this.code = code
    this.status = status
  }
}

export interface NetsuClient {
  getState(): Promise<Snapshot>
  startRun(spec: RunSpec): Promise<number>
  cancelRun(id: number): Promise<void>
  startHost(spec: HostSpec): Promise<void>
  stopHost(): Promise<void>
  /** Returns a function that closes the stream. */
  subscribe(handlers: {
    onEvent(e: ControlEvent): void
    onResync(): void
    onStatus(s: 'open' | 'reconnecting'): void
  }): () => void
}

export interface ClientOptions {
  /** Defaults to the page's own origin. */
  baseUrl?: string
  token: string
  fetch?: typeof fetch
  EventSource?: typeof EventSource
}

const RUN_CREATED = v.object({ id: v.pipe(v.number(), v.integer(), v.minValue(0)) })
/** EventSource.CLOSED: the browser gave up (for example after an HTTP error). */
const ES_CLOSED = 2
const RECREATE_DELAY_MS = 2000

export function createClient(options: ClientOptions): NetsuClient {
  const base = (options.baseUrl ?? '').replace(/\/+$/, '')
  const { token } = options

  async function request(method: string, path: string, body?: unknown): Promise<Response> {
    const headers: Record<string, string> = { authorization: `Bearer ${token}` }
    const init: RequestInit = { method, headers }
    if (body !== undefined) {
      headers['content-type'] = 'application/json'
      init.body = JSON.stringify(body)
    }
    let response: Response
    try {
      response = await (options.fetch ?? fetch)(`${base}${path}`, init)
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : 'network error'
      throw new ApiError('network_error', message, 0)
    }
    if (response.ok) return response
    const text = await response.text().catch(() => '')
    let parsed: v.SafeParseResult<typeof ApiErrorSchema>
    try {
      parsed = v.safeParse(ApiErrorSchema, JSON.parse(text))
    } catch {
      parsed = v.safeParse(ApiErrorSchema, undefined)
    }
    if (parsed.success) {
      throw new ApiError(parsed.output.error.code, parsed.output.error.message, response.status)
    }
    throw new ApiError('http_error', `HTTP ${response.status}`, response.status)
  }

  return {
    async getState() {
      const response = await request('GET', '/api/v1/state')
      return v.parse(SnapshotSchema, await response.json())
    },
    async startRun(spec) {
      const response = await request('POST', '/api/v1/runs', spec)
      return v.parse(RUN_CREATED, await response.json()).id
    },
    async cancelRun(id) {
      await request('DELETE', `/api/v1/runs/${id}`)
    },
    async startHost(spec) {
      await request('POST', '/api/v1/host', spec)
    },
    async stopHost() {
      await request('DELETE', '/api/v1/host')
    },
    subscribe(handlers) {
      const Source = options.EventSource ?? EventSource
      const url = `${base}/api/v1/events?token=${encodeURIComponent(token)}`
      let source: EventSource | null = null
      let timer: ReturnType<typeof setTimeout> | undefined
      let closed = false
      // True after an error: the next open is a reconnect, so state may have
      // changed while we were away and the caller must refetch it.
      let wasDown = false

      const connect = () => {
        if (closed) return
        const es = new Source(url)
        source = es
        es.addEventListener('open', () => {
          if (closed || source !== es) return
          handlers.onStatus('open')
          if (wasDown) {
            wasDown = false
            handlers.onResync()
          }
        })
        es.addEventListener('error', () => {
          if (closed || source !== es) return
          wasDown = true
          handlers.onStatus('reconnecting')
          if (es.readyState === ES_CLOSED) {
            es.close()
            timer = setTimeout(connect, RECREATE_DELAY_MS)
          }
        })
        es.addEventListener('resync', () => {
          if (!closed && source === es) handlers.onResync()
        })
        es.addEventListener('control', (raw) => {
          if (closed || source !== es) return
          const result = parseEvent((raw as MessageEvent<string>).data)
          if (result) handlers.onEvent(result)
          // An event we cannot parse is a missed event: refetch the state.
          else handlers.onResync()
        })
      }
      connect()

      return () => {
        closed = true
        clearTimeout(timer)
        source?.close()
      }
    },
  }
}

function parseEvent(data: string): ControlEvent | null {
  try {
    const result = v.safeParse(ControlEventSchema, JSON.parse(data))
    return result.success ? result.output : null
  } catch {
    return null
  }
}
