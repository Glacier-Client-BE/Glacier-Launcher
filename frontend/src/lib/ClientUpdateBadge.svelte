<script lang="ts">
  // Background update status for the third-party clients (Latite, Flarial,
  // OderSo, LeviLamina, Horizon). Renders a small count badge for the client
  // chip, plus a list with a one-click rollback where a previous DLL is kept.
  import { invoke } from '@tauri-apps/api/core'
  import { onDestroy, onMount } from 'svelte'

  type ClientUpdateInfo = {
    client: string
    installed: string | null
    latest: string | null
    update_available: boolean
    error: string | null
  }

  const POLL_MS = 30 * 60 * 1000
  const ROLLBACK_CLIENTS = new Set(['flarial'])

  let { onToast }: { onToast?: (msg: string, kind: 'success' | 'error') => void } = $props()

  let clients = $state<ClientUpdateInfo[]>([])
  let checking = $state(false)
  let busy = $state<string | null>(null)
  let timer: ReturnType<typeof setInterval> | null = null

  const updateCount = $derived(clients.filter((c) => c.update_available).length)

  async function check() {
    if (checking) return
    checking = true
    try {
      clients = await invoke<ClientUpdateInfo[]>('check_client_updates')
    } catch {
      // Keep the last known status; a failed poll should not clear the badge.
    } finally {
      checking = false
    }
  }

  async function rollback(client: string) {
    busy = client
    try {
      await invoke('rollback_client_dll', { client })
      onToast?.(`Rolled ${client} back to the previous version`, 'success')
      await check()
    } catch (e) {
      onToast?.(`Couldn't roll back ${client}: ${String(e)}`, 'error')
    } finally {
      busy = null
    }
  }

  onMount(() => {
    void check()
    timer = setInterval(() => void check(), POLL_MS)
  })

  onDestroy(() => {
    if (timer) clearInterval(timer)
  })
</script>

{#if updateCount > 0}
  <span class="client-update-badge" aria-label="{updateCount} client updates available">{updateCount}</span>
{/if}

<div class="client-update-list">
  {#each clients as c (c.client)}
    <div class="client-update-row">
      <span class="client-update-name">{c.client}</span>
      {#if c.error}
        <span class="client-update-status">Couldn't check</span>
      {:else if c.update_available}
        <span class="client-update-status pending">Update available</span>
      {:else if c.installed}
        <span class="client-update-status">Up to date</span>
      {:else}
        <span class="client-update-status">Not tracked yet</span>
      {/if}
      {#if ROLLBACK_CLIENTS.has(c.client)}
        <button
          class="btn-sm"
          disabled={busy !== null}
          onclick={() => rollback(c.client)}
        >
          Roll back
        </button>
      {/if}
    </div>
  {/each}
</div>

<style>
  .client-update-badge {
    display: inline-block;
    min-width: 16px;
    padding: 0 4px;
    border-radius: 8px;
    font-size: 11px;
    line-height: 16px;
    text-align: center;
    background: var(--accent, #4aa3ff);
    color: var(--on-accent, #fff);
  }
  .client-update-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .client-update-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .client-update-name {
    flex: 1;
    text-transform: capitalize;
  }
  .client-update-status {
    opacity: 0.7;
    font-size: 12px;
  }
  .client-update-status.pending {
    opacity: 1;
    color: var(--accent, #4aa3ff);
  }
</style>
