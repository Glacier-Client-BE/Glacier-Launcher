<script lang="ts">
  /** Settings -> Storage: what Glacier uses on disk and what can be freed. */
  import { invoke } from '@tauri-apps/api/core'
  import { onMount } from 'svelte'
  import Modal from './components/Modal.svelte'

  let { onToast }: { onToast?: (message: string, kind?: string) => void } = $props()

  type Group = { id: string; label: string; bytes: number }
  type Safe = { id: string; label: string; detail: string; bytes: number; default_on: boolean }
  type Item = {
    id: string
    label: string
    detail: string
    bytes: number
    action: 'open' | 'remove'
    path: string
  }
  type Overview = {
    total_bytes: number
    free_bytes: number
    drive: string
    groups: Group[]
    safe: Safe[]
    largest: Item[]
  }

  let data = $state<Overview | null>(null)
  let loading = $state(true)
  let loadError = $state('')
  let checked = $state<Record<string, boolean>>({})
  let confirmClean = $state(false)
  let removing = $state<Item | null>(null)
  let busy = $state(false)
  let message = $state<{ text: string; error: boolean } | null>(null)

  const chosen = $derived(data ? data.safe.filter((s) => checked[s.id]) : [])
  const chosenBytes = $derived(chosen.reduce((sum, s) => sum + s.bytes, 0))

  function size(bytes: number): string {
    if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(1)} GB`
    if (bytes >= 1024 ** 2) return `${Math.round(bytes / 1024 ** 2)} MB`
    if (bytes > 0) return `${Math.max(1, Math.round(bytes / 1024))} KB`
    return '0 MB'
  }

  async function load() {
    loading = true
    loadError = ''
    try {
      const next = await invoke<Overview>('storage_overview')
      // Keep the player's ticks; forget entries that are gone.
      checked = Object.fromEntries(next.safe.map((s) => [s.id, checked[s.id] ?? s.default_on]))
      data = next
    } catch (e) {
      loadError = String(e)
    } finally {
      loading = false
    }
  }

  onMount(load)

  function report(text: string, error = false) {
    message = { text, error }
    onToast?.(text, error ? 'error' : 'success')
  }

  async function clean() {
    if (busy) return
    confirmClean = false
    busy = true
    message = null
    try {
      const result = await invoke<{ freed_bytes: number; failed: string[] }>('storage_clean', {
        ids: chosen.map((s) => s.id),
      })
      const freed = `Freed ${size(result.freed_bytes)}.`
      if (result.failed.length) report(`${freed} ${result.failed.join(' ')}`, true)
      else report(freed)
    } catch (e) {
      report(String(e), true)
    }
    await load()
    busy = false
  }

  async function remove() {
    const item = removing
    if (busy || !item) return
    removing = null
    busy = true
    message = null
    try {
      await invoke('storage_remove', { id: item.id })
      report(`${item.label} is in the Recycle Bin.`)
    } catch (e) {
      report(String(e), true)
    }
    await load()
    busy = false
  }

  async function open(item: Item) {
    try {
      await invoke('open_folder', { path: item.path })
    } catch (e) {
      report(`Couldn't open the folder: ${e}`, true)
    }
  }
</script>

<div class="storage" aria-busy={loading || busy}>
  {#if !data && loading}
    <span class="sr">Adding up sizes</span>
    <div class="card" aria-hidden="true">
      <div class="skeleton-block line" style="width: 90px"></div>
      <div class="skeleton-block line tall" style="width: 160px"></div>
      <div class="skeleton-block line"></div>
    </div>
    <div class="columns" aria-hidden="true">
      {#each [0, 1] as card (card)}
        <div class="card">
          {#each [0, 1, 2, 3] as row (row)}
            <div class="skeleton-block line tall"></div>
          {/each}
        </div>
      {/each}
    </div>
  {:else if !data}
    <div class="card error" role="alert">
      <h2>Couldn't read your storage</h2>
      <p>{loadError}</p>
      <button type="button" class="action" onclick={load}>Try again</button>
    </div>
  {:else}
    {#if loadError}
      <div class="note error" role="alert">
        <span>{loadError}</span>
        <button type="button" class="action" onclick={load}>Try again</button>
      </div>
    {/if}
    <p class="note" class:error={message?.error} class:hidden={!message} aria-live="polite">
      {message?.text ?? ''}
    </p>

    <section class="card">
      <div class="total">
        <div class="grow">
          <span class="muted">Glacier uses</span>
          <strong class="big">{size(data.total_bytes)}</strong>
        </div>
        <span class="muted">{size(data.free_bytes)} free{data.drive ? ` on ${data.drive}` : ''}</span>
      </div>
      <div class="bar" aria-hidden="true">
        {#each data.groups.filter((g) => g.bytes > 0) as g (g.id)}
          <span class="slice {g.id}" style:flex-grow={g.bytes}></span>
        {/each}
      </div>
      <ul class="legend">
        {#each data.groups.filter((g) => g.bytes > 0) as g (g.id)}
          <li><span class="dot {g.id}"></span>{g.label}<span class="dim">{size(g.bytes)}</span></li>
        {/each}
      </ul>
    </section>

    <div class="columns">
      <section class="card">
        <header>
          <h2>Safe to clean</h2>
          <span class="dim">Comes back when it is needed</span>
        </header>
        {#if data.safe.length === 0}
          <p class="empty">Nothing to clean</p>
        {:else}
          <div>
            {#each data.safe as s (s.id)}
              <label class="row">
                <input type="checkbox" bind:checked={checked[s.id]} />
                <span class="text">
                  <strong>{s.label}</strong>
                  <span class="dim">{s.detail}</span>
                </span>
                <span class="amount">{size(s.bytes)}</span>
              </label>
            {/each}
          </div>
          <button
            type="button"
            class="action primary"
            disabled={chosen.length === 0}
            onclick={() => !busy && (confirmClean = true)}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13" /></svg>
            {busy ? 'Working…' : chosen.length ? `Clean ${size(chosenBytes)}` : 'Clean'}
          </button>
        {/if}
      </section>

      <section class="card">
        <header>
          <h2>Largest items</h2>
          <span class="dim">You decide</span>
        </header>
        {#if data.largest.length === 0}
          <p class="empty">Nothing here yet</p>
        {:else}
          <div>
            {#each data.largest as item (item.id)}
              <div class="row">
                <span class="text">
                  <strong>{item.label}</strong>
                  <span class="dim">{item.detail}</span>
                </span>
                <span class="amount">{size(item.bytes)}</span>
                {#if item.action === 'remove'}
                  <button type="button" class="action item" aria-label="Remove {item.label}" onclick={() => !busy && (removing = item)}>Remove</button>
                {:else}
                  <button type="button" class="action item" aria-label="Open the folder of {item.label}" onclick={() => open(item)}>Open</button>
                {/if}
              </div>
            {/each}
          </div>
        {/if}
        <span class="dim">Removed items go to the Recycle Bin. Worlds are never part of a clean-up.</span>
      </section>
    </div>
  {/if}
</div>

<Modal open={confirmClean} title="Clean {size(chosenBytes)}?" onClose={() => (confirmClean = false)}>
  <ul class="modal-list">
    {#each chosen as s (s.id)}
      <li>{s.label}: {size(s.bytes)}</li>
    {/each}
  </ul>
  <p class="modal-text">
    These are deleted for good, not moved to the Recycle Bin.
    {chosen.some((s) => s.id === 'logs') ? 'Old logs do not come back; the rest is downloaded or made again when needed.' : 'They are downloaded or made again when needed.'}
  </p>
  <div class="modal-actions">
    <button type="button" class="modal-btn modal-btn-cancel" onclick={() => (confirmClean = false)}>Cancel</button>
    <button type="button" class="modal-btn modal-btn-confirm" disabled={chosen.length === 0} onclick={clean}>Clean</button>
  </div>
</Modal>

<Modal open={removing !== null} title="Remove {removing?.label ?? ''}?" onClose={() => (removing = null)}>
  <p class="modal-text">
    It frees {size(removing?.bytes ?? 0)} and goes to the Recycle Bin, so you can restore it from there.
    The space is free once you empty the bin.
  </p>
  <div class="modal-actions">
    <button type="button" class="modal-btn modal-btn-cancel" onclick={() => (removing = null)}>Cancel</button>
    <button type="button" class="modal-btn modal-btn-confirm" onclick={remove}>Remove</button>
  </div>
</Modal>

<style>
  .storage {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
    font-variant-numeric: tabular-nums;
  }
  .columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 340px), 1fr));
    gap: 16px;
    align-items: start;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    padding: 16px;
    border: 1px solid var(--line);
    border-radius: 16px;
    background: var(--bg-panel);
  }
  header,
  .total {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 8px 12px;
  }
  .total {
    align-items: flex-end;
  }
  h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  p {
    margin: 0;
  }
  .grow {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .big {
    font-size: 30px;
    font-weight: 600;
    color: var(--text);
  }
  .muted {
    font-size: 13px;
    color: var(--text-muted);
  }
  .dim {
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-dim);
  }
  .bar {
    display: flex;
    gap: 3px;
    height: 14px;
  }
  .slice {
    flex-basis: 0;
    min-width: 4px;
    border-radius: 4px;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 20px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .legend li {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--text);
  }
  .dot {
    width: 8px;
    height: 8px;
    flex: none;
    border-radius: 999px;
  }
  .java { background: #4f8ff7; }
  .horizon { background: #2fb67c; }
  .bedrock { background: #f0a030; }
  .backups { background: #a677f0; }
  .safe { background: var(--text-dim); }
  .clients { background: #e8609a; }
  .other { background: var(--line-strong); }

  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
    border-top: 1px solid var(--line);
  }
  label.row {
    cursor: pointer;
  }
  input[type='checkbox'] {
    width: 16px;
    height: 16px;
    flex: none;
    margin: 0;
    accent-color: var(--accent);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-wrap: anywhere;
  }
  .text strong,
  .amount {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .amount {
    flex: none;
  }
  .action {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 36px;
    padding: 0 14px;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text);
    font: inherit;
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
  }
  .action:hover:not(:disabled) {
    background: var(--bg-item-hover);
    border-color: var(--accent);
  }
  .action.item {
    min-width: 84px;
  }
  .action.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
  .action.primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .action.primary:disabled {
    border-color: var(--line);
    background: var(--bg-inset);
    color: var(--text-dim);
    cursor: default;
  }
  .empty {
    padding: 24px 0;
    border-top: 1px solid var(--line);
    text-align: center;
    font-size: 13px;
    color: var(--text-muted);
  }
  .note {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 13px;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .note.error,
  .card.error p {
    color: var(--danger-text);
  }
  .card.error {
    align-items: flex-start;
  }
  /* Stays in the page so screen readers hear new messages. */
  .note.hidden,
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .line {
    width: 100%;
    height: 14px;
  }
  .line.tall {
    height: 32px;
  }
  .modal-text,
  .modal-list {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--text-muted);
  }
  .modal-list {
    padding-left: 18px;
    color: var(--text);
  }
</style>
