import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { gameStatus, listGames, processKey, type Game, type GameStatus } from './api'

/**
 * The games of the "Glacier Games" side, the chosen one and how it stands.
 * Shared by the shell (Launch, rail, accent) and the home screen.
 */
const CHOICE = 'glacier.game'

let games = $state<Game[]>([])
let chosen = $state(read())
let status = $state<GameStatus | null>(null)
let error = $state('')
let progress = $state<{ stage: string; percent: number } | null>(null)
let started = false
let turn = 0

function read(): string {
  try {
    return localStorage.getItem(CHOICE) ?? ''
  } catch {
    return ''
  }
}

const game = $derived(games.find((g) => g.id === chosen) ?? games[0] ?? null)

async function refresh() {
  if (!game) return
  const id = game.id
  const mine = ++turn
  try {
    const next = await gameStatus(id)
    // An older answer must not cover a newer one.
    if (mine !== turn) return
    status = next
    error = ''
  } catch (e) {
    if (mine === turn) error = String(e)
  }
}

async function load() {
  if (!started) {
    started = true
    void listen<{ instance_id: string }>('java-process-changed', (e) => {
      if (game && e.payload.instance_id === processKey(game.id)) void refresh()
    })
    void listen<{ game: string; stage: string; percent: number }>('game-progress', (e) => {
      if (!game || e.payload.game !== game.id) return
      progress = e.payload.percent >= 100 ? null : { stage: e.payload.stage, percent: e.payload.percent }
      if (!progress) void refresh()
    })
  }
  if (!games.length) {
    try {
      games = await listGames()
    } catch (e) {
      error = String(e)
      return
    }
  }
  await refresh()
}

export const gameState = {
  get games() {
    return games
  },
  get game() {
    return game
  },
  get status() {
    return status
  },
  get error() {
    return error
  },
  get progress() {
    return progress
  },
  load,
  refresh,
  choose(id: string) {
    if (id === game?.id) return
    chosen = id
    status = null
    progress = null
    try {
      localStorage.setItem(CHOICE, id)
    } catch {
      /* the choice then lasts until the launcher closes */
    }
    void refresh()
  },
  async launch(noMods = false) {
    if (!game) return
    await invoke('game_launch', { game: game.id, noMods })
  },
}
