import { describe, expect, it } from 'vitest'
import {
  defaultHostForm,
  defaultRunForm,
  hostSpecFromForm,
  hostTransports,
  runSpecFromForm,
  showsPort,
  targetLabel,
} from './form'

describe('runSpecFromForm', () => {
  it('builds a tcp spec once a host is typed', () => {
    const spec = runSpecFromForm({ ...defaultRunForm(), target: ' 10.0.0.2 ' })
    expect(spec).toEqual({
      transport: 'tcp',
      target: '10.0.0.2',
      port: 5201,
      duration_secs: 10,
      parallel: 1,
      reverse: false,
      bandwidth: null,
      len: null,
      signal_url: null,
    })
  })

  it('is null for a blank target, a bad port, or an out-of-range duration', () => {
    expect(runSpecFromForm(defaultRunForm())).toBeNull()
    expect(runSpecFromForm({ ...defaultRunForm(), target: 'a', port: '0' })).toBeNull()
    expect(runSpecFromForm({ ...defaultRunForm(), target: 'a', port: 'abc' })).toBeNull()
    expect(runSpecFromForm({ ...defaultRunForm(), target: 'a', duration: '3601' })).toBeNull()
    expect(runSpecFromForm({ ...defaultRunForm(), target: 'a', parallel: '33' })).toBeNull()
  })

  it('keeps bandwidth only for udp and signal url only for webrtc', () => {
    const udp = runSpecFromForm({ ...defaultRunForm(), transport: 'udp', target: 'h', bandwidth: '5M', signalUrl: 'x' })
    expect(udp?.bandwidth).toBe('5M')
    expect(udp?.signal_url).toBeNull()
    const rtc = runSpecFromForm({ ...defaultRunForm(), transport: 'webrtc', target: 'room', bandwidth: '5M', signalUrl: 'https://s/v1/signal' })
    expect(rtc?.bandwidth).toBeNull()
    expect(rtc?.signal_url).toBe('https://s/v1/signal')
  })

  it('ignores the port for iroh and webrtc', () => {
    expect(runSpecFromForm({ ...defaultRunForm(), transport: 'iroh', target: 'code', port: 'junk' })?.transport).toBe('iroh')
  })
})

describe('hostSpecFromForm and helpers', () => {
  it('builds a host spec and rejects a bad port', () => {
    expect(hostSpecFromForm(defaultHostForm())).toEqual({ transport: 'tcp', port: 5201, signal_url: null })
    expect(hostSpecFromForm({ ...defaultHostForm(), port: '70000' })).toBeNull()
  })

  it('labels the target and hides the port per transport', () => {
    expect(targetLabel('iroh')).toBe('Code or ticket')
    expect(targetLabel('webrtc')).toBe('Room code')
    expect(targetLabel('tcp')).toBe('Host')
    expect(showsPort('iroh')).toBe(false)
    expect(showsPort('quic')).toBe(true)
  })

  it('never offers udp as a host', () => {
    expect(hostTransports(['tcp', 'udp', 'quic'])).toEqual(['tcp', 'quic'])
  })
})
