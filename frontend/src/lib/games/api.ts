import { tx } from '../i18nStore.svelte'
import { invoke } from '@tauri-apps/api/core'

/** Glacier's own games: the shapes of `src-tauri/src/commands/games.rs`. */

export interface GameSetting {
  key: string
  label: string
  hint: string
  group: string
  kind: 'choice' | 'toggle' | 'range'
  options: { value: string; label: string }[]
  min?: number | null
  max?: number | null
  step?: number | null
  default: string
}

export interface PackPiece {
  name: string
  label: string
  w: number
  h: number
}

export interface Game {
  id: string
  name: string
  studio: string
  accent: string
  background: { kind: string; moods: string[]; default: string }
  teaser: string
  /** One or two sentences for players who do not have the game yet. */
  description: string
  supports: string[]
  settings: GameSetting[]
  packs: {
    pieces: PackPiece[]
    parts: { name: string; label: string; canHide: boolean; anchor: string; offset: [number, number]; row?: string; width?: number }[]
    anchors: string[]
    colors: { key: string; label: string; default: string }[]
  }
}

export interface GameVersion {
  version: string
  date: string | null
  notes: string[]
  modApi: number | null
  packFormat: number | null
  source: 'download' | 'file'
  sizeBytes: number
}

export interface GameStatus {
  game: string
  installed: GameVersion | null
  previous: GameVersion | null
  latest: { version: string; date: string; notes: string[]; size: number } | null
  latestError: string | null
  updateAvailable: boolean
  hasSource: boolean
  busy: boolean
  running: boolean
  startedAt: number | null
  dataDir: string
  installDir: string | null
  playtimeSeconds: number
  lastPlayed: string | null
  lastExit: { code: number | null; crashed: boolean; noMods: boolean } | null
  activePacks: number
  activeMods: number
  supportsPacks: boolean
  supportsMods: boolean
  supportsNoMods: boolean
}

export interface GameSaves {
  dataDir: string
  files: { file: string; label: string; exists: boolean; size: number; modified: string | null }[]
  achievements: { unlocked: number; total: number }
  backups: {
    id: string
    createdAt: string
    size: number
    files: string[]
    reason: 'manual' | 'before-restore' | 'before-update'
  }[]
}

export interface GamePack {
  folder: string
  isZip: boolean
  uuid: string
  name: string
  description: string
  version: [number, number, number]
  icon: string | null
  subpacks: { folder: string; name: string }[]
  files: string[]
  sizeBytes: number
  warnings: string[]
  error: string | null
}

export interface ActivePack {
  uuid: string
  version: [number, number, number]
  subpack: string | null
}

export interface GamePacks {
  packs: GamePack[]
  active: ActivePack[]
  clashes: { file: string; packs: string[] }[]
  supported: boolean
}

/** In a pack, a value it does not say arrives as null and the game decides. */
export interface PackPart {
  anchor: string
  offset: [number, number]
  size: number
  alpha: number
  visible: boolean
}

export interface GamePackDetail {
  folder: string
  name: string
  description: string
  version: [number, number, number]
  /** Only the pieces the pack brings itself: name to absolute picture path. */
  pieces: Record<string, string>
  colors: Record<string, string>
  parts: Record<string, PackPart>
}

export interface GameMod {
  id: string
  file: string
  isZip: boolean
  name: string
  version: string
  author: string
  description: string
  modApi: number | null
  needs: string[]
  clashesWith: string[]
  on: boolean
  hasRules: boolean
  hasContent: boolean
  script: string | null
  rights: string[]
  sizeBytes: number
  warnings: string[]
  error: string | null
}

export interface GameMods {
  mods: GameMod[]
  clashes: { path: string; mods: string[] }[]
  supported: boolean
}

export const listGames = () => invoke<Game[]>('list_games')
export const gameStatus = (game: string, fresh = false) => invoke<GameStatus>('get_game_status', { game, fresh })
export const gameSaves = (game: string) => invoke<GameSaves>('get_game_saves', { game })
export const gamePacks = (game: string) => invoke<GamePacks>('list_game_packs', { game })
export const gameMods = (game: string) => invoke<GameMods>('list_game_mods', { game })

/** The key of a game in the launcher's list of running games. */
export const processKey = (game: string) => `game:${game}`

/** A picture that ships with the launcher, for example `asset(id, 'ui/sign.png')`. */
export const asset = (game: string, path: string) => `/games/${game}/${path}`

/** A copy added from a file may not know its own version. */
export function versionName(version: string): string {
  return version.startsWith('local-') ? `Own copy ${version.slice(6, 10)}` : `Version ${version}`
}

export function fileSize(bytes: number): string {
  if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(1)} GB`
  if (bytes >= 1024 ** 2) return `${Math.round(bytes / 1024 ** 2)} MB`
  return `${Math.max(1, Math.round(bytes / 1024))} KB`
}

/** "Today, 18:02", "Yesterday, 21:15" or "20 December, 19:40". */
export function when(iso: string): string {
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return ''
  const day = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime()
  const days = Math.round((day(new Date()) - day(d)) / 86400000)
  const time = d.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' })
  if (days === 0) return tx('Today, {time}', { time })
  if (days === 1) return tx('Yesterday, {time}', { time })
  const date = d.toLocaleDateString(undefined, {
    day: 'numeric',
    month: 'long',
    year: d.getFullYear() === new Date().getFullYear() ? undefined : 'numeric',
  })
  return `${date}, ${time}`
}
