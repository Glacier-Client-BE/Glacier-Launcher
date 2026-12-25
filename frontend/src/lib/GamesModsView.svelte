<script lang="ts">
  /** Glacier Games: a game's mods, in play order (later wins). */
  import { invoke } from '@tauri-apps/api/core'
  import { listen } from '@tauri-apps/api/event'
  import { getCurrentWebview } from '@tauri-apps/api/webview'
  import { open as openDialog } from '@tauri-apps/plugin-dialog'
  import { onMount, tick } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import Modal from './components/Modal.svelte'
  import Toggle from './components/Toggle.svelte'
  import { isBusy, once } from './ui/once'
  import { gameMods, gameStatus, processKey, fileSize, type Game, type GameMod, type GameMods, type GameStatus } from './games/api'
  import { gameState } from './games/state.svelte'

  let {
    game,
    onBack,
    onNavigate,
    onToast,
  }: {
    game: Game
    onBack: () => void
    onNavigate: (view: string) => void
    onToast: (message: string, kind: 'success' | 'error' | 'info') => void
  } = $props()

  let data = $state<GameMods | null>(null)
  let mods = $state<GameMod[]>([])
  let status = $state<GameStatus | null>(null)
  let loadError = $state('')
  let removing = $state<GameMod | null>(null)
  let dragging = $state('')
  let hot = $state(false)
  let announce = $state('')

  let saving = false
  let dirty = false
  let turn = 0
  let statusTurn = 0

  const importKey = $derived(`game-mod-import:${game.id}`)
  const importing = $derived(isBusy(importKey))
  const active = $derived(mods.filter((m) => m.on && !m.error))
  const rulesActive = $derived(active.some((m) => m.hasRules || m.hasContent || m.rights.some((r) => ['player', 'world', 'rules', 'things'].includes(r))))
  const gameApi = $derived(status?.installed?.modApi ?? null)
  const playBlocked = $derived(status?.running ? 'The game is running.' : status?.busy ? 'The game is being changed.' : '')

  async function loadMods() {
    const mine = ++turn
    try {
      const next = await gameMods(game.id)
      if (mine !== turn) return
      loadError = ''
      data = next
      // A change that is still being made or saved must not be overwritten.
      if (!saving && !dragging) mods = next.mods
    } catch (e) {
      if (mine === turn) loadError = String(e)
    }
  }

  // Apart from the list: the status may wait for the network.
  async function loadStatus() {
    const mine = ++statusTurn
    try {
      const next = await gameStatus(game.id)
      if (mine === statusTurn) status = next
    } catch {
      /* the list works without it */
    }
  }

  function load() {
    void loadStatus()
    return loadMods()
  }

  async function save() {
    dirty = true
    if (saving) return
    saving = true
    while (dirty) {
      dirty = false
      const seen = new Set<string>()
      const order = mods
        .filter((m) => m.id && !seen.has(m.id) && seen.add(m.id))
        .map((m) => ({ id: m.id, on: m.on }))
      try {
        await invoke('game_mods_set_order', { game: game.id, order })
      } catch (e) {
        onToast(String(e), 'error')
      }
    }
    saving = false
    // Reading again also puts the list back when saving failed.
    await load()
    void gameState.refresh()
  }

  function setOn(mod: GameMod, on: boolean) {
    mods = mods.map((m) => (m.file === mod.file ? { ...m, on } : m))
    void save()
  }

  function place(from: number, to: number): boolean {
    if (from < 0 || to < 0 || to >= mods.length || from === to) return false
    const next = [...mods]
    next.splice(to, 0, ...next.splice(from, 1))
    mods = next
    return true
  }

  async function move(mod: GameMod, by: number) {
    const from = mods.findIndex((m) => m.file === mod.file)
    const focused = document.activeElement as HTMLElement | null
    if (!place(from, from + by)) return
    announce = `${mod.name} is now ${from + by + 1} of ${mods.length}.`
    void save()
    await tick()
    focused?.focus()
  }

  function rowKey(e: KeyboardEvent, mod: GameMod) {
    if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return
    e.preventDefault()
    e.stopPropagation()
    void move(mod, e.key === 'ArrowUp' ? -1 : 1)
  }

  let endDrag: (() => void) | null = null

  // Pointer events, because Tauri's file drop takes over HTML drag and drop.
  function startDrag(e: PointerEvent, mod: GameMod) {
    if (e.button !== 0 || endDrag) return
    e.preventDefault()
    dragging = mod.file
    const before = mods.map((m) => m.file).join('\n')

    const onMove = (ev: PointerEvent) => {
      const row = document.elementFromPoint(ev.clientX, ev.clientY)?.closest<HTMLElement>('[data-mod]')
      if (!row) return
      const from = mods.findIndex((m) => m.file === dragging)
      const to = mods.findIndex((m) => m.file === row.dataset.mod)
      const box = row.getBoundingClientRect()
      const middle = box.top + box.height / 2
      // Only past the middle, so rows of different heights do not swap back and forth.
      if ((to > from && ev.clientY > middle) || (to < from && ev.clientY < middle)) place(from, to)
    }
    const finish = () => {
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', finish)
      window.removeEventListener('pointercancel', finish)
      endDrag = null
      dragging = ''
      if (mods.map((m) => m.file).join('\n') !== before) void save()
    }
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', finish)
    window.addEventListener('pointercancel', finish)
    endDrag = finish
  }

  async function importPaths(paths: string[]) {
    if (isBusy(importKey)) {
      onToast('An import is still running.', 'info')
      return
    }
    await once(importKey, async () => {
      for (const path of paths) {
        try {
          const mod = await invoke<GameMod>('game_mod_import', { game: game.id, path })
          onToast(mod.script && !mod.on ? `Added ${mod.name}. Switch it on when you have seen what it may do.` : `Added ${mod.name}.`, 'success')
        } catch (e) {
          onToast(String(e), 'error')
        }
      }
    })
    await load()
    void gameState.refresh()
  }

  async function pick(folder: boolean) {
    try {
      const picked = await openDialog(
        folder
          ? { directory: true, title: 'Choose a mod folder' }
          : { multiple: true, title: 'Choose mods', filters: [{ name: 'Mod (zip)', extensions: ['zip'] }] },
      )
      if (picked) await importPaths(Array.isArray(picked) ? picked : [picked])
    } catch (e) {
      onToast(String(e), 'error')
    }
  }

  async function remove() {
    const mod = removing
    if (!mod) return
    removing = null
    await once(`game-mod-remove:${game.id}:${mod.file}`, async () => {
      try {
        await invoke('game_mod_remove', { game: game.id, file: mod.file })
        onToast(`${mod.name} is in the Recycle Bin.`, 'success')
      } catch (e) {
        onToast(String(e), 'error')
      }
    })
    await load()
    void gameState.refresh()
  }

  async function openFolder() {
    if (!status) return
    try {
      await invoke('open_folder', { path: `${status.dataDir.replace(/[\\/]+$/, '')}\\mods` })
    } catch (e) {
      onToast(`Couldn't open the folder: ${e}`, 'error')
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

  function nameOf(id: string): string {
    return mods.find((m) => m.id === id)?.name ?? id
  }

  /** What is wrong or worth knowing about one mod. */
  function notes(mod: GameMod): { text: string; error?: boolean }[] {
    if (mod.error) return [{ text: mod.error, error: true }]
    const out: { text: string }[] = []
    if (gameApi !== null && (mod.modApi ?? 0) > gameApi) {
      out.push({ text: 'Made for a newer version of the game. Update the game, or parts of it may be skipped.' })
    }
    if (mod.on) {
      for (const need of mod.needs) {
        const found = mods.find((m) => m.id === need && !m.error)
        if (!found) out.push({ text: `Needs the mod "${need}", which is not installed.` })
        else if (!found.on) out.push({ text: `Needs "${need}", which is switched off.` })
      }
      const at = mods.findIndex((m) => m.file === mod.file)
      for (const other of active) {
        if (other.file === mod.file) continue
        if (mod.clashesWith.includes(other.id) || other.clashesWith.includes(mod.id)) {
          out.push({ text: `Should not run together with ${other.name}.` })
        }
        const shared = (data?.clashes ?? []).filter((c) => c.mods.includes(mod.id) && c.mods.includes(other.id))
        if (shared.length) {
          const later = mods.findIndex((m) => m.file === other.file) > at
          const what = shared.length === 1 ? shared[0].path : `${shared[0].path} and ${shared.length - 1} more`
          out.push({ text: `Same file as ${nameOf(other.id)} (${what}). ${later ? other.name : mod.name} wins.` })
        }
      }
    }
    return [...out, ...mod.warnings.map((text) => ({ text }))]
  }

  // The words of docs/LAUNCHER_PLAN.md 3.4.
  const RIGHTS: Record<string, { hint: string }> = {
    player: { hint: 'Can heal, hurt and feed you and give you things' },
    world: { hint: 'Can change weather and time' },
    sound: { hint: 'Can play sounds' },
    rules: { hint: 'Can change hunger, stamina, lamp oil, nights and the wolf' },
    store: { hint: 'Remembers things between games' },
    things: { hint: 'Puts new objects and creatures into the forest' },
    screen: { hint: 'Shows large words and an own page' },
  }

  function meta(mod: GameMod): string {
    return [mod.version, mod.author && `by ${mod.author}`, mod.script && `${mod.script} script`, mod.hasRules && 'changes rules', mod.hasContent && 'new things', fileSize(mod.sizeBytes)]
      .filter(Boolean)
      .join(', ')
  }

  onMount(() => {
    if (gameState.game?.id === game.id) status = gameState.status
    let gone = false
    const stops: (() => void)[] = []
    const keep = (stop: () => void) => (gone ? stop() : stops.push(stop))

    void listen<{ instance_id: string }>('java-process-changed', (e) => {
      if (e.payload.instance_id === processKey(game.id)) void load()
    }).then(keep)
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const p = event.payload
        if (p.type === 'leave') hot = false
        else if (p.type === 'enter') hot = p.paths.length > 0 && !removing
        else if (p.type === 'drop') {
          hot = false
          if (!removing && p.paths.length) void importPaths(p.paths)
        }
      })
      .then(keep)
    void load()

    return () => {
      gone = true
      endDrag?.()
      stops.forEach((stop) => stop())
    }
  })
</script>

{#snippet headerActions()}
  <button type="button" class="btn-sm" disabled={!status} onclick={openFolder} onmousedown={(e) => e.stopPropagation()}>
    <i class="fa-solid fa-folder-open"></i><span>Open folder</span>
  </button>
  <button type="button" class="btn-sm" disabled={importing} onclick={() => pick(true)} onmousedown={(e) => e.stopPropagation()}>
    <i class="fa-solid fa-folder-plus"></i><span>Import folder</span>
  </button>
  <button type="button" class="btn-sm btn-primary" disabled={importing} onclick={() => pick(false)} onmousedown={(e) => e.stopPropagation()}>
    <i class="fa-solid fa-plus"></i><span>{importing ? 'Importing…' : 'Import zip'}</span>
  </button>
{/snippet}

<PanelHeader title="Mods" subtitle={game.name} {onBack} extraActions={headerActions} />

<div class="panel-body">
  <div class="layout" class:hot>
    <div class="main">
      {#if loadError}
        <div class="card" role="alert">
          <h2>Couldn't read your mods</h2>
          <p class="error">{loadError}</p>
          <button type="button" class="btn-sm" onclick={load}>Try again</button>
        </div>
      {/if}
      {#if data && !data.supported && gameState.status?.installed}
        <p class="card quiet">This version of the game does not read mods yet. They are kept for later.</p>
      {/if}

      {#if !data && !loadError}
        <div class="card" aria-busy="true">
          <span class="sr">Reading your mods</span>
          {#each [0, 1, 2] as row (row)}
            <div class="skeleton-block line" aria-hidden="true"></div>
          {/each}
        </div>
      {:else if data}
        <section class="card">
          <header>
            <h2>Your mods</h2>
            <span class="dim">Later mods win. Drag, or press Alt with the arrow keys.</span>
          </header>
          {#if mods.length === 0}
            <p class="empty">No mods yet. Import a zip or a folder, or drop it on the window.</p>
          {:else}
            <ol>
              {#each mods as mod, i (mod.file)}
                <li data-mod={mod.file} class:dragging={dragging === mod.file}>
                  <!-- svelte-ignore a11y_no_static_element_interactions -->
                  <div class="row" onkeydown={(e) => rowKey(e, mod)}>
                    <span class="handle" aria-hidden="true" onpointerdown={(e) => startDrag(e, mod)}>
                      <i class="fa-solid fa-grip-vertical"></i>
                    </span>
                    <div class="text">
                      <strong>{mod.name}</strong>
                      <span class="dim">{meta(mod)}</span>
                      {#if mod.description}<span class="dim">{mod.description}</span>{/if}
                      {#if mod.script}
                        {#each mod.rights as right (right)}<span class="dim">{RIGHTS[right]?.hint}</span>{:else}<span class="dim">Can only show text</span>{/each}
                      {/if}
                      {#each notes(mod) as note, n (n)}
                        <span class="note" class:error={note.error}>{note.text}</span>
                      {/each}
                    </div>
                    <div class="controls">
                      <button type="button" class="panel-icon-btn" aria-label="Move {mod.name} earlier" data-tooltip="Move up" aria-disabled={i === 0} onclick={() => move(mod, -1)}>
                        <i class="fa-solid fa-chevron-up"></i>
                      </button>
                      <button type="button" class="panel-icon-btn" aria-label="Move {mod.name} later" data-tooltip="Move down" aria-disabled={i === mods.length - 1} onclick={() => move(mod, 1)}>
                        <i class="fa-solid fa-chevron-down"></i>
                      </button>
                      <span class="switch" role="group" aria-label="Use {mod.name}" inert={!!mod.error || !mod.id}>
                        {#if !mod.error && mod.id}
                          <Toggle on={mod.on} onChanged={(v) => setOn(mod, v)} />
                        {/if}
                      </span>
                      <button type="button" class="panel-icon-btn" aria-label="Remove {mod.name}" data-tooltip="Remove" onclick={() => (removing = mod)}>
                        <i class="fa-solid fa-trash"></i>
                      </button>
                    </div>
                  </div>
                </li>
              {/each}
            </ol>
          {/if}
          {#if rulesActive && data?.supported}
            <p class="note">A mod that changes the game is on, so the game counts no achievements.</p>
          {/if}
          {#if status?.running}
            <p class="dim">The game is running. Changes are used at the next start.</p>
          {/if}
        </section>
      {/if}
      <p class="sr" aria-live="polite">{announce}</p>
    </div>

    <aside>
      <section class="card">
        <h2>Something broken?</h2>
        {#if status?.supportsNoMods && status.installed}
          <p>Start once without mods to see if one of them is the reason. Your list stays as it is.</p>
          <button type="button" class="btn-sm" disabled={!!playBlocked || isBusy(`game-launch:${game.id}`)} onclick={playWithoutMods}>
            <i class="fa-solid fa-play"></i><span>Play without mods</span>
          </button>
          {#if playBlocked}<span class="dim">{playBlocked}</span>{/if}
        {:else if status && !status.installed}
          <p>The game is not installed.</p>
          <button type="button" class="btn-sm" onclick={() => onNavigate('games-versions')}>Go to Versions</button>
        {:else}
          <p>Switch your mods off and start the game to see if one of them is the reason.</p>
        {/if}
      </section>
      <section class="card">
        <h2>What mods can do</h2>
        <p>Texts, sounds, rules and scripts. The game runs scripts in a closed box: they can't reach your files, the internet or your saves. While a mod may change the rules, the world or you, the game counts no achievements.</p>
      </section>
    </aside>
  </div>
</div>

<Modal open={removing !== null} title="Remove {removing?.name ?? ''}?" onClose={() => (removing = null)}>
  <p class="modal-text">The mod goes to the Recycle Bin, so you can restore it from there.</p>
  <div class="modal-actions">
    <button type="button" class="modal-btn modal-btn-cancel" onclick={() => (removing = null)}>Cancel</button>
    <button type="button" class="modal-btn modal-btn-confirm" onclick={remove}>Remove</button>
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
  header {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 4px 12px;
  }
  h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  p {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    border-top: 1px solid var(--line);
    border-radius: 10px;
  }
  li.dragging {
    background: var(--bg-item-hover);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding: 10px 0;
  }
  .handle {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 24px;
    align-self: stretch;
    color: var(--text-dim);
    cursor: grab;
    touch-action: none;
    user-select: none;
  }
  .dragging .handle {
    cursor: grabbing;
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
  .controls {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    margin-left: auto;
  }
  .switch {
    display: flex;
    justify-content: center;
    width: 40px;
  }
  .dim {
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-dim);
  }
  .note {
    font-size: 12px;
    font-weight: 600;
    line-height: 1.45;
    color: color-mix(in srgb, var(--orange) 64%, var(--text));
  }
  .note.error,
  p.error {
    color: var(--danger-text);
  }
  .empty {
    padding: 24px 0;
    border-top: 1px solid var(--line);
    text-align: center;
  }
  .card > .btn-sm {
    justify-content: center;
  }
  .btn-sm:disabled,
  .panel-icon-btn:disabled,
  .panel-icon-btn[aria-disabled='true'] {
    background: var(--bg-inset);
    border-color: var(--line);
    color: var(--text-dim);
    cursor: default;
  }
  button:focus-visible {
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
