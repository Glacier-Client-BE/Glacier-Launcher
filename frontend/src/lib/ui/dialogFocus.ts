/**
 * Moves focus into a dialog, keeps Tab inside it and gives focus back after.
 * `[data-autofocus]` marks what should have focus first; else the box itself.
 */
const open: HTMLElement[] = []

const FOCUSABLE = 'button, input, select, textarea, summary, [href], [tabindex]:not([tabindex="-1"])'

export function dialogFocus(box: HTMLElement) {
  const before = document.activeElement as HTMLElement | null
  open.push(box)
  queueMicrotask(() => {
    if (box.contains(document.activeElement)) return
    ;(box.querySelector<HTMLElement>('[data-autofocus]') ?? box).focus()
  })

  function trap(e: KeyboardEvent) {
    // With one dialog over another, only the upper one holds the focus.
    if (e.key !== 'Tab' || open[open.length - 1] !== box) return
    const at = document.activeElement
    const items = [...box.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
      (el) => !el.matches(':disabled') && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== 'hidden',
    )
    const first = items[0]
    const last = items[items.length - 1]
    if (!first) {
      e.preventDefault()
      box.focus()
    } else if (e.shiftKey && (at === first || at === box || !box.contains(at))) {
      e.preventDefault()
      last.focus()
    } else if (!e.shiftKey && (at === last || !box.contains(at))) {
      e.preventDefault()
      first.focus()
    }
  }
  window.addEventListener('keydown', trap)
  return {
    destroy() {
      window.removeEventListener('keydown', trap)
      open.splice(open.indexOf(box), 1)
      if (before?.isConnected) before.focus()
    },
  }
}
