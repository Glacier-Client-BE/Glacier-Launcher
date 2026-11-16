<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * `addons` panel — real CurseForge-backed Bedrock addon browser, replacing
   * the former stub. Hits `search_bedrock_addons` / `install_bedrock_addon`
   * (src-tauri/src/commands/bedrock_addons.rs), which mirror the C#
   * `CurseForgeService` Bedrock game/class ids and `GetDirectoryForClass`
   * install routing. The API key comes from Settings, same as `ModpacksView`.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { onDestroy, onMount } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import InlineProgress from './components/InlineProgress.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import Cover from './components/Cover.svelte'
  import ViewModeToggle from './components/ViewModeToggle.svelte'
  import { loadViewMode, saveViewMode, type ViewMode } from './viewMode'
  import { loadFilterPref, saveFilterPref } from './filterMemory'
  import type { LauncherSettings } from './settings'
  import { swr, invalidatePrefix } from './ui/swr'
  import { once, isBusy } from './ui/once'

  let {
    settings,
    onBack,
    onNavigate,
    onToast,
  }: {
    settings: LauncherSettings
    onBack?: () => void
    onNavigate?: (view: string, strip?: string) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  /** Port of the C# `BedrockClass*` constants (CurseForgeService.cs). */
  type Category = { key: string; label: string; icon: string; classId: number }
  const CATEGORIES: Category[] = [
    { key: 'addons', label: 'Add-ons', icon: 'fa-solid fa-cubes', classId: 4984 },
    { key: 'maps', label: 'Maps', icon: 'fa-solid fa-map', classId: 6913 },
    { key: 'skins', label: 'Skins', icon: 'fa-solid fa-shirt', classId: 6925 },
    { key: 'texturepacks', label: 'Texture Packs', icon: 'fa-solid fa-swatchbook', classId: 6929 },
    { key: 'scripts', label: 'Scripts', icon: 'fa-solid fa-code', classId: 6940 },
  ]

  /** Translated category name; `label` above stays as the English fallback. */
  function categoryLabel(c: Category): string {
    return t(`category.${c.key}`)
  }

  type CfAddon = {
    id: number
    name: string
    summary: string
    thumbnail_url: string
    author_name: string
    download_count: number
    class_id: number
    latest_file_id: number
    category_name: string
  }
  type CfSearchResult = { addons: CfAddon[]; total_count: number }

  const apiKey = $derived(settings.CurseForgeApiKey?.trim() ?? '')

  // QOL: remembers the last-selected category across restarts instead of
  // always resetting to the first tab.
  const savedCategoryKey = loadFilterPref('bedrock-addons.category', CATEGORIES[0].key)
  let category = $state<Category>(CATEGORIES.find((c) => c.key === savedCategoryKey) ?? CATEGORIES[0])
  let query = $state('')
  let loading = $state(false)
  let error = $state('')
  let results = $state<CfAddon[]>([])
  let addonsViewMode = $state<ViewMode>(loadViewMode('bedrock-addons', 'grid'))
  function setAddonsViewMode(m: ViewMode) {
    addonsViewMode = m
    saveViewMode('bedrock-addons', m)
  }
  let searchedOnce = $state(false)

  let searchToken = 0

  /** `force` (refresh / retry buttons pass their click event) bypasses the cache. */
  async function search(force?: unknown) {
    if (!apiKey) {
      error = t('error.noCurseforgeKeyInSettings')
      return
    }
    const token = ++searchToken
    const classId = category.classId
    const q = query
    // Never put the API key in the cache key (it would be persisted to storage).
    const key = `addons:search:${classId}:${q.trim().toLowerCase()}`
    if (force) invalidatePrefix(key)
    loading = true
    error = ''
    searchedOnce = true
    try {
      const res = await swr<CfSearchResult>(
        key,
        () => invoke<CfSearchResult>('search_bedrock_addons', { apiKey, classId, query: q, page: 0 }),
        {
          ttlMs: 60_000,
          onUpdate: (fresh) => {
            if (token === searchToken && Array.isArray(fresh?.addons)) results = fresh.addons
          },
        },
      )
      if (token !== searchToken) return
      results = Array.isArray(res?.addons) ? res.addons : []
    } catch (e) {
      if (token !== searchToken) return
      results = []
      error = String(e)
    } finally {
      if (token === searchToken) loading = false
    }
  }

  function selectCategory(c: Category) {
    if (category.key === c.key) return
    category = c
    saveFilterPref('bedrock-addons.category', c.key)
    void search()
  }

  onMount(() => void search())

  // ── Install progress ─────────────────────────────────────────────────
  // Same `downloads-changed` snapshot pattern as BedrockVanillaVersionsView:
  // the queue pushes the whole download list, matched here by label.
  type DownloadEntry = { id: string; label: string; status: string; progress: number }
  let downloadEntries = $state<DownloadEntry[]>([])
  let unlistenDownloads: UnlistenFn | undefined

  let downloadsDisposed = false
  onMount(() => {
    listen<DownloadEntry[]>('downloads-changed', (e) => {
      downloadEntries = e.payload
    }).then((fn) => {
      if (downloadsDisposed) fn()
      else unlistenDownloads = fn
    })
  })
  onDestroy(() => {
    downloadsDisposed = true
    unlistenDownloads?.()
  })

  let installingId = $state<number | null>(null)

  function progressFor(addon: CfAddon): number {
    const entry = downloadEntries.find(
      (e) => e.label === addon.name && (e.status === 'Downloading' || e.status === 'Queued'),
    )
    return entry?.progress ?? 0
  }

  async function installAddon(addon: CfAddon) {
    if (!apiKey || installingId !== null) return
    await once('addon-install:' + addon.id, () => installAddonInner(addon))
  }
  async function installAddonInner(addon: CfAddon) {
    installingId = addon.id
    try {
      const result = await invoke<{ installed_paths: string[]; warnings: string[] }>(
        'install_bedrock_addon',
        {
          apiKey,
          modId: addon.id,
          fileId: addon.latest_file_id,
          classId: category.classId,
        },
      )
      onToast?.(t('toast.installedName', { name: addon.name }), 'success')
      // Feature 21: the install still succeeds when a conflict is found —
      // it's a warning, not a block — but the user should see it.
      for (const warning of result.warnings ?? []) {
        onToast?.(warning, 'error')
      }
    } catch (e) {
      onToast?.(t('toast.failedToInstallName', { name: addon.name, error: String(e) }), 'error')
    } finally {
      installingId = null
    }
  }

  function formatDownloads(n: number): string {
    if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`
    if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`
    return String(n)
  }

  /** Flat neutral cover tile (no hue-per-name colour washes). */
  function coverTint(_name: string): string {
    return 'var(--bg-raised)'
  }
</script>

<style>
  .ba-retry { margin-top: 10px; }
  .ba-progress { margin-top: 4px; }
  .ba-meta { min-width: 0; }
  .ba-ellipsis {
    display: block;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cv-icon svg { color: var(--text-dim); }
  .ba-meta, .ba-ellipsis { font-variant-numeric: tabular-nums; }
  .settings-layout { gap: 20px; padding-block: 16px; padding-right: 24px; }
  .settings-nav-rail { gap: 4px; flex: 0 0 192px; }
  .settings-nav-btn {
    height: 40px;
    padding: 0 12px;
    border-radius: 10px;
    font-weight: 500;
    color: var(--text-dim);
    background: transparent;
  }
  .settings-nav-btn.active { background: var(--bg-raised); color: var(--text); font-weight: 600; }
  .panel-search-wrap { height: 44px; border-radius: 12px; background: var(--bg-panel); border: 1px solid var(--line-strong); }
  .cv-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  .cv-grid .cv-icon { height: 56px; }
  .cv-grid .cv-body { padding: 12px 14px 14px; }
  .cv-card {
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    box-shadow: none;
  }
  .cv-body { padding: 12px 16px 16px; gap: 8px; }
  .cv-title { font-size: 14px; font-weight: 600; color: var(--text); }
  .cv-sub { font-size: 12px; color: var(--text-dim); }
  .cv-desc { font-size: 12px; color: var(--text-muted); line-height: 1.5; }
  .cv-actions .btn-sm {
    height: 36px;
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text);
    border: 0;
    font-weight: 600;
    box-shadow: none;
  }
  .version-row { border-radius: 12px; }
  .ba-body { padding: 16px 0 16px; gap: 16px; }
  .ba-headrow { display: flex; align-items: center; gap: 10px; }
  .ba-headrow strong { font-size: 15px; font-weight: 600; }
  .ba-headrow span { margin-left: auto; font-size: 12px; color: var(--text-dim); }
  .ba-strip { height: 72px; flex: none; padding: 12px 16px; display: flex; align-items: flex-end; background: var(--bg-raised); box-sizing: border-box; }
  .ba-tile { width: 40px; height: 40px; border-radius: 10px; background: var(--bg); color: var(--text-muted); border: 1px solid var(--line-strong); display: flex; align-items: center; justify-content: center; font-weight: 600; font-size: 14px; object-fit: cover; }
</style>

{#snippet catGlyph(key: string)}
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    {#if key === 'maps'}<path d="M9 4L3 6v14l6-2 6 2 6-2V4l-6 2zM9 4v14M15 6v14"/>
    {:else if key === 'skins'}<path d="M8 3l-5 3 2 4 2-1v11h10V9l2 1 2-4-5-3-2 2h-2z"/>
    {:else if key === 'texturepacks'}<path d="M4 4h11v11H4zM9 9h11v11H9z"/>
    {:else if key === 'scripts'}<path d="M8 6l-6 6 6 6M16 6l6 6-6 6M14 4l-4 16"/>
    {:else}<path d="M12 2l9 5v10l-9 5-9-5V7zM3 7l9 5 9-5M12 12v10"/>{/if}
  </svg>
{/snippet}

{#snippet headerActions()}
  <button
    aria-label={t('tt.refresh')}
    class="panel-icon-btn {loading ? 'spinning' : ''}"
    disabled={loading}
    onclick={search}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip={t('tt.refresh')}
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-3-6.7M21 4v5h-5"/></svg>
  </button>
  <ViewModeToggle mode={addonsViewMode} onChange={setAddonsViewMode} />
{/snippet}

<!-- `.panel-overlay` and `.panel-handle` are supplied once by App.svelte
   around whichever panel is active, so this panel must not emit its own
   or the two nest and render a panel inside a panel. -->
<PanelHeader title={t('panel.browseAddons')} {onBack} extraActions={headerActions} />

<SubTabs strip="packs-addons" active="addons" edition="bedrock" onNavigate={(k, s) => onNavigate?.(k, s)} />

<!--
  IA change: was a horizontal category strip (`.mcv-channel-tabs`, 5 items)
  above a single results list. Same master-detail rail as Settings/Java
  Mods/Tweaks — a category is a persistent choice while browsing, not
  something that needs to sit above a search box that scrolls out of view.
-->
<div class="settings-layout">
  <nav class="settings-nav-rail" aria-label={t('tt.addCategories')}>
    {#each CATEGORIES as c (c.key)}
      <button
        type="button"
        class="settings-nav-btn {category.key === c.key ? 'active' : ''}"
        onclick={() => selectCategory(c)}
        onmousedown={(e) => e.stopPropagation()}
      >
        {@render catGlyph(c.key)} {categoryLabel(c)}
      </button>
    {/each}
  </nav>

  <div class="settings-content">
    <div class="panel-search-wrap settings-search-wrap">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
      <input
        class="panel-search-input"
        aria-label={t('ph.searchCurseforge')}
        placeholder={t('ph.searchCurseforge')}
        bind:value={query}
        onkeydown={(e) => {
          e.stopPropagation()
          if (e.key === 'Enter') void search()
        }}
      />
    </div>

    <div class="panel-body">
      {#if !apiKey}
        <div class="empty-state">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 2l-2 2m-7.6 7.6a5.5 5.5 0 1 1-7.8 7.8 5.5 5.5 0 0 1 7.8-7.8zM15.5 7.5l3 3L22 7l-3-3"/></svg>
          <span>{t('empty.noCurseforgeApiKeySet')}</span>
          <small>{t('empty.addOneSettingsBrowseInstallBedrock')}</small>
        </div>
      {:else if loading && results.length === 0}
        {#if addonsViewMode === 'grid'}
          <div class="cv-grid">
            {#each Array(6) as _, i (i)}
              <div class="cv-card is-skeleton"><div class="cv"></div><div class="cv-body"><div class="skeleton-block skeleton-line"></div><div class="skeleton-block skeleton-line skeleton-line-sm"></div></div></div>
            {/each}
          </div>
        {:else}
          <ListSkeleton rows={6} />
        {/if}
      {:else if error && results.length === 0}
        <div class="empty-state">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 9v4M12 17h.01M10.3 3.9L1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/></svg>
          <span>{t('empty.couldnTLoadResults')}</span>
          <small>{error}</small>
          <button class="btn-sm ba-retry" onclick={search} onmousedown={(e) => e.stopPropagation()}>
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-3-6.7M21 4v5h-5"/></svg> {t('common.retry')}
          </button>
        </div>
      {:else if searchedOnce && results.length === 0}
        <div class="empty-state">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
          <span>{t('empty.noCategoryMatch', { category: categoryLabel(category).toLowerCase() })}</span>
          <small>{t('empty.tryAnotherSearchTermOrCategory')}</small>
        </div>
      {:else}
        {#if error}
          <div class="cache-notice"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zM12 16v-4M12 8h.01"/></svg><span>{error}</span></div>
        {/if}
        {#if addonsViewMode === 'grid'}
        <div class="cv-grid">
        {#each results as addon (addon.id)}
          {@const busy = installingId === addon.id}
          {@const tint = coverTint(addon.name)}
          <article class="cv-card" style="--cv-tint:{tint}">
            <div class="ba-strip">
              {#if addon.thumbnail_url}
                <img class="ba-tile" src={addon.thumbnail_url} alt="" loading="lazy" decoding="async" />
              {:else}
                <span class="ba-tile">{addon.name.slice(0, 2).toUpperCase()}</span>
              {/if}
            </div>
            <div class="cv-body">
              <div class="cv-title" title={addon.name}>{addon.name}</div>
              <div class="cv-sub" title={addon.author_name}>
                {addon.author_name} · {t('addon.downloadCount', { count: formatDownloads(addon.download_count) })}
                {#if addon.category_name} · {addon.category_name}{/if}
              </div>
              {#if addon.summary}<p class="cv-desc" title={addon.summary}>{addon.summary}</p>{/if}
              {#if busy}
                <div class="ba-progress">
                  <InlineProgress progress={progressFor(addon)} showSpinner={false} />
                </div>
              {/if}
              <div class="cv-actions">
                <button
                  type="button"
                  class="btn-sm"
                  data-tooltip={addon.latest_file_id ? t('tt.install') : t('tt.noDownloadableFile')}
                  aria-label={addon.latest_file_id ? t('tt.install') : t('tt.noDownloadableFile')}
                  disabled={installingId !== null || !addon.latest_file_id || isBusy('addon-install:' + addon.id)}
                  onclick={() => installAddon(addon)}
                  onmousedown={(e) => e.stopPropagation()}
                >
                  {#if busy}<span class="spinner"></span>{:else}<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m-5-5l5 5 5-5M4 20h16"/></svg>{/if} {t('common.install')}
                </button>
              </div>
            </div>
          </article>
        {/each}
        </div>
        {:else}
        <div class="version-list">
        {#each results as addon (addon.id)}
          {@const busy = installingId === addon.id}
          <div class="version-row">
            {#if addon.thumbnail_url}
              <img class="version-icon" src={addon.thumbnail_url} alt="" loading="lazy" decoding="async" />
            {:else}
              <div class="version-icon version-icon-placeholder">
                {@render catGlyph(category.key)}
              </div>
            {/if}
            <div class="version-meta ba-meta" title={addon.name}>
              <span class="version-name ba-ellipsis">{addon.name}</span>
              <span class="version-sub ba-ellipsis">
                {addon.author_name} · {t('addon.downloadCount', { count: formatDownloads(addon.download_count) })}
                {#if addon.category_name} · {addon.category_name}{/if}
              </span>
              {#if addon.summary}<span class="version-sub ba-ellipsis" title={addon.summary}>{addon.summary}</span>{/if}
              {#if busy}
                <div class="ba-progress">
                  <InlineProgress progress={progressFor(addon)} showSpinner={false} />
                </div>
              {/if}
            </div>
            <div class="version-actions">
              <button
                type="button"
                class="lib-more"
                data-tooltip={addon.latest_file_id ? t('tt.install') : t('tt.noDownloadableFile')}
                aria-label={addon.latest_file_id ? t('tt.install') : t('tt.noDownloadableFile')}
                disabled={installingId !== null || !addon.latest_file_id || isBusy('addon-install:' + addon.id)}
                onclick={() => installAddon(addon)}
                onmousedown={(e) => e.stopPropagation()}
              >
                {#if busy}<span class="spinner"></span>{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m-5-5l5 5 5-5M4 20h16"/></svg>{/if}
              </button>
            </div>
          </div>
        {/each}
        </div>
        {/if}
      {/if}
    </div>
  </div>
</div>
