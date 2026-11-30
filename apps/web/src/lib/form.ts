// Form rules for the Run and Host cards. Only presentation and "can Start be
// pressed" live here; the server validates every field again and its error
// message is what the page shows.
import type { HostSpec, RunSpec, TransportKind } from './api/schema'

export function targetLabel(transport: TransportKind): string {
  if (transport === 'iroh') return 'Code or ticket'
  if (transport === 'webrtc') return 'Room code'
  return 'Host'
}

export const showsPort = (t: TransportKind) => t !== 'iroh' && t !== 'webrtc'
export const showsBandwidth = (t: TransportKind) => t === 'udp'
export const showsSignalUrl = (t: TransportKind) => t === 'webrtc'
/** The host side of a tcp host already serves udp tests, so udp is not offered. */
export const hostTransports = (transports: TransportKind[]) => transports.filter((t) => t !== 'udp')

export interface RunForm {
  transport: TransportKind
  target: string
  port: string
  duration: string
  parallel: string
  reverse: boolean
  bandwidth: string
  signalUrl: string
}

export interface HostForm {
  transport: TransportKind
  port: string
  signalUrl: string
}

export const defaultRunForm = (): RunForm => ({
  transport: 'tcp',
  target: '',
  port: '5201',
  duration: '10',
  parallel: '1',
  reverse: false,
  bandwidth: '',
  signalUrl: '',
})

export const defaultHostForm = (): HostForm => ({ transport: 'tcp', port: '5201', signalUrl: '' })

function whole(text: string, min: number, max: number): number | null {
  if (!/^\d+$/.test(text.trim())) return null
  const n = Number(text.trim())
  return n >= min && n <= max ? n : null
}

const optional = (text: string): string | null => (text.trim() === '' ? null : text.trim())

/** Returns the spec, or null when the form is not yet complete or in range. */
export function runSpecFromForm(form: RunForm): RunSpec | null {
  const target = form.target.trim()
  const duration = whole(form.duration, 1, 3600)
  const parallel = whole(form.parallel, 1, 32)
  const port = showsPort(form.transport) ? whole(form.port, 1, 65535) : 0
  if (!target || duration === null || parallel === null || port === null) return null
  return {
    transport: form.transport,
    target,
    port: port || 5201,
    duration_secs: duration,
    parallel,
    reverse: form.reverse,
    bandwidth: showsBandwidth(form.transport) ? optional(form.bandwidth) : null,
    len: null,
    signal_url: showsSignalUrl(form.transport) ? optional(form.signalUrl) : null,
  }
}

export function hostSpecFromForm(form: HostForm): HostSpec | null {
  const port = showsPort(form.transport) ? whole(form.port, 1, 65535) : 0
  if (port === null) return null
  return {
    transport: form.transport,
    port: port || 5201,
    signal_url: showsSignalUrl(form.transport) ? optional(form.signalUrl) : null,
  }
}
