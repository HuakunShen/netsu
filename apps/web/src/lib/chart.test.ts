import { describe, expect, it } from 'vitest'
import type { Interval } from './api/schema'
import { chartPath } from './chart'

const at = (end: number, bits_per_second: number): Interval => ({
  start: end - 1,
  end,
  bytes: 0,
  bits_per_second,
})

describe('chartPath', () => {
  it('returns an empty path for no intervals', () => {
    expect(chartPath([], 300, 100)).toEqual({ path: '', maxBitsPerSecond: 0 })
  })

  it('draws one interval as a single move command', () => {
    const { path, maxBitsPerSecond } = chartPath([at(1, 50)], 300, 100)
    expect(path).toBe('M300 0')
    expect(maxBitsPerSecond).toBe(50)
  })

  it('draws an all-zero series as a flat line at the bottom with no NaN', () => {
    const { path } = chartPath([at(1, 0), at(2, 0), at(3, 0)], 300, 100)
    expect(path).not.toContain('NaN')
    expect(path).toBe('M100 100L200 100L300 100')
  })

  it('scales three known points into a 300 by 100 box', () => {
    const { path, maxBitsPerSecond } = chartPath([at(1, 10), at(2, 20), at(3, 40)], 300, 100)
    expect(path).toBe('M100 75L200 50L300 0')
    expect(maxBitsPerSecond).toBe(40)
  })

  it('rounds coordinates to two decimals', () => {
    const { path } = chartPath([at(1, 1), at(3, 3)], 100, 100)
    expect(path).toBe('M33.33 66.67L100 0')
  })

  it('does not divide by zero when the last interval ends at 0', () => {
    expect(chartPath([at(0, 5)], 300, 100).path).not.toContain('NaN')
  })
})
