/**
 * Stale-while-revalidate helper for read-only data (lists fetched via invoke).
 *
 *   const items = await swr<Item[]>('java-instances', () => invoke('list_java_instances'), {
 *     ttlMs: 30_000,
 *     onUpdate: (fresh) => { items = fresh },   // called ONLY when a background refetch
 *   })                                          // produced a value different from the cached one
 *
 * - If a cached value exists (memory, then localStorage under `glacier.swr.v1:`), it is
 *   returned instantly. When it is older than ttlMs (or ttlMs omitted = always revalidate)
 *   a background fetch runs and onUpdate fires with the fresh value.
 * - With no cache the promise resolves with the live fetch (errors propagate in that case only).
 * - Concurrent calls with the same key share one in-flight fetch.
 * - Storage failures (quota, private mode, corrupt JSON) are swallowed; never throws because of storage.
 * - Background-refetch errors are swallowed (stale value stays).
 * - invalidate(key) drops memory + storage; call it after any mutation of that data.
 *   invalidatePrefix('java-') drops many.
 */

const PREFIX = 'glacier.swr.v1:'

type Entry = { value: unknown; at: number }
const mem = new Map<string, Entry>()
const inflight = new Map<string, Promise<unknown>>()

function readStore(key: string): Entry | undefined {
  try {
    const raw = localStorage.getItem(PREFIX + key)
    if (!raw) return undefined
    const e = JSON.parse(raw) as Entry
    if (e && typeof e.at === 'number' && 'value' in e) return e
  } catch {
    /* unavailable or corrupt: treat as a miss */
  }
  return undefined
}

function writeStore(key: string, e: Entry) {
  try {
    localStorage.setItem(PREFIX + key, JSON.stringify(e))
  } catch {
    /* quota or unavailable: caching is optional */
  }
}

function sameValue(a: unknown, b: unknown): boolean {
  try {
    return JSON.stringify(a) === JSON.stringify(b)
  } catch {
    return false
  }
}

function fetchShared<T>(key: string, fetcher: () => Promise<T>): Promise<T> {
  const existing = inflight.get(key)
  if (existing) return existing as Promise<T>
  const p = (async () => {
    try {
      const value = await fetcher()
      const e: Entry = { value, at: Date.now() }
      mem.set(key, e)
      writeStore(key, e)
      return value
    } finally {
      inflight.delete(key)
    }
  })()
  inflight.set(key, p)
  return p
}

export interface SwrOptions<T> {
  /** Age after which the cached value is considered stale and revalidated. Default 0 (always revalidate). */
  ttlMs?: number
  /** Called when a background revalidation yields a value different from what was returned. */
  onUpdate?: (fresh: T) => void
}

export async function swr<T>(key: string, fetcher: () => Promise<T>, opts: SwrOptions<T> = {}): Promise<T> {
  const ttl = opts.ttlMs ?? 0
  const cached = mem.get(key) ?? readStore(key)
  if (cached) {
    if (!mem.has(key)) mem.set(key, cached)
    if (Date.now() - cached.at >= ttl) {
      fetchShared(key, fetcher)
        .then((fresh) => {
          if (!sameValue(fresh, cached.value)) opts.onUpdate?.(fresh)
        })
        .catch(() => {})
    }
    return cached.value as T
  }
  return fetchShared(key, fetcher)
}

/** Synchronous peek at the cached value (memory or storage) for first-paint; undefined on miss. */
export function peek<T>(key: string): T | undefined {
  const e = mem.get(key) ?? readStore(key)
  return e ? (e.value as T) : undefined
}

export function invalidate(key: string) {
  mem.delete(key)
  try {
    localStorage.removeItem(PREFIX + key)
  } catch {
    /* ignore */
  }
}

export function invalidatePrefix(prefix: string) {
  for (const k of [...mem.keys()]) if (k.startsWith(prefix)) mem.delete(k)
  try {
    for (let i = localStorage.length - 1; i >= 0; i--) {
      const k = localStorage.key(i)
      if (k && k.startsWith(PREFIX + prefix)) localStorage.removeItem(k)
    }
  } catch {
    /* ignore */
  }
}
