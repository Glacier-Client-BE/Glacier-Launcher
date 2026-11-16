/**
 * Deferred destructive actions with an Undo toast.
 *
 *   deferDelete({
 *     label: `Removed "${w.name}"`,
 *     hide: () => { worlds = worlds.filter((x) => x !== w) },   // optimistic UI removal
 *     restore: () => { worlds = [...worlds, w] },               // called on Undo
 *     commit: () => invoke('delete_world', { id: w.id }),       // runs after delayMs unless undone
 *     onError: () => reload(),                                  // optional: commit failed
 *   })
 *
 * The destructive call only happens after delayMs (default 5000). Pending commits are also
 * flushed best-effort on beforeunload / pagehide so closing the app never loses a delete.
 * Needs App.svelte to have registered its toast host (see toastBus.ts).
 */
import { toast } from './toastBus'

export interface DeferDeleteOptions {
  label: string
  commit: () => Promise<unknown> | unknown
  hide?: () => void
  restore?: () => void
  delayMs?: number
  undoLabel?: string
  onError?: (e: unknown) => void
}

const pending = new Set<() => void>()
let hooked = false

function hook() {
  if (hooked || typeof window === 'undefined') return
  hooked = true
  const flush = () => {
    for (const f of [...pending]) f()
  }
  window.addEventListener('beforeunload', flush)
  window.addEventListener('pagehide', flush)
}

export function deferDelete(o: DeferDeleteOptions): () => void {
  hook()
  const delay = o.delayMs ?? 5000
  let settled = false
  let timer: ReturnType<typeof setTimeout> | undefined

  const run = () => {
    if (settled) return
    settled = true
    if (timer) clearTimeout(timer)
    pending.delete(run)
    Promise.resolve()
      .then(o.commit)
      .catch((e) => {
        toast(`Could not complete: ${e}`, 'error')
        o.restore?.()
        o.onError?.(e)
      })
  }
  const undo = () => {
    if (settled) return
    settled = true
    if (timer) clearTimeout(timer)
    pending.delete(run)
    o.restore?.()
  }

  try {
    o.hide?.()
  } catch {
    /* ignore */
  }
  pending.add(run)
  timer = setTimeout(run, delay)
  toast(o.label, 'info', { action: { label: o.undoLabel ?? 'Undo', icon: 'fa-solid fa-rotate-left', run: undo }, duration: delay })
  return undo
}
