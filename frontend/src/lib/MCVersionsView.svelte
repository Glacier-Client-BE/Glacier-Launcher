<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * 1:1 port of the `javaversions` panel - Home.razor:5018-5166, with its
   * code-behind in Home.Panels.cs (OpenJavaVersions:404, RefreshJavaVersionsAsync:414,
   * LoadJavaVersionsAsync:416, ToggleJavaSnapshots:438, ToggleJavaHistorical:445,
   * SetActiveJavaVersion:452, HandleJavaInstall:662, HandleJavaLaunch:698) plus
   * `FilteredJavaVersions` (Home.razor.cs:141) and `JavaVersion.TypeLabel`
   * (Models/JavaVersion.cs).
   *
   * The previous contents of this file were a loose re-imagining of the same
   * panel: it invented a four-way Releases/Snapshots/Old/All switcher, an
   * invented "New instance" action wired to `create_java_instance`, an
   * invented `.empty-state` block, and dropped the snapshot/beta toggles, the
   * refresh button, the Installed/Available sections, the active-version
   * marker and the bottom Java tab strip. All of that is replaced below by
   * the original markup.
   *
   * Not the Bedrock `mcversions` panel (Home.razor:4653) - that is
   * BedrockVanillaVersionsView.svelte.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { diffSettings, patchSettings } from './settingsStore'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { onDestroy, onMount, untrack } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import InlineProgress from './components/InlineProgress.svelte'
  import Spinner from './components/Spinner.svelte'
  import Cover from './components/Cover.svelte'
  import type { JavaVersion, LauncherSettings } from './settings'
  import { swr, invalidate } from './ui/swr'
  import { once } from './ui/once'

  const VERSIONS_KEY = 'java-versions'
  const VERSIONS_TTL = 60_000

  let {
    settings,
    onBack,
    onNavigate,
    onSaveSettings,
    onToast,
  }: {
    settings: LauncherSettings
    onBack?: () => void
    onNavigate?: (view: string) => void
    onSaveSettings?: (next: LauncherSettings) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  /**
   * `launch_java_version` launches a bare version id directly against the
   * shared versions pool (no instance's mods/saves attached) - mirrors
   * `JavaLauncherService.LaunchAsync(v.Id)`. Distinct from
   * `launch_java_instance`, which the Profile/Instances panel uses for an
   * instance-scoped launch.
   */

  let installingId = $state<string | null>(null)
  let installProgress = $state(0)
  let unlistenInstall: UnlistenFn | undefined

  let installDisposed = false
  onMount(() => {
    listen<{ version_id: string; stage: string; percent: number }>(
      'java-install-progress',
      (e) => {
        if (e.payload.version_id !== installingId) return
        installProgress = e.payload.percent / 100
      },
    ).then((fn) => {
      if (installDisposed) fn()
      else unlistenInstall = fn
    })
  })
  onDestroy(() => {
    installDisposed = true
    unlistenInstall?.()
  })

  function installJavaVersion(v: Row) {
    return once('java-install:' + v.id, async () => {
      if (installingId) return
      installingId = v.id
      installProgress = 0
      try {
        await invoke('install_java_version', { version: v })
        invalidate(VERSIONS_KEY)
        onToast?.(t('toast.minecraftIdInstalled', { id: v.id }), 'success')
        await loadJavaVersions()
      } catch (e) {
        onToast?.(String(e), 'error')
      } finally {
        installingId = null
      }
    })
  }

  let launchingId = $state<string | null>(null)

  /** Port of `JavaLauncherService.LaunchAsync(v.Id)` via `launch_java_version` -
   * a bare version launch with no instance's mods/saves attached. */
  function launchJavaVersion(v: Row) {
    return once('java-launch:' + v.id, async () => {
      if (launchingId) return
      launchingId = v.id
      try {
        await invoke('launch_java_version', { versionId: v.id })
        onToast?.(t('toast.launchingMinecraftId', { id: v.id }), 'success')
      } catch (e) {
        onToast?.(String(e), 'error')
      } finally {
        launchingId = null
      }
    })
  }

  type Row = JavaVersion & { is_active: boolean }

  let versionsList = $state<Row[]>([])
  let isLoading = $state(false)
  let loadError = $state('')
  let versionsFilter = $state('')

  // Mirrors of the two persisted settings. They are held locally as well
  // because the shell currently mounts this panel without an `onSaveSettings`
  // callback, so the prop object would not re-render on toggle.
  let showSnapshots = $state(untrack(() => settings?.JavaShowSnapshots) ?? false)
  let showHistorical = $state(untrack(() => settings?.JavaShowHistorical) ?? false)

  /** Port of `JavaVersion.TypeLabel`. */
  function typeLabel(type: string): string {
    switch (type) {
      case 'release':
        return 'Release'
      case 'snapshot':
        return 'Snapshot'
      case 'old_beta':
        return 'Beta'
      case 'old_alpha':
        return 'Alpha'
      default:
        return type
    }
  }

  /** "2026-06-16T…" -> "Jun 16, 2026". The raw ISO date wrapped onto a
   *  second line inside the narrow version cards. */
  function releaseDate(iso: string): string {
    if (!iso) return ''
    const d = new Date(iso)
    return Number.isNaN(d.getTime())
      ? iso.slice(0, 10)
      : d.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' })
  }

  /** Cover tint by release type: release green, snapshot orange, old/other dim. */
  function typeTint(type: string): string {
    if (type === 'release') return 'var(--green)'
    if (type === 'snapshot') return 'var(--orange)'
    return 'var(--text-dim)'
  }

  /** Port of `LoadJavaVersionsAsync`. */
  function toRows(list: JavaVersion[]): Row[] {
    const active = settings?.JavaActiveVersion ?? ''
    return list.map((v) => ({ ...v, is_active: v.is_active || v.id === active }))
  }

  async function loadJavaVersions(force: unknown = false) {
    isLoading = true
    loadError = ''
    try {
      // The list carries each version's installed flag, so keep the TTL short and
      // drop the cache after every install/refresh: stale installed-state is never shown after a mutation.
      if (force === true) invalidate(VERSIONS_KEY)
      const list = await swr<JavaVersion[]>(VERSIONS_KEY, () => invoke<JavaVersion[]>('list_java_versions'), {
        ttlMs: VERSIONS_TTL,
        onUpdate: (fresh) => {
          versionsList = toRows(fresh)
        },
      })
      versionsList = toRows(list)
    } catch (e) {
      loadError = String(e)
    } finally {
      isLoading = false
    }
  }

  /** Port of `RefreshJavaVersionsAsync`. */
  function refreshJavaVersions() {
    loadJavaVersions(true)
  }

  function persist(next: LauncherSettings) {
    if (onSaveSettings) onSaveSettings(next)
    else patchSettings(diffSettings(settings, next)).catch(() => {})
  }

  function versionWord(n: number): string {
    return n === 1 ? 'version' : 'versions'
  }

  /** Port of `ToggleJavaSnapshots`. */
  function toggleJavaSnapshots() {
    showSnapshots = !showSnapshots
    if (settings) persist({ ...settings, JavaShowSnapshots: showSnapshots })
  }

  /** Port of `ToggleJavaHistorical`. */
  function toggleJavaHistorical() {
    showHistorical = !showHistorical
    if (settings) persist({ ...settings, JavaShowHistorical: showHistorical })
  }

  /** Port of `SetActiveJavaVersion`. */
  function setActiveJavaVersion(v: Row) {
    for (const jv of versionsList) jv.is_active = false
    v.is_active = true
    if (settings) persist({ ...settings, JavaActiveVersion: v.id })
    onToast?.(t('toast.defaultJavaVersion', { id: v.id }), 'success')
  }

  /** Port of `FilteredJavaVersions` (Home.razor.cs:141). */
  const filtered = $derived.by(() => {
    let q = versionsList
    if (!showSnapshots) q = q.filter((v) => v.type !== 'snapshot')
    if (!showHistorical) q = q.filter((v) => v.type !== 'old_beta' && v.type !== 'old_alpha')
    const filter = versionsFilter.trim()
    if (filter) {
      const needle = filter.toLowerCase()
      q = q.filter((v) => v.id.toLowerCase().includes(needle))
    }
    return q
  })

  const installed = $derived(filtered.filter((v) => v.is_installed))
  const others = $derived(filtered.filter((v) => !v.is_installed))

  /** The "Available" list renders 100 rows at a time; "Show more" adds 100. */
  let othersLimit = $state(100)
  $effect(() => {
    void `${versionsFilter}|${showSnapshots}|${showHistorical}`
    untrack(() => {
      othersLimit = 100
    })
  })
  const othersShown = $derived(others.slice(0, othersLimit))

  /** Release notes keyed `java:<id>`, from the cached changelog file. */
  let releaseNotes = $state<Record<string, string>>({})
  let expandedNotes = $state<Set<string>>(new Set())

  function toggleNotes(id: string) {
    const next = new Set(expandedNotes)
    if (next.has(id)) next.delete(id)
    else next.add(id)
    expandedNotes = next
  }

  /** Notes are optional, so a failed lookup just leaves the map empty. */
  async function loadReleaseNotes() {
    try {
      releaseNotes = await invoke<Record<string, string>>('list_version_release_notes')
    } catch {
      releaseNotes = {}
    }
  }

  loadJavaVersions()
  loadReleaseNotes()
</script>

<style>
  .version-notes-toggle {
    align-self: flex-start;
    margin-top: 6px;
  }
  .notes-chevron {
    display: inline-block;
    transition: transform 150ms ease;
  }
  .notes-chevron.open {
    transform: rotate(180deg);
  }
  .version-notes {
    margin: 6px 0 0;
    padding: 8px 10px;
    max-height: 180px;
    overflow: auto;
    white-space: pre-wrap;
    font-size: 12px;
    border-radius: 6px;
    background: var(--surface-2, rgba(255, 255, 255, 0.04));
  }
  .java-logo {
    width: 18px;
    height: 18px;
    object-fit: contain;
  }
  .client-card-meta {
    min-width: 0;
  }
  .client-card-name,
  .client-card-sub {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .java-warn {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--warn-text);
  }
  .panel-section-label {
    display: block;
    margin: 8px 0 0;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .panel-search-wrap { height: 44px; display: flex; align-items: center; border-radius: 12px; background: var(--bg-panel); border: 1px solid var(--line-strong); }
  .panel-search-wrap > svg { position: absolute; left: 14px; top: 50%; transform: translateY(-50%); color: var(--text-dim); pointer-events: none; }
  .panel-search-wrap .panel-search-input { height: 100%; padding-left: 42px; background: transparent; border: 0; }
  .cv-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
    flex: none;
  }
  .cv-card {
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    box-shadow: none;
  }
  .cv-card.is-active {
    background: color-mix(in srgb, var(--accent) 8%, transparent);
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  }
  .cv-layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 290px;
    gap: 16px;
    align-items: start;
  }
  /* Available list: one flat panel with divided rows (mockup), not stacked tiles. */
  .cv-main .client-card-cols {
    display: flex;
    flex-direction: column;
    gap: 0;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    overflow: hidden;
  }
  .cv-main .client-card {
    width: 100%;
    max-width: none;
    justify-self: stretch;
    align-self: stretch;
    flex-direction: row;
    align-items: center;
    gap: 12px;
    padding: 8px 14px;
    min-height: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
  }
  .cv-main .client-card + .client-card {
    border-top: 1px solid var(--line);
  }
  .cv-main .client-card-header {
    flex: 1;
    min-width: 0;
  }
  .cv-main .client-card-actions {
    margin-left: auto;
  }
  .cv-main {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .cv-aside {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .cv-panel {
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .cv-panel .panel-section-label {
    margin: 0;
  }
  .cv-default {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .cv-default-icon {
    width: 44px;
    height: 44px;
    border-radius: 12px;
    flex: none;
    background: var(--bg-raised);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .cv-default-icon img {
    width: 28px;
    height: 28px;
    object-fit: contain;
  }
  .cv-default-meta {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .cv-fact {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 40px;
    font-size: 13px;
    color: var(--text-muted);
    border-bottom: 1px solid var(--line-strong);
  }
  .cv-fact:last-child {
    border-bottom: 0;
  }
  .cv-fact-val {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
    font-variant-numeric: tabular-nums;
  }
  @media (max-width: 760px) {
    .cv-layout {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .cv-cover {
    position: relative;
    height: 84px;
    flex: none;
    background: var(--bg-raised);
    display: flex;
    align-items: flex-end;
    padding: 10px 12px;
    box-sizing: border-box;
  }
  .cv-mark {
    position: absolute;
    right: 8px;
    top: 8px;
    width: 56px;
    height: 56px;
    object-fit: contain;
    opacity: 0.9;
  }
  .cv-pill {
    position: relative;
    height: 22px;
    padding: 0 9px;
    border-radius: 999px;
    background: var(--bg);
    color: var(--text);
    font-size: 11px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
  }
  .cv-body {
    padding: 12px 16px 14px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
    min-width: 0;
  }
  .cv-title {
    font-size: 16px;
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cv-sub {
    font-size: 12px;
    color: var(--text-dim);
  }
  .cv-desc {
    font-size: 12px;
    color: var(--text-dim);
    min-height: 32px;
    line-height: 1.35;
  }
  .cv-actions {
    margin-top: auto;
    padding-top: 8px;
    display: flex;
    gap: 6px;
  }
  .cv-actions .vcs-btn:not(.vcs-btn-ghost) {
    flex: 1;
  }
  .vcs-btn {
    height: 34px;
    padding: 0 14px;
    border: 0;
    border-radius: 10px;
    background: var(--line);
    color: var(--text);
    font: 600 12px var(--font-body);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    cursor: pointer;
    box-shadow: none;
  }
  .vcs-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .cv-card.is-active .cv-actions .vcs-btn:not(.vcs-btn-ghost) {
    background: var(--accent);
    color: var(--on-accent);
  }
  .cv-actions .vcs-btn-ghost {
    width: 36px;
    padding: 0;
  }
  .client-card-cols {
    flex: none;
    display: flex;
    flex-direction: column;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .client-card {
    background: none;
    border: 0;
    border-bottom: 1px solid var(--line-strong);
    border-radius: 0;
    box-shadow: none;
  }
  .client-card:last-child {
    border-bottom: 0;
  }
  .client-card-header {
    display: flex;
    align-items: center;
    gap: 16px;
    min-height: 60px;
    padding: 12px 16px;
    box-sizing: border-box;
  }
  .client-card-icon {
    width: 36px;
    height: 36px;
    flex: none;
    border-radius: 10px;
    background: var(--bg-raised);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .client-card-name {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .client-card-sub {
    font-size: 12px;
    color: var(--text-dim);
    margin-top: 2px;
  }
  .client-card-header .client-card-meta {
    flex: 1;
  }
  .cv-aside-warn {
    border-radius: 16px;
    background: rgba(250, 166, 26, 0.08);
    border: 1px solid rgba(250, 166, 26, 0.25);
    padding: 16px;
    display: flex;
    gap: 12px;
    color: var(--warn-text);
    font-size: 12px;
    line-height: 1.45;
  }
  .cv-aside-warn svg {
    flex: none;
    margin-top: 1px;
  }
  .cv-aside-warn span {
    color: var(--text);
  }
  .cv-name-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .cv-badge {
    padding: 1px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    flex: none;
  }
  .cv-badge.snap {
    background: var(--orange-bg);
    color: var(--warn-text);
  }
  .cv-badge.hist {
    background: rgba(154, 161, 184, 0.15);
    color: var(--text-muted);
  }
  .client-card-icon .java-logo {
    width: 24px;
    height: 24px;
  }
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 32px 16px;
    color: var(--text-dim);
  }
  @media (max-width: 900px) {
    .cv-grid {
      grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    }
  }
</style>

<PanelHeader title={t('panel.versions')} {onBack}>
  {#snippet extraActions()}
    <button
      type="button"
      class="panel-icon-btn {showSnapshots ? 'active' : ''}"
      onclick={toggleJavaSnapshots}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={showSnapshots ? 'Hide snapshots' : 'Show snapshots'}
      aria-label={showSnapshots ? 'Hide snapshots' : 'Show snapshots'}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 3h6M10 3v6l-5 9a2 2 0 0 0 1.8 3h10.4A2 2 0 0 0 19 18l-5-9V3"/></svg>
    </button>
    <button
      type="button"
      class="panel-icon-btn {showHistorical ? 'active' : ''}"
      onclick={toggleJavaHistorical}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={showHistorical ? 'Hide beta/alpha' : 'Show beta/alpha'}
      aria-label={showHistorical ? 'Hide beta/alpha' : 'Show beta/alpha'}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2"/></svg>
    </button>
    <button
      type="button"
      class="panel-icon-btn {isLoading ? 'spinning' : ''}"
      disabled={isLoading}
      onclick={refreshJavaVersions}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.refresh')}
      aria-label={t('tt.refresh')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg>
    </button>
  {/snippet}
</PanelHeader>

<!-- Java's counterpart to Bedrock's Versions/Instances cross-nav — Java
     instance management used to live buried in a local tab inside Profile,
     with no link back to this panel at all. -->
<SubTabs strip="versions-instances" active="versions" onNavigate={(k) => onNavigate?.(k)} />

<div class="panel-search-wrap">
  <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
  <input
    class="panel-search-input"
    aria-label={t('ph.filterJavaVersions')}
    placeholder={t('ph.filterJavaVersions')}
    bind:value={versionsFilter}
    onkeydown={(e) => e.stopPropagation()}
  />
</div>

{#snippet releaseNotesBlock(id: string)}
  {#if releaseNotes[`java:${id}`]}
    <button
      type="button"
      class="vcs-btn vcs-btn-ghost version-notes-toggle"
      aria-expanded={expandedNotes.has(id)}
      onclick={() => toggleNotes(id)}
      onmousedown={(e) => e.stopPropagation()}
    >
      <i class="fa-solid fa-chevron-down notes-chevron {expandedNotes.has(id) ? 'open' : ''}"></i>
      <span>&nbsp;Release notes</span>
    </button>
    {#if expandedNotes.has(id)}
      <pre class="version-notes">{releaseNotes[`java:${id}`]}</pre>
    {/if}
  {/if}
{/snippet}

<div class="panel-body">
  {#if isLoading && versionsList.length === 0}
    <ListSkeleton rows={6} />
  {:else if versionsList.length === 0 && loadError}
    <div class="versions-loading versions-error">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v5M12 18h.01"/></svg>
      <span>{loadError}</span>
      <button class="btn-sm" onclick={refreshJavaVersions}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg> {t('common.retry')}
      </button>
    </div>
  {:else}
    <div class="cv-layout">
    <div class="cv-main">
    {#if loadError && versionsList.length > 0}
      <div class="cache-notice"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/></svg><span>{loadError}</span></div>
    {/if}

    {#if installed.length > 0}
      <span class="panel-section-label">Installed · {installed.length}</span>
      <div class="cv-grid">
      {#each installed as v (v.id)}
        {@const tint = typeTint(v.type)}
        {@const dateLabel = releaseDate(v.release_time)}
        <article class="cv-card {v.is_active ? 'is-active' : ''}" style="--cv-tint:{tint}">
          <div class="cv-cover">
            {#if v.is_active}<span class="cv-pill">{t('label.active')}</span>{/if}
            <img class="cv-mark" src="/images/mc-java-logo.png" alt="" loading="lazy" decoding="async" />
          </div>
          <div class="cv-body">
            <div class="cv-title" title={`Minecraft ${v.id}`}>Minecraft {v.id}</div>
            <div class="cv-sub">{typeLabel(v.type)}{dateLabel ? ` · ${dateLabel}` : ''}</div>
            {#if v.has_jar}
              <div class="cv-desc">{t('x.readyToLaunch')}</div>
            {:else}
              <div class="cv-desc java-warn">
                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v5M12 18h.01"/></svg> Profile present but jar missing, open in official launcher once
              </div>
            {/if}
            <div class="cv-actions">
              <button
                class="vcs-btn vcs-btn-ghost"
                onclick={() => setActiveJavaVersion(v)}
                onmousedown={(e) => e.stopPropagation()}
                data-tooltip={t('tt.setAsDefault')}
                aria-label={t('tt.setAsDefault')}
              >
                <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 4h6l-1 6 3 3H7l3-3-1-6zM12 13v8"/></svg>
              </button>
              <button
                class="vcs-btn"
                disabled={!v.has_jar || launchingId === v.id}
                onclick={() => launchJavaVersion(v)}
                onmousedown={(e) => e.stopPropagation()}
              >
                {#if launchingId === v.id}<Spinner size={12} />{:else}<svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 5l12 7-12 7z"/></svg>{/if}<span>&nbsp;{launchingId === v.id ? 'Launching…' : 'Launch'}</span>
              </button>
            </div>
          </div>
          {@render releaseNotesBlock(v.id)}
        </article>
      {/each}
      </div>
    {/if}

    {#if others.length > 0}
      <span class="panel-section-label">Available · {others.length}</span>
      <div class="client-card-cols">
      {#each othersShown as v (v.id)}
        <div class="client-card">
          <div class="client-card-header">
            <div class="client-card-icon latite-icon"><img class="chip-icon java-logo" src="images/mc-java-logo.png" alt=""></div>
            <div class="client-card-meta">
              <span class="cv-name-row">
                <span class="client-card-name" title={`Minecraft ${v.id}`}>Minecraft {v.id}</span>
                {#if v.type === 'snapshot'}<span class="cv-badge snap">Snapshot</span>{:else if v.type === 'old_beta' || v.type === 'old_alpha'}<span class="cv-badge hist">{typeLabel(v.type)}</span>{/if}
              </span>
              <span class="client-card-sub" title={v.release_time ? v.release_time.slice(0, 10) : ''}
                >{typeLabel(v.type)}{releaseDate(v.release_time) ? ` · ${releaseDate(v.release_time)}` : ''}</span
              >
            </div>
            <div class="client-card-actions">
              {#if installingId === v.id}
                <InlineProgress progress={installProgress} showSpinner={false} />
              {:else}
                <button
                  class="vcs-btn"
                  disabled={installingId !== null}
                  onclick={() => installJavaVersion(v)}
                  onmousedown={(e) => e.stopPropagation()}
                  data-tooltip={t('tt.install')}
                >
                  <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m-5-5l5 5 5-5M4 20h16"/></svg>Install
                </button>
              {/if}
            </div>
          </div>
          {@render releaseNotesBlock(v.id)}
        </div>
      {/each}
      </div>
      {#if others.length > othersShown.length}
        <button type="button" class="btn-sm" onclick={() => (othersLimit += 100)}>
          Show more ({others.length - othersShown.length} left)
        </button>
      {/if}
    {/if}

    {#if installed.length === 0 && others.length === 0}
      <div class="empty-state">
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
        <span>{t('empty.noResultsFound')}</span>
        <small>Try a different filter or toggle snapshots and beta versions</small>
      </div>
    {/if}
    </div>

    <aside class="cv-aside">
      <div class="cv-panel">
        <span class="panel-section-label">Default</span>
        {#each versionsList.filter((v) => v.is_active) as d (d.id)}
          <div class="cv-default">
            <span class="cv-default-icon"><img src="/images/mc-java-logo.png" alt="" class="java-logo" /></span>
            <div class="cv-default-meta">
              <strong class="cv-title">Minecraft {d.id}</strong>
              <span class="cv-sub">Used when you launch without an instance</span>
            </div>
          </div>
        {:else}
          <span class="cv-sub">No default set</span>
        {/each}
      </div>

      <div class="cv-panel">
        <span class="panel-section-label">Details</span>
        <div class="cv-fact"><span>Snapshots</span><span class="cv-fact-val">{showSnapshots ? 'Shown' : 'Hidden'}</span></div>
        <div class="cv-fact"><span>Beta and alpha</span><span class="cv-fact-val">{showHistorical ? 'Shown' : 'Hidden'}</span></div>
        <div class="cv-fact"><span>Installed</span><span class="cv-fact-val">{versionsList.filter((v) => v.is_installed).length} {versionWord(versionsList.filter((v) => v.is_installed).length)}</span></div>
        <div class="cv-fact"><span>Ready to launch</span><span class="cv-fact-val">{versionsList.filter((v) => v.has_jar).length} {versionWord(versionsList.filter((v) => v.has_jar).length)}</span></div>
      </div>

      {#if installed.some((v) => !v.has_jar)}
        {@const missing = installed.find((v) => !v.has_jar)}
        <div class="cv-aside-warn">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v5M12 18h.01"/></svg>
          <span>Minecraft {missing?.id} has a profile but no jar. Open it once in the official launcher to finish the download</span>
        </div>
      {/if}
    </aside>
    </div>
  {/if}
</div>

