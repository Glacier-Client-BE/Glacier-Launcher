// The last system check, shared by its own page and Home. A check costs the PC
// about two seconds, so Home only reads the stored result and never starts one.
import { invoke } from '@tauri-apps/api/core'

export type CheckResult = {
  id: string
  title: string
  status: 'ok' | 'warn' | 'fix_available'
  detail: string
  fix: { description: string; needs_elevation: boolean } | null
}

const KEY = 'glacier:system-check'

function stored(): { at: number; results: CheckResult[] } {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '')
    if (Array.isArray(v?.results) && typeof v.at === 'number') return v
  } catch {
    /* nothing stored yet */
  }
  return { at: 0, results: [] }
}

export const systemCheck = $state({ ...stored(), running: false, error: '' })

export async function runSystemCheck(): Promise<void> {
  if (systemCheck.running) return
  systemCheck.running = true
  systemCheck.error = ''
  try {
    systemCheck.results = await invoke<CheckResult[]>('run_system_doctor')
    systemCheck.at = Date.now()
    localStorage.setItem(KEY, JSON.stringify({ at: systemCheck.at, results: systemCheck.results }))
  } catch (e) {
    systemCheck.error = String(e)
  } finally {
    systemCheck.running = false
  }
}
