import { readFileSync } from 'node:fs'

// Swap the hand-drawn outline icons for Font Awesome Solid glyphs at compile time.
// Map: normalized inner markup of a stroke icon -> [viewBox, path d] (src/solidIconMap.json).
const iconMap = JSON.parse(readFileSync(new URL('./src/solidIconMap.json', import.meta.url), 'utf8'))
const KEYS = Object.keys(iconMap).sort((a, b) => b.length - a.length)
const SVG_RE = /<svg(\s[^>]*?stroke="currentColor"[^>]*)>([\s\S]*?)<\/svg>/g
const DROP_ATTR = /\s(?:viewBox|fill|stroke|stroke-width|stroke-linecap|stroke-linejoin)=(?:"[^"]*"|\{[^}]*\})/g

const solidIcons = {
  name: 'solid-icons',
  markup({ content }) {
    if (!content.includes('stroke="currentColor"')) return
    let changed = false
    const code = content.replace(SVG_RE, (whole, attrs, inner) => {
      const norm = inner.replace(/\s+/g, ' ').trim()
      const hit = iconMap[norm]
      if (hit) {
        changed = true
        const [vb, d] = hit
        return `<svg${attrs.replace(DROP_ATTR, '')} viewBox="${vb}" fill="currentColor"><path d="${d}"/></svg>`
      }
      // {#if} branch templates: swap each mapped branch for a nested solid glyph, but only
      // convert the icon when every shape element got swapped (otherwise it'd render as blobs).
      if (!norm.includes('{')) return whole
      let out = norm
      for (const key of KEYS) {
        if (!out.includes(key)) continue
        const [vb, d] = iconMap[key]
        out = out.split(key).join(`<svg viewBox="${vb}" x="0" y="0" width="24" height="24"><path d="${d}"/></svg>`)
      }
      if (out === norm) return whole
      const leftover = out.replace(/<svg [^>]*><path d="[^"]*"\/><\/svg>/g, '')
      if (/<(path|circle|rect|line|polyline|polygon|ellipse)\b/.test(leftover)) return whole
      changed = true
      return `<svg${attrs.replace(DROP_ATTR, '')} viewBox="0 0 24 24" fill="currentColor">${out}</svg>`
    })
    return changed ? { code } : undefined
  },
}

/** @type {import("@sveltejs/vite-plugin-svelte").SvelteConfig} */
export default { preprocess: [solidIcons] }
