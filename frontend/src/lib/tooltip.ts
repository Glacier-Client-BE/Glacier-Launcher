/**
 * One floating tooltip for every `[data-tooltip]` element.
 *
 * The old CSS `::after` tooltips lived inside each element, so any ancestor with
 * `overflow: hidden` clipped them and any stacking context buried them under
 * neighbouring panels. This renders a single `position: fixed` bubble on <body>
 * at the top z-index, clamps it inside the window and flips it when it would
 * overflow. `data-tooltip-pos` = top | right | bottom | left (default bottom).
 */
type Pos = 'top' | 'right' | 'bottom' | 'left'

const GAP = 8
const EDGE = 6

let tip: HTMLDivElement | null = null
let target: HTMLElement | null = null
let showTimer: ReturnType<typeof setTimeout> | null = null
let observer: MutationObserver | null = null

function el(): HTMLDivElement {
  if (tip) return tip
  tip = document.createElement('div')
  tip.className = 'gl-tooltip'
  tip.setAttribute('role', 'tooltip')
  // Self-contained styling so it also works in windows that don't load app.css.
  tip.style.cssText = [
    'position:fixed', 'left:0', 'top:0', 'z-index:2147483647', 'pointer-events:none',
    'max-width:320px', 'width:max-content', 'padding:6px 10px', 'border-radius:8px',
    'background:var(--bg-panel,#121526)', 'color:var(--text,#eaecf6)',
    'border:1px solid var(--line-strong,rgba(255,255,255,.08))',
    'font:500 11px/1.35 var(--font-body,"Plus Jakarta Sans","Segoe UI",sans-serif)',
    'white-space:pre-line', 'overflow-wrap:anywhere', 'opacity:0', 'visibility:hidden',
    'transition:opacity 120ms ease-out',
  ].join(';')
  document.body.appendChild(tip)
  return tip
}

function delayMs(): number {
  const raw = getComputedStyle(document.documentElement).getPropertyValue('--tooltip-delay').trim()
  if (!raw) return 350
  const n = parseFloat(raw)
  if (!Number.isFinite(n)) return 350
  return raw.endsWith('ms') ? n : raw.endsWith('s') ? n * 1000 : n
}

function zoom(): number {
  const z = parseFloat(getComputedStyle(document.body).zoom || '1')
  return Number.isFinite(z) && z > 0 ? z : 1
}

function place() {
  if (!tip || !target || !target.isConnected) return hide()
  const text = target.getAttribute('data-tooltip') ?? ''
  if (!text.trim()) return hide()
  tip.textContent = text
  // Body is CSS-zoomed (UI scale); rects come back in zoomed px while the
  // tooltip's own left/top are in unzoomed body px, so divide by the zoom.
  const z = zoom()
  const r = target.getBoundingClientRect()
  const a = { left: r.left / z, top: r.top / z, right: r.right / z, bottom: r.bottom / z, width: r.width / z, height: r.height / z }
  const vw = window.innerWidth / z
  const vh = window.innerHeight / z
  tip.style.left = '0px'
  tip.style.top = '0px'
  tip.style.maxWidth = Math.min(320, vw - EDGE * 2) + 'px'
  const t = tip.getBoundingClientRect()
  const tw = t.width / z
  const th = t.height / z

  const want = (target.getAttribute('data-tooltip-pos') as Pos) || 'bottom'
  const fits: Record<Pos, boolean> = {
    bottom: a.bottom + GAP + th <= vh - EDGE,
    top: a.top - GAP - th >= EDGE,
    right: a.right + GAP + tw <= vw - EDGE,
    left: a.left - GAP - tw >= EDGE,
  }
  const flip: Record<Pos, Pos> = { bottom: 'top', top: 'bottom', right: 'left', left: 'right' }
  const pos: Pos = fits[want] ? want : fits[flip[want]] ? flip[want] : want

  let x: number
  let y: number
  if (pos === 'bottom' || pos === 'top') {
    x = a.left + a.width / 2 - tw / 2
    y = pos === 'bottom' ? a.bottom + GAP : a.top - GAP - th
  } else {
    y = a.top + a.height / 2 - th / 2
    x = pos === 'right' ? a.right + GAP : a.left - GAP - tw
  }
  x = Math.max(EDGE, Math.min(x, vw - EDGE - tw))
  y = Math.max(EDGE, Math.min(y, vh - EDGE - th))
  tip.style.left = Math.round(x) + 'px'
  tip.style.top = Math.round(y) + 'px'
  tip.dataset.pos = pos
  tip.classList.add('show')
  tip.style.opacity = '1'
  tip.style.visibility = 'visible'
}

function hide() {
  if (showTimer) { clearTimeout(showTimer); showTimer = null }
  observer?.disconnect()
  target = null
  if (tip) { tip.classList.remove('show'); tip.style.opacity = '0'; tip.style.visibility = 'hidden' }
}

function enter(node: HTMLElement) {
  if (node === target) return
  hide()
  target = node
  // Keep the text live if the element relabels itself while hovered.
  observer ??= new MutationObserver(() => { if (tip?.classList.contains('show')) place() })
  observer.observe(node, { attributes: true, attributeFilter: ['data-tooltip', 'data-tooltip-pos'] })
  const d = delayMs()
  const go = () => { showTimer = null; el(); place() }
  if (d <= 0) go()
  else showTimer = setTimeout(go, d)
}

function find(e: Event): HTMLElement | null {
  const t = e.target as Element | null
  return (t && typeof t.closest === 'function' ? t.closest('[data-tooltip]') : null) as HTMLElement | null
}

export function installTooltips() {
  if ((window as any).__glTooltips) return
  ;(window as any).__glTooltips = true
  document.addEventListener('pointerover', (e) => {
    const n = find(e)
    if (n) enter(n)
    else if (target) hide()
  }, true)
  document.addEventListener('pointerout', (e) => {
    if (!target) return
    const to = (e as PointerEvent).relatedTarget as Node | null
    if (!to || !target.contains(to)) hide()
  }, true)
  document.addEventListener('focusin', (e) => {
    const n = find(e)
    if (n && (n as HTMLElement).matches(':focus-visible')) enter(n)
  })
  document.addEventListener('focusout', hide)
  for (const ev of ['pointerdown', 'wheel', 'keydown', 'scroll'] as const) {
    window.addEventListener(ev, hide, { capture: true, passive: true })
  }
  window.addEventListener('resize', hide)
  window.addEventListener('blur', hide)
}
