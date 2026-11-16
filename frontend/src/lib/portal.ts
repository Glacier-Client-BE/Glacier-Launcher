/**
 * Moves a node into a top-bar slot (`#tb-back`, `#tb-lead`, `#tb-center`,
 * `#tb-actions`, `#tb-account`). Pages fill the top bar through this instead of
 * positioning themselves over it. A null id leaves the node where it is.
 */
export function portal(node: HTMLElement, id: string | null) {
  let raf = 0
  let tries = 0
  const attach = () => {
    if (!id) return
    const target = document.getElementById(id)
    if (target) target.appendChild(node)
    else if (tries++ < 60) raf = requestAnimationFrame(attach)
  }
  attach()
  return {
    destroy() {
      cancelAnimationFrame(raf)
      if (id) node.remove()
    },
  }
}
