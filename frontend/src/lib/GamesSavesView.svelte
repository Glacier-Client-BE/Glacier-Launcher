<script lang="ts">
  /** Glacier Games: a game's save, its backups and its settings. */
  import { invoke } from '@tauri-apps/api/core'
  import { listen } from '@tauri-apps/api/event'
  import { onMount } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import Modal from './components/Modal.svelte'
  import Toggle from './components/Toggle.svelte'
  import { isBusy, once } from './ui/once'
  import { gameSaves, processKey, fileSize, when, type Game, type GameSaves, type GameSetting } from './games/api'

  let {
    game,
    onBack,
    onToast,
  }: {
    game: Game
    onBack: () => void
    onNavigate: (view: string) => void
    onToast: (message: string, kind: 'success' | 'error' | 'info') => void
  } = $props()

  type Settings = { exists: boolean; values: Record<string, string>; running: boolean }
  type Backup = GameSaves['backups'][number]

  let saves = $state<GameSaves | null>(null)
  let savesError = $state('')
  let settings = $state<Settings | null>(null)
  let settingsError = $state('')
  let values = $state<Record<string, string>>({})
  let restoring = $state<Backup | null>(null)
  let deleting = $state<Backup | null>(null)

  /** What the file is known to hold, to roll back to. */
  let stored: Record<string, string> = {}
  const pending: Record<string, number> = {}
  let chain: Promise<void> = Promise.resolve()

  const jobKey = $derived(`game-save:${game.id}`)
  const busy = $derived(isBusy(jobKey))
  const running = $derived(settings?.running ?? false)
  const hasSave = $derived(saves?.files.some((f) => f.exists) ?? false)
  const groups = $derived.by(() => {
    const out = new Map<string, GameSetting[]>()
    for (const s of game.settings) out.set(s.group, [...(out.get(s.group) ?? []), s])
    return [...out]
  })

  const reasons: Record<Backup['reason'], string> = {
    manual: 'Made by you',
    'before-restore': 'Before a restore',
    'before-update': 'Before an update',
  }

  async function loadSaves() {
    try {
      saves = await gameSaves(game.id)
      savesError = ''
    } catch (e) {
      savesError = String(e)
    }
  }

  async function loadSettings() {
    try {
      const next = await invoke<Settings>('get_game_settings', { game: game.id })
      const shown = { ...next.values }
      stored = { ...next.values }
      // A change still on its way stays on screen.
      for (const key in pending) if (pending[key] > 0) shown[key] = values[key]
      values = shown
      settings = next
      settingsError = ''
    } catch (e) {
      settingsError = String(e)
    }
  }

  function load() {
    void loadSaves()
    void loadSettings()
  }

  function setSetting(key: string, value: string) {
    values[key] = value
    pending[key] = (pending[key] ?? 0) + 1
    chain = chain.then(async () => {
      try {
        await invoke('game_set_setting', { game: game.id, key, value })
        stored[key] = value
      } catch (e) {
        onToast(String(e), 'error')
        if (pending[key] === 1) values[key] = stored[key]
      } finally {
        pending[key]--
      }
    })
  }

  async function job(run: () => Promise<unknown>, done: string) {
    await once(jobKey, async () => {
      try {
        await run()
        onToast(done, 'success')
      } catch (e) {
        onToast(String(e), 'error')
      }
    })
    load()
  }

  function backUp() {
    void job(() => invoke('game_save_backup', { game: game.id }), 'Backup made.')
  }

  function restore() {
    const b = restoring
    if (!b) return
    restoring = null
    void job(() => invoke('game_save_restore', { game: game.id, id: b.id }), 'Save restored.')
  }

  function removeBackup() {
    const b = deleting
    if (!b) return
    deleting = null
    void job(() => invoke('game_save_backup_delete', { game: game.id, id: b.id }), 'The backup is in the Recycle Bin.')
  }

  async function openFolder() {
    if (!saves) return
    try {
      await invoke('open_folder', { path: saves.dataDir })
    } catch (e) {
      onToast(`Couldn't open the folder: ${e}`, 'error')
    }
  }

  function options(s: GameSetting) {
    const value = values[s.key]
    // A value written by hand or by a newer game still shows.
    return s.options.some((o) => o.value === value) ? s.options : [...s.options, { value, label: value }]
  }

  onMount(() => {
    let gone = false
    let stop: (() => void) | undefined
    void listen<{ instance_id: string }>('java-process-changed', (e) => {
      if (e.payload.instance_id === processKey(game.id)) load()
    }).then((un) => (gone ? un() : (stop = un)))
    load()
    return () => {
      gone = true
      stop?.()
    }
  })
</script>

{#snippet headerActions()}
  <button type="button" class="btn-sm" disabled={!saves} onclick={openFolder} onmousedown={(e) => e.stopPropagation()}>
    <i class="fa-solid fa-folder-open"></i><span>Open folder</span>
  </button>
{/snippet}

<PanelHeader title="Saves and settings" subtitle={game.name} {onBack} extraActions={headerActions} />

<div class="panel-body">
  <div class="columns">
    <div class="column">
      {#if savesError}
        <div class="card" role="alert">
          <h2>Couldn't read your save</h2>
          <p class="error">{savesError}</p>
          <button type="button" class="btn-sm" onclick={loadSaves}>Try again</button>
        </div>
      {/if}
      {#if !saves && !savesError}
        <div class="card" aria-busy="true">
          <span class="sr">Reading your save</span>
          {#each [0, 1, 2] as row (row)}
            <div class="skeleton-block line" aria-hidden="true"></div>
          {/each}
        </div>
      {:else if saves}
        <section class="card">
          <header>
            <h2 class="grow">Your save</h2>
            <button type="button" class="btn-sm btn-primary" disabled={busy || !hasSave} onclick={backUp}>
              <i class="fa-solid fa-box-archive"></i><span>{busy ? 'Working…' : 'Back up now'}</span>
            </button>
          </header>
          {#if !hasSave}
            <p>Nothing saved yet. Play the game and your save shows here.</p>
          {/if}
          <div>
            {#each saves.files as f (f.file)}
              <div class="row">
                <span class="text">
                  <strong>{f.label}</strong>
                  <span class="dim">
                    {f.exists ? [f.modified && when(f.modified), fileSize(f.size)].filter(Boolean).join(', ') : 'Not there yet'}
                  </span>
                </span>
              </div>
            {/each}
            {#if saves.achievements.total > 0}
              <div class="row">
                <span class="text">
                  <strong>Achievements found</strong>
                  <span class="dim">{saves.achievements.unlocked} of {saves.achievements.total}</span>
                </span>
              </div>
            {/if}
          </div>
        </section>

        <section class="card">
          <header>
            <h2>Backups</h2>
            <span class="dim">Newest first</span>
          </header>
          {#if running}<p class="note">Close the game to restore a backup.</p>{/if}
          {#if saves.backups.length === 0}
            <p class="empty">No backups yet</p>
          {:else}
            <div>
              {#each saves.backups as b (b.id)}
                <div class="row">
                  <span class="text">
                    <strong>{when(b.createdAt)}</strong>
                    <span class="dim">{reasons[b.reason] ?? b.reason}, {b.files.length === 1 ? '1 file' : `${b.files.length} files`}, {fileSize(b.size)}</span>
                  </span>
                  <button type="button" class="btn-sm" aria-label="Restore the backup of {when(b.createdAt)}" disabled={busy || running} onclick={() => (restoring = b)}>Restore</button>
                  <button type="button" class="panel-icon-btn" aria-label="Delete the backup of {when(b.createdAt)}" data-tooltip="Delete" disabled={busy} onclick={() => (deleting = b)}>
                    <i class="fa-solid fa-trash"></i>
                  </button>
                </div>
              {/each}
            </div>
          {/if}
        </section>
      {/if}
    </div>

    <div class="column">
      <section class="card" aria-busy={!settings && !settingsError}>
        <header>
          <h2>Game settings</h2>
          <span class="dim">Used at the next start</span>
        </header>
        {#if settingsError}
          <p class="error" role="alert">{settingsError}</p>
          <button type="button" class="btn-sm" onclick={loadSettings}>Try again</button>
        {/if}
        {#if !settings}
          {#if !settingsError}
            <span class="sr">Reading the settings</span>
            {#each [0, 1, 2, 3, 4] as row (row)}
              <div class="skeleton-block line" aria-hidden="true"></div>
            {/each}
          {/if}
        {:else if game.settings.length === 0}
          <p class="empty">This game has no settings to change here</p>
        {:else}
          {#if running}
            <p class="note">The game is running. Close it to change its settings.</p>
          {:else if !settings.exists}
            <p>The game has not written its settings yet, so these are its defaults.</p>
          {/if}
          {#each groups as [group, list] (group)}
            <div>
              <h3>{group}</h3>
              {#each list as s (s.key)}
                <div class="row">
                  <span class="text">
                    <strong>{s.label}</strong>
                    {#if s.hint}<span class="dim">{s.hint}</span>{/if}
                  </span>
                  {#if s.kind === 'toggle'}
                    <span role="group" aria-label={s.label} inert={running}>
                      <Toggle on={values[s.key] === '1'} onChanged={(v) => setSetting(s.key, v ? '1' : '0')} />
                    </span>
                  {:else if s.kind === 'range'}
                    <span class="range">
                      <input
                        type="range"
                        aria-label={s.label}
                        min={s.min ?? 0}
                        max={s.max ?? 100}
                        step={s.step ?? 1}
                        style:--pct="{((Number(values[s.key]) - (s.min ?? 0)) / ((s.max ?? 100) - (s.min ?? 0))) * 100}%"
                        value={values[s.key]}
                        disabled={running}
                        oninput={(e) => (values[s.key] = e.currentTarget.value)}
                        onchange={(e) => setSetting(s.key, e.currentTarget.value)}
                      />
                      <output>{values[s.key]}</output>
                    </span>
                  {:else}
                    <select class="setting-select" aria-label={s.label} disabled={running} value={values[s.key]} onchange={(e) => setSetting(s.key, e.currentTarget.value)}>
                      {#each options(s) as o (o.value)}
                        <option value={o.value}>{o.label}</option>
                      {/each}
                    </select>
                  {/if}
                </div>
              {/each}
            </div>
          {/each}
        {/if}
      </section>
    </div>
  </div>
</div>

<Modal open={restoring !== null} title="Restore this backup?" onClose={() => (restoring = null)}>
  <p class="modal-text">
    Your save from {restoring ? when(restoring.createdAt) : ''} comes back. Today's save is backed up first.
  </p>
  <div class="modal-actions">
    <button type="button" class="modal-btn modal-btn-cancel" onclick={() => (restoring = null)}>Cancel</button>
    <button type="button" class="modal-btn modal-btn-confirm" disabled={running} onclick={restore}>Restore</button>
  </div>
</Modal>

<Modal open={deleting !== null} title="Delete this backup?" onClose={() => (deleting = null)}>
  <p class="modal-text">
    The backup from {deleting ? when(deleting.createdAt) : ''} goes to the Recycle Bin, so you can restore it from there.
  </p>
  <div class="modal-actions">
    <button type="button" class="modal-btn modal-btn-cancel" onclick={() => (deleting = null)}>Cancel</button>
    <button type="button" class="modal-btn modal-btn-confirm" onclick={removeBackup}>Delete</button>
  </div>
</Modal>

<style>
  .columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 440px), 1fr));
    align-items: start;
    gap: 16px;
    min-width: 0;
    font-variant-numeric: tabular-nums;
  }
  .column {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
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
  header {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 12px;
  }
  h2,
  h3 {
    margin: 0;
    font-weight: 600;
  }
  h2 {
    font-size: 14px;
    color: var(--text);
  }
  h3 {
    padding-bottom: 6px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .grow {
    flex: 1;
  }
  p {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding: 10px 0;
    border-top: 1px solid var(--line);
  }
  .text {
    display: flex;
    flex: 1 1 150px;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .text strong {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .dim {
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-dim);
  }
  .note {
    font-weight: 600;
    color: color-mix(in srgb, var(--orange) 64%, var(--text));
  }
  p.error {
    color: var(--danger-text);
  }
  .empty {
    padding: 24px 0;
    border-top: 1px solid var(--line);
    text-align: center;
  }
  .setting-select {
    width: 150px;
  }
  .range {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .range input {
    width: 150px;
    accent-color: var(--accent);
  }
  .range output {
    min-width: 28px;
    text-align: right;
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }
  [inert] {
    filter: grayscale(1);
  }
  .card > .btn-sm {
    align-self: flex-start;
  }
  .btn-sm:disabled,
  .panel-icon-btn:disabled,
  .setting-select:disabled {
    background: var(--bg-inset);
    border-color: var(--line);
    color: var(--text-dim);
    cursor: default;
  }
  button:focus-visible,
  select:focus-visible,
  input:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .line {
    width: 100%;
    height: 36px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .modal-text {
    margin: 0 0 12px;
  }
</style>
