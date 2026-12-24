<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * Port of the "levimods" panel — Home.razor:2988-3101 with its code-behind in
   * Home.LeviLaminaMods.cs, backed by `Services/LeviLaminaModsService.cs`
   * (ported as `gl_clients::levilamina_mods`).
   *
   * Bedrock-side LeviLamina mod browser — distinct from the Java Fabric/Forge
   * panel (JavaModsView.svelte). `SearchAsync` filters the (cached) full
   * listing rather than hitting a search endpoint, so the debounced re-search
   * below reproduces the original's behaviour exactly: spinner, refetch,
   * filter.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { open } from '@tauri-apps/plugin-dialog'
  import { onDestroy, onMount } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import InlineProgress from './components/InlineProgress.svelte'
  import ViewModeToggle from './components/ViewModeToggle.svelte'
  import { loadViewMode, saveViewMode, type ViewMode } from './viewMode'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import { swr, peek, invalidate } from './ui/swr'
  import { once } from './ui/once'
  import { deferDelete } from './ui/undo'
  import Cover from './components/Cover.svelte'
  import Modal from './components/Modal.svelte'

  let {
    onBack,
    onToast,
    onOpenClients,
  }: {
    onBack?: () => void
    onToast?: (m: string, kind?: string) => void
    onOpenClients?: () => void
  } = $props()

  type LeviLaminaMod = {
    repo_owner: string
    repo_name: string
    name: string
    description: string
    avatar_url: string
    stars: number
    levilamina: string
    requires: string[]
    compatible: boolean | null
  }

  /** `null` until checked, so the install notice does not flash. */
  let loaderInstalled = $state<boolean | null>(null)

  let levModsQuery = $state('')
  let levModsSearching = $state(false)
  let levModsError = $state('')
  let levModsResults = $state<LeviLaminaMod[]>([])
  let levModsViewMode = $state<ViewMode>(loadViewMode('levilamina-mods'))
  function setLevModsViewMode(m: ViewMode) {
    levModsViewMode = m
    saveViewMode('levilamina-mods', m)
  }
  /**
   * Port of `levModsInstallingRepo` — the original keys this on `RepoName`
   * alone, not on owner/name, so two same-named repos from different owners
   * would both show progress. Kept as-is rather than "fixed".
   */
  let levModsInstallingRepo = $state('')
  type LevModStatus = 'enabled' | 'disabled' | 'missing'
  let levStatus = $state<Record<string, LevModStatus>>({})
  /** Key of the mod whose removal is waiting for a second click. */
  let confirmRemoveKey = $state('')
  /** Rows rendered so far; grows by 100 per "Show more" click. */
  let levModsLimit = $state(100)

  function key(m: LeviLaminaMod) {
    return `${m.repo_owner}/${m.repo_name}`
  }

  /** Flat neutral cover tile (no hue-per-name colour washes). */
  function modTint(_name: string): string {
    return 'var(--bg-raised)'
  }

  /** Port of `LevModsSearchAsync`. */
  const LEV_KEY = 'levilamina-mods-v5'
  function filterLev(all: LeviLaminaMod[]): LeviLaminaMod[] {
    const q = levModsQuery.trim().toLowerCase()
    return q
      ? all.filter(
          (m) => m.name.toLowerCase().includes(q) || m.description.toLowerCase().includes(q),
        )
      : all
  }

  /** Holds on to `list`, so a newer search cannot shift the answers onto other mods. */
  async function loadStatuses(list: LeviLaminaMod[]) {
    try {
      const statuses = await invoke<LevModStatus[]>('levilamina_mod_statuses', {
        repoNames: list.map((m) => m.repo_name),
      })
      list.forEach((m, i) => (levStatus[key(m)] = statuses[i]))
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  }

  async function levModsSearchAsync() {
    levModsSearching = true
    levModsError = ''
    levModsLimit = 100
    try {
      // Cached listing paints instantly (no skeleton) and is revalidated in the background.
      const cached = peek<LeviLaminaMod[]>(LEV_KEY)
      if (cached) {
        levModsResults = filterLev(cached)
        levModsSearching = false
      }
      const all = await swr<LeviLaminaMod[]>(LEV_KEY, () => invoke<LeviLaminaMod[]>('fetch_levilamina_mods'), {
        ttlMs: 60_000,
        onUpdate: (fresh) => {
          levModsResults = filterLev(fresh)
          loadStatuses(fresh)
        },
      })
      levModsResults = filterLev(all)
      await loadStatuses(all)
    } catch (e) {
      levModsError = String(e)
    } finally {
      levModsSearching = false
    }
  }

  /** Port of `DebouncedLevModsSearch` — 350ms, latest input wins. */
  let debounceTimer: ReturnType<typeof setTimeout> | undefined
  function onLevModsSearchInput(value: string) {
    levModsQuery = value
    if (debounceTimer) clearTimeout(debounceTimer)
    debounceTimer = setTimeout(levModsSearchAsync, 350)
  }

  /** Port of `HandleLevModInstall` — same toast texts. */
  async function handleLevModInstall(m: LeviLaminaMod) {
    if (levModsInstallingRepo) return
    await once('lev-install:' + key(m), async () => {
      levModsInstallingRepo = m.repo_name
      try {
        await invoke('download_levilamina_mod', {
          repoOwner: m.repo_owner,
          repoName: m.repo_name,
          modName: m.name,
        })
        levStatus[key(m)] = 'enabled'
        onToast?.(t('toast.nameInstalledExcl', { name: m.name }), 'success')
      } catch (e) {
        onToast?.(t('toast.installFailed', { error: String(e) }), 'error')
      } finally {
        levModsInstallingRepo = ''
      }
    })
  }

  /** Port of `HandleLevModDelete` — row flips to "not installed" at once; the files go after the Undo window. */
  function handleLevModDelete(m: LeviLaminaMod) {
    confirmRemoveKey = ''
    const before = levStatus[key(m)] ?? 'enabled'
    deferDelete({
      label: t('toast.nameRemoved', { name: m.name }),
      hide: () => {
        levStatus[key(m)] = 'missing'
      },
      restore: () => {
        levStatus[key(m)] = before
      },
      commit: async () => {
        await invoke('delete_levilamina_mod', { repoOwner: m.repo_owner, repoName: m.repo_name })
      },
    })
  }

  /** Enables or disables an installed mod without deleting its files. */
  async function handleLevModToggle(m: LeviLaminaMod) {
    const enable = levStatus[key(m)] !== 'enabled'
    try {
      await invoke('set_levilamina_mod_enabled', {
        repoOwner: m.repo_owner,
        repoName: m.repo_name,
        enabled: enable,
      })
      levStatus[key(m)] = enable ? 'enabled' : 'disabled'
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  }

  /** Installed mods the catalog has no row for, such as imported ones. */
  type LocalMod = { name: string; version: string | null; enabled: boolean; folder: string }
  let localMods = $state<LocalMod[]>([])
  /** Folders whose removal is still in its Undo window. */
  let removingLocal = $state<Record<string, boolean>>({})
  const shownLocal = $derived(
    localMods.filter(
      (m) => !removingLocal[m.folder] && m.name.toLowerCase().includes(levModsQuery.trim().toLowerCase()),
    ),
  )

  async function loadLocal() {
    try {
      localMods = await invoke<LocalMod[]>('list_local_levilamina_mods')
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  }

  async function toggleLocal(m: LocalMod) {
    await once('lev-local:' + m.folder, async () => {
      try {
        await invoke('set_local_levilamina_mod_enabled', { folder: m.folder, enabled: !m.enabled })
      } catch (e) {
        onToast?.(String(e), 'error')
      }
      await loadLocal()
    })
  }

  function removeLocal(m: LocalMod) {
    confirmRemoveKey = ''
    deferDelete({
      label: t('toast.nameRemoved', { name: m.name }),
      hide: () => {
        removingLocal[m.folder] = true
      },
      restore: () => {
        delete removingLocal[m.folder]
      },
      commit: async () => {
        await invoke('delete_local_levilamina_mod', { folder: m.folder, enabled: m.enabled })
        await loadLocal()
        delete removingLocal[m.folder]
      },
    })
  }

  /**
   * Live install progress, replacing the original's `levModsInstallProgress`
   * + `ThrottledProgress`. The queue entry is labelled with the mod's display
   * name, matching the C#'s `label: mod.Name`.
   */
  type QueueEntry = { id: string; label: string; status: string; progress: number }
  let queue = $state<QueueEntry[]>([])
  let unlisten: UnlistenFn | undefined
  let levDisposed = false

  function progressFor(m: LeviLaminaMod): number {
    return queue.find((e) => e.status === 'Downloading' && e.label === m.name)?.progress ?? 0
  }

  onMount(() => {
    listen<QueueEntry[]>('downloads-changed', (e) => {
      queue = e.payload
    }).then((fn) => {
      if (levDisposed) fn()
      else unlisten = fn
    })
  })
  onDestroy(() => {
    levDisposed = true
    if (debounceTimer) clearTimeout(debounceTimer)
    unlisten?.()
  })

  function requirement(m: LeviLaminaMod): string {
    const also = m.requires.length ? `. Also needs ${m.requires.join(', ')}` : ''
    const older = m.compatible === false ? 'Newest version needs' : 'Needs'
    return `${older} LeviLamina ${m.levilamina}${also}`
  }

  function checkLoader() {
    invoke<boolean>('levilamina_client_installed')
      .then((v) => (loaderInstalled = v))
      .catch(() => (loaderInstalled = false))
  }

  type LevVersion = {
    version: string
    published_at: string
    prerelease: boolean
    installed: boolean
    minecraft: string | null
  }

  let versions = $state<LevVersion[]>([])
  let versionsLoading = $state(true)
  let versionsError = $state('')
  let installedVersion = $state<string | null>(null)
  let pinned = $state(false)
  let chosenVersion = $state('')
  /** The release being downloaded: a tag, or 'newest'. */
  let loaderBusy = $state('')

  async function loadVersionStatus() {
    try {
      const status = await invoke<{ installed: string | null; pinned: boolean }>('levilamina_version_status')
      installedVersion = status.installed
      pinned = status.pinned
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  }

  async function loadVersions() {
    versionsLoading = true
    versionsError = ''
    try {
      versions = await invoke<LevVersion[]>('list_levilamina_versions')
      const current = versions.find((v) => v.installed) ?? versions.find((v) => !v.prerelease) ?? versions[0]
      chosenVersion = current?.version ?? ''
    } catch (e) {
      versionsError = String(e)
    } finally {
      versionsLoading = false
    }
  }

  function versionLabel(v: LevVersion): string {
    const parts = [v.version]
    if (v.minecraft) parts.push(`Minecraft ${v.minecraft}`)
    if (v.prerelease) parts.push('prerelease')
    if (v.installed) parts.push('installed')
    return parts.join(' · ')
  }

  const loaderProgress = $derived(
    queue.find((e) => e.status === 'Downloading' && e.label === 'LeviLamina')?.progress ?? 0,
  )

  /** `null` installs the newest release and follows updates again. */
  async function installLoader(version: string | null) {
    if (loaderBusy) return
    // Same key as the Clients page, so both never write the folder at once.
    await once('client-dl:levilamina', async () => {
      loaderBusy = version ?? 'newest'
      try {
        await invoke('download_levilamina_client', { version })
        onToast?.(t('toast.nameInstalledExcl', { name: version ? `LeviLamina ${version}` : 'LeviLamina' }), 'success')
      } catch (e) {
        onToast?.(t('toast.installFailed', { error: String(e) }), 'error')
      } finally {
        loaderBusy = ''
      }
      invalidate('client-uptodate:levilamina')
      // Which mods fit depends on the installed loader.
      invalidate(LEV_KEY)
      checkLoader()
      await loadVersionStatus()
      await loadVersions()
      await levModsSearchAsync()
      await loadLocal()
    })
  }

  let importOpen = $state(false)
  let importing = $state(false)

  async function importMod(folder: boolean) {
    if (importing) return
    // A pending removal would take a re-imported copy with it.
    if (Object.keys(removingLocal).length > 0) {
      onToast?.('Wait until the removed mod is gone, or undo it first.', 'info')
      return
    }
    importing = true
    try {
      const path = await open(
        folder
          ? { directory: true, multiple: false, title: 'Choose a LeviLamina mod folder' }
          : { multiple: false, filters: [{ name: 'LeviLamina mod', extensions: ['zip', 'mcmod'] }] },
      )
      if (typeof path !== 'string') return
      importOpen = false
      const done = await invoke<{ name: string; version: string | null; replaced: boolean }>(
        'import_levilamina_mod',
        { path },
      )
      const name = done.version ? `${done.name} ${done.version}` : done.name
      onToast?.(
        done.replaced ? `${name} imported. The old copy is in the Recycle Bin.` : `${name} imported.`,
        'success',
      )
      await loadStatuses(levModsResults)
      await loadLocal()
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      importing = false
    }
  }

  async function openModsFolder() {
    try {
      await invoke('open_levilamina_mods_folder')
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  }

  checkLoader()
  loadVersionStatus()
  loadVersions()

  // Port of `OpenLeviLaminaMods`: search once on open.
  levModsSearchAsync()
  loadLocal()
</script>

<style>
  .lev-layout { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) 288px; gap: 16px; }
  .lev-main { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
  .lev-aside { margin: 16px 24px 16px 0; display: flex; flex-direction: column; gap: 12px; align-self: start; min-width: 0; }
  .lev-aside-card { border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); padding: 16px; display: flex; flex-direction: column; gap: 8px; }
  .lev-aside-card strong { font-size: 13px; font-weight: 600; }
  .lev-aside-card p { margin: 0; color: var(--text-dim); font-size: 12px; line-height: 1.6; }
  .lev-aside-dl { display: flex; flex-direction: column; gap: 8px; }
  .lev-aside-name { font-size: 13px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .lev-search { height: 44px; margin: 16px 0 0 24px; padding: 0 16px; border-radius: 12px; background: var(--bg-panel); border: 1px solid var(--line-strong); display: flex; align-items: center; gap: 10px; }
  .lev-search .panel-search-input { flex: 1; min-width: 0; width: auto; padding: 0; border: 0; background: none; box-shadow: none; }
  .lev-body { padding: 12px 0 16px 24px; gap: 12px; }
  .lev-loader { margin: 16px 0 0 24px; padding: 12px 16px; border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); display: flex; flex-direction: column; gap: 8px; min-width: 0; }
  .lev-loader-row { display: flex; align-items: center; flex-wrap: wrap; gap: 12px; min-width: 0; }
  .lev-loader-title { flex: 1 1 160px; min-width: 0; display: flex; flex-direction: column; }
  .lev-loader-title strong { font-size: 14px; font-weight: 600; }
  .lev-loader-note { margin: 0; font-size: 12px; color: var(--text-dim); overflow-wrap: anywhere; }
  .lev-loader .setting-select { flex: 0 1 280px; min-width: 0; height: 36px; border-radius: 10px; }
  .lev-btn { height: 36px; padding: 0 14px; border-radius: 10px; font-size: 13px; font-weight: 600; }
  .lev-modal-text { margin: 0 0 12px; font-size: 13px; line-height: 1.5; color: var(--text-muted); }
  .lev-modal-actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 12px; }
  .lev-count { margin: 10px 0 0 24px; font-size: 12px; color: var(--text-dim); }
  .lev-install { height: 28px; padding: 0 12px; gap: 6px; background: var(--bg-inset); border: 1px solid color-mix(in srgb, var(--text) 10%, transparent); color: var(--text); box-shadow: none; }
  .lev-body .cv-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .cv-card { overflow: hidden; }
  .lev-list:not(.grid-view) { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .lev-list:not(.grid-view) { align-content: start; }
  .lev-card {
    margin: 0;
  }
  .lev-local { flex: none; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .lev-card.lev-local-card { flex-direction: row; align-items: center; }
  .lev-local-card .client-card-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .lev-avatar-wrap {
    width: 48px; height: 48px; flex: none; padding: 0;
    display: flex; align-items: center; justify-content: center;
    border-radius: 12px; background: var(--bg-raised);
    overflow: hidden;
  }
  .lev-avatar {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    border-radius: 0;
  }
  .lev-fallback-icon {
    color: var(--text-muted);
  }
  .lev-card, .cv-card {
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    box-shadow: none;
  }
  .lev-card { padding: 16px; display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .lev-card .client-card-name { font-size: 15px; }
  .lev-card .client-card-meta { gap: 4px; }
  .lev-card .client-card-actions { gap: 8px; }
  .cv-title, .client-card-name { font-size: 14px; font-weight: 600; color: var(--text); }
  .cv-sub, .client-card-sub { font-size: 12px; color: var(--text-dim); font-variant-numeric: tabular-nums; }
  .cv-desc, .client-card-desc { font-size: 13px; line-height: 1.5; color: var(--text-muted); }
  .lev-dim { font-size: 12px; color: var(--text-dim); font-variant-numeric: tabular-nums; letter-spacing: 0; }
  .lib-more {
    width: 36px;
    height: 36px;
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text-muted);
    border: 0;
    box-shadow: none;
  }
  .lib-more.is-danger { background: transparent; color: var(--text-dim); }
  .lev-more { padding: 16px 0; }
  .lev-name {
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .lev-sub {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .lev-dim {
    font-size: 11px;
    color: var(--text-dim);
  }
  .lev-error-block {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 20px;
    text-align: center;
  }
  .lev-inline-error {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 6px;
  }
  .lev-more {
    display: flex;
    justify-content: center;
    padding: 12px 0;
  }
  .lev-warn { color: var(--text); font-weight: 600; }
  .lev-need {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 8px;
    margin: 10px 0 0 24px;
    padding: 10px 14px;
    border-radius: 12px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    font-size: 12px;
  }
  @media (max-width: 900px) {
    .lev-layout { grid-template-columns: minmax(0, 1fr); }
    .lev-aside { display: none; }
    .lev-body { padding-right: 24px; }
    .lev-need, .lev-search, .lev-loader { margin-right: 24px; }
    .lev-body .cv-grid, .lev-local, .lev-list:not(.grid-view) { grid-template-columns: minmax(0, 1fr); }
  }
</style>

{#snippet headerActions()}
  <button
    type="button"
    class="panel-icon-btn {levModsSearching ? 'spinning' : ''}"
    disabled={levModsSearching}
    onclick={() => {
      levModsSearchAsync()
      loadLocal()
    }}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip={t('tt.refresh')}
    aria-label={t('tt.refresh')}
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-3-6.7M21 4v5h-5"/></svg>
  </button>
  <ViewModeToggle mode={levModsViewMode} onChange={setLevModsViewMode} />
{/snippet}
<PanelHeader title={t('panel.leviLaminaMods')} {onBack} extraActions={headerActions} />

{#snippet modActions(m: LeviLaminaMod)}
  {#if levModsInstallingRepo === m.repo_name}
    <InlineProgress progress={progressFor(m)} />
  {:else if (levStatus[key(m)] ?? 'missing') !== 'missing'}
    <button
      type="button"
      class="toggle {levStatus[key(m)] === 'enabled' ? 'on' : ''}"
      role="switch"
      aria-checked={levStatus[key(m)] === 'enabled'}
      data-tooltip={levStatus[key(m)] === 'enabled' ? t('tt.disable') : t('tt.enable')}
      aria-label={`${levStatus[key(m)] === 'enabled' ? t('tt.disable') : t('tt.enable')} ${m.name}`}
      onclick={() => handleLevModToggle(m)}
      onmousedown={(e) => e.stopPropagation()}
    ></button>
    {#if confirmRemoveKey === key(m)}
      <button
        type="button"
        class="lib-more is-danger"
        data-tooltip={t('tt.confirmDelete')}
        aria-label={t('tt.confirmDelete')}
        onclick={() => handleLevModDelete(m)}
        onmousedown={(e) => e.stopPropagation()}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg>
      </button>
    {:else}
      <button
        type="button"
        class="lib-more is-danger"
        data-tooltip={t('tt.remove')}
        aria-label={t('tt.remove')}
        onclick={() => (confirmRemoveKey = key(m))}
        onmousedown={(e) => e.stopPropagation()}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/></svg>
      </button>
    {/if}
  {:else}
    <button
      type="button"
      class="btn-sm btn-primary lev-install"
      disabled={loaderInstalled === false}
      data-tooltip={t('tt.install')}
      aria-label={t('tt.install')}
      onclick={() => handleLevModInstall(m)}
      onmousedown={(e) => e.stopPropagation()}
    >
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m-5-5l5 5 5-5M4 20h16"/></svg>
      Install
    </button>
  {/if}
{/snippet}

<div class="lev-layout">
<div class="lev-main">
<section class="lev-loader" aria-label="LeviLamina version">
  <div class="lev-loader-row">
    <div class="lev-loader-title">
      <strong>LeviLamina</strong>
      <span class="lev-loader-note">{installedVersion ? `Installed: ${installedVersion}` : 'Not installed'}</span>
    </div>
    <select
      class="setting-select"
      aria-label="LeviLamina version"
      bind:value={chosenVersion}
      disabled={versionsLoading || !!loaderBusy || versions.length === 0}
    >
      {#if versions.length === 0}
        <option value="">{versionsLoading ? 'Loading versions...' : 'No versions to show'}</option>
      {/if}
      {#each versions as v (v.version)}
        <option value={v.version}>{versionLabel(v)}</option>
      {/each}
    </select>
    {#if loaderBusy}
      <InlineProgress progress={loaderProgress} />
    {:else}
      <button
        type="button"
        class="btn-sm btn-primary lev-btn"
        disabled={!chosenVersion || chosenVersion === installedVersion}
        onclick={() => installLoader(chosenVersion)}
      >{chosenVersion && chosenVersion === installedVersion ? 'Installed' : 'Install'}</button>
    {/if}
    <button
      type="button"
      class="btn-sm lev-btn"
      disabled={importing || loaderInstalled === false}
      onclick={() => (importOpen = true)}
    >{importing ? 'Importing...' : 'Import mod'}</button>
  </div>
  {#if pinned}
    <div class="lev-loader-row">
      <p class="lev-loader-note">You picked this version, so updates leave it alone.</p>
      <button type="button" class="btn-sm lev-btn" disabled={!!loaderBusy} onclick={() => installLoader(null)}>Use the newest</button>
    </div>
  {/if}
  {#if versionsError}
    <div class="lev-loader-row">
      <p class="lev-loader-note">{versionsError}</p>
      <button type="button" class="btn-sm lev-btn" onclick={loadVersions}>{t('common.retry')}</button>
    </div>
  {/if}
</section>
<div class="panel-search-wrap lev-search">
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
  <input
    class="panel-search-input"
    aria-label={t('ph.searchLevilamina')}
    placeholder={t('ph.searchLevilamina')}
    value={levModsQuery}
    oninput={(e) => onLevModsSearchInput(e.currentTarget.value)}
    onkeydown={(e) => e.stopPropagation()}
  />
</div>
{#if loaderInstalled === false}
  <div class="lev-need" role="status">
    <span>Mods need LeviLamina. Install a version above or on the Clients page.</span>
    {#if onOpenClients}
      <button type="button" class="btn-sm btn-primary" onclick={onOpenClients}>Open Clients</button>
    {/if}
  </div>
{:else if loaderInstalled}
  <div class="lev-need" role="status">
    <span>Experimental: mods install, but the game may not load them yet.</span>
  </div>
{/if}
{#if levModsResults.length > 0 && !levModsSearching}
  <div class="lev-count">{levModsResults.length} mods from the LeviLamina catalog</div>
{/if}

<div class="panel-body lev-body">
  {#if shownLocal.length > 0}
    <span class="panel-section-label">Imported</span>
    <div class="lev-local">
      {#each shownLocal as m (m.folder)}
        <div class="client-card lev-card lev-local-card">
          <div class="client-card-meta" title={m.folder}>
            <span class="client-card-name lev-name">{m.name}</span>
            <span class="client-card-sub">{m.version ? `Version ${m.version}` : 'No version given'}</span>
          </div>
          <button
            type="button"
            class="toggle {m.enabled ? 'on' : ''}"
            role="switch"
            aria-checked={m.enabled}
            data-tooltip={m.enabled ? t('tt.disable') : t('tt.enable')}
            aria-label={`${m.enabled ? t('tt.disable') : t('tt.enable')} ${m.name}`}
            onclick={() => toggleLocal(m)}
            onmousedown={(e) => e.stopPropagation()}
          ></button>
          {#if confirmRemoveKey === 'local:' + m.folder}
            <button type="button" class="lib-more is-danger" data-tooltip={t('tt.confirmDelete')} aria-label={t('tt.confirmDelete')} onclick={() => removeLocal(m)} onmousedown={(e) => e.stopPropagation()}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg>
            </button>
          {:else}
            <button type="button" class="lib-more is-danger" data-tooltip={t('tt.remove')} aria-label={`${t('tt.remove')} ${m.name}`} onclick={() => (confirmRemoveKey = 'local:' + m.folder)} onmousedown={(e) => e.stopPropagation()}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/></svg>
            </button>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
  {#if levModsSearching}
    {#if levModsViewMode === 'grid'}
      <div class="cv-grid">
        {#each Array(6) as _, i (i)}
          <div class="cv-card is-skeleton">
            <div class="cv"></div>
            <div class="cv-body">
              <div class="skeleton-block skeleton-line"></div>
              <div class="skeleton-block skeleton-line skeleton-line-sm"></div>
            </div>
          </div>
        {/each}
      </div>
    {:else}
      <ListSkeleton rows={4} />
    {/if}
  {:else if levModsError && levModsResults.length === 0}
    <div class="lev-error-block">
      <span class="error-text"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 9v4M12 17h.01M10.3 3.9L1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/></svg> {levModsError}</span>
      <button
        class="btn-sm"
        onclick={levModsSearchAsync}
        onmousedown={(e) => e.stopPropagation()}
      >
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-3-6.7M21 4v5h-5"/></svg> {t('common.retry')}
      </button>
    </div>
  {:else if levModsResults.length === 0}
    <div class="empty-state">
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true"><path d="M3 7l9-4 9 4v10l-9 4-9-4zM3 7l9 4 9-4M12 11v10"/></svg>
      <span>{t('empty.noModsFound')}</span>
      <small>{t('empty.tryDifferentSearchTerm')}</small>
    </div>
  {:else}
    {#if levModsError}
      <span class="error-text lev-inline-error"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 9v4M12 17h.01M10.3 3.9L1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/></svg> {levModsError}</span>
    {/if}
    {#if levModsViewMode === 'grid'}
    <div class="cv-grid">
    {#each levModsResults.slice(0, levModsLimit) as m (key(m))}
      {@const tint = modTint(m.name)}
      <article class="cv-card" style="--cv-tint:{tint}">
        <Cover {tint} mark="/images/clients/levi-lamina.png" height={96} />
        <div class="cv-icon" aria-hidden="true">
          {#if m.avatar_url}
            <img src={m.avatar_url} loading="lazy" decoding="async" alt="" />
          {:else}
            <svg class="lev-fallback-icon" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true"><path d="M10 3h4v3a2 2 0 1 0 4 0V3h3v7h-3a2 2 0 1 0 0 4h3v7h-7v-3a2 2 0 1 0-4 0v3H3v-7h3a2 2 0 1 0 0-4H3V3z"/></svg>
          {/if}
        </div>
        <div class="cv-body">
          <div class="cv-title" title={m.name}>{m.name}</div>
          <div class="cv-sub">
            <span class="lev-dim"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z"/></svg> {m.stars}</span>
          </div>
          {#if m.description}
            <p class="cv-desc">{m.description}</p>
          {/if}
          <span class="lev-dim" class:lev-warn={m.compatible === false}>{requirement(m)}</span>
          <div class="cv-actions">
            {@render modActions(m)}
          </div>
        </div>
      </article>
    {/each}
    </div>
    {:else}
    <div class="version-list lev-list">
    {#each levModsResults.slice(0, levModsLimit) as m (key(m))}
      <div class="client-card lev-card">
        <div class="client-card-header">
          <div class="client-card-icon lev-avatar-wrap">
            {#if m.avatar_url}
              <img
                src={m.avatar_url}
                loading="lazy"
                decoding="async"
                class="lev-avatar"
                alt=""
              />
            {:else}
              <svg class="lev-fallback-icon" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true"><path d="M10 3h4v3a2 2 0 1 0 4 0V3h3v7h-3a2 2 0 1 0 0 4h3v7h-7v-3a2 2 0 1 0-4 0v3H3v-7h3a2 2 0 1 0 0-4H3V3z"/></svg>
            {/if}
          </div>
          <div class="client-card-meta" title={m.name}>
            <span class="client-card-name lev-name">{m.name}</span>
            <span class="client-card-sub lev-sub">
              <span class="lev-dim"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z"/></svg> {m.stars}</span>
            </span>
          </div>
          <div class="client-card-actions">
            {@render modActions(m)}
          </div>
        </div>
        {#if m.description}
          <p class="client-card-desc">{m.description}</p>
        {/if}
        <span class="lev-dim" class:lev-warn={m.compatible === false}>{requirement(m)}</span>
      </div>
    {/each}
    </div>
    {/if}
    {#if levModsResults.length > levModsLimit}
      <div class="lev-more">
        <button type="button" class="btn-sm" onclick={() => (levModsLimit += 100)}>
          Show more ({levModsResults.length - levModsLimit} left)
        </button>
      </div>
    {/if}
  {/if}
</div>
</div>

<aside class="lev-aside" aria-label="Downloads">
  {#if levModsInstallingRepo}
    {@const cur = levModsResults.find((m) => m.repo_name === levModsInstallingRepo)}
    <div class="lev-aside-card">
      <strong>Downloading</strong>
      <div class="lev-aside-dl">
        <span class="lev-aside-name">{cur ? cur.name : levModsInstallingRepo}</span>
        {#if cur}<InlineProgress progress={progressFor(cur)} />{/if}
      </div>
    </div>
  {/if}
  <div class="lev-aside-card">
    <strong>Removing a mod</strong>
    <p>The mod leaves the list at once. Its files are deleted when the undo window closes, so a mistake can still be reverted.</p>
  </div>
</aside>
</div>

<Modal open={importOpen} title="Import mod" onClose={() => (importOpen = false)}>
  <p class="lev-modal-text">
    A mod is a .zip file or a folder with a manifest.json. A .dll on its own cannot be loaded.
    Mods from outside the catalog are listed under Imported.
  </p>
  <div class="lev-modal-actions">
    <button type="button" class="btn-sm lev-btn" onclick={openModsFolder}>Open mods folder</button>
    <button type="button" class="btn-sm lev-btn" disabled={importing} onclick={() => importMod(true)}>Choose a folder</button>
    <button type="button" class="btn-sm btn-primary lev-btn" disabled={importing} onclick={() => importMod(false)}>Choose a zip</button>
  </div>
</Modal>
