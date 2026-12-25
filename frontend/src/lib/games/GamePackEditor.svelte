<script lang="ts">
  import { onDestroy } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { open } from '@tauri-apps/plugin-dialog'
  import PanelHeader from '../components/PanelHeader.svelte'
  import PanelTabs from '../components/PanelTabs.svelte'
  import Modal from '../components/Modal.svelte'
  import GameHudPreview, { fileUrl, placeOf } from './GameHudPreview.svelte'
  import { asset, type Game, type GamePackDetail, type PackPart, type PackPiece } from './api'

  let {
    game,
    folder,
    packsDir,
    inUse,
    onUse,
    onExport,
    onBack,
    onToast,
  }: {
    game: Game
    folder: string
    /** `<data>/packs`, empty while unknown. */
    packsDir: string
    inUse: boolean
    onUse: () => void
    onExport: () => void
    onBack: () => void
    onToast: (message: string, kind: 'success' | 'error' | 'info') => void
  } = $props()

  const tabs = [
    { id: 'pieces', label: 'Pieces', icon: 'fa-solid fa-shapes' },
    { id: 'places', label: 'Places', icon: 'fa-solid fa-up-down-left-right' },
    { id: 'colors', label: 'Colors', icon: 'fa-solid fa-palette' },
    { id: 'about', label: 'About', icon: 'fa-solid fa-circle-info' },
  ]
  let tab = $state('pieces')

  let detail = $state<GamePackDetail | null>(null)
  let loadError = $state('')
  let stamp = $state(Date.now())

  let name = $state('')
  let description = $state('')
  let colors = $state<Record<string, string>>({})
  let parts = $state<Record<string, PackPart>>({})

  async function load() {
    loadError = ''
    try {
      const d = await invoke<GamePackDetail>('get_game_pack', { game: game.id, folder })
      name = savedName = d.name
      description = d.description
      colors = { ...d.colors }
      parts = { ...d.parts }
      detail = d
    } catch (e) {
      loadError = String(e)
    }
  }

  // Only the pictures: whatever is being typed stays.
  async function refreshPieces() {
    if (!detail) return
    try {
      const d = await invoke<GamePackDetail>('get_game_pack', { game: game.id, folder })
      detail.pieces = d.pieces
      stamp = Date.now()
    } catch (e) {
      onToast(String(e), 'error')
    }
  }

  // --- saving ------------------------------------------------------------
  let revision = 0
  let savedRevision = 0
  let savedName = ''
  let timer: ReturnType<typeof setTimeout> | undefined
  let chain: Promise<boolean> = Promise.resolve(true)
  let saveState = $state<'saved' | 'waiting' | 'failed'>('saved')
  let saveError = $state('')

  function changed() {
    revision++
    saveState = 'waiting'
    clearTimeout(timer)
    timer = setTimeout(flush, 500)
  }

  /** Writes what is not yet saved; saves run one after another. */
  function flush(): Promise<boolean> {
    clearTimeout(timer)
    chain = chain.then(async () => {
      if (revision === savedRevision) return true
      const sending = revision
      const edit = {
        name: name.trim() || savedName,
        description,
        colors: $state.snapshot(colors),
        parts: $state.snapshot(parts),
      }
      try {
        await invoke('game_pack_save', { game: game.id, folder, edit })
        savedRevision = sending
        savedName = edit.name
        saveError = ''
        saveState = revision === sending ? 'saved' : 'waiting'
        return true
      } catch (e) {
        saveError = String(e)
        saveState = 'failed'
        return false
      }
    })
    return chain
  }

  onDestroy(() => {
    if (revision !== savedRevision) {
      void flush().then((ok) => {
        if (!ok) onToast(saveError, 'error')
      })
    }
  })

  let stuck = $state(false)
  async function back() {
    if (await flush()) onBack()
    else stuck = true
  }
  const leave = () => {
    savedRevision = revision
    onBack()
  }
  async function after(action: () => void) {
    if (await flush()) action()
    else onToast(saveError, 'error')
  }

  // --- pieces ------------------------------------------------------------
  let chosen = $state('')
  let piece = $derived<PackPiece | undefined>(game.packs.pieces.find((p) => p.name === chosen) ?? game.packs.pieces[0])
  let ownCount = $derived(game.packs.pieces.filter((p) => detail?.pieces[p.name]).length)
  let pictures = $derived(
    Object.fromEntries(Object.entries(detail?.pieces ?? {}).map(([k, path]) => [k, fileUrl(path, stamp)])),
  )
  let removing = $state<PackPiece | null>(null)
  let working = false

  async function setPiece(target: string, path: string | null) {
    if (working) return
    working = true
    try {
      await invoke('game_pack_set_piece', { game: game.id, folder, piece: target, path })
      await refreshPieces()
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      working = false
    }
  }

  async function choosePicture(target: string) {
    try {
      const path = await open({ multiple: false, filters: [{ name: 'PNG picture', extensions: ['png'] }] })
      if (typeof path === 'string') await setPiece(target, path)
    } catch (e) {
      onToast(String(e), 'error')
    }
  }

  async function openFolder() {
    try {
      await invoke('open_folder', { path: `${packsDir}\\${folder}` })
    } catch (e) {
      onToast(String(e), 'error')
    }
  }

  function pieceFallback(e: Event, target: string) {
    const img = e.currentTarget as HTMLImageElement
    const original = asset(game.id, `ui/${target}.png`)
    if (!img.src.endsWith(original)) img.src = original
  }

  // --- places ------------------------------------------------------------
  let chosenPart = $state('')
  let partInfo = $derived(game.packs.parts.find((p) => p.name === chosenPart) ?? game.packs.parts[0])
  let place = $derived(placeOf(partInfo, parts[partInfo?.name]))

  function setPlace(patch: Partial<PackPart>) {
    parts = { ...parts, [partInfo.name]: { ...place, ...patch } }
    changed()
  }

  function setAnchor(anchor: string) {
    const home = partInfo
    // An offset that was right for one corner throws the part off the screen at another.
    const offset: [number, number] =
      home?.anchor === anchor
        ? [...home.offset]
        : [
            anchor.includes('right') ? -24 : anchor.includes('left') ? 24 : 0,
            anchor.startsWith('top') ? 24 : anchor.startsWith('bottom') ? -24 : 0,
          ]
    setPlace({ anchor, offset })
  }

  function setOffset(axis: 0 | 1, e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const value = input.valueAsNumber
    if (Number.isNaN(value)) {
      input.value = String(place.offset[axis])
      return
    }
    const next: [number, number] = [...place.offset]
    next[axis] = Math.max(-4000, Math.min(4000, Math.round(value)))
    input.value = String(next[axis])
    setPlace({ offset: next })
  }

  function resetPlace() {
    const next = { ...parts }
    delete next[partInfo.name]
    parts = next
    changed()
  }

  const anchorLabel = (a: string) => a.replace('_', ' ')

  // --- colors ------------------------------------------------------------
  function setColor(key: string, value: string) {
    colors = { ...colors, [key]: value.toUpperCase() }
    changed()
  }
  function resetColor(key: string) {
    const next = { ...colors }
    delete next[key]
    colors = next
    changed()
  }

  load()
</script>

<svelte:window onfocus={refreshPieces} />

{#snippet actions()}
  <button type="button" class="btn-sm" onclick={() => after(onExport)}>
    <i class="fa-solid fa-file-export"></i><span>Export</span>
  </button>
  <button type="button" class="btn-sm" class:btn-primary={!inUse} onclick={() => after(onUse)}>
    <i class="fa-solid {inUse ? 'fa-stop' : 'fa-check'}"></i><span>{inUse ? 'Stop using' : 'Use'}</span>
  </button>
{/snippet}

<PanelHeader title={detail?.name ?? 'Texture pack'} subtitle={name || game.name} onBack={back} extraActions={actions} />
<PanelTabs {tabs} active={tab} onSelect={(id) => (tab = id)} header />

<div class="panel-body">
  <div class="editor">
    {#if saveState === 'failed'}
      <div class="note error" role="alert">
        <span>Your changes are not saved: {saveError}</span>
        <button type="button" class="btn-sm" onclick={() => flush()}>Try again</button>
        {#if stuck}<button type="button" class="btn-sm" onclick={leave}>Leave without saving</button>{/if}
      </div>
    {/if}

    {#if loadError}
      <div class="note error" role="alert">
        <span>{loadError}</span>
        <button type="button" class="btn-sm" onclick={load}>Try again</button>
      </div>
    {:else if !detail}
      <div class="card" aria-busy="true"><p class="dim">Opening the pack</p></div>
    {:else}
      <div class="columns">
        <section class="card">
          {#if tab === 'pieces'}
            <header>
              <h2>Pieces</h2>
              <span class="dim grow">{ownCount} of {game.packs.pieces.length} are your own</span>
              {#if packsDir}
                <button type="button" class="btn-sm" onclick={openFolder}>
                  <i class="fa-solid fa-folder-open"></i><span>Open folder</span>
                </button>
              {/if}
            </header>
            {#if game.packs.pieces.length === 0}
              <p class="dim">This game has no pieces to paint.</p>
            {:else}
              <div class="tiles">
                {#each game.packs.pieces as p (p.name)}
                  <button
                    type="button"
                    class="tile"
                    class:own={detail.pieces[p.name]}
                    class:chosen={piece?.name === p.name}
                    aria-pressed={piece?.name === p.name}
                    onclick={() => (chosen = p.name)}
                  >
                    <img src={pictures[p.name] ?? asset(game.id, `ui/${p.name}.png`)} alt="" onerror={(e) => pieceFallback(e, p.name)} />
                    <strong>{p.label}</strong>
                    <span class="dim">{detail.pieces[p.name] ? 'Your picture' : 'From the game'}</span>
                  </button>
                {/each}
              </div>
            {/if}
          {:else if tab === 'places' && partInfo}
            <header><h2>Places</h2></header>
            <label class="field">
              <span class="dim">Part of the screen</span>
              <select class="setting-select" value={partInfo.name} onchange={(e) => (chosenPart = e.currentTarget.value)}>
                {#each game.packs.parts as p (p.name)}
                  <option value={p.name}>{p.label}{parts[p.name] ? ' (changed)' : ''}</option>
                {/each}
              </select>
            </label>
            <div class="place">
              <div class="anchors" role="group" aria-label="Held at">
                {#each game.packs.anchors as a (a)}
                  <button
                    type="button"
                    class:on={place.anchor === a}
                    aria-pressed={place.anchor === a}
                    aria-label={anchorLabel(a)}
                    data-tooltip={anchorLabel(a)}
                    onclick={() => setAnchor(a)}
                  ><span></span></button>
                {/each}
              </div>
              <div class="offsets">
                <label class="field">
                  <span class="dim">Across</span>
                  <input type="number" min="-4000" max="4000" value={place.offset[0]} onchange={(e) => setOffset(0, e)} />
                </label>
                <label class="field">
                  <span class="dim">Down</span>
                  <input type="number" min="-4000" max="4000" value={place.offset[1]} onchange={(e) => setOffset(1, e)} />
                </label>
              </div>
            </div>
            <label class="field">
              <span class="dim">Size {Math.round(place.size * 100)} %</span>
              <input type="range" min="0.5" max="2" step="0.05" style:--pct="{((place.size - 0.5) / 1.5) * 100}%" value={place.size} oninput={(e) => setPlace({ size: Number(e.currentTarget.value) })} />
            </label>
            <label class="field">
              <span class="dim">Solid {Math.round(place.alpha * 100)} %</span>
              <input type="range" min="0" max="1" step="0.05" style:--pct="{place.alpha * 100}%" value={place.alpha} oninput={(e) => setPlace({ alpha: Number(e.currentTarget.value) })} />
            </label>
            {#if partInfo.canHide}
              <label class="check">
                <input type="checkbox" checked={place.visible} onchange={(e) => setPlace({ visible: e.currentTarget.checked })} />
                <span>Show this part</span>
              </label>
            {:else}
              <p class="dim">This part always shows: the game needs it.</p>
            {/if}
            {#if parts[partInfo.name]}
              <button type="button" class="btn-sm start" onclick={resetPlace}>
                <i class="fa-solid fa-rotate-left"></i><span>Put it back</span>
              </button>
            {/if}
          {:else if tab === 'colors'}
            <header><h2>Colors</h2></header>
            {#each game.packs.colors as c (c.key)}
              <div class="color">
                <label>
                  <input type="color" value={(colors[c.key] ?? c.default).toLowerCase()} oninput={(e) => setColor(c.key, e.currentTarget.value)} />
                  <span>{c.label}</span>
                </label>
                <span class="dim">Game: {c.default}</span>
                {#if colors[c.key]}
                  <button type="button" class="btn-sm" onclick={() => resetColor(c.key)} aria-label="Reset {c.label}">Reset</button>
                {/if}
              </div>
            {:else}
              <p class="dim">This game has no colors to change.</p>
            {/each}
          {:else if tab === 'about'}
            <header><h2>About</h2></header>
            <label class="field">
              <span class="dim">Name</span>
              <input type="text" maxlength="80" bind:value={name} oninput={changed} />
            </label>
            {#if !name.trim()}<p class="dim">A pack needs a name. The old one is kept until you type one.</p>{/if}
            <label class="field">
              <span class="dim">Description</span>
              <textarea rows="3" maxlength="300" bind:value={description} oninput={changed}></textarea>
            </label>
            <p class="dim">Version {detail.version.join('.')}</p>
          {/if}
          <p class="dim" aria-live="polite">
            {saveState === 'saved' ? 'Changes save by themselves.' : saveState === 'waiting' ? 'Saving' : 'Not saved'}
          </p>
        </section>

        <div class="side">
          <GameHudPreview {game} pieces={pictures} {colors} {parts} caption="This pack on its own, on a picture from the game." />
          {#if tab === 'pieces' && piece}
            <section class="card">
              <header>
                <h2>{piece.label}</h2>
                <span class="dim">{piece.w} x {piece.h}</span>
              </header>
              <div class="row">
                <button type="button" class="btn-sm" onclick={() => choosePicture(piece.name)}>
                  <i class="fa-solid fa-image"></i><span>Choose picture</span>
                </button>
                {#if detail.pieces[piece.name]}
                  <button type="button" class="btn-sm" onclick={() => (removing = piece ?? null)}>
                    <i class="fa-solid fa-rotate-left"></i><span>Use the one from the game</span>
                  </button>
                {/if}
              </div>
              <p class="dim">
                A PNG with the same shape, at most 1024 x 800. Keep it near the size of the original: all pictures
                in use share that much room. The folder "originals" holds the ones to paint over.
              </p>
            </section>
          {/if}
        </div>
      </div>
    {/if}
  </div>
</div>

<Modal open={removing !== null} title="Use the picture from the game?" onClose={() => (removing = null)}>
  <p>Your picture for "{removing?.label}" is taken out of this pack.</p>
  <div class="modal-actions">
    <button type="button" class="btn-sm" onclick={() => (removing = null)}>Keep mine</button>
    <button
      type="button"
      class="btn-sm btn-danger"
      onclick={() => {
        const target = removing!.name
        removing = null
        setPiece(target, null)
      }}>Take it out</button>
  </div>
</Modal>

<style>
  .editor {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1.5fr) minmax(0, 1fr);
    gap: 16px;
    align-items: start;
  }
  @container (max-width: 900px) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .side {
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
  header,
  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 12px;
  }
  h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .grow {
    flex: 1;
  }
  button {
    font-family: inherit;
  }
  .dim {
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-dim);
  }
  .note {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding: 12px 16px;
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    background: var(--bg-panel);
    font-size: 13px;
    color: var(--text);
  }
  .note.error {
    border-color: var(--red);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(128px, 1fr));
    gap: 12px;
  }
  .tile {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    min-width: 0;
    padding: 10px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--bg-inset);
    color: var(--text);
    font-size: 12px;
    text-align: left;
    cursor: pointer;
  }
  .tile:hover {
    background: var(--bg-item-hover);
  }
  .tile.own {
    border-color: var(--line-strong);
  }
  .tile.chosen {
    border-color: var(--accent);
    background: var(--accent-bg);
  }
  .tile img {
    width: 100%;
    height: 64px;
    margin-bottom: 6px;
    object-fit: contain;
  }
  button:focus-visible,
  input:focus-visible,
  select:focus-visible,
  textarea:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  input[type='text'],
  input[type='number'],
  textarea {
    box-sizing: border-box;
    width: 100%;
    min-height: 36px;
    padding: 8px 12px;
    border: 1px solid var(--line-strong);
    background: var(--bg-inset);
    color: var(--text);
    font: inherit;
    font-size: 13px;
    resize: vertical;
  }
  input[type='range'] {
    width: 100%;
    accent-color: var(--accent);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--text);
  }
  input[type='checkbox'] {
    accent-color: var(--accent);
  }
  .place {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 16px;
  }
  .anchors {
    display: grid;
    grid-template-columns: repeat(3, 40px);
    gap: 4px;
  }
  .anchors button {
    display: grid;
    place-items: center;
    height: 32px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--bg-inset);
    cursor: pointer;
  }
  .anchors span {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--text-dim);
  }
  .anchors button.on {
    border-color: var(--accent);
    background: var(--accent);
  }
  .anchors button.on span {
    background: var(--on-accent);
  }
  .offsets {
    display: flex;
    flex: 1;
    gap: 12px;
    min-width: 180px;
  }
  .offsets .field {
    flex: 1;
  }
  .start {
    align-self: flex-start;
  }
  .color {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    min-height: 36px;
  }
  .color label {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    font-size: 13px;
    color: var(--text);
  }
  input[type='color'] {
    width: 44px;
    height: 32px;
    padding: 2px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--bg-inset);
    cursor: pointer;
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 16px;
  }
</style>
