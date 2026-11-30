import { describe, expect, it } from 'vitest'
import { formatBits, formatBytes } from './format'

// Expected strings follow netsu-rs/src/format.rs `format_bits` / `format_bytes`
// (the two doc-comment examples `1_500_000 -> "1.43 MBytes"` and
// `"1.50 Mbits/sec"`, plus values checked against the same algorithm).
describe('formatBits', () => {
  it.each([
    [0, '0 bits/sec'],
    [999, '999 bits/sec'],
    [1000, '1 Kbits/sec'],
    [1_500_000, '1.50 Mbits/sec'],
    [12_345_678, '12.35 Mbits/sec'],
    [99_999_999, '100.00 Mbits/sec'],
    [1_000_000_000, '1 Gbits/sec'],
    [123_456_789_012, '123 Gbits/sec'],
  ])('formats %d as %s', (input, expected) => {
    expect(formatBits(input)).toBe(expected)
  })

  it('treats negative and non-finite input as zero', () => {
    expect(formatBits(-5)).toBe('0 bits/sec')
    expect(formatBits(Number.NaN)).toBe('0 bits/sec')
  })
})

describe('formatBytes', () => {
  it.each([
    [0, '0 Bytes'],
    [1023, '1023 Bytes'],
    [1024, '1 KBytes'],
    [1_500_000, '1.43 MBytes'],
    [104_857_600, '100 MBytes'],
    [1_073_741_824, '1 GBytes'],
    [5_000_000_000_000, '4.55 TBytes'],
  ])('formats %d as %s', (input, expected) => {
    expect(formatBytes(input)).toBe(expected)
  })
})
