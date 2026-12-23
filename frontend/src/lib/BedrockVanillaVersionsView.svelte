<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * 1:1 port of the `mcversions` panel ("MC Versions — Vanilla Version
   * Switcher") in `Pages/Home.razor`, together with its code-behind in
   * `Pages/Home.Panels.cs`: `OpenMcVersions` / `RefreshMcVersionsAsync` /
   * `LoadMcVersionsAsync` / `HandleMcVersionDownload` /
   * `HandleMcVersionSwitch` / `HandleMcVersionDelete` / the
   * `McVersionActions` RenderFragment, `FilteredMcVersions`
   * (Home.razor.cs:101-121) and `Models/VanillaVersion.cs`.
   *
   * Backed by gl_bedrock::wu through list_vanilla_bedrock_versions /
   * installed_vanilla_bedrock_versions / download_vanilla_bedrock_version /
   * delete_vanilla_bedrock_version / switch_vanilla_bedrock_version.
   *
   * No scoped <style> block: every class below is defined in app.css (a
   * verbatim copy of the original stylesheet), and Svelte's scoping would
   * make local rules win over it.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { patchSettings } from './settingsStore'
  import { invokeCached } from './invokeCache'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { onDestroy, onMount } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import InlineProgress from './components/InlineProgress.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import { once, isBusy, busyKeys } from './ui/once'
  import { deferDelete } from './ui/undo'

  let {
    onBack,
    onNavigate,
    onToast,
  }: {
    onBack?: () => void
    onNavigate?: (view: string, strip?: string) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  function toast(message: string, kind = 'info') {
    onToast?.(message, kind)
  }

  /** Port of `Models/VanillaVersion.cs`. */
  type VanillaVersion = {
    version: string
    update_id: string
    package_name: string
    channel: string
    size_bytes: number
    /** `"gdk"` for community-archive entries; `IsGdk` is `Source == "gdk"`. */
    source: string
    friendly_version: string
    download_url: string
    sha256: string
    /** Set by the backend; `reason` says why a build cannot be installed. */
    installable: boolean
    reason: string
    is_downloaded: boolean
    is_downloading: boolean
    is_switching: boolean
    is_active: boolean
    progress: number
    error_message: string
  }

  type WuVersion = Pick<
    VanillaVersion,
    | 'version'
    | 'update_id'
    | 'package_name'
    | 'channel'
    | 'size_bytes'
    | 'source'
    | 'friendly_version'
    | 'download_url'
    | 'sha256'
    | 'installable'
    | 'reason'
  >

  /** Port of `VanillaVersion.IsGdk`. */
  function isGdk(v: VanillaVersion): boolean {
    return v.source === 'gdk'
  }

  // Legacy Bedrock versions are all "1.x.y.z"; the newer calendar-based
  // scheme (e.g. "26.1") uses a non-1 major, so we prefix those with "v" to
  // match Mojang's own marketing naming. (`VanillaVersion.DisplayName`.)
  function displayName(v: VanillaVersion): string {
    const baseName = v.version.startsWith('1.') ? v.version : `v${v.version}`
    return v.channel === 'Preview' ? `${baseName} Preview` : baseName
  }

  /** Port of `VanillaVersion.SizeLabel`. */
  function sizeLabel(bytes: number): string {
    if (bytes >= 1_073_741_824) return `${(bytes / 1_073_741_824).toFixed(1)} GB`
    if (bytes >= 1_048_576) return `${(bytes / 1_048_576).toFixed(0)} MB`
    if (bytes > 0) return `${(bytes / 1024).toFixed(0)} KB`
    return ''
  }

  let mcVersionsList = $state<VanillaVersion[]>([])
  /** Installed build, for the GDK-cutoff note in the info popover. */
  let installedVersion = $state<{ installed: boolean; display_version: string }>({
    installed: false,
    display_version: '',
  })
  invoke<{ installed: boolean; display_version: string; is_preview: boolean }>(
    'installed_bedrock_version',
  )
    .then((v) => (installedVersion = v))
    .catch(() => {})

  /** Port of `mcvInfoOpen` - the About-versions popover. */
  let mcvInfoOpen = $state(false)

  let isLoadingMcVersions = $state(false)
  let mcVersionsError = $state('')
  let mcVersionsFilter = $state('')
  let mcVersionsChannel = $state('all')
  let mcOnlyInstallable = $state(true)

  /** Port of `FilteredMcVersions` (Home.razor.cs:101-121). */
  const filteredMcVersions = $derived.by(() => {
    let q = mcVersionsList
    // Builds already on disk stay visible so they can be switched or deleted.
    if (mcOnlyInstallable) q = q.filter((v) => v.installable || v.is_downloaded || v.is_active)
    if (mcVersionsChannel === 'release') q = q.filter((v) => v.channel !== 'Preview')
    else if (mcVersionsChannel === 'preview') q = q.filter((v) => v.channel === 'Preview')
    if (mcVersionsFilter.trim()) {
      const filter = mcVersionsFilter.trim().toLowerCase()
      q = q.filter((v) => v.version.toLowerCase().includes(filter))
    }
    return q
  })

  /** Installed = downloaded or active: a handful, shown as cover cards. */
  const installedList = $derived(filteredMcVersions.filter((v) => v.is_active || v.is_downloaded))
  const restList = $derived(filteredMcVersions.filter((v) => !v.is_active && !v.is_downloaded))

  const latestRelease = $derived(mcVersionsList.find((v) => v.installable && v.channel !== 'Preview'))
  const latestPreview = $derived(mcVersionsList.find((v) => v.installable && v.channel === 'Preview'))

  /** Cover tint by channel: release green, preview orange. */
  function channelTint(v: VanillaVersion): string {
    return v.channel === 'Preview' ? 'var(--orange)' : 'var(--green)'
  }
  /** Rows of `restList` rendered so far; grows by 100 per "Show more" click. */
  let restLimit = $state(100)
  /** Row key of the version whose delete is waiting for confirmation. */
  let confirmDeleteKey = $state('')

  function rowKey(v: VanillaVersion): string {
    return `${v.version}|${v.channel}`
  }

  /** Port of `LoadMcVersionsAsync` / `RefreshMcVersionsAsync`. */
  async function refreshMcVersionsAsync() {
    isLoadingMcVersions = true
    mcVersionsError = ''
    let active = ''
    try {
      const settings = await invoke<{ ActiveVanillaVersion?: string }>('get_settings')
      active = settings?.ActiveVanillaVersion ?? ''
    } catch {
      active = ''
    }
    try {
      // Cached briefly: the Windows Update list barely changes between opens.
      const versions = await invokeCached<WuVersion[]>('list_vanilla_bedrock_versions', undefined, 10 * 60 * 1000)
      const downloaded = new Set(await invoke<string[]>('installed_vanilla_bedrock_versions'))
      mcVersionsList = versions.map((v) => ({
        ...v,
        // A list cached by an older launcher has no `installable` field.
        installable: v.installable !== false,
        is_downloaded: downloaded.has(v.version),
        is_downloading: false,
        is_switching: false,
        is_active: v.version === active,
        progress: 0,
        error_message: '',
      }))
    } catch (e) {
      mcVersionsError = String(e)
    } finally {
      isLoadingMcVersions = false
    }
  }

  // ── Download progress ────────────────────────────────────────────────
  // The queue pushes `downloads-changed` (the port of
  // `DownloadService.Changed`) carrying the whole snapshot, so this listens
  // rather than polling. Each Bedrock job is labelled "Bedrock <version>".
  type DownloadEntry = { id: string; label: string; status: string; progress: number }

  let downloadEntries = $state<DownloadEntry[]>([])
  let unlistenDownloads: UnlistenFn | undefined

  function entryFor(v: VanillaVersion): DownloadEntry | undefined {
    return downloadEntries.find(
      (e) => e.label === `Bedrock ${v.version}` && (e.status === 'Downloading' || e.status === 'Queued'),
    )
  }

  let downloadsDisposed = false
  onMount(() => {
    listen<DownloadEntry[]>('downloads-changed', (e) => {
      downloadEntries = e.payload
    }).then((fn) => {
      // Destroyed before the listener resolved: release it now, don't leak it.
      if (downloadsDisposed) fn()
      else unlistenDownloads = fn
    })
  })
  onDestroy(() => {
    downloadsDisposed = true
    unlistenDownloads?.()
  })

  /** Port of `HandleMcVersionDownload`. */
  async function handleMcVersionDownload(v: VanillaVersion) {
    await once('vanilla-download:' + v.version, () => doMcVersionDownload(v))
  }
  async function doMcVersionDownload(v: VanillaVersion) {
    if (v.is_downloading) return
    v.is_downloading = true
    v.error_message = ''
    v.progress = 0
    try {
      await invoke('download_vanilla_bedrock_version', {
        version: {
          version: v.version,
          update_id: v.update_id,
          package_name: v.package_name,
          size_bytes: v.size_bytes,
          channel: v.channel,
          // Archive entries carry their URL and hash on the row; without
          // these the backend has nothing to download or verify against.
          source: v.source,
          friendly_version: v.friendly_version,
          download_url: v.download_url,
          sha256: v.sha256,
        },
      })
      v.is_downloaded = true
      toast(`Minecraft ${v.version} downloaded!`, 'success')
    } catch (e) {
      const message = String(e)
      if (/cancel/i.test(message)) toast(`Minecraft ${v.version} download cancelled.`, 'info')
      else v.error_message = message
    } finally {
      v.is_downloading = false
      v.progress = 0
    }
  }

  function cancelMcVersionDownload(v: VanillaVersion) {
    const entry = entryFor(v)
    if (entry) invoke('cancel_download', { id: entry.id }).catch(() => {})
  }

  /** Port of `HandleMcVersionSwitch`. */
  async function handleMcVersionSwitch(v: VanillaVersion) {
    await once('vanilla-switch', () => doMcVersionSwitch(v))
  }
  async function doMcVersionSwitch(v: VanillaVersion) {
    v.is_switching = true
    v.error_message = ''
    try {
      await invoke('switch_vanilla_bedrock_version', { version: v.version })
      await patchSettings({ ActiveVanillaVersion: v.version })
      for (const mv of mcVersionsList) mv.is_active = mv.version === v.version
      toast(`Switched to Minecraft ${v.version}!`, 'success')
    } catch (e) {
      v.error_message = String(e)
      toast(String(e), 'error')
    } finally {
      v.is_switching = false
    }
  }

  /** Port of `HandleMcVersionDelete`. */
  function handleMcVersionDelete(v: VanillaVersion) {
    confirmDeleteKey = ''
    const key = 'vanilla-delete:' + v.version
    if (isBusy(key) || !v.is_downloaded) return
    busyKeys.add(key)
    const release = () => busyKeys.delete(key)
    deferDelete({
      label: `Removed Minecraft ${v.version}`,
      hide: () => {
        v.is_downloaded = false
      },
      restore: () => {
        v.is_downloaded = true
        release()
      },
      commit: async () => {
        try {
          await invoke('delete_vanilla_bedrock_version', { version: v.version })
          if (v.is_active) for (const mv of mcVersionsList) mv.is_active = false
        } catch (e) {
          v.is_downloaded = true
          v.error_message = String(e)
          throw e
        } finally {
          release()
        }
      },
    })
  }

  refreshMcVersionsAsync()
</script>

{#snippet mcVersionActions(v: VanillaVersion)}
  {#if v.is_downloading}
    <InlineProgress progress={v.progress || (entryFor(v)?.progress ?? 0)} onCancel={() => cancelMcVersionDownload(v)} />
  {:else if v.is_switching}
    <div class="version-actions">
      <button type="button" class="lib-more" disabled aria-label="Switching" data-tooltip="Switching">
        <span class="spinner"></span>
      </button>
    </div>
  {:else if !v.is_downloaded && v.installable}
    <div class="version-actions">
      <button
        type="button"
        class="btn-sm"
        disabled={isBusy('vanilla-download:' + v.version)}
        onclick={() => handleMcVersionDownload(v)}
      >Download</button>
    </div>
  {:else if !v.is_downloaded}
    <span class="vv-sub vv-blocked">Not available</span>
  {:else}
    <div class="version-actions">
      {#if !v.is_active}
        <button
          type="button"
          class="btn-sm"
          disabled={isBusy('vanilla-switch')}
          onclick={() => handleMcVersionSwitch(v)}
        >Switch</button>
      {/if}
      <details class="more-menu">
        <summary class="lib-more" aria-label="More actions" data-tooltip="More actions"><svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.75"/><circle cx="12" cy="12" r="1.75"/><circle cx="19" cy="12" r="1.75"/></svg></summary>
        <div class="more-menu-list">
          {#if confirmDeleteKey === rowKey(v)}
            <button type="button" class="more-menu-item is-danger" onclick={() => handleMcVersionDelete(v)}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg>
              Confirm delete
            </button>
            <button type="button" class="more-menu-item" onclick={() => (confirmDeleteKey = '')}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg>
              Cancel
            </button>
          {:else}
            <button type="button" class="more-menu-item is-danger" onclick={() => (confirmDeleteKey = rowKey(v))}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/></svg>
              Delete
            </button>
          {/if}
        </div>
      </details>
    </div>
  {/if}
{/snippet}

{#snippet headerActions()}
    <div style="position:relative;">
      <button
        type="button"
        class="panel-icon-btn {mcvInfoOpen ? 'active' : ''}"
        onclick={() => (mcvInfoOpen = !mcvInfoOpen)}
        onmousedown={(e) => e.stopPropagation()}
        data-tooltip={t('tt.aboutVersions')}
        aria-label={t('tt.aboutVersions')}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/></svg>
      </button>
      {#if mcvInfoOpen}
        <div class="mcv-info-pop" role="presentation" onclick={(e) => e.stopPropagation()}>
          <p>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/></svg>
            Switch between Minecraft Bedrock versions. Sideloading a specific version
            requires <b>{t('x.developerMode')}</b>; the Microsoft Store option below does not.
          </p>
          <p class="mcv-info-pop-warn">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10.3 4.2L2.6 17.5A2 2 0 0 0 4.3 20.5h15.4a2 2 0 0 0 1.7-3L13.7 4.2a2 2 0 0 0-3.4 0z"/><path d="M12 10v4M12 17h.01"/></svg>
            Microsoft's own appx/Windows-Update channel stops at <b>1.21.120</b> — after
            the <b>GDK</b> move, newer builds
            ({installedVersion.installed ? `like your ${installedVersion.display_version}` : '1.26 / v26 and up'})
            were never published there. Glacier fills the gap with the
            <b>community GDK unpack archive</b>, which mirrors those builds pre-extracted;
            each download is checked against the archive's published SHA-256. Rows sourced
            that way are marked <b>GDK</b>. They're third-party mirrors, not a Microsoft
            endpoint — for a first-party install use
            <b>Install latest from Microsoft Store</b> below.
          </p>
        </div>
      {/if}
    </div>
    <button
      type="button"
      class="panel-icon-btn {isLoadingMcVersions ? 'spinning' : ''}"
      disabled={isLoadingMcVersions}
      onclick={refreshMcVersionsAsync}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.refresh')}
      aria-label={t('tt.refresh')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.4-5.7L20 8.6M20 4v4.6h-4.6"/></svg>
    </button>
{/snippet}
<PanelHeader title={t('panel.mcVersions')} subtitle="Bedrock Edition" {onBack} extraActions={headerActions} />



<SubTabs strip="versions-instances" active="versions" onNavigate={(k, s) => onNavigate?.(k, s)} />

<!-- ── Microsoft Store install (BedrockUpdater method) ──
     `InstallFromStoreAsync` is backed by `StoreInstallService`, which wraps
     WinRT's `AppInstallManager`
     (`Windows.ApplicationModel.Store.Preview.InstallControl`). The `windows`
     crate ships no bindings for that namespace — it is a restricted preview
     contract, and there is no
     `ApplicationModel_Store_Preview_InstallControl` feature to enable — so
     there is no honest way to drive an in-app install with real progress
     from Rust today. Both buttons render disabled and say so, rather than
     pretending to work or silently substituting a different behaviour (e.g.
     shelling out to a Store deep link, which installs without any of the
     progress reporting the original shows). See PARITY.md. -->
{#snippet versionRow(v: VanillaVersion)}
  <div class="vv-row {v.is_active ? 'is-active' : ''} {v.error_message ? 'error-row' : ''}">
    <img class="vv-logo" src="/images/mc-logo.png" alt="" loading="lazy" decoding="async" />
    <div class="vv-meta" title="Minecraft {displayName(v)}">
      <div class="vv-name-line">
        <strong class="vv-name">Minecraft {displayName(v)}</strong>
        <span class="vv-chan">{v.channel === 'Preview' ? t('x.preview') : t('x.release')}</span>
        {#if isGdk(v)}
          <span class="mcv-source-tag" data-tooltip={t('tt.communityGdkUnpackArchive')}>GDK</span>
        {/if}
        {#if v.is_active}
          <span class="vv-ok">{t('label.active')}</span>
        {:else if v.is_downloaded}
          <span class="vv-ok">Downloaded</span>
        {/if}
      </div>
      {#if v.error_message}
        <span class="vv-sub error-text">{v.error_message}</span>
      {:else if !v.installable && !v.is_downloaded}
        <span class="vv-sub">{v.reason}</span>
      {:else}
        <span class="vv-sub">{sizeLabel(v.size_bytes)}{v.is_downloaded ? ' · Ready' : ''}</span>
      {/if}
    </div>
    {@render mcVersionActions(v)}
  </div>
{/snippet}

<div class="vv-layout">
<div class="vv-main">
<div class="mcv-store-row">
  <div class="mcv-store-meta">
    <span class="mcv-store-title"
      ><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 3h8v8H3zM13 3h8v8h-8zM3 13h8v8H3zM13 13h8v8h-8z"/></svg>Install latest from Microsoft
      Store</span
    >
    <span class="mcv-store-sub">No Developer Mode required. Installs the current Release or Preview.</span>
  </div>
  <button
    type="button"
    class="vcs-btn"
    disabled
    data-tooltip={t('tt.unavailableNeedsWinrtAppinstallmanagerWhichHas')}
    onmousedown={(e) => e.stopPropagation()}>{t('x.release')}</button
  >
  <button
    type="button"
    class="vcs-btn vcs-btn-ghost"
    disabled
    data-tooltip={t('tt.unavailableNeedsWinrtAppinstallmanagerWhichHas')}
    onmousedown={(e) => e.stopPropagation()}>{t('x.preview')}</button
  >
</div>

<label class="panel-search-wrap vv-search">
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
  <input
    class="panel-search-input"
    placeholder={t('ph.filterMcVersions')}
    bind:value={mcVersionsFilter}
    onkeydown={(e) => e.stopPropagation()}
  />
</label>

<div class="mcv-channel-tabs">
  <button
    type="button"
    class="mcv-channel-tab {mcVersionsChannel === 'all' ? 'active' : ''}"
    aria-pressed={mcVersionsChannel === 'all'}
    onclick={() => (mcVersionsChannel = 'all')}
    onmousedown={(e) => e.stopPropagation()}>{t('x.all')}</button
  >
  <button
    type="button"
    class="mcv-channel-tab {mcVersionsChannel === 'release' ? 'active' : ''}"
    aria-pressed={mcVersionsChannel === 'release'}
    onclick={() => (mcVersionsChannel = 'release')}
    onmousedown={(e) => e.stopPropagation()}>{t('x.releases')}</button
  >
  <button
    type="button"
    class="mcv-channel-tab {mcVersionsChannel === 'preview' ? 'active' : ''}"
    aria-pressed={mcVersionsChannel === 'preview'}
    onclick={() => (mcVersionsChannel = 'preview')}
    onmousedown={(e) => e.stopPropagation()}>{t('x.previews')}</button
  >
  <label class="mcv-only">
    <input type="checkbox" bind:checked={mcOnlyInstallable} />
    Only installable
  </label>
</div>

<div class="panel-body vv-body">
  {#if isLoadingMcVersions}
    <ListSkeleton rows={6} />
  {:else if mcVersionsList.length === 0 && mcVersionsError}
    <div class="versions-loading versions-error">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10.3 4.2L2.6 17.5A2 2 0 0 0 4.3 20.5h15.4a2 2 0 0 0 1.7-3L13.7 4.2a2 2 0 0 0-3.4 0z"/><path d="M12 10v4M12 17h.01"/></svg>
      <span>{mcVersionsError}</span>
      <button type="button" class="btn-sm" style="margin-top:8px;" onclick={refreshMcVersionsAsync}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.4-5.7L20 8.6M20 4v4.6h-4.6"/></svg> {t('common.retry')}
      </button>
    </div>
  {:else if mcVersionsList.length === 0}
    <div class="versions-loading"><span class="version-sub">{t('x.noVersionsFound')}</span></div>
  {:else}
    {#if mcVersionsError && mcVersionsList.length > 0}
      <div class="cache-notice"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/></svg><span>{mcVersionsError}</span></div>
    {/if}

    {#if latestRelease || latestPreview}
      <section class="vv-card" aria-label="Latest versions">
        <div class="vv-card-head"><strong>Latest</strong></div>
        <div class="vv-latest">
          {#each [latestRelease, latestPreview] as lv, i (i)}
            {#if lv}
              <div class="vv-latest-tile">
                <img class="vv-logo" src="/images/mc-logo.png" alt="" loading="lazy" decoding="async" />
                <div class="vv-meta">
                  <span class="vv-kicker" style="color:{channelTint(lv)}">{lv.channel === 'Preview' ? 'Latest preview' : 'Latest release'}</span>
                  <strong class="vv-latest-ver">{lv.version}</strong>
                  <span class="vv-sub">{sizeLabel(lv.size_bytes)}</span>
                </div>
                {@render mcVersionActions(lv)}
              </div>
            {/if}
          {/each}
        </div>
      </section>
    {/if}

    {#if filteredMcVersions.length === 0}
      <div class="versions-loading"><span class="version-sub">{t('empty.noResultsFound')}</span></div>
    {/if}

    {#if installedList.length > 0}
      <h2 class="vv-h2">Installed ({installedList.length})</h2>
      <div class="vv-list">
        {#each installedList as v (rowKey(v))}
          {@render versionRow(v)}
        {/each}
      </div>
    {/if}

    {#if restList.length > 0}
      {#if installedList.length > 0}
        <h2 class="vv-h2">{t('x.allVersions')}</h2>
      {/if}
      <div class="vv-list">
        {#each restList.slice(0, restLimit) as v (rowKey(v))}
          {@render versionRow(v)}
        {/each}
      </div>
    {/if}
    {#if restList.length > restLimit}
      <div class="mcv-more">
        <button type="button" class="btn-sm" onclick={() => (restLimit += 100)}>
          Show more ({restList.length - restLimit} left)
        </button>
      </div>
    {/if}
  {/if}
</div>

</div>

<aside class="vv-aside" aria-label="Download source">
  <div class="vv-card">
    <div class="vv-aside-head"><strong>Download source</strong><span>Where versions come from</span></div>
    <div class="vv-sources" role="radiogroup" aria-label="Download source">
      <div class="vv-source on" role="radio" aria-checked="true">
        <span class="vv-dot"></span>
        <span class="vv-source-main"><strong>Windows Update</strong><span>Microsoft's own appx channel</span></span>
        <span class="vv-source-state">{mcVersionsList.some((v) => !isGdk(v)) ? 'Active' : isLoadingMcVersions ? '...' : 'None'}</span>
      </div>
      <div class="vv-source on" role="radio" aria-checked="true">
        <span class="vv-dot"></span>
        <span class="vv-source-main"><strong>Community GDK archive</strong><span>GDK builds, checked by SHA-256</span></span>
        <span class="vv-source-state">{mcVersionsList.some((v) => isGdk(v)) ? 'Active' : isLoadingMcVersions ? '...' : 'None'}</span>
      </div>
    </div>
    <span class="vv-sub">Every package is checked against its SHA-256 before install.</span>
  </div>
</aside>
</div>

<style>
  .vv-layout { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) 300px; gap: 16px; }
  .vv-main { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  .vv-aside { margin: 12px 24px 16px 0; min-width: 0; align-self: start; }
  .vv-aside-head { display: flex; flex-direction: column; gap: 4px; }
  .vv-aside-head strong { font-size: 14px; font-weight: 600; }
  .vv-aside-head span { font-size: 12px; color: var(--text-dim); }
  .vv-sources { display: flex; flex-direction: column; gap: 8px; }
  .vv-source { display: flex; align-items: center; gap: 12px; padding: 12px; border-radius: 10px; border: 1px solid var(--line); background: var(--bg-inset); }
  .vv-source.on { border-color: var(--accent); background: color-mix(in srgb, var(--accent) 12%, var(--bg-panel)); }
  .vv-dot { width: 8px; height: 8px; flex: none; border-radius: 999px; background: var(--green); }
  .vv-source-main { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .vv-source-main strong { font-size: 13px; font-weight: 600; }
  .vv-source-main span { font-size: 11px; color: var(--text-dim); }
  .vv-source-state { font-size: 12px; font-weight: 500; color: var(--green); }
  .mcv-store-row {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 12px 24px 0;
    padding: 12px 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    box-shadow: none;
  }
  .vv-search { order: 1; }
  .mcv-channel-tabs { order: 2; }
  .mcv-store-row { order: 3; }
  .vv-body { order: 4; }
  .mcv-store-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .mcv-store-title { display: flex; align-items: center; gap: 8px; font-size: 14px; font-weight: 600; }
  .mcv-store-sub { font-size: 12px; color: var(--text-dim); }
  .mcv-store-row .vcs-btn {
    flex: none;
    height: 36px;
    padding: 0 16px;
    border-radius: 10px;
    font-size: 12px;
    font-weight: 600;
    background: var(--bg-inset);
    border: 1px solid var(--line-strong);
  }
  .vv-search {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 44px;
    margin: 12px 24px 0;
    padding: 0 16px;
    border-radius: 10px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    color: var(--text-dim);
  }
  .vv-search:focus-within { border-color: var(--accent); }
  .vv-search svg { flex: none; }
  .vv-search .panel-search-input {
    flex: 1;
    min-width: 0;
    width: auto;
    padding: 0;
    border: 0;
    background: none;
    box-shadow: none;
    border-radius: 0;
    font-size: 14px;
  }
  .mcv-channel-tabs { display: flex; flex-wrap: wrap; gap: 8px; margin: 12px 24px 0; }
  .mcv-channel-tab {
    height: 32px;
    padding: 0 12px;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: transparent;
    color: var(--text-muted);
    font: 500 12px 'Plus Jakarta Sans', 'Segoe UI', sans-serif;
    cursor: pointer;
  }
  .mcv-channel-tab.active {
    background: color-mix(in srgb, var(--accent) 12%, var(--bg-panel));
    border-color: var(--accent);
    color: var(--text);
  }
  .mcv-only { display: flex; align-items: center; gap: 6px; margin-left: auto; font-size: 12px; color: var(--text-muted); cursor: pointer; }
  .mcv-only input { accent-color: var(--accent); margin: 0; }
  .vv-blocked { flex: none; }
  .vv-body { padding: 12px 24px 16px; gap: 12px; }
  .vv-card {
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .vv-card-head strong { font-size: 14px; font-weight: 600; }
  .vv-latest { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(280px, 100%), 1fr)); gap: 12px; }
  .vv-latest-tile {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px;
    border-radius: 12px;
    background: var(--bg-inset);
    min-width: 0;
  }
  .vv-kicker { font-size: 12px; }
  .vv-latest-ver { font-size: 18px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .vv-h2 { margin: 0; font-size: 14px; font-weight: 600; color: var(--text-muted); }
  .vv-list { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
  .vv-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 64px;
    padding: 8px 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    box-shadow: none;
  }
  .vv-row.is-active { border-color: var(--accent); }
  .vv-logo { width: 18px; height: 18px; flex: none; }
  .vv-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; font-variant-numeric: tabular-nums; }
  .vv-name-line { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; min-width: 0; }
  .vv-name { font-size: 14px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .vv-chan { font-size: 12px; color: var(--text-dim); }
  .vv-ok { font-size: 12px; color: var(--green); }
  .vv-sub { font-size: 12px; color: var(--text-dim); }
  .error-text { color: var(--red); }
  .mcv-more { display: flex; justify-content: center; padding: 12px 0; }
  .version-actions { display: flex; align-items: center; gap: 8px; flex: none; }
  .btn-sm {
    height: 36px;
    padding: 0 16px;
    border-radius: 10px;
    background: color-mix(in srgb, var(--accent) 12%, var(--bg-panel));
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
  }
  .btn-sm:hover { background: color-mix(in srgb, var(--accent) 22%, var(--bg-panel)); }
  .more-menu { position: relative; }
  .more-menu > summary { list-style: none; cursor: pointer; }
  .more-menu > summary::-webkit-details-marker { display: none; }
  .more-menu-list {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 10;
    min-width: 168px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 4px;
    border-radius: 10px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
  }
  .more-menu-item {
    height: 36px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text);
    font: 500 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif;
    text-align: left;
    cursor: pointer;
  }
  .more-menu-item:hover { background: var(--bg-item-hover); }
  .more-menu-item.is-danger { color: var(--red); }
</style>
