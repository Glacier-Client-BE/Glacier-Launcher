/**
 * Idempotency guard for buttons that kick off install / launch / download / delete.
 *
 *   async function install(id: string) {
 *     await once('install:' + id, async () => { await invoke('install_thing', { id }) })
 *   }
 *   <button disabled={isBusy('install:' + id)} ...>      // reactive: re-reads busyKeys
 *
 * once() ignores re-entry (returns undefined) while a run with the same key is in flight and
 * always releases the key in finally, even when fn throws (the error is rethrown to the caller).
 * busyKeys is a Svelte 5 reactive set; isBusy() reads it so templates update automatically.
 */
import { SvelteSet } from 'svelte/reactivity'

export const busyKeys = new SvelteSet<string>()

export function isBusy(key: string): boolean {
  return busyKeys.has(key)
}

export async function once<T>(key: string, fn: () => Promise<T> | T): Promise<T | undefined> {
  if (busyKeys.has(key)) return undefined
  busyKeys.add(key)
  try {
    return await fn()
  } finally {
    busyKeys.delete(key)
  }
}
