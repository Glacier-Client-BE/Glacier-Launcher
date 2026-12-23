import { invoke, convertFileSrc } from '@tauri-apps/api/core'

/** One thumbnail request per source path+edge for the lifetime of the page. */
const pending = new Map<string, Promise<string>>()

/** Resolves to a URL of a small cached JPEG for `path` (never the original). */
export function thumbUrl(path: string, edge = 320): Promise<string> {
  const key = `${edge}|${path}`
  let p = pending.get(key)
  if (!p) {
    p = invoke<string>('image_thumb', { path, edge }).then((thumb) => convertFileSrc(thumb))
    // Drop failures so a later render can retry.
    p.catch(() => pending.delete(key))
    pending.set(key, p)
  }
  return p
}
