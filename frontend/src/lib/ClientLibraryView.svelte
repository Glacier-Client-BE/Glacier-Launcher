<script lang="ts">
  import PanelHeader from './components/PanelHeader.svelte'
  import { t } from './i18nStore.svelte'
  /**
   * Literal port of the `clientlibrary` panel — Home.razor:4022-4185, with
   * behaviour from Pages/Home.ClientLibrary.cs (108 lines) and
   * Services/ClientLibraryService.cs.
   *
   * This is the GitHub-backed community catalog (Indigo-Tools/ClientLibrary) —
   * distinct from the "Utilities > Library" tab, which manages the user's own
   * local .dll/.exe files.
   *
   * Same DOM order, class names, tooltips and strings as the original. The
   * three distinct states are preserved exactly: loading
   * (`_clLoading && _clPacks.Count == 0`), error
   * (`_clError != "" && _clPacks.Count == 0`) and no-match
   * (`clFiltered.Count == 0`).
   *
   * `instanceDir` of "" means "the live game install" — the backend resolves
   * the real per-account com.mojang path itself, so it is NOT a disabled state.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { onDestroy, onMount } from 'svelte'
  import SubTabs from './components/SubTabs.svelte'
  import InlineProgress from './components/InlineProgress.svelte'
    import { swr, invalidate } from './ui/swr'
  import { once, isBusy } from './ui/once'
  import { deferDelete } from './ui/undo'

  const LIB_KEY = 'clientlib-packs'
  const LIB_TTL = 10 * 60_000

  let {
    instanceDir = '',
    onBack,
    onNavigate,
    onToast,
  }: {
    instanceDir?: string
    onBack?: () => void
    onNavigate?: (view: string) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  /** Port of `ClientLibraryDownload`. */
  type ClientLibraryDownload = {
    label: string
    file_name: string
    repo_path: string
    is_extension: boolean
  }
  /** Port of `ClientLibraryPack`. */
  type ClientLibraryPack = {
    version: string
    name: string
    icon_url: string
    banner_url: string
    description: string
    downloads: ClientLibraryDownload[]
  }

  // ── Port of Home.ClientLibrary.cs:12-17. ────────────────────────────────
  let _clPacks = $state<ClientLibraryPack[]>([])
  let _clLoading = $state(false)
  let _clError = $state('')
  let _clFilter = $state('')
  // The search box updates `_clFilter` ~150ms after typing so the derived
  // list is not rebuilt on every keystroke.
  let _clFilterInput = $state('')
  let _clFilterTimer: ReturnType<typeof setTimeout> | undefined
  function onClFilterInput(e: Event) {
    _clFilterInput = (e.currentTarget as HTMLInputElement).value
    clearTimeout(_clFilterTimer)
    _clFilterTimer = setTimeout(() => (_clFilter = _clFilterInput), 150)
  }
  onDestroy(() => clearTimeout(_clFilterTimer))
  let _clVersion = $state('all')
  let _clExpanded = $state<Set<string>>(new Set())
  /** Port of `ClientLibVersions()` (Home.ClientLibrary.cs:46). */
  let _clVersions = $state<string[]>([])

  let _clInstalled = $state<Set<string>>(new Set())
  let _clBusyPath = $state<string | null>(null)
  let _clProgress = $state(0)
  /** Two-step guard for uninstall: first click arms, second click removes. */
  let _clConfirmUninstallPath = $state<string | null>(null)
  /** Packs rendered so far; grows by 100 per "Show more" click. */
  let _clLimit = $state(100)

  /** Flat neutral cover tile (no hue-per-name colour washes). */
  function coverTint(_name: string): string {
    return 'var(--bg-raised)'
  }

  /** Port of `ClientLibraryPack.Key`. */
  function packKey(p: ClientLibraryPack) {
    return `${p.version}/${p.name}`
  }
  /** Port of `ClientLibraryPack.MainDownloads`. */
  function mainDownloads(p: ClientLibraryPack) {
    return p.downloads.filter((d) => !d.is_extension)
  }
  /** Port of `ClientLibraryPack.Extensions`. */
  function extensions(p: ClientLibraryPack) {
    return p.downloads.filter((d) => d.is_extension)
  }

  /** Port of `LoadClientLibraryAsync(bool refresh = false)` (Home.ClientLibrary.cs:27). */
  async function fetchLibrary(refresh: boolean): Promise<{ packs: ClientLibraryPack[]; versions: string[] }> {
    const packs = await invoke<ClientLibraryPack[]>('get_client_library_packs', { refresh })
    // `ClientLibVersions()` orders the distinct versions numerically descending
    // ("1.21" above "1.9"); the backend does the ordering.
    let versions: string[]
    try {
      versions = await invoke<string[]>('client_library_versions', { packs })
    } catch {
      versions = Array.from(new Set(packs.map((p) => p.version)))
    }
    return { packs, versions }
  }

  async function loadClientLibrary(refresh = false) {
    if (_clLoading) return
    _clLoading = true
    _clError = ''
    try {
      // The catalog changes rarely: serve the cached copy instantly and revalidate in the background.
      if (refresh) invalidate(LIB_KEY)
      const lib = await swr(LIB_KEY, () => fetchLibrary(refresh), {
        ttlMs: LIB_TTL,
        onUpdate: (fresh) => {
          _clPacks = fresh.packs
          _clVersions = fresh.versions
          refreshInstalled().catch(() => {})
        },
      })
      _clPacks = lib.packs
      _clVersions = lib.versions
      if (_clPacks.length === 0) {
        invalidate(LIB_KEY)
        _clError = 'The library index came back empty.'
      }
      // Installed state is always probed live, never cached.
      await refreshInstalled()
    } catch (e) {
      _clPacks = []
      _clVersions = []
      _clError = String(e)
    } finally {
      _clLoading = false
    }
  }

  /** Port of `IsClientDownloadInstalled` (Home.ClientLibrary.cs:75), pre-resolved. */
  async function refreshInstalled() {
    // Probes run concurrently; sequential awaits made N*M IPC round-trips
    // block the panel on the N5100 for no benefit.
    const downloads = _clPacks.flatMap((p) => p.downloads)
    const results = await Promise.all(
      downloads.map((d) =>
        invoke<boolean>('is_client_library_download_installed', { instanceDir, download: d })
          .then((yes) => (yes ? d.repo_path : null))
          // a probe failure just means "not installed"
          .catch(() => null),
      ),
    )
    _clInstalled = new Set(results.filter((r): r is string => r !== null))
  }


  /** Port of `FilteredClientLibrary` (Home.ClientLibrary.cs:48). */
  const clFiltered = $derived(
    _clPacks.filter((p) => {
      if (_clVersion !== 'all' && p.version !== _clVersion) return false
      const f = _clFilter.trim().toLowerCase()
      if (f) {
        if (!p.name.toLowerCase().includes(f) && !p.description.toLowerCase().includes(f)) return false
      }
      return true
    }),
  )

  /** Port of `IsClientPackExpanded` (Home.ClientLibrary.cs:61). */
  function isClientPackExpanded(p: ClientLibraryPack) {
    return _clExpanded.has(packKey(p))
  }

  /** Port of `ToggleClientPack` (Home.ClientLibrary.cs:63). */
  function toggleClientPack(p: ClientLibraryPack) {
    const next = new Set(_clExpanded)
    const key = packKey(p)
    if (next.has(key)) next.delete(key)
    else next.add(key)
    _clExpanded = next
  }

  /** Port of `SetClientLibVersion` (Home.ClientLibrary.cs:69). */
  function setClientLibVersion(v: string) {
    _clVersion = v
  }

  /** Port of `InstallClientPackAsync` (Home.ClientLibrary.cs:78). */
  function installClientPack(d: ClientLibraryDownload) {
    return once('clientlib-install', async () => {
      if (_clBusyPath || _clRemoving.has(d.repo_path)) return
      _clBusyPath = d.repo_path
      _clProgress = 0
      try {
        await invoke('install_client_library_download', { instanceDir, download: d })
        _clInstalled = new Set([..._clInstalled, d.repo_path])
        onToast?.(t('toast.installedLabelToPacks', { label: d.label }), 'success')
      } catch (e) {
        onToast?.(t('toast.installFailed', { error: String(e) }), 'error')
      } finally {
        _clBusyPath = null
        _clProgress = 0
      }
    })
  }

  /** Paths whose uninstall is in its Undo window (install is blocked so the pending commit cannot hit a fresh copy). */
  let _clRemoving = $state<Set<string>>(new Set())
  function setRemoving(path: string, on: boolean) {
    const next = new Set(_clRemoving)
    if (on) next.add(path)
    else next.delete(path)
    _clRemoving = next
  }

  /** Port of `UninstallClientPack` (Home.ClientLibrary.cs:95), now with Undo. */
  function uninstallClientPack(d: ClientLibraryDownload) {
    _clConfirmUninstallPath = null
    if (_clRemoving.has(d.repo_path) || _clBusyPath === d.repo_path) return
    deferDelete({
      label: t('toast.removedLabel', { label: d.label }),
      hide: () => {
        setRemoving(d.repo_path, true)
        const next = new Set(_clInstalled)
        next.delete(d.repo_path)
        _clInstalled = next
      },
      restore: () => {
        setRemoving(d.repo_path, false)
        _clInstalled = new Set([..._clInstalled, d.repo_path])
      },
      commit: async () => {
        try {
          await invoke('uninstall_client_library_download', { instanceDir, download: d })
        } finally {
          setRemoving(d.repo_path, false)
        }
      },
      onError: () => {
        refreshInstalled().catch(() => {})
      },
    })
  }

  /** Port of `OpenUrl(ClientLibraryService.SiteUrl)`. */
  async function openSiteUrl() {
    try {
      const url = await invoke<string>('client_library_site_url')
      if (url) invoke('open_url', { url }).catch(() => {})
    } catch {
      /* ignore */
    }
  }

  // Port of `OpenClientLibrary` (Home.ClientLibrary.cs:21) — loads without refresh.
  onMount(() => loadClientLibrary(false))
</script>

<style>
  .cl-retry { margin-top: 10px; }
  .cl-progress { margin-top: 4px; }
  .cl-meta { min-width: 0; flex: 1; display: flex; flex-direction: column; gap: 4px; }
  .cl-ellipsis {
    display: block;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Version filter: the board's segmented track (rule 7), stacked vertically
     because the catalog's version list is unbounded. */
  .cl-version-seg {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 4px;
    border-radius: 12px;
    background: var(--bg-rail);
    border: 1px solid var(--line);
  }
  .cl-version-seg .settings-nav-btn {
    flex: 0 0 32px;
    min-height: 32px;
    height: 32px;
    padding: 0 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-dim);
    font-size: 12px;
    font-weight: 600;
    gap: 8px;
    align-items: center;
  }
  .cl-version-seg .settings-nav-btn:hover {
    background: var(--bg-item-hover);
    color: var(--text);
  }
  .cl-version-seg .settings-nav-btn.active {
    background: var(--accent);
    color: var(--on-accent);
  }
  .cl-version-seg .settings-nav-btn-count {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-dim);
    background: transparent;
    padding: 0;
  }
  .cl-version-seg .settings-nav-btn.active .settings-nav-btn-count {
    color: color-mix(in srgb, var(--bg) 66%, transparent);
    background: transparent;
  }

  /* Search field: 44px card surface, radius 12, icon inline. */
  .panel-search-wrap {
    height: 44px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 16px;
    margin: 0 var(--panel-gutter);
    border-radius: 12px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    color: var(--text-dim);
  }
  .panel-search-wrap > svg { flex: none; }
  .panel-search-wrap:focus-within {
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  }
  .panel-search-input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font-size: 13px;
    box-shadow: none;
  }
  .panel-search-input:focus {
    border: 0;
    background: transparent;
    box-shadow: none;
  }

  /* Cards: 16px surfaces, a 40px icon header, chevron trailing. */
  .cv-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
    gap: 12px;
    align-items: start;
  }
  .cv-card {
    display: flex;
    flex-direction: column;
    min-width: 0;
    padding: 0;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    box-shadow: none;
    overflow: hidden;
    transition: background-color var(--t), border-color var(--t);
  }
  .cv-card:hover {
    transform: none;
    background: var(--bg-item-hover);
    border-color: var(--line-strong);
  }
  .cv-card.is-active,
  .cv-card.is-active:hover {
    background: var(--bg-raised);
    border-color: var(--accent);
  }
  .cv-icon {
    width: 40px;
    height: 40px;
    flex: none;
    margin: 0;
    display: grid;
    place-items: center;
    overflow: hidden;
    border: 0;
    border-radius: 12px;
    background: var(--bg-raised);
    color: var(--text-muted);
  }
  .cv-card.is-active .cv-icon {
    background: var(--bg-item);
  }
  .cv-icon img {
    width: 100%;
    height: 100%;
    padding: 8px;
    box-sizing: border-box;
    object-fit: contain;
  }
  .cv-icon svg { color: var(--text-dim); }

  .cl-pack-head {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 16px;
    border-radius: 16px;
    cursor: pointer;
    user-select: none;
  }
  .cl-pack-head:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .cl-pack-body {
    display: flex;
    flex-direction: column;
    padding: 0 16px 16px;
  }
  .cl-pack-head.is-open .cl-pack-caret { transform: rotate(180deg); }
  .cl-pack-caret {
    flex: none;
    color: var(--text-dim);
    transition: transform var(--t);
  }
  .cv-title {
    min-width: 0;
    font-size: 14px;
    font-weight: 600;
    line-height: 1.3;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cv-sub {
    min-width: 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cl-pack-desc { margin: 0 0 8px; font-size: 12px; line-height: 1.5; color: var(--text-muted); }
  .cl-dl-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 0;
    border-top: 1px solid var(--line);
  }
  .cl-dl-row > svg { flex: none; color: var(--text-dim); }
  .cl-dl-row .version-name { font-size: 13px; font-weight: 500; color: var(--text); }
  .cl-dl-row .version-sub { font-size: 11px; color: var(--text-dim); }
  .cl-dl-row .version-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .cl-dl-row .version-actions { display: flex; align-items: center; gap: 6px; flex: none; }

  /* Row controls: 36px, radius 10; install is the surface action, removal
     stays a quiet ghost until hovered. */
  .lib-more {
    width: 36px;
    height: 36px;
    margin-left: 0;
    padding: 0;
    flex: none;
    display: grid;
    place-items: center;
    border: 1px solid transparent;
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text);
    box-shadow: none;
    cursor: pointer;
    transition: background-color var(--t), color var(--t);
  }
  .lib-more:hover:not(:disabled) {
    background: var(--bg-raised);
  }
  .lib-more:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .lib-more.is-danger {
    background: transparent;
    color: var(--text-dim);
  }
  .lib-more.is-danger:hover:not(:disabled) {
    background: rgba(240, 71, 71, 0.14);
    color: #ff8a8a;
  }
  .lib-more:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .cl-more { display: flex; justify-content: center; padding: 16px 0; }
  .settings-layout { gap: 20px; padding-block: 16px; padding-right: 24px; }
  .settings-nav-rail { width: 192px; flex: none; gap: 4px; align-self: flex-start; }
  .cl-version-seg, .settings-nav-rail { background: transparent; border: 0; padding: 0; }
  .settings-nav-rail .settings-nav-btn { height: 40px; padding: 0 12px; gap: 10px; border-radius: 10px; font-size: 14px; font-weight: 500; color: var(--text-dim); background: transparent; }
  .settings-nav-rail .settings-nav-btn.active { background: color-mix(in srgb, var(--accent) 12%, var(--bg-panel)); color: var(--text); font-weight: 600; }
  .cl-body { padding: 16px 0 0; gap: 16px; }
  .cl-count { font-size: 12px; color: var(--text-dim); font-variant-numeric: tabular-nums; }
  .cl-body .cv-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .cl-pack-head .cv-icon { width: 44px; height: 44px; }
  .cl-pack-head .cl-meta { flex: 1; }
  .cl-body .cv-body { padding: 0; gap: 0; }
  .cl-body .cv-title { font-size: 15px; }
</style>

{#snippet headerActions()}
    <button
      class="panel-icon-btn"
      onclick={openSiteUrl}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.indigoToolsClientlibraryGithub')}
      aria-label={t('tt.openGithub')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/></svg>
    </button>
    <button
      class="panel-icon-btn {_clLoading ? 'spinning' : ''}"
      disabled={_clLoading}
      onclick={() => loadClientLibrary(true)}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.refresh')}
      aria-label={t('tt.refresh')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-3-6.7M21 4v5h-5"/></svg>
    </button>
{/snippet}
<PanelHeader title={t('x.clientLibrary')} onBack={onBack} extraActions={headerActions} />

<SubTabs strip="packs-addons" active="clientlib" edition="bedrock" onNavigate={(k) => onNavigate?.(k)} />

<!--
  IA change: the version filter was a `.mcv-channel-tabs` row that has to
  wrap onto more and more lines as the community catalog grows Minecraft
  versions — unlike the fixed 2-4 item strips elsewhere, this list is
  unbounded. Same master-detail rail as Settings/Java Mods/Tweaks fixes
  that; the accordion pack list becomes a `.client-card-cols` grid so
  browsing many packs isn't one long column of full-width rows either.
-->
<div class="settings-layout">
  <nav class="settings-nav-rail" aria-label={t('tt.minecraftVersion')}>
    <button
      type="button"
      class="settings-nav-btn {_clVersion === 'all' ? 'active' : ''}"
      onclick={() => setClientLibVersion('all')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l9 5-9 5-9-5zM3 13l9 5 9-5"/></svg> <span>{t('x.all')}</span>
      <span class="settings-nav-btn-count">{_clPacks.length}</span>
    </button>
    {#each _clVersions as v (v)}
      <button
        type="button"
        class="settings-nav-btn {_clVersion === v ? 'active' : ''}"
        onclick={() => setClientLibVersion(v)}
        onmousedown={(e) => e.stopPropagation()}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 2l9 5v10l-9 5-9-5V7zM3 7l9 5 9-5M12 12v10"/></svg> <span>MC {v}</span>
        <span class="settings-nav-btn-count">{_clPacks.filter((p) => p.version === v).length}</span>
      </button>
    {/each}
  </nav>

  <div class="settings-content">
    <div class="panel-search-wrap settings-search-wrap">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
      <input
        class="panel-search-input"
        aria-label={t('ph.searchClients')}
        placeholder={t('ph.searchClients')}
        value={_clFilterInput}
        oninput={onClFilterInput}
        onkeydown={(e) => e.stopPropagation()}
      />
    </div>

    <div class="panel-body cl-body">
      {#if !_clLoading && clFiltered.length > 0}
        <div class="cl-count">{clFiltered.length} client{clFiltered.length === 1 ? '' : 's'}</div>
      {/if}
      {#if _clLoading && _clPacks.length === 0}
        <div class="cv-grid">
          {#each Array(6) as _, i (i)}
            <div class="cv-card is-skeleton"><div class="cv"></div><div class="cv-body"><div class="skeleton-block skeleton-line"></div><div class="skeleton-block skeleton-line skeleton-line-sm"></div></div></div>
          {/each}
        </div>
      {:else if _clError && _clPacks.length === 0}
        <div class="empty-state">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 9v4M12 17h.01M10.3 3.9L1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/></svg>
          <span>{t('empty.couldnTLoadLibrary')}</span>
          <small>{_clError}</small>
          <button
            class="btn-sm cl-retry"
            onclick={() => loadClientLibrary(true)}
            onmousedown={(e) => e.stopPropagation()}
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-3-6.7M21 4v5h-5"/></svg> {t('common.retry')}
          </button>
        </div>
      {:else}
        {#if _clError}
          <div class="cache-notice"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zM12 16v-4M12 8h.01"/></svg><span>{_clError}</span></div>
        {/if}

        {#if clFiltered.length === 0}
          <div class="empty-state">
            <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
            <span>{t('empty.noClientsMatch')}</span>
            <small>{t('empty.tryAnotherMinecraftVersionOrClear')}</small>
          </div>
        {/if}

        <div class="cv-grid">
        {#each clFiltered.slice(0, _clLimit) as pack (packKey(pack))}
          {@const open = isClientPackExpanded(pack)}
          {@const tint = coverTint(pack.name)}
          <article class="cv-card" class:is-active={open} style="--cv-tint:{tint}">
            <div class="cv-body">
            <div
              class="cl-pack-head"
              class:is-open={open}
              role="button"
              tabindex="0"
              aria-expanded={open}
              onclick={() => toggleClientPack(pack)}
              onkeydown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') toggleClientPack(pack)
              }}
              onmousedown={(e) => e.stopPropagation()}
            >
              <div class="cv-icon">
                  {#if pack.icon_url}
                    <img src={pack.icon_url} alt="" loading="lazy" decoding="async" />
                  {:else}
                    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 2l9 5v10l-9 5-9-5V7zM3 7l9 5 9-5M12 12v10"/></svg>
                  {/if}
                </div>
              <div class="version-meta cl-meta" title={pack.name}>
                <div class="cv-title">{pack.name}</div>
                <div class="cv-sub">
                  MC {pack.version} · {mainDownloads(pack).length} download{mainDownloads(pack).length === 1 ? '' : 's'}
                  {#if extensions(pack).length > 0} · {extensions(pack).length} extension{extensions(pack).length === 1 ? '' : 's'}{/if}
                </div>
              </div>
              <svg class="cl-pack-caret" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
            </div>

            {#if open}
              <div class="cl-pack-body">
                {#if pack.description}<p class="cl-pack-desc">{pack.description}</p>{/if}
                {#each [...mainDownloads(pack), ...extensions(pack)] as dl (dl.repo_path)}
                  {@const isInstalled = _clInstalled.has(dl.repo_path)}
                  {@const busy = _clBusyPath === dl.repo_path}
                  <div class="cl-dl-row">
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{#if dl.is_extension}<path d="M10 3h4v3a2 2 0 1 0 4 0V3h3v7h-3a2 2 0 1 0 0 4h3v7h-7v-3a2 2 0 1 0-4 0v3H3v-7h3a2 2 0 1 0 0-4H3V3z"/>{:else}<path d="M21 8l-9-5-9 5v8l9 5 9-5zM3 8l9 5 9-5M12 13v8"/>{/if}</svg>
                    <div class="version-meta cl-meta" title={dl.label}>
                      <span class="version-name cl-ellipsis">{dl.label}</span>
                      <span class="version-sub cl-ellipsis">
                        {dl.is_extension ? 'Extension' : 'Client pack'}
                        {#if isInstalled} · installed{/if}
                      </span>
                      {#if busy}
                        <div class="cl-progress">
                          <InlineProgress progress={_clProgress} showSpinner={false} />
                        </div>
                      {/if}
                    </div>
                    <div class="version-actions">
                      {#if isInstalled}
                        {#if _clConfirmUninstallPath === dl.repo_path}
                          <button
                            type="button"
                            class="lib-more is-danger"
                            data-tooltip="Confirm remove"
                            aria-label="Confirm remove"
                            onclick={() => uninstallClientPack(dl)}
                            onmousedown={(e) => e.stopPropagation()}
                          >
                            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg>
                          </button>
                        {:else}
                          <button
                            type="button"
                            class="lib-more is-danger"
                            data-tooltip={t('tt.removeFromResourcePacks')}
                            aria-label={t('tt.removeFromResourcePacks')}
                            onclick={() => (_clConfirmUninstallPath = dl.repo_path)}
                            onmousedown={(e) => e.stopPropagation()}
                          >
                            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/></svg>
                          </button>
                        {/if}
                      {/if}
                      {#if !isInstalled}
                      <button
                        type="button"
                        class="lib-more"
                        data-tooltip="Install to resource packs"
                        aria-label="Install to resource packs"
                        disabled={_clBusyPath !== null || isBusy('clientlib-install') || _clRemoving.has(dl.repo_path)}
                        onclick={() => installClientPack(dl)}
                        onmousedown={(e) => e.stopPropagation()}
                      >
                        {#if busy}<span class="spinner"></span>{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m-5-5l5 5 5-5M4 20h16"/></svg>{/if}
                      </button>
                      {/if}
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
            </div>
          </article>
        {/each}
        </div>
        {#if clFiltered.length > _clLimit}
          <div class="cl-more">
            <button type="button" class="btn-sm" onclick={() => (_clLimit += 100)}>
              Show more ({clFiltered.length - _clLimit} left)
            </button>
          </div>
        {/if}
      {/if}
    </div>
  </div>
</div>
