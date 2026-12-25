// Shared presentation helpers for Java instances — used by the instance
// library, the instance page, the wizard and the home hero so all four
// describe an instance the same way.
import { tx } from './i18nStore.svelte'
import { convertFileSrc } from '@tauri-apps/api/core'
import type { JavaInstance } from './settings'

/** Asset-protocol URL of the instance's custom icon, or '' when it has none.
 *  `updated_at` busts the webview cache when the icon is replaced. */
export function instanceIconUrl(inst: Pick<JavaInstance, 'icon' | 'updated_at'>): string {
  if (!inst.icon) return ''
  return convertFileSrc(inst.icon) + '?v=' + encodeURIComponent(inst.updated_at ?? '')
}

export type LoaderId = 'vanilla' | 'fabric' | 'quilt' | 'forge' | 'neoforge'

export const LOADERS: { id: LoaderId; label: string; icon: string; img: string; blurb: string }[] = [
  { id: 'vanilla', label: 'Vanilla', icon: 'fa-solid fa-cube', img: '/images/mc-java-logo.png', blurb: 'The unmodified game' },
  { id: 'fabric', label: 'Fabric', icon: 'fa-solid fa-scroll', img: '/images/loaders/fabric.png', blurb: 'Light and fast, most performance mods' },
  { id: 'quilt', label: 'Quilt', icon: 'fa-solid fa-table-cells', img: '/images/loaders/quilt.svg', blurb: 'Fabric-compatible fork' },
  { id: 'forge', label: 'Forge', icon: 'fa-solid fa-hammer', img: '/images/loaders/forge.svg', blurb: 'Classic big content mods' },
  { id: 'neoforge', label: 'NeoForge', icon: 'fa-solid fa-fire', img: '/images/loaders/neoforge.png', blurb: 'Modern Forge for 1.20.2+' },
]

export function loaderMeta(id: string | null | undefined) {
  return LOADERS.find((l) => l.id === id) ?? LOADERS[0]
}

export interface InstanceInfo {
  /** Minecraft version, e.g. "1.21.4". Empty when the instance has none. */
  mc: string
  loader: LoaderId
  loaderVersion: string
}

/**
 * Resolves what an instance actually runs. Newer instances carry
 * `loader`/`loader_version` next to a vanilla `version_id`; older ones only
 * have a loader *profile id* as their `version_id`
 * (`fabric-loader-0.16.9-1.21.4`, `1.20.1-forge-47.2.0`,
 * `quilt-loader-0.26.0-1.20.4`, `neoforge-21.1.77`) with no loader field, so
 * those are parsed apart here instead of being shown raw.
 */
export function describeInstance(inst: Pick<JavaInstance, 'version_id' | 'loader' | 'loader_version'>): InstanceInfo {
  const raw = (inst.version_id ?? '').trim()
  const explicit = inst.loader && inst.loader !== 'vanilla' ? (inst.loader as LoaderId) : null

  let m = /^(fabric|quilt)-loader-([^-]+)-(.+)$/i.exec(raw)
  if (m) return { loader: explicit ?? (m[1].toLowerCase() as LoaderId), loaderVersion: inst.loader_version || m[2], mc: m[3] }

  m = /^(.+?)-(forge|neoforge)-(.+)$/i.exec(raw)
  if (m) return { loader: explicit ?? (m[2].toLowerCase() as LoaderId), loaderVersion: inst.loader_version || m[3], mc: m[1] }

  m = /^neoforge-(.+)$/i.exec(raw)
  if (m) return { loader: explicit ?? 'neoforge', loaderVersion: inst.loader_version || m[1], mc: '' }

  return { loader: explicit ?? 'vanilla', loaderVersion: inst.loader_version ?? '', mc: raw }
}

/** "Fabric 1.21.4" / "Vanilla 1.21.4" / "No version yet". */
export function instanceSummary(inst: Pick<JavaInstance, 'version_id' | 'loader' | 'loader_version'>): string {
  const info = describeInstance(inst)
  const label = loaderMeta(info.loader).label
  if (!info.mc) return info.loader === 'vanilla' ? tx('Default version') : label
  return `${label} ${info.mc}`
}

export function formatPlaytime(seconds: number | undefined | null): string {
  const s = Math.max(0, Math.floor(seconds ?? 0))
  if (s <= 0) return tx('Never played')
  if (s < 60) return tx('Under 1m played')
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  if (h >= 100) return tx('{h}h played', { h })
  if (h > 0) return tx('{h}h {m}m played', { h, m })
  return tx('{m}m played', { m })
}

export function formatLastPlayed(iso: string | undefined | null): string {
  if (!iso) return ''
  const dt = new Date(iso)
  if (Number.isNaN(dt.getTime())) return ''
  const mins = (Date.now() - dt.getTime()) / 60000
  if (mins < 2) return tx('Played just now')
  if (mins < 60) return tx('Played {m}m ago', { m: Math.floor(mins) })
  const hours = mins / 60
  if (hours < 24) return tx('Played {h}h ago', { h: Math.floor(hours) })
  const days = hours / 24
  if (days < 2) return tx('Played yesterday')
  if (days < 30) return tx('Played {d}d ago', { d: Math.floor(days) })
  return tx('Played {date}', { date: dt.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' }) })
}

/** One or two letters for the instance tile, e.g. "Create Mod Pack" -> "CM". */
export function instanceInitials(name: string): string {
  const words = name.trim().split(/[\s_\-.]+/).filter(Boolean)
  if (words.length === 0) return '?'
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase()
  return (words[0][0] + words[1][0]).toUpperCase()
}

export const INSTANCE_ACCENTS = ['#7289da', '#43b581', '#faa61a', '#f04747', '#c471ed', '#4fc3f7', '#eb459e', '#dbb989']

/** The tile colour: the user's pick, else a stable one derived from the id
 *  so a library of untouched instances still reads as distinct tiles. */
export function instanceColor(inst: Pick<JavaInstance, 'id' | 'accent_color'>): string {
  if (inst.accent_color) return inst.accent_color
  let h = 0
  for (let i = 0; i < inst.id.length; i++) h = (h * 31 + inst.id.charCodeAt(i)) >>> 0
  return INSTANCE_ACCENTS[h % INSTANCE_ACCENTS.length]
}
