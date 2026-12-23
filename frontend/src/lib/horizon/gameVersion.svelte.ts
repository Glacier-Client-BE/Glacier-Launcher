import { invoke } from '@tauri-apps/api/core'

/** The Minecraft version of the Horizon build Play starts; '' while unknown, with `error` saying why. */
export const horizonGame = $state({ version: '', error: '' })

export async function loadHorizonGame() {
  try {
    const version = await invoke<string>('horizon_game_version')
    horizonGame.version = typeof version === 'string' ? version : ''
    horizonGame.error = ''
  } catch (e) {
    horizonGame.version = ''
    horizonGame.error = String(e)
  }
}
