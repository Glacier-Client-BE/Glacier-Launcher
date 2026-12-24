<script lang="ts">
  /**
   * Settings > System > Data folder: copies the launcher data to another
   * folder, checks every file, then points Glacier at it. Restart needed.
   * Drawn as setting rows inside the caller's settings section.
   */
  import { onMount } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { confirm, open } from '@tauri-apps/plugin-dialog'

  interface DataMoveStatus {
    currentRoot: string
    pointerRoot: string | null
    pointerFile: string | null
    destination: string | null
    destinationError: string | null
    gameRunning: boolean
    canMove: boolean
  }

  interface DataMoveResult {
    newRoot: string
    files: number
    bytes: number
    restartRequired: boolean
  }

  let status = $state<DataMoveStatus | null>(null)
  let loadError = $state('')
  let destinationPick = $state<string | null>(null)
  let busy = $state(false)
  let message = $state('')
  let messageIsError = $state(false)

  function formatBytes(n: number): string {
    if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`
    if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`
    return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`
  }

  async function refresh(destination: string | null) {
    try {
      status = await invoke<DataMoveStatus>('data_move_status', { destination })
      loadError = ''
    } catch (e) {
      loadError = String(e)
    }
  }

  onMount(() => {
    void refresh(null)
  })

  async function pickDestination() {
    const picked = await open({ directory: true, multiple: false, title: 'Choose an empty folder for Glacier data' })
    if (typeof picked !== 'string') return
    destinationPick = picked
    message = ''
    await refresh(picked)
  }

  async function move() {
    if (!status?.canMove || !destinationPick || busy) return
    const ok = await confirm(
      `Copy all Glacier launcher data to:\n${destinationPick}\n\n` +
        'Close games and servers first. Every copied file is verified before the location switches. ' +
        'The old folder stays as a recovery copy and still uses disk space. Glacier must restart afterwards.',
      { title: 'Move data folder', kind: 'warning' },
    )
    if (!ok) return
    busy = true
    message = ''
    try {
      const result = await invoke<DataMoveResult>('data_move_start', { destination: destinationPick })
      message = `Copied ${result.files} files (${formatBytes(result.bytes)}). Restart Glacier to use the new folder.`
      messageIsError = false
      await refresh(destinationPick)
    } catch (e) {
      message = String(e)
      messageIsError = true
    } finally {
      busy = false
    }
  }

  const destinationHint = $derived.by(() => {
    if (!status) return ''
    if (status.destinationError) return status.destinationError
    if (status.gameRunning) return 'Close running games and servers before moving.'
    if (status.destination) return 'An empty folder. Every file is checked after copying.'
    return ''
  })
</script>

<div class="setting-row">
  <div class="setting-meta">
    <span class="setting-label">Data folder</span>
    <span class="setting-hint truncate" data-tooltip={status?.currentRoot}>
      {loadError || status?.currentRoot || 'Reading…'}
    </span>
    {#if status?.pointerRoot && status.pointerRoot !== status.currentRoot}
      <span class="setting-hint">Points to {status.pointerRoot} after a restart.</span>
    {/if}
  </div>
  <button type="button" class="btn-sm" disabled={busy || !status} onclick={pickDestination}>
    <i class="fa-solid fa-folder-open"></i> Move to…
  </button>
</div>

{#if destinationPick && status}
  <div class="setting-row">
    <div class="setting-meta">
      <span class="setting-label">Move to {destinationPick}</span>
      {#if message}
        <span class="setting-hint" style:color={messageIsError ? 'var(--red)' : undefined}>{message}</span>
      {:else if destinationHint}
        <span class="setting-hint" style:color={status.destinationError || status.gameRunning ? 'var(--red)' : undefined}>{destinationHint}</span>
      {/if}
    </div>
    <button type="button" class="btn-sm" disabled={!status.canMove || busy} onclick={move}>
      <i class="fa-solid fa-truck-moving"></i> {busy ? 'Moving…' : 'Move'}
    </button>
  </div>
{/if}
