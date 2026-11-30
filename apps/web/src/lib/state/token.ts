// The page token. It arrives once as `?token=`, is kept in sessionStorage and
// removed from the address bar so it is not left in history or screenshots.
// Storage can be blocked (private windows, strict settings): every access is
// guarded and the page still works from the address token alone.
const KEY = 'netsu.token'

function read(storage: Storage): string | null {
  try {
    return storage.getItem(KEY) || null
  } catch {
    return null
  }
}

export function saveToken(storage: Storage, token: string): void {
  try {
    storage.setItem(KEY, token)
  } catch {
    // Storage unavailable: the token lives for this page load only.
  }
}

export function clearToken(storage: Storage): void {
  try {
    storage.removeItem(KEY)
  } catch {
    // Nothing to clear.
  }
}

export function takeToken(location: Location, history: History, storage: Storage): string | null {
  const params = new URLSearchParams(location.search)
  const fromUrl = params.get('token')
  if (fromUrl) {
    saveToken(storage, fromUrl)
    params.delete('token')
    const query = params.toString()
    history.replaceState(null, '', `${location.pathname}${query ? `?${query}` : ''}${location.hash}`)
    return fromUrl
  }
  return read(storage)
}
