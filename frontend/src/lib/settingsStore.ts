import { invoke } from '@tauri-apps/api/core'
import type { LauncherSettings } from './settings'

export type SettingsPatch = Partial<LauncherSettings>

/** The keys of `after` that differ from `before`. */
export function diffSettings(before: LauncherSettings, after: LauncherSettings): SettingsPatch {
  const patch: Record<string, unknown> = {}
  for (const key of Object.keys(after) as (keyof LauncherSettings)[]) {
    if (before[key] !== after[key] && JSON.stringify(before[key]) !== JSON.stringify(after[key])) patch[key] = after[key]
  }
  return patch as SettingsPatch
}

/** `source`'s values for the keys in `patch`. */
export function pickSettings(source: LauncherSettings, patch: SettingsPatch): SettingsPatch {
  return Object.fromEntries(Object.keys(patch).map((k) => [k, source[k as keyof LauncherSettings]])) as SettingsPatch
}

/**
 * Saves the given keys and returns all settings after the merge. There is no
 * way to save a whole settings object: this window's copy can be older than
 * the file, and writing it back would undo whatever the backend saved since.
 */
export function patchSettings(patch: SettingsPatch): Promise<LauncherSettings> {
  return invoke<LauncherSettings>('patch_settings', { patch })
}

/**
 * Sends patches one at a time. Changes made while one is being written are
 * joined into a single next one, so dragging a slider costs a few writes
 * instead of one per pixel, and an older answer can never arrive last.
 */
export class SettingsSaver {
  #pending: SettingsPatch | null = null
  #running: Promise<void> | null = null

  constructor(
    private onSaved: (merged: LauncherSettings) => void,
    private onFailed: (patch: SettingsPatch, error: unknown) => void,
  ) {}

  /** True while this window knows something the backend doesn't yet. */
  get busy(): boolean {
    return this.#running !== null
  }

  /** Resolves once this patch, and any that joined it, is on disk. */
  save(patch: SettingsPatch): Promise<void> {
    this.#pending = { ...this.#pending, ...patch }
    this.#running ??= this.#drain()
    return this.#running
  }

  async #drain(): Promise<void> {
    let merged: LauncherSettings | null = null
    while (this.#pending) {
      const patch = this.#pending
      this.#pending = null
      try {
        merged = await patchSettings(patch)
      } catch (e) {
        this.onFailed(patch, e)
      }
    }
    this.#running = null
    if (merged) this.onSaved(merged)
  }
}
