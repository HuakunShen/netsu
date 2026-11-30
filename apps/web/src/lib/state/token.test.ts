import { describe, expect, it } from 'vitest'
import { clearToken, saveToken, takeToken } from './token'

function fakeStorage(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial))
  return {
    data,
    storage: {
      getItem: (k: string) => data.get(k) ?? null,
      setItem: (k: string, v: string) => void data.set(k, v),
      removeItem: (k: string) => void data.delete(k),
    } as unknown as Storage,
  }
}

function fakeLocation(url: string) {
  const u = new URL(url)
  return { pathname: u.pathname, search: u.search, hash: u.hash } as Location
}

function fakeHistory() {
  const calls: string[] = []
  return {
    calls,
    history: { replaceState: (_s: unknown, _t: string, url: string) => void calls.push(url) } as unknown as History,
  }
}

const throwingStorage = {
  getItem() {
    throw new Error('blocked')
  },
  setItem() {
    throw new Error('blocked')
  },
  removeItem() {
    throw new Error('blocked')
  },
} as unknown as Storage

describe('takeToken', () => {
  it('reads the token, stores it and strips only that parameter from the address', () => {
    const { data, storage } = fakeStorage()
    const { calls, history } = fakeHistory()
    const token = takeToken(fakeLocation('http://h:5280/?token=dev&x=1#frag'), history, storage)
    expect(token).toBe('dev')
    expect(data.get('netsu.token')).toBe('dev')
    expect(calls).toEqual(['/?x=1#frag'])
  })

  it('strips a lone token parameter down to the bare path', () => {
    const { storage } = fakeStorage()
    const { calls, history } = fakeHistory()
    takeToken(fakeLocation('http://h/?token=dev'), history, storage)
    expect(calls).toEqual(['/'])
  })

  it('falls back to storage without touching the address', () => {
    const { storage } = fakeStorage({ 'netsu.token': 'saved' })
    const { calls, history } = fakeHistory()
    expect(takeToken(fakeLocation('http://h/'), history, storage)).toBe('saved')
    expect(calls).toEqual([])
  })

  it('prefers the address token over the stored one', () => {
    const { data, storage } = fakeStorage({ 'netsu.token': 'old' })
    const { history } = fakeHistory()
    expect(takeToken(fakeLocation('http://h/?token=new'), history, storage)).toBe('new')
    expect(data.get('netsu.token')).toBe('new')
  })

  it('returns null when there is neither', () => {
    const { storage } = fakeStorage()
    const { history } = fakeHistory()
    expect(takeToken(fakeLocation('http://h/'), history, storage)).toBeNull()
  })

  it('ignores an empty token parameter', () => {
    const { storage } = fakeStorage()
    const { history } = fakeHistory()
    expect(takeToken(fakeLocation('http://h/?token='), history, storage)).toBeNull()
  })

  it('survives a storage that throws', () => {
    const { calls, history } = fakeHistory()
    expect(takeToken(fakeLocation('http://h/?token=dev'), history, throwingStorage)).toBe('dev')
    expect(calls).toEqual(['/'])
    expect(takeToken(fakeLocation('http://h/'), history, throwingStorage)).toBeNull()
  })
})

describe('saveToken and clearToken', () => {
  it('stores and removes the token', () => {
    const { data, storage } = fakeStorage()
    saveToken(storage, 'abc')
    expect(data.get('netsu.token')).toBe('abc')
    clearToken(storage)
    expect(data.has('netsu.token')).toBe(false)
  })

  it('does not throw when storage throws', () => {
    expect(() => saveToken(throwingStorage, 'abc')).not.toThrow()
    expect(() => clearToken(throwingStorage)).not.toThrow()
  })
})
