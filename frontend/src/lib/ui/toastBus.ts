/**
 * Module-level bridge to App.svelte's toast host, so any view/helper can raise a toast
 * (including one with an action button) without receiving the onToast prop.
 *
 *   import { toast } from './ui/toastBus'
 *   toast('Removed "Foo"', 'info', { action: { label: 'Undo', run: restore }, duration: 5000 })
 *
 * App.svelte registers its showToast via setToastHandler() on mount. Before registration
 * (or in tests) toast() is a harmless no-op.
 */
export type ToastAction = { label: string; icon?: string; run: () => void }
export type ToastOptions = { action?: ToastAction; duration?: number }
export type ToastHandler = (message: string, kind?: string, opts?: ToastOptions) => void

let handler: ToastHandler | null = null

export function setToastHandler(h: ToastHandler | null) {
  handler = h
}

export function toast(message: string, kind: string = 'info', opts?: ToastOptions) {
  try {
    handler?.(message, kind, opts)
  } catch {
    /* a toast must never break the caller */
  }
}
