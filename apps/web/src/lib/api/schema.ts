// valibot mirror of `netsu::control` (netsu-rs/src/control/types.rs). Every API
// response and event is parsed with these before the page touches it.
import * as v from 'valibot'

const count = v.pipe(v.number(), v.integer(), v.minValue(0))
const port = v.pipe(v.number(), v.integer(), v.minValue(0), v.maxValue(65535))

export const TransportKindSchema = v.picklist(['tcp', 'udp', 'ws', 'quic', 'iroh', 'webrtc'])
export type TransportKind = v.InferOutput<typeof TransportKindSchema>

/** Fields the server serializes as `null` are optional on the way out. */
const optionalText = v.optional(v.nullable(v.string()))

export const RunSpecSchema = v.object({
  transport: TransportKindSchema,
  target: v.string(),
  port,
  duration_secs: count,
  parallel: count,
  reverse: v.boolean(),
  bandwidth: optionalText,
  len: optionalText,
  signal_url: optionalText,
  interface: optionalText,
})
export type RunSpec = v.InferOutput<typeof RunSpecSchema>

export const HostSpecSchema = v.object({
  transport: TransportKindSchema,
  port,
  signal_url: optionalText,
})
export type HostSpec = v.InferOutput<typeof HostSpecSchema>

export const IntervalSchema = v.object({
  start: v.number(),
  end: v.number(),
  bytes: count,
  bits_per_second: v.number(),
})
export type Interval = v.InferOutput<typeof IntervalSchema>

export const UdpSummarySchema = v.object({
  jitter_ms: v.number(),
  lost: count,
  packets: count,
  lost_percent: v.number(),
})
export type UdpSummary = v.InferOutput<typeof UdpSummarySchema>

export const RunSummarySchema = v.object({
  duration_seconds: v.number(),
  sent_bytes: count,
  received_bytes: count,
  send_bits_per_second: v.number(),
  receive_bits_per_second: v.number(),
  udp: v.nullable(UdpSummarySchema),
  /** `client::connection_json` output, or null. */
  connection: v.unknown(),
})
export type RunSummary = v.InferOutput<typeof RunSummarySchema>

export const HostInfoSchema = v.object({
  transport: TransportKindSchema,
  port: v.nullable(port),
  addresses: v.array(v.string()),
  code: v.nullable(v.string()),
  ticket: v.nullable(v.string()),
  client_command: v.string(),
})
export type HostInfo = v.InferOutput<typeof HostInfoSchema>

export const RunFailureKindSchema = v.picklist(['cancelled', 'error'])
export type RunFailureKind = v.InferOutput<typeof RunFailureKindSchema>

export const ControlEventSchema = v.variant('type', [
  v.object({
    type: v.literal('run_started'),
    id: count,
    spec: RunSpecSchema,
    started_at_ms: count,
  }),
  v.object({ type: v.literal('run_interval'), id: count, interval: IntervalSchema }),
  v.object({ type: v.literal('run_finished'), id: count, summary: RunSummarySchema }),
  v.object({
    type: v.literal('run_failed'),
    id: count,
    kind: RunFailureKindSchema,
    message: v.string(),
  }),
  v.object({ type: v.literal('host_starting'), spec: HostSpecSchema }),
  v.object({ type: v.literal('host_listening'), info: HostInfoSchema }),
  v.object({ type: v.literal('host_interval'), interval: IntervalSchema }),
  v.object({
    type: v.literal('host_test_complete'),
    duration_seconds: v.number(),
    bytes: count,
    bits_per_second: v.number(),
  }),
  v.object({ type: v.literal('host_stopped'), reason: v.nullable(v.string()) }),
])
export type ControlEvent = v.InferOutput<typeof ControlEventSchema>

export const RunOutcomeSchema = v.variant('type', [
  v.object({ type: v.literal('finished'), summary: RunSummarySchema }),
  v.object({ type: v.literal('failed'), kind: RunFailureKindSchema, message: v.string() }),
])
export type RunOutcome = v.InferOutput<typeof RunOutcomeSchema>

export const RunRecordSchema = v.object({
  id: count,
  spec: RunSpecSchema,
  started_at_ms: count,
  outcome: RunOutcomeSchema,
})
export type RunRecord = v.InferOutput<typeof RunRecordSchema>

export const ActiveRunSchema = v.object({
  id: count,
  spec: RunSpecSchema,
  started_at_ms: count,
  intervals: v.array(IntervalSchema),
})
export type ActiveRun = v.InferOutput<typeof ActiveRunSchema>

export const HostTestSchema = v.object({
  duration_seconds: v.number(),
  bytes: count,
  bits_per_second: v.number(),
})
export type HostTest = v.InferOutput<typeof HostTestSchema>

export const HostStateSchema = v.object({
  spec: HostSpecSchema,
  phase: v.picklist(['starting', 'listening']),
  info: v.nullable(HostInfoSchema),
  intervals: v.array(IntervalSchema),
  last_test: v.nullable(HostTestSchema),
})
export type HostState = v.InferOutput<typeof HostStateSchema>

export const SnapshotSchema = v.object({
  version: v.string(),
  transports: v.array(TransportKindSchema),
  run: v.nullable(ActiveRunSchema),
  host: v.nullable(HostStateSchema),
  host_stop_reason: v.nullable(v.string()),
  /** Newest first. */
  history: v.array(RunRecordSchema),
})
export type Snapshot = v.InferOutput<typeof SnapshotSchema>

/** HTTP error envelope: `{ "error": { "code": "...", "message": "..." } }`. */
export const ApiErrorSchema = v.object({
  error: v.object({ code: v.string(), message: v.string() }),
})
