// Mirrors netsu-rs/src/format.rs `format_bits` / `format_bytes` so the page
// prints the same numbers as the CLI.

/** iperf3-style rounding: integers and values >= 100 print whole, else 2 dp. */
function fmtValue(value: number): string {
  return value >= 100 || Number.isInteger(value) ? String(Math.round(value)) : value.toFixed(2)
}

function scale(n: number, base: number, units: string[]): string {
  let value = Number.isFinite(n) && n > 0 ? n : 0
  let i = 0
  while (value >= base && i < units.length - 1) {
    value /= base
    i++
  }
  return `${fmtValue(value)} ${units[i]}`
}

/** `1_500_000` -> `"1.50 Mbits/sec"` (1000-based). */
export function formatBits(bitsPerSecond: number): string {
  return scale(bitsPerSecond, 1000, ['bits/sec', 'Kbits/sec', 'Mbits/sec', 'Gbits/sec'])
}

/** `1_500_000` -> `"1.43 MBytes"` (1024-based). */
export function formatBytes(n: number): string {
  return scale(n, 1024, ['Bytes', 'KBytes', 'MBytes', 'GBytes', 'TBytes'])
}
