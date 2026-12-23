<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { untrack } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import Spinner from './components/Spinner.svelte'
  import type { LauncherSettings } from './settings'
  import { swr, peek, invalidate, invalidatePrefix } from './ui/swr'
  import { once, isBusy } from './ui/once'

  // Ported from Components/ModpacksPanel.razor. Search hits
  // `search_curseforge_modpacks` / `search_modrinth_modpacks`. Install hits
  // the new `install_curseforge_modpack` / `install_modrinth_modpack`
  // commands (src-tauri/src/commands/modpack.rs): download the pack
  // archive, extract overrides into a freshly created Java instance, and
  // download every mod file. Simplified vs. the C# original: no automatic
  // mod-loader install (Fabric/Forge/Quilt/NeoForge) — the instance is
  // created with the pack's Minecraft version, and the user installs/selects
  // the loader afterward via the existing Java mod-loader install commands.
  let { settings, onBack, onNavigate }: { settings: LauncherSettings; onBack?: () => void; onNavigate?: (view: string, strip?: string) => void } = $props()
  /** Narrow windows only: the filter column is folded away until asked for. */
  let filtersOpen = $state(false)

  let installingId = $state<string | null>(null)
  let installMsg = $state('')

  type PackResult = {
    id: string
    numericId: number
    title: string
    author: string
    summary: string
    icon: string
    /** Gallery-style picture for the card cover ('' when the source has none). */
    thumbnail: string
    downloads: number
    source: 'cf' | 'mr'
  }

  let source = $state<'cf' | 'mr'>(untrack(() => settings.CurseForgeApiKey)?.trim() ? 'cf' : 'mr')
  let sourceTouched = $state(false)
  let query = $state('')
  let searching = $state(false)
  let searched = $state(false)
  let error = $state('')
  let results = $state<PackResult[]>([])

  // Filters. Modrinth's search takes game version, loader and sort server-side;
  // CurseForge's search takes none of them, so there the version/loader
  // dropdowns are disabled and only sorting (downloads, name) applies.
  let mcVersion = $state('')
  let mcVersions = $state<string[]>([])
  let loaderFilter = $state('')
  let sortBy = $state<'downloads' | 'updated' | 'name'>('downloads')

  /** Release Minecraft versions, newest first, for the game-version dropdown. */
  async function loadMcVersions() {
    try {
      const all = await invoke<{ id: string; type: string }[]>('list_java_versions')
      mcVersions = all.filter((v) => v.type === 'release').slice(0, 40).map((v) => v.id)
    } catch {
      mcVersions = []
    }
  }

  // Name sort has no server-side index on either source, so it is applied here.
  const visibleResults = $derived(
    sortBy === 'name'
      ? [...results].sort((a, b) => a.title.localeCompare(b.title, undefined, { sensitivity: 'base' }))
      : results,
  )

  const cfAvailable = $derived(!!settings.CurseForgeApiKey?.trim())

  function truncate(s: string, n: number): string {
    if (!s) return ''
    return s.length <= n ? s : s.slice(0, n).trimEnd() + '…'
  }

  function formatDownloads(count: number): string {
    if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(1)}M`
    if (count >= 1_000) return `${(count / 1_000).toFixed(1)}K`
    return `${count}`
  }

  function setSource(s: 'cf' | 'mr') {
    sourceTouched = true
    if (source === s) return
    source = s
    search()
  }

  // Resync the default source if the CurseForge API key becomes available/unavailable
  // while this view is mounted (e.g. user edits it in Settings), but only until the
  // user manually picks a source themselves.
  $effect(() => {
    if (sourceTouched) return
    const next = settings.CurseForgeApiKey?.trim() ? 'cf' : 'mr'
    if (next !== source) {
      source = next
      // The list on screen belongs to the other source: reload it.
      untrack(() => void search())
    }
  })

  /** Latest search wins: a slow earlier response must not overwrite a newer one. */
  let searchSeq = 0

  async function search() {
    const seq = ++searchSeq
    const src = source
    const q = query
    if (src === 'cf' && !cfAvailable) {
      searched = false
      searching = false
      results = []
      return
    }
    if (src === 'cf' && sortBy === 'updated') sortBy = 'downloads'
    const filters = {
      gameVersion: src === 'mr' ? mcVersion : '',
      loader: src === 'mr' ? loaderFilter : '',
      sort: sortBy === 'name' ? 'relevance' : sortBy,
    }
    error = ''
    searched = true
    // Search results are remote and change slowly: a 60s cache makes switching source / re-searching instant.
    const key = `modpacks:${src}:${q.trim().toLowerCase()}:${filters.gameVersion}:${filters.loader}:${filters.sort}`
    const cached = peek<PackResult[]>(key)
    if (cached) {
      results = cached
      searching = false
    } else {
      results = []
      searching = true
    }
    try {
      const fresh = await swr<PackResult[]>(key, () => fetchPacks(src, q, filters), {
        ttlMs: 60_000,
        onUpdate: (list) => {
          if (seq === searchSeq) results = list
        },
      })
      if (seq === searchSeq) results = fresh
    } catch (e) {
      if (seq === searchSeq) error = String(e)
    } finally {
      if (seq === searchSeq) searching = false
    }
  }

  async function fetchPacks(
    src: 'cf' | 'mr',
    query: string,
    filters: { gameVersion: string; loader: string; sort: string },
  ): Promise<PackResult[]> {
    {
      let results: PackResult[]
      if (src === 'cf') {
        const res = await invoke<{
          addons: {
            id: number
            name: string
            summary: string
            thumbnail_url: string
            author_name: string
            download_count: number
          }[]
        }>('search_curseforge_modpacks', { apiKey: settings.CurseForgeApiKey, query, page: 0 })
        results = res.addons.map((a) => ({
          id: String(a.id),
          numericId: a.id,
          title: a.name,
          author: a.author_name,
          summary: a.summary,
          icon: a.thumbnail_url,
          thumbnail: a.thumbnail_url,
          downloads: a.download_count,
          source: 'cf',
        }))
      } else {
        const res = await invoke<{
          projects: {
            id: string
            title: string
            description: string
            icon_url: string
            author: string
            downloads: number
          }[]
        }>('search_modrinth_projects', {
          query,
          projectType: 'modpack',
          offset: 0,
          loaders: filters.loader ? [filters.loader] : null,
          gameVersion: filters.gameVersion || null,
          category: null,
          sort: filters.sort,
        })
        results = res.projects.map((p) => ({
          id: p.id,
          numericId: 0,
          title: p.title,
          author: p.author,
          summary: p.description,
          icon: p.icon_url,
          thumbnail: '',
          downloads: p.downloads,
          source: 'mr',
        }))
      }
      return results
    }
  }

  function onSearchKey(e: KeyboardEvent) {
    if (e.key === 'Enter') search()
  }

  async function install(r: PackResult) {
    if (installingId !== null) return
    await once('modpack-install:' + r.source + r.id, () => doInstall(r))
  }

  async function doInstall(r: PackResult) {
    installingId = r.source + r.id
    installMsg = ''
    try {
      type InstallResult = {
        instance_id: string
        instance_name: string
        files_installed: number
        files_failed: number
        loader: string | null
        loader_version: string
      }
      const result =
        r.source === 'cf'
          ? await invoke<InstallResult>('install_curseforge_modpack', {
              apiKey: settings.CurseForgeApiKey,
              modId: r.numericId,
              packName: r.title,
            })
          : await invoke<InstallResult>('install_modrinth_modpack', { projectId: r.id, packName: r.title })

      // A pack is built for one loader; without it the instance would launch
      // as plain vanilla with a mods folder nothing reads. Install it now.
      let loaderNote = ''
      if (result.loader) {
        installMsg = `Installing ${result.loader} for "${result.instance_name}"…`
        try {
          await invoke('install_loader', {
            instanceId: result.instance_id,
            loader: result.loader,
            version: result.loader_version || null,
          })
          loaderNote = ` ${result.loader[0].toUpperCase()}${result.loader.slice(1)} is set up — it's ready to play from Instances.`
        } catch (e) {
          loaderNote = ` The ${result.loader} loader didn't install (${e}) — set it from the instance's Settings.`
        }
      }
      installMsg = `Installed "${result.instance_name}" — ${result.files_installed} file(s) downloaded${
        result.files_failed ? `, ${result.files_failed} failed` : ''
      }.${loaderNote}`
    } catch (e) {
      installMsg = `Install failed: ${e}`
    } finally {
      installingId = null
      // A new instance (and its mods) now exists: nothing cached about instances may be shown again.
      invalidate('java-instances')
      invalidatePrefix('java-mods:')
    }
  }

  search()
  loadMcVersions()
</script>

<style>
  /* Board language: one flat var(--bg-panel) card per pack, 16px padding and radius,
     a 44px search field and rule-7 segmented source tabs. */
  .versions-client-switcher {
    gap: 4px;
    margin: 0;
    padding: 4px;
    border-radius: 12px;
    background: var(--bg-rail);
    border: 0;
    overflow: visible;
  }
  .versions-client-switcher.switcher-wrap { row-gap: 4px; }
  .versions-client-switcher .vcs-btn {
    flex: 0 0 auto;
    min-width: fit-content;
    height: 32px;
    padding: 0 14px;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 600;
  }
  .versions-client-switcher .vcs-btn:hover {
    background: var(--line);
    color: var(--text);
  }
  .versions-client-switcher .vcs-btn.active {
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: none;
  }

  .modpack-search {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 12px;
  }
  .modpack-search-icon {
    position: absolute;
    left: 14px;
    top: 50%;
    transform: translateY(-50%);
    font-size: 14px;
    color: var(--text-dim);
    pointer-events: none;
  }
  .modpack-search .panel-search-input {
    flex: 1;
    min-width: 0;
    padding-left: 42px;
  }
  .modpack-search-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    min-width: 36px;
    min-height: 36px;
    flex: none;
    padding: 0;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: var(--bg-panel);
    color: var(--text);
  }
  .modpack-search-btn:hover:not(:disabled) {
    background: var(--bg-item-hover);
  }

  /* Pack cards: 16px radius/padding, flat surface, no cover tint or lift. */
  .cv-grid { gap: 12px; align-items: start; }
  .cv-card.mp-card {
    background: var(--bg-panel);
    border: 1px solid var(--line);
    border-radius: 16px;
    box-shadow: none;
    padding: 16px;
    gap: 0;
  }
  .cv-card.mp-card:hover {
    transform: none;
    background: var(--bg-item-hover);
    border-color: var(--line-strong);
  }
  .mp-thumb {
    position: relative;
    height: 104px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text-dim);
    font-size: 28px;
  }
  .mp-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .mp-count {
    position: absolute;
    right: 8px;
    bottom: 8px;
    height: 24px;
    padding: 0 8px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border-radius: 8px;
    background: var(--bg-inset);
    color: var(--text-muted);
    font-size: 11px;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
  }
  .mp-card .cv-icon {
    width: 38px;
    height: 38px;
    margin: -19px 0 0 0;
    border: 3px solid var(--bg-panel);
    border-radius: 10px;
    background: var(--bg-raised);
  }
  .mp-card .cv-body {
    padding: 12px 0 0;
    gap: 6px;
  }
  .mp-card .cv-title {
    font-size: 14px;
    font-weight: 600;
  }
  .mp-card .cv-sub {
    font-size: 12px;
    color: var(--text-dim);
  }
  .mp-card .cv-desc {
    font-size: 12px;
    color: var(--text-dim);
    line-height: 1.5;
  }
  .mp-card .cv-actions {
    margin-top: 12px;
  }
  .mp-card .cv-actions .vcs-btn {
    flex: 1;
    width: 100%;
    height: 36px;
    border-radius: 10px;
    background: var(--line-strong);
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
  }
  .mp-card .cv-actions .vcs-btn:hover:not(:disabled) {
    background: var(--bg-item-hover);
  }
  .mp-card .cv-actions .vcs-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .modpack-icon-fallback {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    background: var(--bg-raised);
    color: var(--text-muted);
  }
  .mp-card .cv-icon i {
    font-size: 18px;
    color: var(--text-muted);
  }
  .modpack-status {
    margin-top: 8px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .mp-layout { display: grid; grid-template-columns: minmax(0, 1fr) 288px; gap: 20px; align-items: start; }
  .mp-main { min-width: 0; }
  .mp-filter-btn { display: none; height: 40px; flex: none; }
  .mp-aside { position: sticky; top: 0; }
  .mp-aside-card { display: flex; flex-direction: column; gap: 8px; padding: 16px; border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); }
  .mp-aside-title { font-size: 13px; font-weight: 600; color: var(--text-muted); }
  .mp-aside-text { font-size: 12px; line-height: 1.5; color: var(--text-dim); font-variant-numeric: tabular-nums; }
  .mp-aside-line { display: flex; align-items: center; gap: 8px; font-size: 13px; font-weight: 500; }
  .mp-filter-row { display: flex; flex-direction: column; gap: 6px; font-size: 12px; color: var(--text-dim); }
  .mp-filter-row .setting-select { width: 100%; }
  .mp-aside-card + .mp-aside-card { margin-top: 12px; }
  .mp-main :global(.cv-grid) { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .cv-card.mp-card { padding: 0; overflow: hidden; }
  .mp-thumb { height: 96px; border-radius: 0; }
  .mp-card .cv-icon { display: none; }
  .mp-card .cv-body { padding: 12px; }
  .mp-card .cv-desc { display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; min-height: 36px; color: var(--text-muted); }
  .mp-card .cv-title, .mp-card .cv-sub { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .mp-card .cv-actions { margin-top: auto; padding-top: 8px; }
  .mp-card .cv-actions .vcs-btn { height: 32px; border-radius: 8px; background: var(--bg-raised); border: 1px solid var(--line-strong); }
  .modpack-search-btn { width: 40px; height: 40px; background: var(--accent); color: var(--on-accent); border: 0; }
  .modpack-search-btn:hover:not(:disabled) { background: var(--accent-hover); }
  .modpack-search .panel-search-input { height: 40px; border-radius: 10px; background: var(--bg-panel); }
  .versions-client-switcher { align-self: flex-start; width: fit-content; background: var(--bg-inset); margin-bottom: 12px; }
  .versions-client-switcher .vcs-btn.active { background: var(--bg-raised); color: var(--text); }
  .mp-chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .mp-chip { height: 28px; padding: 0 12px; border-radius: 999px; border: 1px solid color-mix(in srgb, var(--text) 10%, transparent); background: transparent; color: var(--text); font-size: 12px; font-weight: 600; }
  .mp-chip:hover:not(:disabled) { background: var(--line); }
  .mp-chip.on { background: var(--bg-raised); border-color: var(--accent); }
  .mp-chip:disabled { opacity: .45; cursor: default; }
  .mp-sort-row { flex-direction: row; align-items: center; justify-content: space-between; }
  .mp-sort-row .setting-select { width: 150px; }
  .mp-card .cv-actions { display: flex; justify-content: flex-end; }
  .mp-card .cv-actions .vcs-btn { flex: none; width: auto; padding: 0 14px; }
  .mp-aside-card { gap: 12px; }
  @media (max-width: 900px) { .mp-layout { grid-template-columns: 1fr; } .mp-aside { display: none; } .filters-open .mp-aside { display: block; position: static; order: -1; } .mp-filter-btn { display: inline-flex; } }
</style>

<SubTabs strip="packs-addons" active="modpacks" edition="java" onNavigate={(k, s) => onNavigate?.(k, s)} />

<PanelHeader title="Modpacks" {onBack}>
  {#snippet extraActions()}
    <div class="seg seg-control" role="group" aria-label="Source">
      <button class="seg-btn" class:active={source === 'cf'} aria-pressed={source === 'cf'} onclick={() => setSource('cf')}>CurseForge</button>
      <button class="seg-btn" class:active={source === 'mr'} aria-pressed={source === 'mr'} onclick={() => setSource('mr')}>Modrinth</button>
    </div>
  {/snippet}
</PanelHeader>

<div class="panel-body mp-layout" class:filters-open={filtersOpen}>
 <div class="mp-main">

  <div class="modpack-search">
    <i class="fa-solid fa-magnifying-glass modpack-search-icon" aria-hidden="true"></i>
    <input
      class="panel-search-input"
      aria-label={t('ph.searchModpacks')}
      placeholder={t('ph.searchModpacks')}
      bind:value={query}
      onkeydown={onSearchKey}
    />
    <button class="btn-sm modpack-search-btn" onclick={search} aria-label={t('tt.searchModpacks')}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg></button>
    <button type="button" class="btn-sm mp-filter-btn" aria-expanded={filtersOpen} onclick={() => (filtersOpen = !filtersOpen)}>Filters</button>
  </div>

  {#if source === 'cf' && !cfAvailable}
    <div class="empty-state">
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="8" cy="15" r="4"/><path d="M11 12l9-9M17 6l3 3"/></svg>
      <span>{t('empty.curseforgeApiKeyIsRequiredBrowse')}</span>
    </div>
  {/if}

  {#if searching}
    <div class="cv-grid">
      {#each Array(6) as _, i (i)}
        <div class="cv-card is-skeleton"><div class="cv"></div><div class="cv-body"><div class="skeleton-block skeleton-line"></div><div class="skeleton-block skeleton-line skeleton-line-sm"></div></div></div>
      {/each}
    </div>
  {:else if error}
    <div class="versions-loading versions-error">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3L2 20h20L12 3z"/><path d="M12 10v4M12 17v.5"/></svg><span>{error}</span>
      <button type="button" class="btn-sm" onclick={search}>{t('common.retry')}</button>
    </div>
  {:else if results.length === 0 && searched}
    <div class="empty-state">
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>
      <span>No modpacks found for "{query}".</span>
      <small>Try a different search term or source.</small>
    </div>
  {/if}


  <div class="cv-grid">
  {#each visibleResults as r (r.source + r.id)}
    <article class="cv-card mp-card">
      <div class="mp-thumb">
        {#if r.thumbnail}
          <img src={r.thumbnail} loading="lazy" decoding="async" alt="" />
        {:else}
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3z"/><path d="M12 12l8-4.5M12 12v9M12 12L4 7.5"/></svg>
        {/if}
        <span class="mp-count"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11M7 10l5 5 5-5M5 20h14"/></svg> {formatDownloads(r.downloads)}</span>
      </div>
      <div class="cv-icon">
        {#if r.icon}
          <img src={r.icon} loading="lazy" decoding="async" alt="" />
        {:else}
          <div class="modpack-icon-fallback"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3z"/><path d="M12 12l8-4.5M12 12v9M12 12L4 7.5"/></svg></div>
        {/if}
      </div>
      <div class="cv-body">
        <div class="cv-title" title={r.title}>{r.title}</div>
        <div class="cv-sub" title={r.author}>by {r.author}</div>
        <p class="cv-desc">{truncate(r.summary, 140)}</p>
        <div class="cv-actions">
          <button
            class="vcs-btn"
            disabled={installingId !== null || isBusy('modpack-install:' + r.source + r.id)}
            onclick={() => install(r)}
            data-tooltip={t('tt.downloadPackInstallItIntoNew')}
          >
            {#if installingId === r.source + r.id}
              <Spinner />
            {:else}
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11M7 10l5 5 5-5M5 20h14"/></svg>&nbsp;Install
            {/if}
          </button>
        </div>
      </div>
    </article>
  {/each}
  </div>
 </div>
 <aside class="mp-aside" aria-label="Filters and install status">
  <div class="mp-aside-card">
    <span class="mp-aside-title">Filters</span>
    <div class="mp-filter-row">
      <span>Minecraft version</span>
      <div class="mp-chips" role="group" aria-label="Minecraft version">
        <button type="button" class="mp-chip" class:on={mcVersion === ''} disabled={source !== 'mr'} onclick={() => { mcVersion = ''; void search() }}>Any</button>
        {#each mcVersions.slice(0, 3) as v (v)}
          <button type="button" class="mp-chip" class:on={mcVersion === v} disabled={source !== 'mr'} onclick={() => { mcVersion = v; void search() }}>{v}</button>
        {/each}
      </div>
    </div>
    <div class="mp-filter-row">
      <span>Loader</span>
      <div class="mp-chips" role="group" aria-label="Loader">
        <button type="button" class="mp-chip" class:on={loaderFilter === ''} disabled={source !== 'mr'} onclick={() => { loaderFilter = ''; void search() }}>Any</button>
        {#each [['fabric', 'Fabric'], ['forge', 'Forge'], ['neoforge', 'NeoForge'], ['quilt', 'Quilt']] as [id, label] (id)}
          <button type="button" class="mp-chip" class:on={loaderFilter === id} disabled={source !== 'mr'} onclick={() => { loaderFilter = id; void search() }}>{label}</button>
        {/each}
      </div>
    </div>
    <label class="mp-filter-row mp-sort-row">
      <span>Sort</span>
      <select
        class="setting-select"
        aria-label="Sort"
        value={sortBy}
        onchange={(e) => {
          sortBy = e.currentTarget.value as 'downloads' | 'updated' | 'name'
          void search()
        }}
      >
        <option value="downloads">Downloads</option>
        {#if source === 'mr'}
          <option value="updated">Recently updated</option>
        {/if}
        <option value="name">Name</option>
      </select>
    </label>
    {#if source !== 'mr'}
      <p class="mp-aside-text">Version and loader filters need Modrinth; CurseForge search has neither.</p>
    {/if}
  </div>
  <div class="mp-aside-card">
    <span class="mp-aside-title">Last install</span>
    {#if installingId !== null}
      <span class="mp-aside-line"><Spinner /> Installing…</span>
    {/if}
    {#if installMsg}
      <span class="mp-aside-text">{installMsg}</span>
    {:else if installingId === null}
      <span class="mp-aside-text">Nothing installed yet. Pick a pack and press install.</span>
    {/if}
  </div>
 </aside>
</div>
