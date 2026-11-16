<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * Phase 8 — Modrinth browse v2. Uses `search_modrinth_projects`,
   * `get_modrinth_project_details` and `install_modrinth_mod`
   * (`src-tauri/src/commands/java_mods.rs`). The loader, Minecraft version,
   * category and sort filters are sent to Modrinth as server-side facets.
   * The detail view loads the project's gallery and full version list on demand.
   *
   * N5100 constraint: the result list only ever mounts a small window of
   * DOM nodes (visible slice + overscan) via manual scroll-position math,
   * recalculated on a rAF-throttled scroll handler — no virtualization
   * library.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { onMount } from 'svelte'
  import Spinner from './components/Spinner.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import { swr } from './ui/swr'
  import { once, isBusy } from './ui/once'

  const SEARCH_TTL_MS = 60_000
  const DETAILS_TTL_MS = 10 * 60_000

  /** Mirrors `gl_modpack::models::MrProject` (Rust). */
  type MrProject = {
    id: string
    slug: string
    title: string
    description: string
    icon_url: string
    author: string
    downloads: number
    project_type: string
    category_name?: string | null
  }

  let {
    instanceId,
    onBack,
    onToast,
  }: {
    /** Instance to install mods into. */
    instanceId?: string
    onBack?: () => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  function toast(message: string, kind = 'info') {
    onToast?.(message, kind)
  }

  const LOADERS = ['fabric', 'forge', 'quilt', 'neoforge'] as const
  const SORTS = [
    { id: 'relevance', label: 'Relevance' },
    { id: 'downloads', label: 'Downloads' },
    { id: 'title', label: 'Name (A-Z)' },
  ] as const

  let query = $state('')
  let selectedLoaders = $state<Set<string>>(new Set())
  let mcVersion = $state('')
  let category = $state('')
  let sort = $state<(typeof SORTS)[number]['id']>('relevance')

  let results = $state<MrProject[]>([])
  let loading = $state(false)
  let error = $state('')
  let totalCount = $state(0)
  let offset = $state(0)
  const PAGE_SIZE = 20

  let searchToken = 0

  async function runSearch(reset: boolean) {
    const token = ++searchToken
    loading = true
    error = ''
    if (reset) offset = 0
    try {
      type SearchRes = { projects: MrProject[]; total_count: number }
      const args = {
        query,
        projectType: 'mod',
        offset,
        loaders: [...selectedLoaders],
        gameVersion: mcVersion.trim(),
        category: category.trim(),
        // "title" is not a Modrinth index; it is sorted on the client below.
        sort: sort === 'title' ? 'relevance' : sort,
      }
      const fetcher = () => invoke<SearchRes>('search_modrinth_projects', args)
      // First pages are cached per full filter set (query included); paging is always live.
      const res = reset
        ? await swr<SearchRes>('modrinth:search:' + JSON.stringify({ ...args, loaders: [...args.loaders].sort() }), fetcher, {
            ttlMs: SEARCH_TTL_MS,
            onUpdate: (fresh) => {
              if (token !== searchToken || !fresh?.projects) return
              results = fresh.projects
              totalCount = fresh.total_count
            },
          })
        : await fetcher()
      if (token !== searchToken) return
      if (!res || !Array.isArray(res.projects)) throw new Error('Unexpected response from Modrinth')
      results = reset ? res.projects : [...results, ...res.projects]
      totalCount = res.total_count
    } catch (e) {
      if (token === searchToken) error = String(e)
    } finally {
      if (token === searchToken) loading = false
    }
  }

  let debounceTimer: ReturnType<typeof setTimeout> | undefined
  function scheduleSearch() {
    clearTimeout(debounceTimer)
    debounceTimer = setTimeout(() => runSearch(true), 250)
  }
  function onQueryInput() {
    scheduleSearch()
  }

  runSearch(true)

  function toggleLoader(l: string) {
    const s = new Set(selectedLoaders)
    if (s.has(l)) s.delete(l)
    else s.add(l)
    selectedLoaders = s
    scheduleSearch()
  }

  // Sort: "title" is applied client-side; the other orders come from Modrinth.
  const filtered = $derived.by(() => {
    const sorted = [...results]
    if (sort === 'downloads') sorted.sort((a, b) => b.downloads - a.downloads)
    else if (sort === 'title') sorted.sort((a, b) => a.title.localeCompare(b.title))
    return sorted
  })

  // ---- windowed rendering (N5100: cap DOM nodes for an unbounded list) ----
  // 72px row + 8px gap = 80, matching .modrinth-v2-card in the style block.
  const ROW_HEIGHT = 80
  const OVERSCAN = 4
  let viewportEl: HTMLDivElement | undefined
  let viewportHeight = $state(600)
  let scrollTop = $state(0)
  let rafPending = false

  function onScroll() {
    if (rafPending) return
    rafPending = true
    requestAnimationFrame(() => {
      rafPending = false
      if (viewportEl) scrollTop = viewportEl.scrollTop
      // Infinite-scroll: fetch next page once near the bottom.
      if (
        viewportEl &&
        !loading &&
        results.length < totalCount &&
        viewportEl.scrollTop + viewportEl.clientHeight > viewportEl.scrollHeight - ROW_HEIGHT * 4
      ) {
        offset += PAGE_SIZE
        runSearch(false)
      }
    })
  }

  function measureViewport() {
    if (viewportEl) viewportHeight = viewportEl.clientHeight
  }

  const totalHeight = $derived(filtered.length * ROW_HEIGHT)
  const startIndex = $derived(Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN))
  const visibleCount = $derived(Math.ceil(viewportHeight / ROW_HEIGHT) + OVERSCAN * 2)
  const endIndex = $derived(Math.min(filtered.length, startIndex + visibleCount))
  const visibleSlice = $derived(filtered.slice(startIndex, endIndex))
  const topPad = $derived(startIndex * ROW_HEIGHT)

  // -- detail sub-view --------------------------------------------------
  let detailProject = $state<MrProject | null>(null)

  /** Mirrors `gl_modpack::models::MrProjectDetails` (Rust). */
  type MrProjectDetails = {
    gallery: { url: string; title?: string | null; description?: string | null }[]
    versions: {
      name: string
      version_number: string
      game_versions: string[]
      loaders: string[]
      date_published: string
      downloads: number
    }[]
  }

  /** Which extra section the detail dialog shows; loaded on first open. */
  let detailView = $state<'gallery' | 'versions' | null>(null)
  let details = $state<MrProjectDetails | null>(null)
  let detailsLoading = $state(false)
  let detailsError = $state('')

  async function showDetails(view: 'gallery' | 'versions') {
    if (!detailProject) return
    detailView = view
    if (details || detailsLoading) return
    detailsLoading = true
    detailsError = ''
    try {
      const pid = detailProject.id
      const d = await swr<MrProjectDetails>('modrinth:details:' + pid, () => invoke<MrProjectDetails>('get_modrinth_project_details', { projectId: pid }), { ttlMs: DETAILS_TTL_MS })
      if (detailProject?.id === pid) details = d
    } catch (e) {
      detailsError = String(e)
    } finally {
      detailsLoading = false
    }
  }

  function closeDetail() {
    detailProject = null
    detailView = null
    details = null
    detailsError = ''
  }
  let installing = $state(false)

  onMount(() => {
    measureViewport()
    window.addEventListener('resize', measureViewport)
    return () => {
      window.removeEventListener('resize', measureViewport)
      clearTimeout(debounceTimer)
    }
  })

  async function install(p: MrProject) {
    if (!instanceId) {
      toast('Pick an instance first.', 'error')
      return
    }
    await once('mr-install:' + instanceId + ':' + p.id, () => installInner(p))
  }
  async function installInner(p: MrProject) {
    installing = true
    try {
      const res = await invoke<{ file_name: string; dependency_warnings: { title: string; installed: boolean }[] }>(
        'install_modrinth_mod',
        { instanceId, projectId: p.id },
      )
      toast(`Installed ${res.file_name}.`, 'success')
      const missingDeps = res.dependency_warnings.filter((d) => !d.installed)
      if (missingDeps.length) {
        toast(`Missing dependencies: ${missingDeps.map((d) => d.title).join(', ')}`, 'warning')
      }
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      installing = false
    }
  }
</script>

<style>
  /* Board: result rows on the left, a 320px column of 16px filter cards
     on the right, one 44px search field, one accent action per row at most. */
  .modrinth-v2 {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 320px;
    gap: 16px;
    padding: 16px 24px;
    box-sizing: border-box;
    font-variant-numeric: tabular-nums;
  }
  .modrinth-v2-main {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    min-height: 0;
  }
  .modrinth-v2-search {
    height: 44px;
    box-sizing: border-box;
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 14px;
    border-radius: 10px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    color: var(--text-dim);
  }
  .modrinth-v2-search:focus-within {
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .modrinth-v2-search input {
    flex: 1;
    min-width: 0;
    height: 100%;
    background: none;
    border: 0;
    color: var(--text);
    font: inherit;
    font-size: 13px;
    outline: none;
  }
  .modrinth-v2-search input::placeholder {
    color: var(--text-dim);
  }
  .modrinth-v2-viewport {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: thin;
  }
  /* 72 row + 8 margin = 80, matching ROW_HEIGHT in the script. */
  .modrinth-v2-card {
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 72px;
    margin-bottom: 8px;
    padding: 0 12px 0 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    border-radius: 16px;
    color: var(--text);
    transition: background-color var(--t), border-color var(--t);
  }
  .modrinth-v2-card:hover {
    background: var(--bg-raised);
    border-color: var(--line-strong);
  }
  .modrinth-v2-icon {
    width: 38px;
    height: 38px;
    flex-shrink: 0;
    border-radius: 10px;
    object-fit: cover;
    background: var(--bg-raised);
  }
  .modrinth-v2-card-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .modrinth-v2-card-top {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .modrinth-v2-card-title {
    font-size: 14px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .modrinth-v2-pill {
    flex: none;
    padding: 2px 8px;
    border-radius: 7px;
    border: 0;
    background: var(--bg-item);
    color: var(--text-dim);
    font-size: 11px;
    font-weight: 600;
    line-height: 16px;
    text-transform: capitalize;
  }
  .modrinth-v2-card-desc {
    font-size: 13px;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .modrinth-v2-card-meta {
    display: flex;
    gap: 12px;
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .modrinth-v2-card-meta span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .modrinth-v2-actions {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .modrinth-v2-btn {
    height: 32px;
    padding: 0 16px;
    border-radius: 10px;
    border: 0;
    background: var(--line-strong);
    color: var(--text);
    font-family: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: background-color var(--t), opacity var(--t);
  }
  .modrinth-v2-btn:hover:not(:disabled) {
    background: var(--bg-item-hover);
  }
  .modrinth-v2-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .modrinth-v2-more {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border-radius: 10px;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }
  .modrinth-v2-more:hover {
    background: var(--line);
    color: var(--text);
  }
  .modrinth-v2-btn:focus-visible,
  .modrinth-v2-more:focus-visible,
  .modrinth-v2-chip:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  /* Right column: a stack of 16px cards, 12px apart (contract rule 6). */
  .modrinth-v2-sidebar {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: thin;
  }
  .modrinth-v2-panel {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    flex: none;
  }
  .modrinth-v2-panel h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-dim);
  }
  .modrinth-v2-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .modrinth-v2-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-dim);
  }
  .modrinth-v2-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .modrinth-v2-chip {
    height: 32px;
    padding: 0 12px;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: transparent;
    color: var(--text-muted);
    font-family: inherit;
    font-size: 12px;
    font-weight: 600;
    text-transform: capitalize;
    cursor: pointer;
    transition: background-color var(--t), border-color var(--t), color var(--t);
  }
  .modrinth-v2-chip:hover {
    background: var(--bg-item);
    color: var(--text);
  }
  .modrinth-v2-chip.on,
  .modrinth-v2-chip[aria-pressed='true'] {
    background: var(--line-strong);
    border-color: color-mix(in srgb, var(--text) 16%, transparent);
    color: var(--text);
  }
  .modrinth-v2-more-filters summary {
    height: 36px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: transparent;
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    list-style: none;
  }
  .modrinth-v2-more-filters summary:hover {
    background: var(--bg-item);
    color: var(--text);
  }
  .modrinth-v2-more-filters[open] summary {
    margin-bottom: 0;
  }
  .modrinth-v2-more-filters .modrinth-v2-group + .wizard-field,
  .modrinth-v2-more-filters .wizard-field + .wizard-field {
    margin-top: 0;
  }
  .modrinth-v2-gallery {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 8px;
    max-height: 260px;
    overflow: auto;
  }
  .modrinth-v2-gallery figure {
    margin: 0;
  }
  .modrinth-v2-gallery img {
    width: 100%;
    aspect-ratio: 16 / 9;
    object-fit: cover;
    border-radius: 10px;
    background: var(--bg-raised);
  }
  .modrinth-v2-gallery figcaption {
    font-size: 12px;
    line-height: 1.4;
    color: var(--text-dim);
  }
  .modrinth-v2-versions {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 260px;
    overflow: auto;
    font-size: 12px;
  }
  .modrinth-v2-versions li {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
    padding: 8px 0;
    font-variant-numeric: tabular-nums;
    border-bottom: 1px solid var(--line);
  }
  .modrinth-v2-icon-lg {
    width: 64px;
    height: 64px;
    border-radius: 12px;
    object-fit: cover;
    background: var(--bg-raised);
  }
  .mod-icon-fallback {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    flex-shrink: 0;
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text-muted);
  }
  .mod-icon-fallback-lg {
    width: 64px;
    height: 64px;
    border-radius: 12px;
  }
  .modrinth-v2-error {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 8px;
  }
  .modrinth-v2-error .error-text {
    margin: 0;
    flex: 1;
    min-width: 0;
    font-size: 12px;
    color: var(--text-dim);
  }
  .modrinth-v2-icon-svg {
    flex: none;
    display: block;
  }
  .modrinth-v2-card { height: 104px; box-sizing: border-box; gap: 14px; padding: 14px; border-radius: 16px; align-items: flex-start; }
  .modrinth-v2-icon { width: 72px; height: 72px; flex: none; border-radius: 10px; background: var(--bg-raised); }
  .modrinth-v2-card-title { font-size: 16px; }
  .modrinth-v2-actions { align-self: stretch; }
  .modrinth-v2-btn { padding: 0 16px; border-radius: 10px; font-weight: 600; font-size: 12px; }
  .modrinth-v2-chip[aria-pressed='true'] { background: var(--line-strong); border-color: color-mix(in srgb, var(--text) 16%, transparent); color: var(--text); }
</style>

<PanelHeader title="" {onBack} />

<div class="modrinth-v2">
  <div class="modrinth-v2-main">
    <label class="modrinth-v2-search">
      <svg class="modrinth-v2-icon-svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
      <input
        aria-label={t('ph.searchModrinthMods')}
        placeholder={t('ph.searchModrinthMods')}
        bind:value={query}
        oninput={onQueryInput}
      />
    </label>

    {#if error}
      <div class="modrinth-v2-error">
        <p class="error-text">{error}</p>
        <button type="button" class="modrinth-v2-btn" onclick={() => runSearch(true)}>{t('common.retry')}</button>
      </div>
    {/if}

    <div
      class="modrinth-v2-viewport"
      bind:this={viewportEl}
      onscroll={onScroll}
    >
      <div class="modrinth-v2-spacer" style="height:{totalHeight}px;">
        <div class="modrinth-v2-window" style="transform:translateY({topPad}px);">
          {#each visibleSlice as p (p.id)}
            <div class="modrinth-v2-card">
              {#if p.icon_url}
                <img class="modrinth-v2-icon" src={p.icon_url} alt="" loading="lazy" />
              {:else}
                <span class="mod-icon-fallback" aria-hidden="true">
                  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/></svg>
                </span>
              {/if}
              <div class="modrinth-v2-card-body">
                <div class="modrinth-v2-card-top">
                  <div class="modrinth-v2-card-title" title={p.title}>{p.title}</div>
                  <span class="modrinth-v2-pill">{p.project_type}</span>
                </div>
                <div class="modrinth-v2-card-desc" title={p.description}>{p.description}</div>
                <div class="modrinth-v2-card-meta">
                  <span>Modrinth</span>
                  <span>{p.author}</span>
                  <span>{p.downloads.toLocaleString()} downloads</span>
                </div>
              </div>
              <div class="modrinth-v2-actions">
                <button
                  type="button"
                  class="modrinth-v2-btn"
                  onclick={() => install(p)}
                  disabled={installing || !instanceId || isBusy('mr-install:' + instanceId + ':' + p.id)}
                >Install</button>
                <button
                  type="button"
                  class="modrinth-v2-more"
                  aria-label="More actions"
                  onclick={() => { details = null; detailView = null; detailsError = ''; detailProject = p }}
                >
                  <svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true"><circle cx="5" cy="12" r="1.75" fill="currentColor"/><circle cx="12" cy="12" r="1.75" fill="currentColor"/><circle cx="19" cy="12" r="1.75" fill="currentColor"/></svg>
                </button>
              </div>
            </div>
          {/each}
        </div>
      </div>
      {#if loading}
        <ListSkeleton rows={4} />
      {/if}
      {#if !loading && filtered.length === 0}
        <div class="empty-state">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
          <span>{t('x.noResults')}</span>
          <small>Try a different search, or change the filters on the right.</small>
        </div>
      {/if}
    </div>
  </div>

  <aside class="modrinth-v2-sidebar">
    <div class="modrinth-v2-panel">
      <h3>{t('x.filters')}</h3>
      <div class="modrinth-v2-group">
        <span class="modrinth-v2-label">{t('x.loader')}</span>
        <div class="modrinth-v2-chips">
          {#each LOADERS.slice(0, 3) as l (l)}
            <button type="button" class="modrinth-v2-chip" aria-pressed={selectedLoaders.has(l)} onclick={() => toggleLoader(l)}>{l}</button>
          {/each}
        </div>
      </div>
      <label class="modrinth-v2-group">
        <span class="modrinth-v2-label">{t('x.sort')}</span>
        <select class="setting-select" bind:value={sort} onchange={scheduleSearch}>
          {#each SORTS as s (s.id)}
            <option value={s.id}>{s.label}</option>
          {/each}
        </select>
      </label>
    </div>
    <details class="modrinth-v2-more-filters modrinth-v2-panel">
      <summary>More filters</summary>
      <div class="modrinth-v2-group">
        <span class="modrinth-v2-label">{t('x.loader')}</span>
        <div class="modrinth-v2-chips">
          {#each LOADERS.slice(3) as l (l)}
            <button type="button" class="modrinth-v2-chip" aria-pressed={selectedLoaders.has(l)} onclick={() => toggleLoader(l)}>{l}</button>
          {/each}
        </div>
      </div>
      <label class="wizard-field">
        <span>{t('x.mcVersion')}</span>
        <input class="setting-input" bind:value={mcVersion} oninput={scheduleSearch} placeholder="e.g. 1.21.1" />
      </label>
      <label class="wizard-field">
        <span>{t('label.category')}</span>
        <input class="setting-input" bind:value={category} oninput={scheduleSearch} placeholder="e.g. adventure" />
      </label>
    </details>
  </aside>
</div>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && detailProject) closeDetail() }} />

{#if detailProject}
  <div class="wizard-overlay" role="presentation" onclick={(e) => e.target === e.currentTarget && closeDetail()}>
    <div class="wizard-card modrinth-v2-detail">
      <div class="wizard-head">
        <h2>{detailProject.title}</h2>
        <button class="panel-icon-btn" onclick={closeDetail} aria-label={t('tt.close')}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
        </button>
      </div>
      <div class="wizard-body">
        {#if detailProject.icon_url}
          <img class="modrinth-v2-icon-lg" src={detailProject.icon_url} alt="" />
        {:else}
          <span class="mod-icon-fallback mod-icon-fallback-lg" aria-hidden="true">
            <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/></svg>
          </span>
        {/if}
        <p>{detailProject.description}</p>
        <div class="wizard-review">
          <div><strong>{t('x.author')}</strong><span>{detailProject.author}</span></div>
          <div><strong>{t('nav.downloads')}</strong><span>{detailProject.downloads.toLocaleString()}</span></div>
          <div><strong>{t('x.type')}</strong><span>{detailProject.project_type}</span></div>
          {#if detailProject.category_name}<div><strong>{t('label.category')}</strong><span>{detailProject.category_name}</span></div>{/if}
        </div>
        <button class="btn-sm" class:active={detailView === 'gallery'} onclick={() => showDetails('gallery')}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true"><path d="M4 5h16v14H4z"/><path d="M4 16l5-5 4 4 3-3 4 4"/></svg>
          Gallery
        </button>
        <button class="btn-sm" class:active={detailView === 'versions'} onclick={() => showDetails('versions')}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M6 4v12M6 16a2 2 0 1 0 0 .01M18 6a2 2 0 1 0 0 .01M18 8c0 5-12 3-12 8"/></svg>
          All versions
        </button>
        {#if detailView}
          {#if detailsLoading}
            <div class="wizard-hint"><Spinner size={14} /> Loading…</div>
          {:else if detailsError}
            <div class="wizard-hint">{detailsError}</div>
          {:else if details && detailView === 'gallery'}
            {#if details.gallery.length === 0}
              <div class="wizard-hint">This project has no gallery images</div>
            {:else}
              <div class="modrinth-v2-gallery">
                {#each details.gallery as img (img.url)}
                  <figure>
                    <img src={img.url} alt={img.title ?? ''} loading="lazy" />
                    {#if img.title}<figcaption>{img.title}</figcaption>{/if}
                  </figure>
                {/each}
              </div>
            {/if}
          {:else if details && detailView === 'versions'}
            {#if details.versions.length === 0}
              <div class="wizard-hint">No versions published</div>
            {:else}
              <ul class="modrinth-v2-versions">
                {#each details.versions as v (v.version_number + v.name)}
                  <li>
                    <strong>{v.version_number}</strong>
                    <span>{v.game_versions.slice(0, 3).join(', ')}{v.game_versions.length > 3 ? '…' : ''}</span>
                    <span>{v.loaders.join(', ')}</span>
                    <span>{v.date_published.slice(0, 10)}</span>
                  </li>
                {/each}
              </ul>
            {/if}
          {/if}
        {/if}
      </div>
      <div class="wizard-footer">
        <button class="btn-sm" onclick={closeDetail}>{t('common.close')}</button>
        <button class="btn-sm btn-primary" onclick={() => detailProject && install(detailProject)} disabled={installing || !instanceId || isBusy('mr-install:' + instanceId + ':' + detailProject.id)}>
          {#if installing}<Spinner size={14} />{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11m-5-5l5 5 5-5M4 20h16"/></svg>{/if} Install latest
        </button>
      </div>
    </div>
  </div>
{/if}
