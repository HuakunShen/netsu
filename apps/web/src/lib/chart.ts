import type { Interval } from './api/schema'

const round = (n: number) => Number(n.toFixed(2))

/**
 * SVG path for a throughput line. X is `interval.end` scaled to the last
 * interval's `end`; Y is `bits_per_second` scaled to the maximum, floored at 1
 * so an all-zero series draws flat along the bottom instead of dividing by zero.
 * `maxBitsPerSecond` is the true maximum (0 for an all-zero or empty series).
 */
export function chartPath(
  intervals: Interval[],
  width: number,
  height: number,
): { path: string; maxBitsPerSecond: number } {
  if (intervals.length === 0) return { path: '', maxBitsPerSecond: 0 }
  const maxBitsPerSecond = Math.max(...intervals.map((i) => i.bits_per_second))
  const yScale = Math.max(1, maxBitsPerSecond)
  const lastEnd = intervals[intervals.length - 1]!.end
  const path = intervals
    .map((interval, index) => {
      const x = lastEnd > 0 ? (interval.end / lastEnd) * width : 0
      const y = height - (Math.max(0, interval.bits_per_second) / yScale) * height
      return `${index === 0 ? 'M' : 'L'}${round(x)} ${round(y)}`
    })
    .join('')
  return { path, maxBitsPerSecond }
}
