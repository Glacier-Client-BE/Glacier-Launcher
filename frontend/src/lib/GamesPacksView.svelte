<script lang="ts">
  import { onDestroy, tick } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { getCurrentWebview } from '@tauri-apps/api/webview'
  import { open, save } from '@tauri-apps/plugin-dialog'
  import PanelHeader from './components/PanelHeader.svelte'
  import Modal from './components/Modal.svelte'
  import GamePackEditor from './games/GamePackEditor.svelte'
  import GameHudPreview, { fileUrl } from './games/GameHudPreview.svelte'
  import { gameState } from './games/state.svelte'
  import { once, isBusy } from './ui/once'
  import {
    asset,
    fileSize,
    gamePacks,
    gameStatus,
    type ActivePack,
    type Game,
    type GamePack,
    type GamePackDetail,
    type GamePacks,
    type PackPart,
  } from './games/api'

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

  let data = $state<GamePacks | null>(null)
  let details = $state<Record<string, GamePackDetail>>({})
  let loadError = $state('')
  let packsDir = $state('')
  let stamp = $state(Date.now())
  let editing = $state<string | null>(null)

  let loads = 0
  let saving = false
  let queued: ActivePack[] | null = null

  async function load() {
    const mine = ++loads
    try {
      const next = await gamePacks(game.id)
      const wanted = next.packs.filter((p) => !p.error && next.active.some((a) => a.uuid === p.uuid))
      const read = await Promise.allSettled(
        wanted.map((p) =>
          invoke<GamePackDetail>('get_game_pack', {
            game: game.id,
            folder: p.folder,
            subpack: next.active.find((a) => a.uuid === p.uuid)?.subpack ?? null,
          }),
        ),
      )
      // A newer load or an order still being written knows better.
      if (mine !== loads || saving) return
      details = Object.fromEntries(
        read.flatMap((r, i) => (r.status === 'fulfilled' ? [[wanted[i].folder, r.value]] : [])),
      )
      data = next
      if (editing && !next.packs.some((p) => p.folder === editing)) editing = null
      stamp = Date.now()
      loadError = ''
    } catch (e) {
      if (mine === loads) loadError = String(e)
    }
    if (!packsDir) {
      try {
        const status = await gameStatus(game.id)
        packsDir = `${status.dataDir.replace(/[\\/]+$/, '')}\\packs`
      } catch {
        // Only "Open folder" needs it, and it stays hidden without.
      }
    }
  }

  // --- what is on screen ---------------------------------------------------
  type Row = { key: string; pack: GamePack | null; entry: ActivePack | null }

  let dragOrder = $state<ActivePack[] | null>(null)

  let used = $derived.by((): Row[] => {
    if (!data) return []
    const free = [...data.packs]
    const claim = (match: (p: GamePack) => boolean) => {
      const i = free.findIndex(match)
      return i < 0 ? null : free.splice(i, 1)[0]
    }
    return (dragOrder ?? data.active).map((entry, i) => {
      const pack =
        claim((p) => p.uuid === entry.uuid && p.version.join() === entry.version.join()) ??
        claim((p) => p.uuid === entry.uuid)
      return { key: pack ? pack.folder : `missing:${entry.uuid}:${i}`, pack, entry }
    })
  })

  let idle = $derived.by((): Row[] => {
    const taken = new Set(used.map((r) => r.pack?.folder))
    return (data?.packs ?? [])
      .filter((p) => !taken.has(p.folder))
      .map((pack) => ({ key: pack.folder, pack, entry: null }))
  })

  const filesOf = (pack: GamePack) => pack.files.map((f) => f.replaceAll('\\', '/'))

  const title = (pack: GamePack) => pack.name || pack.folder

  /** The pack's own picture of a piece, else the game's (zips cannot be read from here). */
  function pictureOf(pack: GamePack, name: string, subpack: string | null): string {
    if (!pack.isZip && packsDir) {
      const files = filesOf(pack)
      const file = [subpack ? `subpacks/${subpack}/ui/${name}.png` : '', `ui/${name}.png`].find((f) => f && files.includes(f))
      if (file) return fileUrl(`${packsDir}\\${pack.folder}\\${file.replaceAll('/', '\\')}`, stamp)
    }
    return asset(game.id, `ui/${name}.png`)
  }

  function iconFallback(e: Event, name: string | undefined) {
    const img = e.currentTarget as HTMLImageElement
    const original = asset(game.id, `ui/${name ?? 'plank'}.png`)
    if (!img.src.endsWith(original)) img.src = original
  }

  /** The names of the pieces a pack paints, with those of the chosen variant. */
  function paints(pack: GamePack, subpack: string | null): string[] {
    const names = new Set(game.packs.pieces.map((p) => p.name))
    const found = new Set<string>()
    for (const file of filesOf(pack)) {
      const m = /^(?:subpacks\/([^/]+)\/)?ui\/([^/]+)\.png$/.exec(file)
      if (m && (!m[1] || m[1] === subpack) && names.has(m[2])) found.add(m[2])
    }
    return [...found]
  }

  function covered(pack: GamePack): { count: number; by: string } {
    let count = 0
    const above = new Set<string>()
    for (const clash of data?.clashes ?? []) {
      const at = clash.packs.indexOf(pack.uuid)
      if (at < 1 || !/ui\/[^/]+\.png$/.test(clash.file.replaceAll('\\', '/'))) continue
      count++
      const winner = data?.packs.find((p) => p.uuid === clash.packs[0])
      above.add(winner ? title(winner) : 'a pack above')
    }
    return { count, by: [...above].join(', ') }
  }

  // Each file comes from the uppermost pack that has it, so lay them on from the bottom.
  let look = $derived.by(() => {
    const pieces: Record<string, string> = {}
    let colors: Record<string, string> = {}
    let parts: Record<string, PackPart> = {}
    let zips = false
    for (const { pack } of [...used].reverse()) {
      if (!pack || pack.error) continue
      const detail = details[pack.folder]
      if (!detail) {
        zips ||= pack.isZip
        continue
      }
      for (const [name, path] of Object.entries(detail.pieces)) pieces[name] = fileUrl(path, stamp)
      if (filesOf(pack).includes('ui/_ui.json') || Object.keys(detail.colors).length || Object.keys(detail.parts).length) {
        colors = detail.colors
        parts = detail.parts
      }
    }
    return { pieces, colors, parts, zips }
  })

  // --- order ----------------------------------------------------------------
  async function setActive(active: ActivePack[]) {
    if (!data) return
    data = { ...data, active }
    queued = active
    if (saving) return
    saving = true
    try {
      while (queued) {
        const next: ActivePack[] = queued
        queued = null
        await invoke('game_packs_set_active', { game: game.id, active: next })
      }
    } catch (e) {
      queued = null
      onToast(String(e), 'error')
    } finally {
      saving = false
      await load()
    }
  }

  const entries = () => used.map((r) => r.entry!)

  function moved(list: ActivePack[], from: number, to: number) {
    const next = [...list]
    next.splice(to, 0, ...next.splice(from, 1))
    return next
  }

  async function move(from: number, to: number) {
    if (to < 0 || to >= used.length) return
    const focused = document.activeElement as HTMLElement | null
    const row = focused?.closest<HTMLElement>('[data-row]')
    setActive(moved(entries(), from, to))
    await tick()
    focused?.focus()
    if (document.activeElement !== focused) row?.focus()
  }

  const stopUsing = (at: number) => setActive(entries().filter((_, i) => i !== at))

  function use(pack: GamePack) {
    setActive([{ uuid: pack.uuid, version: pack.version, subpack: pack.subpacks[0]?.folder ?? null }, ...entries()])
  }

  function setVariant(at: number, subpack: string) {
    setActive(entries().map((e, i) => (i === at ? { ...e, subpack: subpack || null } : e)))
  }

  function rowKey(e: KeyboardEvent, at: number) {
    // Alt+Down opens a list.
    if (e.target instanceof HTMLSelectElement || !e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return
    e.preventDefault()
    move(at, at + (e.key === 'ArrowUp' ? -1 : 1))
  }

  let list = $state<HTMLElement>()
  let dragging = $state<string | null>(null)
  let endDrag: ((commit: boolean) => void) | null = null

  // Pointer events: HTML drag and drop is off while Tauri takes file drops.
  function startDrag(e: PointerEvent, key: string, from: number) {
    if (e.button !== 0 || endDrag) return
    e.preventDefault()
    const start = entries()
    let at = from
    dragging = key
    const onMove = (ev: PointerEvent) => {
      const rows = [...(list?.querySelectorAll<HTMLElement>('[data-row]') ?? [])]
      let to = 0
      rows.forEach((row, i) => {
        const box = row.getBoundingClientRect()
        if (i !== at && ev.clientY > box.top + box.height / 2) to++
      })
      if (to !== at) {
        dragOrder = moved(dragOrder ?? start, at, to)
        at = to
      }
    }
    const onUp = () => endDrag?.(true)
    const onCancel = () => endDrag?.(false)
    const onEscape = (ev: KeyboardEvent) => {
      if (ev.key !== 'Escape') return
      ev.preventDefault()
      ev.stopImmediatePropagation()
      endDrag?.(false)
    }
    endDrag = (commit) => {
      endDrag = null
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
      window.removeEventListener('pointercancel', onCancel)
      window.removeEventListener('keydown', onEscape, true)
      const order = dragOrder
      dragOrder = null
      dragging = null
      if (commit && order && at !== from) setActive(order)
    }
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
    window.addEventListener('pointercancel', onCancel)
    window.addEventListener('keydown', onEscape, true)
  }

  // --- import, export, folder, new, remove -----------------------------------
  async function importPaths(paths: string[]) {
    if (isBusy('game-pack-import')) return onToast('Still importing, try again in a moment', 'info')
    await once('game-pack-import', async () => {
      for (const path of paths) {
        try {
          const pack = await invoke<GamePack>('game_pack_import', { game: game.id, path })
          onToast(`Imported ${title(pack)}`, 'success')
        } catch (e) {
          onToast(String(e), 'error')
        }
      }
      await load()
    })
  }

  async function pickImport(directory: boolean) {
    try {
      const picked = await open(
        directory
          ? { directory: true, multiple: true }
          : { multiple: true, filters: [{ name: 'Texture pack', extensions: ['zip', 'litfpack'] }] },
      )
      if (picked) await importPaths(Array.isArray(picked) ? picked : [picked])
    } catch (e) {
      onToast(String(e), 'error')
    }
  }

  async function exportPack(pack: GamePack) {
    await once('game-pack-export', async () => {
      try {
        const dest = await save({
          defaultPath: `${title(pack).replace(/[<>:"/\\|?*]/g, '').trim() || pack.folder}.litfpack`,
          filters: [{ name: 'Texture pack', extensions: ['litfpack', 'zip'] }],
        })
        if (!dest) return
        await invoke('game_pack_export', { game: game.id, folder: pack.folder, dest })
        onToast(`Exported ${title(pack)}`, 'success')
      } catch (e) {
        onToast(String(e), 'error')
      }
    })
  }

  async function openFolder(pack?: GamePack) {
    try {
      await invoke('open_folder', { path: pack && !pack.isZip ? `${packsDir}\\${pack.folder}` : packsDir })
    } catch (e) {
      onToast(String(e), 'error')
    }
  }

  let creating = $state(false)
  let newName = $state('')
  let newDescription = $state('')
  let newOriginals = $state(true)
  let createError = $state('')

  function askNew() {
    newName = ''
    newDescription = ''
    newOriginals = true
    createError = ''
    creating = true
  }

  async function create(e: SubmitEvent) {
    e.preventDefault()
    if (!newName.trim()) {
      createError = 'Give the pack a name.'
      return
    }
    await once('game-pack-create', async () => {
      try {
        const pack = await invoke<GamePack>('game_pack_create', {
          game: game.id,
          name: newName.trim(),
          description: newDescription.trim(),
          withOriginals: newOriginals,
        })
        creating = false
        await load()
        editing = pack.folder
      } catch (err) {
        createError = String(err)
      }
    })
  }

  let removing = $state<GamePack | null>(null)

  async function remove() {
    const pack = removing
    if (!pack) return
    removing = null
    await once('game-pack-remove', async () => {
      try {
        await invoke('game_pack_remove', { game: game.id, folder: pack.folder })
        // Looked up only now: the list may have been read again meanwhile.
        const at = used.findIndex((r) => r.pack?.folder === pack.folder)
        if (at >= 0) await stopUsing(at)
        await load()
        onToast(`${title(pack)} is in the Recycle Bin`, 'success')
      } catch (e) {
        onToast(String(e), 'error')
        await load()
      }
    })
  }

  let menu = $state<string | null>(null)

  function outside(e: PointerEvent) {
    if (menu && !(e.target as Element).closest('[data-menu]')) menu = null
  }
  function escapeMenu(e: KeyboardEvent) {
    if (menu === null || e.key !== 'Escape') return
    e.preventDefault()
    e.stopImmediatePropagation()
    menu = null
  }

  // --- the editor -------------------------------------------------------------
  let editPack = $derived(data?.packs.find((p) => p.folder === editing))
  let editUsedAt = $derived(used.findIndex((r) => r.pack?.folder === editing))

  function closeEditor() {
    editing = null
    load()
  }

  // --- files dropped on the window ----------------------------------------------
  let dropHot = $state(false)
  let destroyed = false
  let unlisten: (() => void) | undefined

  getCurrentWebview()
    .onDragDropEvent((event) => {
      const p = event.payload
      const free = !editing && !creating && !removing
      dropHot = free && (p.type === 'enter' || p.type === 'over')
      if (p.type === 'drop' && free) importPaths(p.paths)
    })
    .then((un) => {
      if (destroyed) un()
      else unlisten = un
    })
    .catch(() => {
      // Outside Tauri there are no file drops; the Import buttons still work.
    })

  onDestroy(() => {
    destroyed = true
    unlisten?.()
    endDrag?.(false)
  })

  load()
</script>

<svelte:window
  onfocus={() => {
    if (!editing && !endDrag) load()
  }}
  onpointerdown={outside}
  onkeydowncapture={escapeMenu}
/>

{#snippet actions()}
  <button type="button" class="btn-sm" onclick={askNew}>
    <i class="fa-solid fa-plus"></i><span>New pack</span>
  </button>
  <button type="button" class="panel-icon-btn" aria-label="Import a pack folder" data-tooltip="Import a folder" onclick={() => pickImport(true)}>
    <i class="fa-solid fa-folder-plus"></i>
  </button>
  <button type="button" class="btn-sm btn-primary" aria-busy={isBusy('game-pack-import')} onclick={() => pickImport(false)}>
    <i class="fa-solid {isBusy('game-pack-import') ? 'fa-spinner fa-spin' : 'fa-file-import'}"></i><span>Import</span>
  </button>
{/snippet}

{#snippet row(r: Row, at: number)}
  {@const pack = r.pack}
  {@const inUse = r.entry !== null}
  {@const made = pack ? paints(pack, r.entry?.subpack ?? null) : []}
  {@const hidden = pack && inUse ? covered(pack) : null}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <li
    class="row"
    class:dragging={dragging === r.key}
    data-row={inUse ? '' : undefined}
    tabindex={inUse ? 0 : undefined}
    aria-label={inUse ? `${pack ? title(pack) : 'Missing pack'}, place ${at + 1} of ${used.length}. Alt and arrow keys move it.` : undefined}
    onkeydown={inUse ? (e) => rowKey(e, at) : undefined}
  >
    {#if inUse && used.length > 1}
      <span class="grip" aria-hidden="true" onpointerdown={(e) => startDrag(e, r.key, at)}>
        <i class="fa-solid fa-grip-vertical"></i>
      </span>
    {/if}
    <span class="icon" aria-hidden="true">
      {#if pack?.icon}
        <img src={fileUrl(pack.icon, stamp)} alt="" onerror={(e) => iconFallback(e, made[0])} />
      {:else if pack && made.length}
        <img src={pictureOf(pack, made[0], r.entry?.subpack ?? null)} alt="" onerror={(e) => iconFallback(e, made[0])} />
      {:else}
        <i class="fa-solid {pack ? 'fa-image' : 'fa-circle-question'}"></i>
      {/if}
    </span>
    <div class="text">
      {#if pack}
        <strong>{title(pack)}</strong>
        <span class="dim">
          {pack.version.join('.')}, changes {made.length} {made.length === 1 ? 'piece' : 'pieces'}, {fileSize(pack.sizeBytes)}
        </span>
        {#if pack.description}<span class="dim">{pack.description}</span>{/if}
        {#if pack.error}<span class="bad">{pack.error}</span>{/if}
        {#each pack.warnings as warning, i (i)}<span class="warn">{warning}</span>{/each}
        {#if hidden?.count}
          <span class="warn">{hidden.count} {hidden.count === 1 ? 'piece' : 'pieces'} covered by {hidden.by}</span>
        {/if}
        {#if inUse && pack && !pack.error && pack.subpacks.length}
          <select class="setting-select" aria-label="Variant of {title(pack)}" value={r.entry?.subpack ?? ''} onchange={(e) => setVariant(at, e.currentTarget.value)}>
            <option value="">No variant</option>
            {#each pack.subpacks as s (s.folder)}<option value={s.folder}>{s.name}</option>{/each}
          </select>
        {/if}
      {:else}
        <strong>Missing pack</strong>
        <span class="dim">It is in your list but no longer on this PC.</span>
      {/if}
    </div>
    <div class="controls">
      {#if inUse && used.length > 1}
        <button type="button" class="flat" class:gone={at === 0} aria-label="Move {pack ? title(pack) : 'missing pack'} up" data-tooltip="Move up" onclick={() => move(at, at - 1)}>
          <i class="fa-solid fa-chevron-up"></i>
        </button>
        <button type="button" class="flat" class:gone={at === used.length - 1} aria-label="Move {pack ? title(pack) : 'missing pack'} down" data-tooltip="Move down" onclick={() => move(at, at + 1)}>
          <i class="fa-solid fa-chevron-down"></i>
        </button>
      {/if}
      {#if pack && !pack.isZip && !pack.error}
        <button type="button" class="btn-sm" onclick={() => (editing = pack.folder)}>Edit</button>
      {/if}
      {#if inUse}
        <button type="button" class="btn-sm" onclick={() => stopUsing(at)}>Stop using</button>
      {:else if pack && !pack.error}
        <button type="button" class="btn-sm" onclick={() => use(pack)}>Use</button>
      {/if}
      {#if pack}
        <div class="more" data-menu>
          <button type="button" class="flat" aria-label="More for {title(pack)}" aria-expanded={menu === pack.folder} data-tooltip={menu ? undefined : 'More'} onclick={() => (menu = menu === pack.folder ? null : pack.folder)}>
            <i class="fa-solid fa-ellipsis"></i>
          </button>
          {#if menu === pack.folder}
            <div class="menu">
              {#if packsDir}
                <button type="button" onclick={() => { menu = null; openFolder(pack) }}>
                  <i class="fa-solid fa-folder-open"></i>Open folder
                </button>
              {/if}
              <button type="button" onclick={() => { menu = null; exportPack(pack) }}>
                <i class="fa-solid fa-file-export"></i>Export
              </button>
              <button type="button" onclick={() => { menu = null; removing = pack }}>
                <i class="fa-solid fa-trash"></i>Remove
              </button>
              {#if pack.isZip}<p class="dim">To edit this zip, import it: Glacier then unpacks it.</p>{/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </li>
{/snippet}

{#if editing && editPack}
  {#key editing}
    <GamePackEditor
      {game}
      folder={editPack.folder}
      {packsDir}
      inUse={editUsedAt >= 0}
      onUse={() => (editUsedAt >= 0 ? stopUsing(editUsedAt) : editPack && use(editPack))}
      onExport={() => editPack && exportPack(editPack)}
      onBack={closeEditor}
      {onToast}
    />
  {/key}
{:else}
  <PanelHeader title="Texture packs" subtitle={game.name} {onBack} extraActions={actions} />

  <div class="panel-body">
    <div class="packs" class:hot={dropHot}>
      {#if loadError}
        <div class="note error" role="alert">
          <span>{loadError}</span>
          <button type="button" class="btn-sm" onclick={load}>Try again</button>
        </div>
      {/if}
      {#if !data}
        {#if !loadError}<div class="card" aria-busy="true"><p class="dim">Looking for packs</p></div>{/if}
      {:else}
        {#if !data.supported && gameState.status?.installed}
          <p class="note">This version of the game does not read packs yet. They are kept for later.</p>
        {/if}
        <div class="columns">
          <div class="lists">
            <section class="card">
              <header>
                <h2>In use</h2>
                <span class="dim">The upper pack wins</span>
              </header>
              <ul bind:this={list}>
                {#each used as r, i (r.key)}{@render row(r, i)}{/each}
                <li class="row">
                  <span class="icon" aria-hidden="true"><img src={asset(game.id, 'ui/plank.png')} alt="" /></span>
                  <div class="text">
                    <strong>The look of the game</strong>
                    <span class="dim">Always at the bottom</span>
                  </div>
                </li>
              </ul>
            </section>
            <section class="card">
              <header>
                <h2>On this PC</h2>
                <span class="dim grow">Not in use</span>
                {#if packsDir}
                  <button type="button" class="btn-sm" onclick={() => openFolder()}>
                    <i class="fa-solid fa-folder-open"></i><span>Open folder</span>
                  </button>
                {/if}
              </header>
              {#if idle.length}
                <ul>
                  {#each idle as r (r.key)}{@render row(r, -1)}{/each}
                </ul>
              {:else}
                <p class="dim">
                  {data.packs.length ? 'All your packs are in use.' : 'No packs yet. Import one or make your own with New pack.'}
                </p>
              {/if}
            </section>
            <p class="dim">Drop a .litfpack, .zip or pack folder on this window to import it. Packs hold no code.</p>
          </div>
          <GameHudPreview
            {game}
            pieces={look.pieces}
            colors={look.colors}
            parts={look.parts}
            caption={look.zips
              ? 'Your packs in their order, on a picture from the game. Zip packs are not shown here.'
              : 'Your packs in their order, on a picture from the game.'}
          />
        </div>
      {/if}
    </div>
  </div>
{/if}

<Modal open={creating} title="New pack" onClose={() => (creating = false)}>
  <form onsubmit={create}>
    <label class="field">
      <span>Name</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input type="text" maxlength="80" autofocus bind:value={newName} />
    </label>
    <label class="field">
      <span>Description</span>
      <input type="text" maxlength="300" bind:value={newDescription} />
    </label>
    <label class="check">
      <input type="checkbox" bind:checked={newOriginals} />
      <span>Start with the pictures of the game</span>
    </label>
    {#if createError}<p class="bad" role="alert">{createError}</p>{/if}
    <div class="modal-actions">
      <button type="button" class="btn-sm" onclick={() => (creating = false)}>Cancel</button>
      <button type="submit" class="btn-sm btn-primary" aria-busy={isBusy('game-pack-create')}>Make pack</button>
    </div>
  </form>
</Modal>

<Modal open={removing !== null} title="Remove pack?" onClose={() => (removing = null)}>
  <p>"{removing ? title(removing) : ''}" goes to the Recycle Bin.</p>
  <div class="modal-actions">
    <button type="button" class="btn-sm" onclick={() => (removing = null)}>Cancel</button>
    <button type="button" class="btn-sm btn-danger" onclick={remove}>Remove</button>
  </div>
</Modal>

<style>
  .packs {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
    border-radius: 16px;
  }
  .packs.hot {
    outline: 2px dashed var(--accent);
    outline-offset: 4px;
  }
  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1.7fr) minmax(0, 1fr);
    gap: 16px;
    align-items: start;
  }
  @container (max-width: 900px) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .lists {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 8px;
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
  .dim {
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-dim);
  }
  .warn,
  .bad {
    font-size: 12px;
    line-height: 1.45;
    color: var(--warn-text);
  }
  .bad {
    color: var(--danger-text);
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
    color: var(--text-muted);
  }
  .note.error {
    border-color: var(--red);
    color: var(--text);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding: 12px 4px;
    border-top: 1px solid var(--line);
    border-radius: 10px;
  }
  .row.dragging {
    background: var(--bg-item-hover);
  }
  .row:focus-visible,
  button:focus-visible,
  select:focus-visible,
  input:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .grip {
    display: grid;
    place-items: center;
    width: 20px;
    height: 36px;
    color: var(--text-dim);
    cursor: grab;
    touch-action: none;
  }
  .icon {
    display: grid;
    place-items: center;
    flex: none;
    width: 52px;
    height: 52px;
    border-radius: 10px;
    background: var(--bg-inset);
    color: var(--text-dim);
    overflow: hidden;
  }
  .icon img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .text {
    display: flex;
    flex: 1 1 160px;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  strong {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .controls {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: 8px;
    margin-left: auto;
  }
  .text select {
    align-self: flex-start;
    max-width: 200px;
    margin-top: 6px;
  }
  .flat {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .flat:hover {
    background: var(--bg-item-hover);
    color: var(--text);
  }
  .gone {
    visibility: hidden;
  }
  .more {
    position: relative;
  }
  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 20;
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 190px;
    padding: 6px;
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    background: var(--bg-raised);
  }
  .menu button {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 36px;
    padding: 0 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text);
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }
  .menu button:hover {
    background: var(--bg-item-hover);
  }
  .menu p {
    padding: 4px 10px;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .field input {
    box-sizing: border-box;
    width: 100%;
    height: 36px;
    padding: 0 12px;
    border: 1px solid var(--line-strong);
    background: var(--bg-inset);
    color: var(--text);
    font-size: 13px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--text);
  }
  .check input {
    accent-color: var(--accent);
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 16px;
  }
</style>
