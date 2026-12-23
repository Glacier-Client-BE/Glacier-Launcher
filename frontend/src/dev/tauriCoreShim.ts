// Dev-server only (see vite.config.ts): lets screenshot tooling feed fake command
// results via window.__glFake = { command: value | (args) => value }. Never in builds.
// While a fake set is active, settings can't be faked and every write-style command
// is swallowed, so fake data can never be persisted to the user's real files.
import { invoke as realInvoke } from '@tauri-apps/api/core'
export * from '@tauri-apps/api/core'

const NEVER_FAKE = new Set(['get_settings'])
const WRITE_RE = /^(save|set|patch|update|delete|remove|create|apply|install|uninstall|import|export|clear|rename|move|restore|toggle|dismiss|write|add|launch|inject|download|cancel|kill|open)_/

export function invoke<T>(cmd: string, args?: any, options?: any): Promise<T> {
  const fake = (window as any).__glFake
  if (fake) {
    if (cmd in fake && !NEVER_FAKE.has(cmd)) {
      const v = fake[cmd]
      return Promise.resolve(typeof v === 'function' ? v(args) : structuredClone(v))
    }
    if (WRITE_RE.test(cmd)) return Promise.resolve(undefined as T)
  }
  return realInvoke<T>(cmd, args, options)
}
