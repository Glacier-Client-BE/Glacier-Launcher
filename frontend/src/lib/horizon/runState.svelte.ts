import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

/**
 * Whether Horizon is installed and running, kept current while a panel is
 * open. Call `start()` when the panel mounts and `destroy()` when it goes.
 */
export function createHorizonRunState() {
  let installed = $state(false)
  let running = $state(false)
  let loaded = $state(false)
  let stop: UnlistenFn | undefined
  let dead = false

  async function refresh() {
    try {
      const status = await invoke<{ installed: boolean; running: boolean }>('horizon_status')
      installed = status.installed
      running = status.running
    } catch {
      // The panels show their own errors; the flags just stay as they were.
    } finally {
      loaded = true
    }
  }

  async function start() {
    await refresh()
    const un = await listen<{ instance_id: string; status: string }>('java-process-changed', (event) => {
      if (event.payload.instance_id === 'horizon') void refresh()
    })
    if (dead) un()
    else stop = un
  }

  function destroy() {
    dead = true
    stop?.()
  }

  return {
    get installed() {
      return installed
    },
    get running() {
      return running
    },
    get loaded() {
      return loaded
    },
    refresh,
    start,
    destroy,
  }
}
