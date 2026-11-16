/**
 * Drag-and-drop routing for the Horizon panel. A file dropped on the window
 * goes to whichever section is under the cursor. A section opts in with a
 * `data-drop="<key>"` attribute and receives the paths through the
 * `dropZone` action below. Nothing else inside the panel accepts drops.
 */
import { getCurrentWebview } from '@tauri-apps/api/webview'

const DROP_EVENT = 'horizon-drop'

/** The section element under a point in the webview, in physical pixels. */
function sectionAt(x: number, y: number): HTMLElement | null {
  const scale = window.devicePixelRatio || 1
  const el = document.elementFromPoint(x / scale, y / scale) as HTMLElement | null
  return el?.closest<HTMLElement>('[data-drop]') ?? null
}

/** Svelte action: `use:dropZone={(paths) => ...}` on a section root. */
export function dropZone(node: HTMLElement, handler: (paths: string[]) => void) {
  let current = handler
  const listener = (event: Event) => {
    current((event as CustomEvent<{ paths: string[] }>).detail.paths)
  }
  node.addEventListener(DROP_EVENT, listener)
  return {
    update(next: (paths: string[]) => void) {
      current = next
    },
    destroy() {
      node.removeEventListener(DROP_EVENT, listener)
    },
  }
}

/**
 * Listens for file drags on the window and routes drops to the section under
 * the cursor. `onUnrouted` runs when a drop lands outside every section.
 * Returns the unlisten function.
 */
export function routeHorizonDrops(onUnrouted: (paths: string[]) => void): Promise<() => void> {
  let hot: HTMLElement | null = null
  const setHot = (next: HTMLElement | null) => {
    if (hot === next) return
    hot?.classList.remove('drop-hot')
    next?.classList.add('drop-hot')
    hot = next
  }
  return getCurrentWebview().onDragDropEvent((event) => {
    const p = event.payload
    if (p.type === 'leave') {
      setHot(null)
    } else if (p.type === 'enter' || p.type === 'over') {
      setHot(sectionAt(p.position.x, p.position.y))
    } else if (p.type === 'drop') {
      const target = sectionAt(p.position.x, p.position.y)
      setHot(null)
      if (target) target.dispatchEvent(new CustomEvent(DROP_EVENT, { detail: { paths: p.paths } }))
      else onUnrouted(p.paths)
    }
  })
}
