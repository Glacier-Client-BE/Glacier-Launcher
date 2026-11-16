/**
 * Svelte action: Amazon-style "safe triangle" for hover submenus/dropdown trees.
 *
 *   <div class="menu-item" use:safeTriangle={{ submenu: () => subEl, onClose: () => (open = false) }}>
 *     ...
 *     <div class="submenu" bind:this={subEl}>...</div>
 *   </div>
 *
 * While the pointer leaves the trigger heading toward the open submenu (inside the cone from the
 * last pointer position to the submenu's near edge corners), `onClose` is held off for graceMs
 * (default 300). Any move that leaves the cone, entering the submenu, or re-entering the trigger
 * resolves it. Passive listeners, no layout reads except on pointerleave.
 *
 * The consumer keeps the submenu open via its own mouseenter/mouseleave; this action calls
 * `onClose` ONLY after the grace period expires (use it instead of closing on mouseleave).
 */
export interface SafeTriangleOptions {
  submenu: () => HTMLElement | null | undefined
  onClose: () => void
  graceMs?: number
}

type P = { x: number; y: number }

function sign(a: P, b: P, c: P) {
  return (a.x - c.x) * (b.y - c.y) - (b.x - c.x) * (a.y - c.y)
}
function inTriangle(p: P, a: P, b: P, c: P) {
  const d1 = sign(p, a, b)
  const d2 = sign(p, b, c)
  const d3 = sign(p, c, a)
  const neg = d1 < 0 || d2 < 0 || d3 < 0
  const pos = d1 > 0 || d2 > 0 || d3 > 0
  return !(neg && pos)
}

export function safeTriangle(node: HTMLElement, initial: SafeTriangleOptions) {
  let opts = initial
  let timer: ReturnType<typeof setTimeout> | undefined
  let tracking = false
  let last: P = { x: 0, y: 0 }

  const stop = () => {
    tracking = false
    if (timer) clearTimeout(timer)
    timer = undefined
    document.removeEventListener('pointermove', onMove)
  }
  const arm = () => {
    if (timer) clearTimeout(timer)
    timer = setTimeout(() => {
      stop()
      opts.onClose()
    }, opts.graceMs ?? 300)
  }
  const onMove = (e: PointerEvent) => {
    const sub = opts.submenu()
    if (!sub) return stop()
    const p = { x: e.clientX, y: e.clientY }
    const r = sub.getBoundingClientRect()
    if (p.x >= r.left && p.x <= r.right && p.y >= r.top && p.y <= r.bottom) return stop()
    const nr = node.getBoundingClientRect()
    if (p.x >= nr.left && p.x <= nr.right && p.y >= nr.top && p.y <= nr.bottom) return stop()
    // submenu on the right or left of the trigger: use the near vertical edge
    const nearX = r.left >= nr.right - 1 ? r.left : r.right
    const inCone = inTriangle(p, last, { x: nearX, y: r.top }, { x: nearX, y: r.bottom })
    if (inCone) arm()
    else {
      stop()
      opts.onClose()
    }
    last = p
  }
  const onLeave = (e: PointerEvent) => {
    last = { x: e.clientX, y: e.clientY }
    if (!opts.submenu()) return opts.onClose()
    tracking = true
    arm()
    document.addEventListener('pointermove', onMove, { passive: true })
  }
  const onEnter = () => {
    if (tracking) stop()
  }

  node.addEventListener('pointerleave', onLeave)
  node.addEventListener('pointerenter', onEnter)
  return {
    update(o: SafeTriangleOptions) {
      opts = o
    },
    destroy() {
      stop()
      node.removeEventListener('pointerleave', onLeave)
      node.removeEventListener('pointerenter', onEnter)
    },
  }
}
