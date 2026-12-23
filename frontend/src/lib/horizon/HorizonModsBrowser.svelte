<script lang="ts">
  /**
   * Horizon's Mods page: Mods, Modpacks, Resource packs, Shader packs and Data
   * packs from Horizon's registry (and Modrinth for resource and data packs).
   * The backend checks each download's hash before it reaches the game folder.
   */
  import { onMount } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import Toggle from '../components/Toggle.svelte'
  import { horizonGame, loadHorizonGame } from './gameVersion.svelte'

  type Kind = 'mod' | 'modpack' | 'resourcepack' | 'shader' | 'datapack'
  type Source = 'horizon' | 'modrinth' | 'curseforge'

  interface Hit {
    source: Source
    project: string
    name: string
    summary: string
    author: string
    icon: string
    downloads: number | null
    updated: string | null
    categories: string[]
    tags: string[]
    license: string
    page_url: string
    version: string | null
    game: string | null
    installable: boolean
    reason: string | null
    official: boolean
    signed: boolean
  }

  interface SearchResult {
    source: Source
    kind: Kind
    results: Hit[]
    categories: string[]
    tags: string[]
    index_generated: string | null
  }

  /** A record of `mod-browser.json`: what was installed, from where, checked against which hash. */
  interface InstalledRecord {
    kind: Kind
    source: Source
    project: string
    name: string
    version: string
    file: string
    target: string
    checksum_algo: string
    checksum: string
    world: string | null
    signed: boolean
    installed_at: number
  }

  interface Pack extends InstalledRecord {
    latest: string | null
    update_available: boolean
  }

  interface JavaWorld {
    name: string
    path: string
  }

  const TABS: { id: string; label: string; icon: string }[] = [
    { id: 'mod', label: 'Mods', icon: '<path d="M12 3l9 5v8l-9 5-9-5V8zM3 8l9 5 9-5M12 13v8" />' },
    { id: 'modpack', label: 'Modpacks', icon: '<path d="M3 4h18v4H3zM5 8v12h14V8M10 12h4" />' },
    { id: 'resourcepack', label: 'Resource packs', icon: '<path d="M4 4h12v16H4zM16 8h4v12H8v-4M7 8h6M7 12h6" />' },
    { id: 'shader', label: 'Shader packs', icon: '<circle cx="12" cy="12" r="4" /><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />' },
    { id: 'datapack', label: 'Data packs', icon: '<ellipse cx="12" cy="5" rx="8" ry="3" /><path d="M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3" />' },
  ]
  const SOURCES: Record<Kind, Source[]> = {
    mod: ['horizon'],
    modpack: ['horizon'],
    resourcepack: ['horizon', 'modrinth', 'curseforge'],
    shader: ['horizon'],
    datapack: ['horizon', 'modrinth'],
  }
  const SOURCE_LABEL: Record<Source, string> = {
    horizon: "Horizon's registry",
    modrinth: 'Modrinth',
    curseforge: 'CurseForge',
  }
  const KIND_LABEL: Record<Kind, string> = {
    mod: 'Mod',
    modpack: 'Modpack',
    resourcepack: 'Resource pack',
    shader: 'Shader pack',
    datapack: 'Data pack',
  }

  let {
    kind,
  }: {
    /** The kind to browse, picked from the Mods panel's rail. */
    kind?: Kind
  } = $props()

  let tab = $state<Kind>('mod')
  let source = $state<Source>('horizon')
  let query = $state('')
  let showAll = $state(false)
  let picked = $state<string[]>([])
  let pickedTags = $state<string[]>([])
  let filtersOpen = $state(false)
  let result = $state<SearchResult | null>(null)
  let searching = $state(false)
  let searchError = $state('')
  let installed = $state<Pack[]>([])
  let installedError = $state('')
  let worlds = $state<JavaWorld[]>([])
  let world = $state('')
  let busy = $state('')
  let message = $state('')
  let messageIsError = $state(false)
  let confirmKey = $state('')
  let searchToken = 0

  const updates = $derived(installed.filter((p) => p.update_available))
  const filterCount = $derived(picked.length + pickedTags.length)

  function packKey(p: { kind: string; source: string; project: string; world: string | null }): string {
    return [p.kind, p.source, p.project, p.world ?? ''].join('|')
  }

  function errText(e: unknown): string {
    if (typeof e === 'string') return e
    if (e instanceof Error) return e.message
    return String(e)
  }

  function say(text: string, error = false) {
    message = text
    messageIsError = error
  }

  /** The installed pack a result is, for its tab. Data packs live in worlds, so they are not listed here. */
  function installedFor(hit: Hit): Pack | undefined {
    return installed.find((p) => p.kind === tab && p.source === hit.source && p.project === hit.project)
  }

  async function refreshInstalled() {
    try {
      installed = await invoke<Pack[]>('horizon_registry_installed')
      installedError = ''
    } catch (e) {
      installedError = errText(e)
    }
  }

  async function loadWorlds() {
    try {
      worlds = await invoke<JavaWorld[]>('horizon_worlds')
      if (!worlds.some((w) => w.name === world)) world = worlds[0]?.name ?? ''
    } catch {
      worlds = []
    }
  }

  async function search() {
    const token = ++searchToken
    searching = true
    searchError = ''
    try {
      const found = await invoke<SearchResult>('horizon_registry_search', {
        args: {
          kind: tab,
          source,
          query,
          categories: picked,
          tags: pickedTags,
          show_all: showAll,
        },
      })
      if (token === searchToken) result = found
    } catch (e) {
      if (token === searchToken) {
        result = null
        searchError = errText(e)
      }
    } finally {
      if (token === searchToken) searching = false
    }
  }

  function selectTab(id: string) {
    tab = id as Kind
    source = SOURCES[tab][0]
    picked = []
    pickedTags = []
    filtersOpen = false
    confirmKey = ''
    if (tab === 'datapack') void loadWorlds()
    void search()
  }

  function chooseSource(s: Source) {
    source = s
    picked = []
    pickedTags = []
    void search()
  }

  function togglePicked(c: string) {
    picked = picked.includes(c) ? picked.filter((x) => x !== c) : [...picked, c]
    void search()
  }

  function togglePickedTag(t: string) {
    pickedTags = pickedTags.includes(t) ? pickedTags.filter((x) => x !== t) : [...pickedTags, t]
    void search()
  }

  function clearFilters() {
    picked = []
    pickedTags = []
    void search()
  }

  async function install(hit: Hit) {
    if (tab === 'datapack' && !world) {
      say('Choose the world to put this data pack in first.', true)
      return
    }
    busy = `install|${hit.source}|${hit.project}`
    try {
      const rec = await invoke<InstalledRecord>('horizon_registry_install', {
        args: {
          kind: tab,
          source: hit.source,
          project: hit.project,
          name: hit.name,
          world: tab === 'datapack' ? world : null,
        },
      })
      if (rec.kind === 'modpack') {
        say(`Installed ${rec.name} ${rec.version} as an instance. Pick it in Instances, then Launch.`)
      } else {
        const algo = rec.checksum_algo === 'sha512' ? 'SHA-512' : rec.checksum_algo === 'sha1' ? 'SHA-1' : 'SHA-256'
        say(`Installed ${rec.name} ${rec.version}. Its ${algo} matched.`)
      }
      await refreshInstalled()
    } catch (e) {
      say(errText(e), true)
    } finally {
      busy = ''
    }
  }

  async function updateOne(p: Pack) {
    await invoke<InstalledRecord>('horizon_registry_install', {
      args: { kind: p.kind, source: p.source, project: p.project, name: p.name, world: p.world },
    })
  }

  async function updatePack(p: Pack) {
    busy = packKey(p)
    try {
      await updateOne(p)
      say(`Updated ${p.name} to ${p.latest ?? 'the newest version'}.`)
      await refreshInstalled()
    } catch (e) {
      say(errText(e), true)
    } finally {
      busy = ''
    }
  }

  async function updateAll() {
    const list = updates
    busy = 'update-all'
    const failed: string[] = []
    let done = 0
    for (const p of list) {
      try {
        await updateOne(p)
        done++
      } catch (e) {
        failed.push(`${p.name}: ${errText(e)}`)
      }
    }
    await refreshInstalled()
    busy = ''
    if (failed.length) say(`Updated ${done}. Failed: ${failed.join('; ')}`, true)
    else say(`Updated ${done} pack${done === 1 ? '' : 's'}.`)
  }

  /** Removing asks twice: the first click arms the button. */
  async function removePack(p: Pack) {
    const key = packKey(p)
    if (confirmKey !== key) {
      confirmKey = key
      return
    }
    confirmKey = ''
    busy = key
    try {
      await invoke('horizon_registry_remove', {
        args: { kind: p.kind, source: p.source, project: p.project, world: p.world },
      })
      say(`Removed ${p.name}.`)
      await refreshInstalled()
    } catch (e) {
      say(errText(e), true)
    } finally {
      busy = ''
    }
  }

  function openPage(url: string) {
    if (!url.startsWith('https://')) return
    invoke('open_url', { url }).catch((e) => say(errText(e), true))
  }

  function formatCount(n: number | null): string {
    if (n == null) return ''
    if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`
    if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`
    return String(n)
  }

  // The Mods panel's rail picks the kind; the browser follows it.
  $effect(() => {
    if (kind && kind !== tab) selectTab(kind)
  })

  onMount(() => {
    void loadHorizonGame()
    void refreshInstalled()
    if (kind && kind !== tab) selectTab(kind)
    else void search()
  })
</script>

<div class="hmb">
  {#if !kind}
  <div class="versions-client-switcher switcher-wrap" role="tablist">
    {#each TABS as entry (entry.id)}
      <button
        type="button"
        class="vcs-btn {tab === entry.id ? 'active' : ''}"
        role="tab"
        aria-selected={tab === entry.id}
        onclick={() => selectTab(entry.id)}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html entry.icon}</svg>&nbsp;{entry.label}
      </button>
    {/each}
  </div>
  {/if}

  {#if installedError}
    <div class="hmb-msg error">{installedError}</div>
  {/if}

  {#if installed.length > 0}
    <div class="hmb-head">
      <span class="panel-section-label">Installed</span>
      <button class="vcs-btn vcs-btn-ghost" disabled={updates.length === 0 || busy !== ''} onclick={updateAll}>
        Update all ({updates.length})
      </button>
    </div>
    <div class="hmb-list">
      {#each installed as p (packKey(p))}
        <div class="hmb-row">
          <div class="hmb-body">
            <div class="hmb-title">
              <strong>{p.name}</strong>
              <span class="hmb-muted">{p.version}</span>
              {#if p.update_available}<span class="hmb-badge">Update to {p.latest}</span>{/if}
            </div>
            <div class="hmb-muted">
              {KIND_LABEL[p.kind]} · {SOURCE_LABEL[p.source]} · {p.file}{p.signed ? ' · signed, signature checked' : ''}
            </div>
            <div class="hmb-muted hmb-mono" title={p.checksum}>
              {p.checksum_algo.toUpperCase()} {p.checksum.slice(0, 16)}…
            </div>
          </div>
          <div class="hmb-actions">
            {#if p.update_available}
              <button class="vcs-btn" disabled={busy !== ''} onclick={() => updatePack(p)}>Update</button>
            {/if}
            <button class="vcs-btn vcs-btn-ghost" disabled={busy !== ''} onclick={() => removePack(p)}>
              {confirmKey === packKey(p) ? 'Confirm remove' : 'Remove'}
            </button>
          </div>
        </div>
      {/each}
    </div>
  {/if}

  <div class="panel-search-wrap">
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
    <input
      class="panel-search-input"
      placeholder="Search {KIND_LABEL[tab].toLowerCase()}s (Enter)"
      aria-label="Search"
      bind:value={query}
      onkeydown={(e) => {
        if (e.key === 'Enter') void search()
      }}
    />
  </div>

  <div class="hmb-toolbar">
    {#if SOURCES[tab].length > 1}
      <div class="versions-client-switcher switcher-wrap hmb-sources" role="group" aria-label="Source">
        {#each SOURCES[tab] as s (s)}
          <button
            type="button"
            class="vcs-btn {source === s ? 'active' : ''}"
            aria-pressed={source === s}
            onclick={() => chooseSource(s)}
          >
            {SOURCE_LABEL[s]}
          </button>
        {/each}
      </div>
    {/if}
    {#if source === 'horizon' && result && (result.categories.length || result.tags.length)}
      <button type="button" class="btn-sm" aria-expanded={filtersOpen} onclick={() => (filtersOpen = !filtersOpen)}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 5h18l-7 8v6l-4 2v-8z" /></svg> Filters{filterCount ? ` (${filterCount})` : ''}
      </button>
    {/if}
    {#if source === 'horizon'}
      <span class="hmb-check">
        <Toggle
          on={showAll}
          onChanged={(v) => {
            showAll = v
            void search()
          }}
        />
        Show everything
      </span>
    {/if}
  </div>

  {#if tab === 'datapack'}
    <div class="hmb-world">
      {#if worlds.length}
        <label>
          Install into world
          <select class="setting-select" bind:value={world}>
            {#each worlds as w (w.name)}
              <option value={w.name}>{w.name}</option>
            {/each}
          </select>
        </label>
      {:else}
        <span class="hmb-muted">Create a world in Horizon first; data packs live in a world.</span>
      {/if}
    </div>
  {/if}

  {#if picked.length || pickedTags.length}
    <div class="hmb-chips">
      {#each picked as c (c)}
        <button class="hmb-chip active" onclick={() => togglePicked(c)} aria-label="Remove {c}">{c} ×</button>
      {/each}
      {#each pickedTags as t (t)}
        <button class="hmb-chip active" onclick={() => togglePickedTag(t)} aria-label="Remove #{t}">#{t} ×</button>
      {/each}
      <button class="vcs-btn vcs-btn-ghost" onclick={clearFilters}>Clear filters</button>
    </div>
  {/if}

  {#if filtersOpen && result}
    <div class="hmb-filters">
      {#if result.categories.length}
        <span class="panel-section-label">Categories</span>
        <div class="hmb-chips">
          {#each result.categories as c (c)}
            <button class="hmb-chip" class:active={picked.includes(c)} onclick={() => togglePicked(c)}>{c}</button>
          {/each}
        </div>
      {/if}
      {#if result.tags.length}
        <span class="panel-section-label">Tags</span>
        <div class="hmb-chips">
          {#each result.tags as t (t)}
            <button class="hmb-chip" class:active={pickedTags.includes(t)} onclick={() => togglePickedTag(t)}>#{t}</button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}

  {#if message}
    <div class="hmb-msg" class:error={messageIsError} role="status">{message}</div>
  {/if}
  {#if searchError}
    <div class="hmb-msg error">{searchError}</div>
  {/if}

  {#if source === 'modrinth' && horizonGame.version}
    <p class="hmb-muted">Modrinth results are made for Minecraft {horizonGame.version}.</p>
  {/if}
  {#if source === 'curseforge'}
    <p class="hmb-muted">CurseForge resource packs are installed only when CurseForge lists a SHA-1 for the file matching your Minecraft version.</p>
  {/if}

  {#if searching && !result}
    <p class="hmb-muted">Searching…</p>
  {:else if result}
    {#if result.index_generated}
      <p class="hmb-muted">Registry index of {result.index_generated.slice(0, 10)}.</p>
    {/if}
    {#if result.results.length === 0 && !searching}
      <p class="hmb-muted">No packs match. Try other words, or Show everything.</p>
    {/if}
    <div class="hmb-list">
      {#each result.results as hit (hit.source + hit.project)}
        {@const have = installedFor(hit)}
        <article class="hmb-row" class:blocked={!hit.installable}>
          <div class="hmb-icon" aria-hidden="true">
            {#if hit.icon.startsWith('https://')}
              <img src={hit.icon} alt="" loading="lazy" />
            {:else}
              <span>{hit.name.slice(0, 1).toUpperCase()}</span>
            {/if}
          </div>
          <div class="hmb-body">
            <div class="hmb-title">
              <strong>{hit.name}</strong>
              {#if hit.version}<span class="hmb-muted">{hit.version}</span>{/if}
            </div>
            <div class="hmb-muted">
              {hit.source === 'modrinth'
                ? `by ${hit.author} · from Modrinth`
                : hit.source === 'curseforge'
                  ? `by ${hit.author} · from CurseForge`
                  : hit.official
                    ? 'from Horizon'
                    : `by ${hit.author} · ${SOURCE_LABEL.horizon}`}
              {#if hit.license} · {hit.license}{/if}
              {#if hit.downloads != null} · {formatCount(hit.downloads)} downloads{/if}
            </div>
            {#if hit.summary}<p class="hmb-summary">{hit.summary}</p>{/if}
            {#if hit.categories.length}
              <div class="hmb-chips">
                {#each hit.categories as c (c)}<span class="hmb-chip static">{c}</span>{/each}
              </div>
            {/if}
            {#if hit.reason}<div class="hmb-muted">{hit.reason}</div>{/if}
            {#if hit.signed}<div class="hmb-muted">Signed by its author. The file's signature is checked when it installs.</div>{/if}
          </div>
          <div class="hmb-actions">
            {#if hit.page_url.startsWith('https://')}
              <button class="vcs-btn vcs-btn-ghost" onclick={() => openPage(hit.page_url)}>Page</button>
            {/if}
            {#if hit.installable}
              {#if have && (hit.version === null || have.version === hit.version)}
                <button class="vcs-btn" disabled>Installed</button>
              {:else}
                <button class="vcs-btn" disabled={busy !== ''} onclick={() => install(hit)}>
                  {have ? 'Update' : 'Install'}
                </button>
              {/if}
            {/if}
          </div>
        </article>
      {/each}
    </div>
  {/if}
</div>

<style>
  .hmb {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 0 var(--panel-gutter) var(--panel-gutter);
    min-width: 0;
  }
  .hmb-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }
  .hmb-toolbar,
  .hmb-seg,
  .hmb-chips,
  .hmb-world,
  .hmb-actions,
  .hmb-title {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .hmb-seg .active {
    color: var(--accent);
  }
  .hmb-check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text-dim);
  }
  .hmb-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .hmb-row {
    display: flex;
    gap: 12px;
    padding: var(--card-pad-y) var(--card-pad-x);
    background: var(--bg-item);
    border-radius: var(--r-sm);
    min-width: 0;
    flex-wrap: wrap;
  }
  .hmb-row.blocked {
    opacity: 0.7;
  }
  .hmb-body {
    flex: 1 1 220px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
    overflow-wrap: anywhere;
  }
  .hmb-summary {
    margin: 2px 0;
    color: var(--text);
  }
  .hmb-icon {
    width: 48px;
    height: 48px;
    flex: 0 0 48px;
    border-radius: var(--r-sm);
    background: var(--bg-inset);
    display: grid;
    place-items: center;
    overflow: hidden;
    color: var(--text-dim);
  }
  .hmb-icon img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .hmb-muted {
    color: var(--text-dim);
    font-size: 0.9em;
  }
  .hmb-mono {
    font-family: var(--font-mono);
  }
  .hmb-badge {
    background: var(--accent-bg);
    color: var(--accent);
    border-radius: 999px;
    padding: 1px 8px;
    font-size: 0.85em;
  }
  .hmb-chip {
    border: 1px solid var(--bg-item-hover);
    background: var(--bg-item);
    color: var(--text-dim);
    border-radius: 999px;
    padding: 2px 10px;
    font-size: 0.85em;
    cursor: pointer;
  }
  .hmb-chip.active {
    background: var(--accent-bg);
    color: var(--accent);
    border-color: var(--accent);
  }
  .hmb-chip.static {
    cursor: default;
  }
  .hmb-filters {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: var(--card-pad-y) var(--card-pad-x);
    background: var(--bg-inset);
    border-radius: var(--r-sm);
  }
  .hmb-msg {
    padding: 8px 12px;
    border-radius: var(--r-sm);
    background: var(--green-bg);
    overflow-wrap: anywhere;
  }
  .hmb-msg.error {
    background: var(--red-bg);
  }
  .hmb-world select {
    margin-left: 6px;
  }
  .hmb-sources {
    flex: 1 1 260px;
    margin: 0;
  }
  .hmb-check {
    font-size: 12px;
    font-weight: 500;
  }

  /* Board: flat cards on var(--bg-panel), sentence-case labels, one accent action per screen. */
  .hmb-row {
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  .hmb-icon {
    width: 48px;
    height: 48px;
    border-radius: 12px;
    background: var(--bg-raised);
    color: var(--text-muted);
  }
  .hmb-title strong {
    font-size: 15px;
    font-weight: 600;
    color: var(--text);
  }
  .hmb-muted {
    color: var(--text-dim);
    font-size: 12px;
  }
  .hmb-summary {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--text-muted);
  }
  .hmb-mono,
  .hmb-title span {
    font-variant-numeric: tabular-nums;
  }
  .hmb-badge {
    font-size: 11px;
    font-weight: 500;
    color: var(--warn-text);
  }
  .hmb-head .panel-section-label {
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text-dim);
  }
  .hmb .hmb-actions .vcs-btn:not(.vcs-btn-ghost) {
    background: var(--bg-raised);
    color: var(--text);
    font-weight: 500;
  }
  .hmb .hmb-actions .vcs-btn:disabled {
    background: transparent;
    color: var(--text-dim);
  }
  .hmb .hmb-msg {
    background: var(--bg-raised);
    color: var(--text-muted);
  }
  .hmb .hmb-msg.error {
    color: var(--danger-text);
  }
</style>
