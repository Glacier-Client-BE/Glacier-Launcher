<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * Port of the "tweaks" panel - Home.razor:3102-3266 with its code-behind in
   * Home.Tweaks.cs, backed by `Services/TweaksService.cs`: the VanillaTweaks
   * build endpoint for Java, and a BedrockTweaks GitHub-repo `.mcpack`
   * assembly for Bedrock.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { onDestroy, onMount, untrack } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import { swr, invalidate } from './ui/swr'
  import { once, isBusy } from './ui/once'

  let {
    edition,
    minecraftDir,
    onBack,
    onNavigate,
    onToast,
  }: {
    edition: 'Java' | 'Bedrock'
    minecraftDir: string
    onBack?: () => void
    onNavigate?: (view: string, strip?: string) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  const isJava = $derived(edition === 'Java')

  type Pack = {
    id: string
    name: string
    description: string
    category_id: string
    category: string
    icon_url: string
  }
  type Category = { id: string; name: string; packs: Pack[] }
  /** BedrockTweaks' `packs.json` splits what's conceptually one category into
   *  a parent plus several "Parent / Sub-thing" children (e.g. "Aesthetic"
   *  and "Aesthetic / More Zombies", or "GUI" with five+ children) — each of
   *  those rendered as its own top-level rail entry, so the rail had 27
   *  buttons where ~13 real topics exist. Java's flat VanillaTweaks
   *  categories have no "/" and end up one group per category, unaffected. */
  type CategoryGroup = { id: string; name: string; categories: Category[] }

  /** Fetched rather than hardcoded - `TweaksService.JavaVersions` is the source. */
  let javaVersions = $state<string[]>([])
  let javaVersion = $state('')
  /** Port of `_javaVerOpen` - the custom `.tw-dropdown`, not a native select. */
  let javaVerOpen = $state(false)
  let categories = $state<Category[]>([])
  let engineVersion = $state<[number, number, number]>([1, 20, 0])
  let versionLabel = $state('')
  /** IA change: was an accordion of categories you expanded one at a time,
   *  each pushing the next one further down. Now that the panel opens wide
   *  (WIDE_DASHBOARD_VIEWS), this is master-detail instead — a category rail
   *  on the left, the selected category's packs as a card grid on the
   *  right, same pattern as Settings/Java Mods. */
  let selectedCategoryId = $state('')
  let selected = $state<Map<string, Pack>>(new Map())
  let loading = $state(true)
  let error = $state('')
  let building = $state(false)
  /** Port of `_tweaksEditionIsJava` - which edition the loaded list belongs to. */
  let loadedEditionIsJava = $state(false)

  /** Port of `TweakKey` (Home.Tweaks.cs:36) - `CategoryId|Category|Id`, verbatim. */
  function packKey(p: Pack) {
    return `${p.category_id}|${p.category}|${p.id}`
  }

  /** Port of `TweaksTitle` - NOT "Java Tweaks". */
  const tweaksTitle = $derived(isJava ? 'Vanilla Tweaks' : 'Bedrock Tweaks')

  /** Port of `TweaksVersionLabel`. */
  const tweaksVersionLabel = $derived(
    loadedEditionIsJava ? javaVersion : versionLabel ? `MC ${versionLabel}` : '',
  )

  /** Port of `LoadTweaksAsync` - clears selection AND expansion each time. */
  type BedrockIndex = { categories: Category[]; engine_version: [number, number, number]; version_label: string }
  const TWEAKS_TTL = 10 * 60_000
  let loadToken = 0

  async function load(force: unknown = false) {
    const token = ++loadToken
    loading = true
    error = ''
    selected = new Map()
    selectedCategoryId = ''
    loadedEditionIsJava = isJava
    const java = isJava
    const version = javaVersion
    // The pack catalogs are remote, rarely-changing lists: cache them per edition/version.
    const key = java ? `tweaks:java:${version}` : 'tweaks:bedrock'
    try {
      if (force === true) invalidate(key)
      if (java) {
        const list = await swr<Category[]>(key, () => invoke<Category[]>('list_vanilla_tweaks', { version }), {
          ttlMs: TWEAKS_TTL,
          onUpdate: (fresh) => {
            if (token === loadToken) categories = fresh
          },
        })
        if (token !== loadToken) return
        categories = list
      } else {
        const idx = await swr<BedrockIndex>(key, () => invoke<BedrockIndex>('list_bedrock_tweaks'), {
          ttlMs: TWEAKS_TTL,
          onUpdate: (fresh) => {
            if (token !== loadToken) return
            categories = fresh.categories
            engineVersion = fresh.engine_version
            versionLabel = fresh.version_label
          },
        })
        if (token !== loadToken) return
        categories = idx.categories
        engineVersion = idx.engine_version
        versionLabel = idx.version_label
      }
    } catch (e) {
      if (token !== loadToken) return
      error = String(e)
      categories = []
    } finally {
      if (token === loadToken) loading = false
    }
  }

  // vanillatweaks.net answers 403 to pictures requested by another site, so
  // those come through the backend, a few at a time: a whole category at once
  // makes the site drop most of the connections. Bedrock Tweaks has no such
  // block, so its pictures load straight into the lazy <img>.
  let iconCache = $state<Map<string, string>>(new Map())
  let iconQueue: string[] = []
  let iconsLoading = 0

  function resolveIcons(urls: string[]) {
    // The category on screen first; what is left of the previous one can wait.
    iconQueue = [...new Set([...urls.filter((u) => u && !iconCache.has(u)), ...iconQueue])]
    for (let i = iconsLoading; i < 4; i++) void nextIcon()
  }

  async function nextIcon() {
    const url = iconQueue.shift()
    if (!url) return
    if (!url.startsWith('https://vanillatweaks.net/')) {
      iconCache = new Map(iconCache).set(url, url)
      return nextIcon()
    }
    iconsLoading++
    try {
      const dataUrl = await invoke<string>('fetch_image_bytes', { url })
      iconCache = new Map(iconCache).set(url, dataUrl)
    } catch (e) {
      // Leave unresolved — the CSS fallback icon behind it stays visible.
      // Logged (not just swallowed): a silent catch here is exactly why a
      // real backend fetch failure looked identical to "icons just don't
      // exist" instead of a diagnosable error.
      console.warn(`Tweak pack icon failed to load: ${url}`, e)
    } finally {
      iconsLoading--
      void nextIcon()
    }
  }

  /** Groups categories that share a "/"-namespaced parent id into one rail
   *  entry, preserving each sub-category's own name/packs for section
   *  headers in the detail pane. Order follows first-seen order in
   *  `categories` (already the source's own ordering). */
  const categoryGroups = $derived.by(() => {
    const groups = new Map<string, Category[]>()
    for (const c of categories) {
      const topId = c.id.split('/')[0]
      if (!groups.has(topId)) groups.set(topId, [])
      groups.get(topId)!.push(c)
    }
    const result: CategoryGroup[] = []
    for (const [topId, cats] of groups) {
      const parent = cats.find((c) => c.id === topId)
      const name = parent ? parent.name : (cats[0].name.split(' / ')[0] ?? cats[0].name)
      result.push({ id: topId, name, categories: cats })
    }
    return result
  })

  /** A sub-category's own display label within its group's detail pane —
   *  drops the "Parent / " prefix `packs.json` puts on every child's name,
   *  since the parent is already the rail's active label. */
  function subCategoryLabel(g: CategoryGroup, c: Category): string {
    if (c.id === g.id) return ''
    const idx = c.name.indexOf(' / ')
    return idx === -1 ? c.name : c.name.slice(idx + 3)
  }

  /** Was `ToggleCategory` (accordion expand/collapse, keyed on `c.Name`).
   *  Master-detail replaces expand/collapse with selection — picking a
   *  category shows its packs in the detail pane instead of pushing every
   *  other category down the page. */
  function selectCategory(g: CategoryGroup) {
    selectedCategoryId = g.id
    resolveIcons(g.categories.flatMap((c) => c.packs.map((p) => p.icon_url)))
  }

  const selectedCategory = $derived(
    categoryGroups.find((g) => g.id === selectedCategoryId) ?? categoryGroups[0] ?? null,
  )

  $effect(() => {
    if (categoryGroups.length === 0) return
    if (!categoryGroups.some((g) => g.id === selectedCategoryId)) {
      const first = categoryGroups[0]
      untrack(() => selectCategory(first))
    }
  })

  function isTweakSelected(p: Pack) {
    return selected.has(packKey(p))
  }

  function toggleTweak(p: Pack) {
    const next = new Map(selected)
    const key = packKey(p)
    if (next.has(key)) next.delete(key)
    else next.set(key, p)
    selected = next
  }

  function categorySelectedCount(g: CategoryGroup) {
    return g.categories.reduce(
      (sum, c) => sum + c.packs.filter((p) => isTweakSelected(p)).length,
      0,
    )
  }

  function groupPackCount(g: CategoryGroup) {
    return g.categories.reduce((sum, c) => sum + c.packs.length, 0)
  }

  /** Port of `InstallTweaksAsync` - same toast texts, selection cleared on success. */
  function buildAndInstall() {
    return once('tweaks-build', runBuildAndInstall)
  }

  async function runBuildAndInstall() {
    if (selected.size === 0 || building) return
    building = true
    error = ''
    try {
      if (loadedEditionIsJava) {
        const bySelectionCat = new Map<string, string[]>()
        for (const p of selected.values()) {
          const arr = bySelectionCat.get(p.category) ?? []
          arr.push(p.id)
          bySelectionCat.set(p.category, arr)
        }
        const selection = Object.fromEntries(bySelectionCat)
        const path = await invoke<string>('build_vanilla_tweaks_pack', {
          minecraftDir,
          version: javaVersion,
          selection,
        })
        onToast?.(t('toast.installedToResourcepacksDash', { file: baseName(path) }), 'success')
      } else {
        const path = await invoke<string>('build_bedrock_tweaks_pack', {
          destDir: `${minecraftDir}\\resource_packs`,
          engineVersion,
          selection: Array.from(selected.values()),
        })
        onToast?.(t('toast.installedFileToPacks', { file: baseName(path) }), 'success')
      }
      selected = new Map()
    } catch (e) {
      onToast?.(String(e), 'error')
      error = String(e)
    } finally {
      building = false
    }
  }

  /** `Path.GetFileName` equivalent, for the install toasts. */
  function baseName(path: string): string {
    const parts = path.split(/[\\/]/)
    return parts[parts.length - 1] || path
  }

  /** Port of `ToggleJavaVerDropdown` - inert while loading or building. */
  function toggleJavaVerDropdown() {
    if (loading || building) return
    javaVerOpen = !javaVerOpen
  }

  /** Port of `SelectJavaTweaksVersion` - reselecting the same version only closes. */
  function selectJavaTweaksVersion(v: string) {
    javaVerOpen = false
    if (v === javaVersion) return
    javaVersion = v
    load()
  }

  /**
   * Real build progress, replacing the original's `_tweaksProgress` +
   * `IProgress<double>`. Both build paths run through the shared download
   * queue - Java submits one `VanillaTweaks pack` entry, Bedrock a batch all
   * labelled `BedrockTweaks file` - so the share of those entries that have
   * finished is the honest figure, pushed by `downloads-changed`.
   */
  type QueueEntry = { id: string; label: string; status: string; progress: number }
  let queue = $state<QueueEntry[]>([])
  let unlisten: UnlistenFn | undefined
  let tweaksDisposed = false

  const tweaksProgress = $derived.by(() => {
    const label = loadedEditionIsJava ? 'VanillaTweaks pack' : 'BedrockTweaks file'
    const mine = queue.filter((e) => e.label === label)
    if (mine.length === 0) return 0
    const done = mine.filter((e) => e.status === 'Completed').length
    const partial = mine
      .filter((e) => e.status === 'Downloading')
      .reduce((sum, e) => sum + e.progress, 0)
    return Math.min(1, (done + partial) / mine.length)
  })

  onMount(() => {
    invoke<string[]>('tweaks_java_versions')
      .then((list) => {
        javaVersions = list
        // Port of `_javaTweaksVersion = TweaksService.JavaVersions[0]`.
        if (!javaVersion && list.length > 0) {
          javaVersion = list[0]
          // The Java list can only be fetched once a version is known: the
          // endpoint is `.../json/<version>/rpcategories.json`, so loading
          // before this resolves requests `.../json//rpcategories.json` and
          // 404s. The C# has no such window because `_javaTweaksVersion` is
          // initialised synchronously from `TweaksService.JavaVersions[0]`.
          if (isJava) load()
        }
      })
      .catch(() => {})
    listen<QueueEntry[]>('downloads-changed', (e) => {
      queue = e.payload
    }).then((fn) => {
      if (tweaksDisposed) fn()
      else unlisten = fn
    })
  })
  onDestroy(() => {
    tweaksDisposed = true
    unlisten?.()
  })

  // Bedrock needs no version, so it can load immediately; Java waits for the
  // version list above.
  if (!untrack(() => isJava)) load()
</script>

{#snippet headerActions()}
    {#if isJava}
      <div class="tw-dropdown {javaVerOpen ? 'open' : ''}">
        <button
          class="tw-dropdown-btn"
          onclick={toggleJavaVerDropdown}
          onmousedown={(e) => e.stopPropagation()}
          disabled={loading || building}
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/><path d="M3.3 7L12 12l8.7-5M12 22V12"/></svg>
          <span>MC {javaVersion}</span>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class="tw-dropdown-caret"><path d="M6 9l6 6 6-6"/></svg>
        </button>
        {#if javaVerOpen}
          <div class="tw-dropdown-menu">
            {#each javaVersions as ver (ver)}
              <button
                class="tw-dropdown-item {javaVersion === ver ? 'active' : ''}"
                onclick={() => selectJavaTweaksVersion(ver)}
                onmousedown={(e) => e.stopPropagation()}
              >
                <span>MC {ver}</span>
                {#if javaVersion === ver}
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg>
                {/if}
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {:else if tweaksVersionLabel}
      <span class="tweaks-version-pill" data-tooltip={t('tt.bedrocktweaksShipsOneCurrentPackSet')}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/><path d="M3.3 7L12 12l8.7-5M12 22V12"/></svg> {tweaksVersionLabel}
      </span>
    {/if}
    <button
      type="button"
      class="panel-icon-btn {loading ? 'spinning' : ''}"
      disabled={loading}
      onclick={() => load(true)}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.refresh')}
      aria-label={t('tt.refresh')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg>
    </button>
{/snippet}
<PanelHeader title={tweaksTitle} {onBack} extraActions={headerActions} />

<SubTabs strip="packs-addons" active="tweaks" edition={isJava ? 'java' : 'bedrock'} onNavigate={(k, s) => onNavigate?.(k, s)} />

{#if loading}
  <div class="panel-body"><ListSkeleton rows={5} /></div>
{:else if error && categories.length === 0}
  <div class="panel-body">
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4l9 16H3zM12 10v4M12 17h.01"/></svg>
      <span>{t('empty.couldnTLoadTweaks')}</span>
      <small>{error}</small>
      <button
        type="button"
        class="btn-sm retry-btn"
        onclick={load}
        onmousedown={(e) => e.stopPropagation()}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg> {t('common.retry')}
      </button>
    </div>
  </div>
{:else if categories.length === 0}
  <div class="panel-body">
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2"/><circle cx="8" cy="17" r="2"/></svg>
      <span>{t('empty.noTweaksAvailable')}</span>
      <small>{t('empty.tryDifferentMinecraftVersion')}</small>
    </div>
  </div>
{:else}
  <div class="settings-layout">
    <nav class="settings-nav-rail" aria-label={t('tt.tweakCategories')}>
      {#each categoryGroups as g (g.id)}
        {@const selCount = categorySelectedCount(g)}
        <button
          type="button"
          class="settings-nav-btn {selectedCategory?.id === g.id ? 'active' : ''}"
          onclick={() => selectCategory(g)}
          onmousedown={(e) => e.stopPropagation()}
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2"/><circle cx="8" cy="17" r="2"/></svg>
          <span class="nav-label truncate" title={g.name}>{g.name}</span>
          <span class="settings-nav-btn-count {selCount > 0 ? 'count-active' : ''}"
            >{selCount > 0 ? selCount : groupPackCount(g)}</span
          >
        </button>
      {/each}
    </nav>

    <div class="settings-content">
      <div class="panel-body tw-body">
        <div class="tw-head">
          <div>
            {#if selectedCategory}<h2>{selectedCategory.name}</h2>{/if}
            <p class="setting-hint intro">
              {isJava
                ? 'Pick tweaks, then build & install them straight into your resourcepacks folder.'
                : 'Pick tweaks, then Glacier assembles a single .mcpack and imports it into your resource packs.'}
            </p>
          </div>
          <span class="tw-picked">{selected.size} picked across all topics</span>
        </div>
        {#if selectedCategory}
          {#each selectedCategory.categories as c (c.id)}
            {@const subLabel = subCategoryLabel(selectedCategory, c)}
            {#if subLabel}
              <span class="panel-section-label">{subLabel}</span>
            {/if}
            <div class="client-card-cols {subLabel ? 'has-sub' : ''}">
              {#each c.packs as p (packKey(p))}
                {@const sel = isTweakSelected(p)}
                <button
                  type="button"
                  class="client-card tweak-pack-card {sel ? 'client-active' : ''}"
                  onclick={() => toggleTweak(p)}
                >
                  <div class="client-card-header">
                    <span class="tweak-icon client-card-icon tweak-icon-box">
                      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class="tweak-icon-fallback"><path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2"/><circle cx="8" cy="17" r="2"/></svg>
                      {#if iconCache.has(p.icon_url)}
                        <img class="tweak-icon-img" src={iconCache.get(p.icon_url)} alt="" loading="lazy" decoding="async" onerror={(e) => ((e.currentTarget as HTMLImageElement).hidden = true)} />
                      {/if}
                    </span>
                    <div class="client-card-meta tw-meta">
                      <span class="client-card-name truncate" title={p.name}>{p.name}</span>
                    </div>
                    <div
                      class="toggle {sel ? 'on' : ''}"
                      role="switch"
                      aria-checked={sel}
                      tabindex="0"
                      onclick={(e) => {
                        e.stopPropagation()
                        toggleTweak(p)
                      }}
                      onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && toggleTweak(p)}
                    ></div>
                  </div>
                  {#if p.description}
                    <p class="client-card-desc" title={p.description}>{p.description}</p>
                  {/if}
                </button>
              {/each}
            </div>
          {/each}
        {/if}
      </div>

      <!-- Footer lives in the right column (under the pack grid), not full width. -->
      <div class="tw-footer">
        {#if building}
          <div class="progress-bar-wrap progress-grow">
            <div class="progress-bar-fill" style="width:{Math.round(tweaksProgress * 100)}%"></div>
          </div>
          <span class="dl-pct">{Math.floor(tweaksProgress * 100)}%</span>
        {:else}
          <span class="footer-count">{selected.size} {selected.size === 1 ? 'tweak' : 'tweaks'} selected</span>
          <div class="tw-footer-spacer"></div>
          <button
            type="button"
            class="tw-clear-btn"
            disabled={selected.size === 0}
            onclick={() => (selected = new Map())}
            onmousedown={(e) => e.stopPropagation()}
          >
            Clear
          </button>
          <button
            type="button"
            class="btn-sm btn-primary tw-build-btn"
            disabled={selected.size === 0 || isBusy('tweaks-build')}
            onclick={buildAndInstall}
            onmousedown={(e) => e.stopPropagation()}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m-5-5l5 5 5-5M4 20h16"/></svg> Build &amp; Install
          </button>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  /* Pack cards sit on the shared client-card surface; this file only adds the
     spacing and small text roles its markup needs. Colours come from tokens. */
  .retry-btn {
    margin-top: 12px;
  }
  .nav-label {
    flex: 1;
    min-width: 0;
  }
  .count-active {
    color: var(--accent-hover);
    background: var(--accent-bg);
  }
  .intro {
    margin: 0 0 8px;
  }
  .has-sub {
    margin-bottom: 16px;
  }
  .tweak-icon-box {
    padding: 8px;
  }
  .progress-grow {
    flex: 1;
    min-width: 0;
  }
  .tw-meta {
    min-width: 0;
  }
  .footer-count {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
    min-width: 2ch;
  }
  .count-active {
    font-variant-numeric: tabular-nums;
  }
  .intro {
    line-height: 1.5;
    text-wrap: pretty;
    max-width: 65ch;
  }
  .retry-btn {
    min-height: 32px;
  }
  .retry-btn:active:not(:disabled) {
    transform: scale(0.97);
  }
  .retry-btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .truncate {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .client-card-desc {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    line-height: 1.5;
    text-wrap: pretty;
    font-size: 12px;
    color: var(--text-dim);
  }
  .tweak-pack-card {
    padding: 16px;
    gap: 12px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    box-shadow: none;
  }
  .tweak-pack-card.client-active {
    background: var(--bg-panel);
    border-color: var(--accent);
  }
  .tweak-icon-box {
    width: 40px;
    height: 40px;
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text-muted);
    box-shadow: none;
  }
  .client-card-name { font-size: 14px; font-weight: 600; color: var(--text); }
  .panel-section-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-dim);
    letter-spacing: 0;
    text-transform: none;
  }
  .settings-nav-btn {
    height: 40px;
    padding: 0 12px;
    border-radius: 10px;
    font-weight: 500;
    color: var(--text-dim);
    background: transparent;
  }
  .settings-nav-btn.active { background: var(--bg-raised); color: var(--text); font-weight: 600; }
  .intro { color: var(--text-dim); font-size: 13px; }
  .footer-count { color: var(--text-muted); font-size: 13px; }
  .btn-primary { background: var(--accent); color: var(--on-accent); font-weight: 600; box-shadow: none; }
  .settings-layout { gap: 0; padding-block: 0; padding-right: 0; }
  .settings-nav-rail { width: 220px; flex: none; padding: 20px 12px; gap: 4px; border-right: 1px solid var(--line-strong); }
  .settings-nav-btn { height: 44px; gap: 12px; font-size: 13px; }
  .settings-nav-btn.active { background: color-mix(in srgb, var(--accent) 12%, var(--bg-panel)); }
  .settings-content { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .tw-body { padding: 20px 28px 12px; gap: 16px; flex: 1; min-height: 0; overflow: auto; }
  .tw-footer { height: 64px; flex: none; display: flex; align-items: center; gap: 12px; padding: 0 28px; border-top: 1px solid var(--line); background: var(--bg-inset); }
  .tw-footer-spacer { flex: 1; }
  .tw-clear-btn { height: 36px; padding: 0 16px; border-radius: 10px; border: 0; background: transparent; color: var(--text-dim); font: 600 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer; }
  .tw-clear-btn:disabled { opacity: 0.5; cursor: default; }
  .tw-footer .tw-build-btn { height: 40px; padding: 0 20px; border-radius: 10px; font-size: 13px; display: flex; align-items: center; gap: 8px; }
  .tw-footer .tw-build-btn:disabled { background: var(--line); color: var(--text-dim); opacity: 1; }
  .tw-head { display: flex; align-items: flex-end; gap: 16px; }
  .tw-head > div { flex: 1; min-width: 0; }
  .tw-head h2 { margin: 0; font-size: 20px; font-weight: 600; }
  .tw-head p.intro { margin: 8px 0 0; max-width: none; }
  .tw-picked { color: var(--text-dim); font-size: 12px; white-space: nowrap; }
  .tw-body .client-card-cols { grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }
  .tw-body .panel-section-label { margin: 0 0 -4px; font-size: 11px; }
  .tweak-pack-card.client-active { background: color-mix(in srgb, var(--accent) 8%, var(--bg-panel)); border-color: var(--accent); }
  .tweak-pack-card .toggle { width: 40px; height: 24px; flex: none; }
</style>

