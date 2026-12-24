<script lang="ts">
  /** Glacier Games: install, update, check and remove a game. */
  import { invoke } from '@tauri-apps/api/core'
  import { listen } from '@tauri-apps/api/event'
  import { getCurrentWebview } from '@tauri-apps/api/webview'
  import { open as openDialog } from '@tauri-apps/plugin-dialog'
  import { onMount, untrack } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import Modal from './components/Modal.svelte'
  import { isBusy, once } from './ui/once'
  import { gameStatus, processKey, fileSize, versionName, type Game, type GameStatus } from './games/api'
  import { gameState } from './games/state.svelte'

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

  type Source = { url: string; builtIn: boolean }
  type Repair = { checked: number; damaged: string[]; fixed: string[]; needsFile: boolean }
  type Progress = { stage: string; percent: number }

  let status = $state<GameStatus | null>(null)
  let loadError = $state('')
  let loading = $state(true)
  let progress = $state<Progress | null>(null)
  let step = $state('')
  let failure = $state('')
  let repair = $state<Repair | null>(null)
  let source = $state<Source | null>(null)
  let sourceError = $state('')
  let address = $state('')
  let log = $state<string[] | null>(null)
  let confirmBack = $state(false)
  let confirmRemove = $state(false)
  let hot = $state(false)
  let turn = 0

  const opKey = $derived(`game-op:${game.id}`)
  const working = $derived(isBusy(opKey) || (status?.busy ?? false))
  const locked = $derived(
    status?.running ? 'Close the game to change its files.' : working ? 'Wait until the current step is done.' : '',
  )
  const installed = $derived(status?.installed ?? null)
  const previous = $derived(status?.previous ?? null)
  const latest = $derived(status?.latest ?? null)
  const offered = $derived(latest && (!installed || status?.updateAvailable) ? latest : null)
  const notes = $derived(offered ?? installed)
  const crashed = $derived(!!status?.lastExit?.crashed && !status.running)
  const addressOk = $derived(/^https:\/\/\S+$/i.test(address.trim()))

  /** `fresh` asks the release list again instead of using the last answer. */
  async function load(fresh = false) {
    const mine = ++turn
    loading = true
    try {
      const next = await gameStatus(game.id, fresh)
      if (mine !== turn) return
      status = next
      loadError = ''
      if (!next.busy && !isBusy(opKey)) progress = null
      if (next.running) log = null
    } catch (e) {
      if (mine === turn) loadError = String(e)
    } finally {
      if (mine === turn) loading = false
    }
  }

  async function loadSource() {
    try {
      source = await invoke<Source>('get_game_source', { game: game.id })
      address = source.builtIn ? '' : source.url
      sourceError = ''
    } catch (e) {
      sourceError = String(e)
    }
  }

  /** One step that changes the game's files at a time. */
  async function change(label: string, run: () => Promise<void>) {
    if (locked) {
      onToast(locked, 'info')
      return
    }
    await once(opKey, async () => {
      step = label
      progress = null
      failure = ''
      repair = null
      try {
        await run()
      } catch (e) {
        failure = String(e)
        onToast(failure, 'error')
      }
    })
    step = ''
    progress = null
    await load()
    void gameState.refresh()
  }

  function install() {
    const update = !!installed
    void change(update ? 'Updating' : 'Installing', async () => {
      await invoke('game_install', { game: game.id })
      onToast(update ? `${game.name} is up to date.` : `${game.name} is installed.`, 'success')
    })
  }

  function installFrom(path: string) {
    void change('Installing', async () => {
      await invoke('game_install_file', { game: game.id, path })
      onToast(`${game.name} is installed.`, 'success')
    })
  }

  async function pick(folder: boolean) {
    try {
      const picked = await openDialog(
        folder
          ? { directory: true, title: 'Choose the folder with the program' }
          : { title: 'Choose the zip of the game', filters: [{ name: 'Zip', extensions: ['zip'] }] },
      )
      if (typeof picked === 'string') installFrom(picked)
    } catch (e) {
      onToast(String(e), 'error')
    }
  }

  function check() {
    void change('Checking files', async () => {
      repair = await invoke<Repair>('game_repair', { game: game.id })
    })
  }

  function goBack() {
    confirmBack = false
    void change('Going back', async () => {
      await invoke('game_rollback', { game: game.id })
      onToast('The version before is in use again.', 'success')
    })
  }

  function uninstall() {
    confirmRemove = false
    void change('Removing', async () => {
      await invoke('game_uninstall', { game: game.id })
      onToast(`${game.name} was removed.`, 'success')
    })
  }

  async function setSource(url: string) {
    await once(`game-source:${game.id}`, async () => {
      try {
        await invoke('game_set_source', { game: game.id, url })
        onToast(url ? 'Download address saved.' : 'Using the built-in address.', 'success')
        await loadSource()
      } catch (e) {
        onToast(String(e), 'error')
      }
    })
    await load()
    void gameState.refresh()
  }

  async function showLog() {
    try {
      log = (await invoke<string[]>('get_game_log', { game: game.id })).slice(-60)
    } catch (e) {
      onToast(String(e), 'error')
    }
  }

  async function copyLog() {
    try {
      await navigator.clipboard.writeText((log ?? []).join('\n'))
      onToast('Log copied.', 'success')
    } catch (e) {
      onToast(`Couldn't copy the log: ${e}`, 'error')
    }
  }

  async function playWithoutMods() {
    await once(`game-launch:${game.id}`, async () => {
      try {
        await invoke('game_launch', { game: game.id, noMods: true })
      } catch (e) {
        onToast(String(e), 'error')
      }
    })
    await load()
  }

  /** A release date is a day, not a moment: no clock time and no time zone shift. */
  function day(date: string | null | undefined): string {
    const m = date?.match(/^(\d{4})-(\d{2})-(\d{2})/)
    if (!m) return date ?? ''
    const d = new Date(+m[1], +m[2] - 1, +m[3])
    return d.toLocaleDateString(undefined, {
      day: 'numeric',
      month: 'long',
      year: d.getFullYear() === new Date().getFullYear() ? undefined : 'numeric',
    })
  }

  const list = (...parts: (string | null | undefined)[]) => parts.filter(Boolean).join(', ')

  // A step started before this view opened has no promise here, so ask until it ends.
  $effect(() => {
    if (!working || step) return
    const timer = setInterval(() => {
      // A slow answer must not be thrown away by the next question.
      if (!untrack(() => loading)) void load()
    }, 2000)
    return () => clearInterval(timer)
  })

  onMount(() => {
    if (gameState.game?.id === game.id) status = gameState.status
    let gone = false
    const stops: (() => void)[] = []
    const keep = (stop: () => void) => (gone ? stop() : stops.push(stop))

    void listen<{ instance_id: string }>('java-process-changed', (e) => {
      if (e.payload.instance_id === processKey(game.id)) {
        log = null
        void load()
      }
    }).then(keep)
    void listen<Progress & { game: string }>('game-progress', (e) => {
      if (e.payload.game !== game.id) return
      progress = { stage: e.payload.stage, percent: Math.max(0, Math.min(100, e.payload.percent)) }
      if (e.payload.percent >= 100 && !step) void load()
    }).then(keep)
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const p = event.payload
        const dialog = confirmBack || confirmRemove
        if (p.type === 'leave') hot = false
        else if (p.type === 'enter') hot = p.paths.length > 0 && !dialog
        else if (p.type === 'drop') {
          hot = false
          if (dialog || !p.paths.length) return
          if (p.paths.length === 1 && /\.zip$/i.test(p.paths[0])) installFrom(p.paths[0])
          else onToast('Drop one zip of the game.', 'info')
        }
      })
      .then(keep)
    void load()
    void loadSource()

    return () => {
      gone = true
      stops.forEach((stop) => stop())
    }
  })
</script>

{#snippet headerActions()}
  <button type="button" class="btn-sm" disabled={loading} onclick={() => load(true)} onmousedown={(e) => e.stopPropagation()}>
    <i class="fa-solid fa-rotate"></i><span>{loading ? 'Checking…' : 'Check for updates'}</span>
  </button>
{/snippet}

{#snippet fileButtons()}
  <button type="button" class="btn-sm" disabled={!!locked} onclick={() => pick(false)}>
    <i class="fa-solid fa-file-zipper"></i><span>Choose zip</span>
  </button>
  <button type="button" class="btn-sm" disabled={!!locked} onclick={() => pick(true)}>
    <i class="fa-solid fa-folder-open"></i><span>Choose folder</span>
  </button>
{/snippet}

<PanelHeader title="Versions" subtitle={game.name} {onBack} extraActions={headerActions} />

<div class="panel-body">
  <div class="layout" class:hot>
    <div class="main">
      {#if loadError}
        <div class="card" role="alert">
          <h2>Couldn't read the game</h2>
          <p class="error">{loadError}</p>
          <button type="button" class="btn-sm start" onclick={() => load(true)}>Try again</button>
        </div>
      {/if}

      {#if !status}
        {#if !loadError}
          <div class="card" aria-busy="true">
            <span class="sr">Looking at the game</span>
            {#each [0, 1, 2] as row (row)}
              <div class="skeleton-block line" aria-hidden="true"></div>
            {/each}
          </div>
        {/if}
      {:else}
        {#if crashed}
          <section class="card crash">
            <h2>The game closed with an error</h2>
            <p>
              {status.lastExit?.code === null ? 'It ended without an exit code.' : `Exit code ${status.lastExit?.code}.`}
            </p>
            <div class="buttons">
              <button type="button" class="btn-sm" onclick={showLog}>Show the log</button>
              {#if log?.length}
                <button type="button" class="btn-sm" onclick={copyLog}><i class="fa-solid fa-copy"></i><span>Copy</span></button>
              {/if}
              {#if status.supportsNoMods && installed && !status.lastExit?.noMods}
                <button type="button" class="btn-sm" disabled={working || isBusy(`game-launch:${game.id}`)} onclick={playWithoutMods}>
                  <i class="fa-solid fa-play"></i><span>Play without mods</span>
                </button>
              {/if}
            </div>
            {#if log}
              {#if log.length}
                <!-- svelte-ignore a11y_no_noninteractive_tabindex -- so the keyboard can scroll the log -->
                <pre tabindex="0" aria-label="Last lines of the game's log">{log.join('\n')}</pre>
              {:else}
                <p>The log is empty.</p>
              {/if}
            {/if}
          </section>
        {/if}

        <section class="card">
          <div class="row top">
            <span class="text">
              {#if offered && installed}
                <strong>{versionName(offered.version)} is ready</strong>
                <span class="dim">{list(day(offered.date), fileSize(offered.size))}. Your save is backed up first.</span>
              {:else if offered}
                <strong>{versionName(offered.version)} is ready to install</strong>
                <span class="dim">{list(day(offered.date), fileSize(offered.size))}</span>
              {:else if installed}
                <strong>{versionName(installed.version)} is installed</strong>
                <span class="dim">
                  {!status.hasSource
                    ? 'The download address does not exist yet. Newer versions can be installed from a file.'
                    : latest
                      ? 'This is the newest version.'
                      : 'Updates could not be checked.'}
                </span>
              {:else if status.hasSource}
                <strong>Not installed</strong>
                <span class="dim">The download could not be reached. Try again, or install from a file.</span>
              {:else}
                <strong>Not installed</strong>
                <span class="dim">The download address does not exist yet. Install the game from a zip or a folder.</span>
              {/if}
            </span>
            {#if offered}
              <button type="button" class="btn-sm btn-primary" disabled={!!locked} onclick={install}>
                <i class="fa-solid fa-download"></i><span>{installed ? 'Update' : 'Install'}</span>
              </button>
            {:else if !installed && status.hasSource}
              <button type="button" class="btn-sm" disabled={loading} onclick={() => load(true)}>Try again</button>
            {/if}
          </div>
          {#if working}
            <div class="progress">
              <span class="dim">{progress?.stage || step || 'Working'}{progress ? `, ${Math.round(progress.percent)}%` : ''}</span>
              <div
                class="track"
                role="progressbar"
                aria-label={progress?.stage || step || 'Working'}
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow={progress ? Math.round(progress.percent) : undefined}
              >
                <span style:transform="scaleX({progress ? progress.percent / 100 : 0})"></span>
              </div>
            </div>
          {/if}
          {#if locked}<p class="note">{locked}</p>{/if}
          {#if failure}<p class="error" role="alert">{failure}</p>{/if}
          {#if status.latestError}<p class="dim">{status.latestError}</p>{/if}
        </section>

        {#if installed}
          <section class="card">
            <h2>On this PC</h2>
            <div>
              <div class="row">
                <span class="text">
                  <strong>{versionName(installed.version)}</strong>
                  <span class="dim">{list('In use', day(installed.date), fileSize(installed.sizeBytes))}</span>
                </span>
                <button type="button" class="btn-sm" disabled={!!locked} onclick={check}>
                  <i class="fa-solid fa-shield-halved"></i><span>Check files</span>
                </button>
              </div>
              {#if previous}
                <div class="row">
                  <span class="text">
                    <strong>{versionName(previous.version)}</strong>
                    <span class="dim">{list('The version before', day(previous.date))}</span>
                  </span>
                  <button type="button" class="btn-sm" disabled={!!locked} onclick={() => (confirmBack = true)}>
                    <i class="fa-solid fa-rotate-left"></i><span>Go back to it</span>
                  </button>
                </div>
              {/if}
            </div>
            {#if repair}
              <div class="result" role="status">
                <p>
                  Checked {repair.checked} files.
                  {repair.damaged.length ? `${repair.damaged.length} damaged.` : 'All fine.'}
                  {repair.fixed.length ? `${repair.fixed.length} repaired.` : ''}
                </p>
                {#if repair.damaged.length}
                  <ul>
                    {#each repair.damaged as file (file)}
                      <li>{file}</li>
                    {/each}
                  </ul>
                {/if}
                {#if repair.needsFile}<p class="note">Install the game from the file again to repair it.</p>{/if}
              </div>
            {/if}
          </section>
        {/if}

        <section class="card">
          <div class="row first">
            <span class="text">
              <strong>Install from a file</strong>
              <span class="dim">A zip of the game, or the folder with the program. You can also drop the zip here.</span>
            </span>
            {@render fileButtons()}
          </div>
          {#if installed}
            <div class="row">
              <span class="text">
                <strong>Remove the game</strong>
                <span class="dim">Saves, packs and mods stay</span>
              </span>
              <button type="button" class="btn-sm btn-danger" disabled={!!locked} onclick={() => (confirmRemove = true)}>
                <i class="fa-solid fa-trash"></i><span>Remove</span>
              </button>
            </div>
          {/if}
        </section>
      {/if}

      {#if sourceError}
        <div class="card" role="alert">
          <h2>Couldn't read the download address</h2>
          <p class="error">{sourceError}</p>
          <button type="button" class="btn-sm start" onclick={loadSource}>Try again</button>
        </div>
      {/if}
      {#if source}
        <form
          class="card"
          onsubmit={(e) => {
            e.preventDefault()
            if (addressOk) void setSource(address.trim())
          }}
        >
          <div class="row first">
            <label class="text" for="game-source">
              <strong>Download address</strong>
              <span class="dim">
                {source.builtIn ? (source.url ? 'Using the built-in one' : 'There is no built-in one yet') : 'Using your own'}
              </span>
            </label>
            <input id="game-source" type="text" spellcheck="false" autocomplete="off" placeholder="https://" bind:value={address} />
            <button type="submit" class="btn-sm" disabled={!addressOk || (!source.builtIn && address.trim() === source.url)}>Save</button>
            {#if !source.builtIn}
              <button type="button" class="btn-sm" onclick={() => setSource('')}>Use the built-in one</button>
            {/if}
          </div>
          {#if address.trim() && !addressOk}<p class="note">The address must start with https://</p>{/if}
        </form>
      {/if}
    </div>

    {#if notes?.notes.length}
      <aside>
        <section class="card">
          <h2>New in {notes.version}</h2>
          <ul>
            {#each notes.notes as line, i (i)}
              <li>{line}</li>
            {/each}
          </ul>
        </section>
      </aside>
    {/if}
  </div>
</div>

<Modal open={confirmBack} title="Go back to {previous ? versionName(previous.version) : ''}?" onClose={() => (confirmBack = false)}>
  <p class="modal-text">Your save is backed up first. A save from a newer version may not load in an older one.</p>
  <div class="modal-actions">
    <button type="button" class="modal-btn modal-btn-cancel" onclick={() => (confirmBack = false)}>Cancel</button>
    <button type="button" class="modal-btn modal-btn-confirm" disabled={!!locked} onclick={goBack}>Go back</button>
  </div>
</Modal>

<Modal open={confirmRemove} title="Remove {game.name}?" onClose={() => (confirmRemove = false)}>
  <p class="modal-text">The game's files are deleted. Your saves, packs and mods stay.</p>
  <div class="modal-actions">
    <button type="button" class="modal-btn modal-btn-cancel" onclick={() => (confirmRemove = false)}>Cancel</button>
    <button type="button" class="modal-btn modal-btn-confirm" disabled={!!locked} onclick={uninstall}>Remove</button>
  </div>
</Modal>

<style>
  .layout {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 16px;
    min-width: 0;
    border-radius: 16px;
    outline: 2px dashed transparent;
    outline-offset: 4px;
    font-variant-numeric: tabular-nums;
  }
  .layout.hot {
    outline-color: var(--accent);
  }
  .main,
  aside {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .main {
    flex: 999 1 580px;
  }
  aside {
    flex: 1 1 280px;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    margin: 0;
    padding: 16px;
    border: 1px solid var(--line);
    border-radius: 16px;
    background: var(--bg-panel);
  }
  .card.crash {
    border-color: color-mix(in srgb, var(--red) 55%, var(--line));
  }
  h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  p,
  ul {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  ul {
    padding-left: 18px;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding: 10px 0;
    border-top: 1px solid var(--line);
  }
  .row.top,
  .row.first {
    padding-top: 0;
    border-top: 0;
  }
  .row:last-child {
    padding-bottom: 0;
  }
  .text {
    display: flex;
    flex: 1 1 200px;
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
  .dim,
  p.dim {
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-dim);
  }
  p.note {
    font-weight: 600;
    color: color-mix(in srgb, var(--orange) 64%, var(--text));
  }
  p.error {
    color: var(--danger-text);
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .start {
    align-self: flex-start;
  }
  .progress,
  .result {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .track {
    height: 8px;
    overflow: hidden;
    border-radius: 4px;
    background: var(--bg-inset);
  }
  .track span {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform 0.2s linear;
  }
  .result ul {
    max-height: 120px;
    overflow: auto;
  }
  pre {
    max-height: 220px;
    margin: 0;
    padding: 12px;
    overflow: auto;
    border-radius: 10px;
    background: var(--bg-inset);
    color: var(--text-muted);
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
  input {
    flex: 1 1 220px;
    min-width: 0;
    height: 36px;
    box-sizing: border-box;
    padding: 0 12px;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    background: var(--bg-inset);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
  .btn-sm:disabled {
    background: var(--bg-inset);
    border: 1px solid var(--line);
    color: var(--text-dim);
    cursor: default;
  }
  button:focus-visible,
  input:focus-visible,
  pre:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .line {
    width: 100%;
    height: 40px;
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
