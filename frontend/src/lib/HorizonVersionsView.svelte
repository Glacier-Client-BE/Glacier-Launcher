<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { onMount, onDestroy, untrack } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import InlineProgress from './components/InlineProgress.svelte'
  import Spinner from './components/Spinner.svelte'
  import { horizonSelection } from './horizon/selection.svelte'
  import { horizonGame, loadHorizonGame } from './horizon/gameVersion.svelte'
  import './horizon/horizon.css'

  /**
   * Horizon's Versions panel, laid out like Java's MC Versions: the builds on
   * this PC as cover cards (Launch, play this one, remove, patch notes) and
   * the published builds as small cards with Install. Horizon
   * (horizon-rust/horizon) is the native Rust rewrite of Minecraft Java.
   */
  let {
    onBack,
    onNavigate,
    onToast = () => {},
  }: {
    onBack?: () => void
    onNavigate?: (view: string) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  const TINT = 'hsl(270 55% 55%)'
  const MARK = '/images/clients/horizon.svg'

  type HorizonBuild = {
    id: string
    name: string
    zipSha256: string
    installedAt: number
    publishedAt: string
    notes: string
    playable: boolean
  }
  type HorizonLatest = {
    name: string
    publishedAt: string
    notes: string
    zipSha256: string
    updateAvailable: boolean
  }
  type HorizonOfficialNotes = { name: string; notes: string }
  type HorizonStatus = {
    installed: boolean
    officialBuild: string | null
    officialNotes: HorizonOfficialNotes | null
    officialNotesError: string | null
    /** Every build the Horizon launcher keeps, newest first. */
    officialBuilds: { id: string; playable: boolean; launcherSelected: boolean }[]
    /** The build picked here; null follows the Horizon launcher's choice. */
    officialChoice: string | null
    current: HorizonBuild | null
    previous: HorizonBuild | null
    canRollback: boolean
    installedBuilds: HorizonBuild[]
    /** The build the player picked to play; null follows the newest install. */
    selectedBuild: string | null
    latest: HorizonLatest | null
    latestError: string | null
    stateError: string | null
    busy: boolean
    running: boolean
    repoUrl: string
    websiteUrl: string
  }
  type QueueEntry = { label: string; status: string; progress: number }
  type ReleaseOption = { tag: string; name: string; publishedAt: string; installedId: string | null }

  let horizon = $state<HorizonStatus | null>(null)
  let horizonLoading = $state(false)
  /** Set while an install, update or uninstall is in flight. */
  let horizonWorking = $state(false)
  let horizonStage = $state('')
  let horizonStageProgress = $state(0)
  let launching = $state(false)
  let queue = $state<QueueEntry[]>([])
  let notesFor = $state<string | null>(null)

  let releases = $state<ReleaseOption[]>([])
  let releasesError = $state('')
  let releasesLimit = $state(12)
  /** The tag, or build id, of the version being installed, played or removed. */
  let versionBusy = $state('')

  const downloadProgress = $derived(
    queue.find((e) => e.label === 'Horizon' && e.status === 'Downloading')?.progress ?? 0,
  )
  const busy = $derived(horizonWorking || !!horizon?.busy)
  const running = $derived(!!horizon?.running || launching)
  const locked = $derived(busy || running || versionBusy !== '')
  const playingId = $derived(horizon?.selectedBuild ?? horizon?.current?.id ?? null)
  const available = $derived(releases.filter((r) => !r.installedId))
  const availableShown = $derived(available.slice(0, releasesLimit))

  function dateLabel(iso: string | number | null | undefined): string {
    if (!iso) return ''
    const d = new Date(typeof iso === 'number' ? iso * 1000 : iso)
    return Number.isNaN(d.getTime()) ? '' : d.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' })
  }

  async function loadHorizon() {
    horizonLoading = true
    try {
      horizon = await invoke<HorizonStatus>('horizon_status')
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      horizonLoading = false
    }
  }

  async function loadReleases() {
    try {
      releases = await invoke<ReleaseOption[]>('horizon_releases')
      releasesError = ''
    } catch (e) {
      releasesError = String(e)
    }
  }

  // Installing, switching or removing a build can change the game version.
  $effect(() => {
    void horizon
    untrack(() => void loadHorizonGame())
  })

  function refresh() {
    void loadHorizon()
    void loadReleases()
  }

  async function launch() {
    if (busy || running) return
    launching = true
    try {
      await invoke<number>('horizon_launch', { instance: horizonSelection.id || null })
      onToast('Horizon is starting…', 'success')
      await loadHorizon()
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      launching = false
    }
  }

  async function installRelease(release: ReleaseOption) {
    if (locked) return
    versionBusy = release.tag
    horizonWorking = true
    horizonStage = ''
    horizonStageProgress = 0
    try {
      horizon = await invoke<HorizonStatus>('horizon_install_release', { tag: release.tag })
      onToast(`${release.name} is installed and plays now`, 'success')
      await loadReleases()
    } catch (e) {
      onToast(String(e), 'error')
      await loadHorizon()
    } finally {
      horizonWorking = false
      versionBusy = ''
    }
  }

  /** Plays one installed build, or `null` to follow the newest install. */
  async function playBuild(id: string | null) {
    if (locked) return
    versionBusy = id ?? 'newest'
    try {
      horizon = await invoke<HorizonStatus>('horizon_select_build', { id })
      onToast(id ? 'That build plays now' : 'Playing the newest installed build', 'success')
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      versionBusy = ''
    }
  }

  async function removeBuild(build: HorizonBuild) {
    if (locked) return
    if (!window.confirm(`Remove ${build.name} from disk? Your worlds and options are kept.`)) return
    versionBusy = build.id
    try {
      await invoke('horizon_remove_build', { id: build.id })
      onToast(`${build.name} removed`, 'info')
      await loadHorizon()
      await loadReleases()
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      versionBusy = ''
    }
  }

  /** Removes one of the Horizon launcher's builds (never the one that plays). */
  async function removeOfficial(id: string) {
    if (locked) return
    if (!window.confirm(`Remove ${id} from disk? Your worlds and options are kept.`)) return
    versionBusy = id
    try {
      horizon = await invoke<HorizonStatus>('horizon_remove_official_build', { id })
      onToast(`${id} removed`, 'info')
      await loadReleases()
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      versionBusy = ''
    }
  }

  async function uninstall() {
    if (busy || running) return
    if (!window.confirm('Uninstall Horizon? Its builds are removed. Your worlds and options in its game folder are kept.')) return
    horizonWorking = true
    try {
      await invoke('horizon_uninstall')
      onToast('Horizon removed. Worlds were kept.', 'info')
      await loadHorizon()
      await loadReleases()
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      horizonWorking = false
    }
  }

  /** Plays one of the Horizon launcher's builds, or `null` to follow that launcher. */
  async function playOfficial(id: string | null) {
    if (locked) return
    versionBusy = id ?? 'follow'
    try {
      horizon = await invoke<HorizonStatus>('horizon_select_official_build', { id })
      onToast(id ? `${id} plays now` : "Following the Horizon launcher's choice", 'success')
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      versionBusy = ''
    }
  }

  /** Prepares a Horizon launcher build here, then plays it. */
  async function prepareOfficial(id: string) {
    if (locked) return
    versionBusy = id
    horizonWorking = true
    horizonStage = `Preparing ${id}`
    horizonStageProgress = 0
    try {
      horizon = await invoke<HorizonStatus>('horizon_prepare_official_build', { id })
      onToast(`${id} is ready and plays now`, 'success')
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      versionBusy = ''
      horizonWorking = false
    }
  }

  function openUrl(url: string) {
    invoke('open_url', { url }).catch((e) => onToast(String(e), 'error'))
  }

  /** Patch notes for a card: the official install's, or a build's own. */
  function notesOf(id: string): { name: string; text: string } {
    if (!horizon) return { name: '', text: '' }
    if (id === 'official') {
      const n = horizon.officialNotes
      return {
        name: n?.name ?? horizon.officialBuild ?? '',
        text: n?.notes || (horizon.officialNotesError ? `No patch notes found (${horizon.officialNotesError}).` : 'No patch notes found for this build.'),
      }
    }
    const b = horizon.installedBuilds.find((x) => x.id === id)
    return { name: b?.name ?? '', text: b?.notes || 'No patch notes for this build.' }
  }

  const unlisten: UnlistenFn[] = []
  onMount(() => {
    listen<{ stage: string; percent: number }>('horizon-progress', (e) => {
      horizonStage = e.payload.stage
      horizonStageProgress = e.payload.percent
    }).then((fn) => unlisten.push(fn))
    listen<{ instance_id: string; status: string }>('java-process-changed', (e) => {
      if (e.payload.instance_id === 'horizon') void loadHorizon()
    }).then((fn) => unlisten.push(fn))
    listen<QueueEntry[]>('downloads-changed', (e) => {
      queue = e.payload
    }).then((fn) => unlisten.push(fn))
  })
  onDestroy(() => unlisten.forEach((fn) => fn()))

  refresh()
</script>

{#snippet headerActions()}
  <button
    type="button"
    class="panel-icon-btn"
    onclick={() => openUrl('https://playhorizon.dev')}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip="playhorizon.dev"
    aria-label="playhorizon.dev"
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18" /></svg>
  </button>
  {#if horizon?.installed && !horizon.officialBuild}
    <button
      type="button"
      class="panel-icon-btn"
      disabled={busy || running}
      onclick={uninstall}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.uninstall')}
      aria-label={t('tt.uninstall')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" /></svg>
    </button>
  {/if}
  <button
    type="button"
    class="panel-icon-btn {horizonLoading ? 'spinning' : ''}"
    disabled={horizonLoading}
    onclick={refresh}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip={t('tt.refresh')}
    aria-label={t('tt.refresh')}
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" /></svg>
  </button>
{/snippet}

<PanelHeader subtitle="Horizon" title="Versions" {onBack} extraActions={headerActions} />

<SubTabs strip="horizon-play" active="versions" onNavigate={(k) => onNavigate?.(k)} />

<div class="panel-body horizon-view">
  {#if horizonLoading && !horizon}
    <ListSkeleton rows={4} />
  {:else if horizon}
    <div class="hv-layout">
    <div class="hv-main">
    {#if horizon.stateError}
      <div class="cache-notice"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v5M12 18v.01" /></svg><span>{horizon.stateError}</span></div>
    {/if}
    {#if horizon.latestError}
      <div class="cache-notice"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M12 11v6M12 7v.01" /></svg><span>Could not check for new builds: {horizon.latestError}</span></div>
    {/if}
    {#if horizonWorking}
      <div class="cache-notice">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m-5-5l5 5 5-5M4 20h16" /></svg><span>{horizonStage || 'Installing Horizon…'}</span>
        <InlineProgress progress={downloadProgress || horizonStageProgress / 100} showSpinner />
      </div>
    {/if}

    {#if horizon.officialBuild}
      <span class="panel-section-label">Installed · {horizon.officialBuilds.length}</span>
      <div class="cv-grid">
        {#each horizon.officialBuilds as build (build.id)}
          {@const playing = build.id === horizon.officialBuild}
          <article class="cv-card {playing ? 'is-active' : ''}" style="--cv-tint:{TINT}">
            <div class="cv-pillrow">
              {#if playing}<span class="cv-pill">{t('label.active')}</span>{/if}
            </div>
            <div class="cv-icon"><img src={MARK} alt="" loading="lazy" decoding="async" /></div>
            <div class="cv-body">
              <div class="cv-title" title={build.id}>{build.id}</div>
              <div class="cv-sub">
                {build.id.startsWith('native-') ? 'Native build' : 'Nightly'} · Horizon launcher{build.launcherSelected ? ' · its pick' : ''}
              </div>
              <div class="cv-desc">
                {#if !build.playable}
                  {t('horizon.notPrepared')}
                {:else if playing}
                  {t('x.readyToLaunch')}
                {:else}
                  Installed
                {/if}
              </div>
              <div class="cv-actions">
                {#if playing}
                  <button class="vcs-btn" disabled={busy || running} onclick={launch} onmousedown={(e) => e.stopPropagation()}>
                    {#if launching}<Spinner size={12} />{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 5l12 7-12 7z" /></svg>{/if}<span>&nbsp;{running ? 'Running' : 'Launch'}</span>
                  </button>
                {:else if !build.playable}
                  <button class="vcs-btn" disabled={locked} onclick={() => prepareOfficial(build.id)} onmousedown={(e) => e.stopPropagation()}>
                    {#if versionBusy === build.id}<Spinner size={12} />{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 4l6 6-3 3-6-6zM11 7l-7 7 3 3 7-7" /></svg>{/if}<span>&nbsp;{t('horizon.prepare')}</span>
                  </button>
                {:else}
                  <button class="vcs-btn" disabled={locked} onclick={() => playOfficial(build.id)} onmousedown={(e) => e.stopPropagation()}>
                    {#if versionBusy === build.id}<Spinner size={12} />{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 3h6l-1 6 3 3H7l3-3zM12 12v9" /></svg>{/if}<span>&nbsp;{t('horizon.playThis')}</span>
                  </button>
                {/if}
                <details class="cv-more" onmousedown={(e) => e.stopPropagation()} onclick={(e) => e.stopPropagation()}>
                  <summary aria-label="More actions" title="More actions"><svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.75" /><circle cx="12" cy="12" r="1.75" /><circle cx="19" cy="12" r="1.75" /></svg></summary>
                  <div class="cv-menu">
                    {#if playing}
                      <button type="button" class="vcs-btn-ghost" onclick={() => (notesFor = notesFor === 'official' ? null : 'official')}>Patch notes</button>
                    {/if}
                    {#if !build.launcherSelected}
                      <button type="button" disabled={locked} onclick={() => removeOfficial(build.id)}>Remove from disk</button>
                    {/if}
                  </div>
                </details>
              </div>
            </div>
          </article>
        {/each}
      </div>
      {#if horizon.officialChoice}
        <button type="button" class="btn-sm" disabled={locked} onclick={() => playOfficial(null)}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" /></svg> Follow the Horizon launcher's choice
        </button>
      {/if}
    {:else if horizon.installedBuilds.length > 0}
      <span class="panel-section-label">Installed · {horizon.installedBuilds.length}</span>
      <div class="cv-grid">
        {#each horizon.installedBuilds as build (build.id)}
          {@const playing = playingId === build.id}
          <article class="cv-card {playing ? 'is-active' : ''}" style="--cv-tint:{TINT}">
            <div class="cv-pillrow">
              {#if playing}<span class="cv-pill">{t('label.active')}</span>{/if}
            </div>
            <div class="cv-icon"><img src={MARK} alt="" loading="lazy" decoding="async" /></div>
            <div class="cv-body">
              <div class="cv-title" title={build.name}>{build.name}</div>
              <div class="cv-sub">Nightly{dateLabel(build.publishedAt) ? ` · ${dateLabel(build.publishedAt)}` : ''}</div>
              <div class="cv-desc">
                {#if !build.playable}
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v5M12 18v.01" /></svg> Files incomplete, install it again
                {:else if playing && horizon.latest?.updateAvailable}
                  A newer build is available below
                {:else}
                  {playing ? t('x.readyToLaunch') : 'Installed'}
                {/if}
              </div>
              <div class="cv-actions">
                {#if playing}
                  <button class="vcs-btn" disabled={busy || running || !build.playable} onclick={launch} onmousedown={(e) => e.stopPropagation()}>
                    {#if launching}<Spinner size={12} />{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 5l12 7-12 7z" /></svg>{/if}<span>&nbsp;{running ? 'Running' : 'Launch'}</span>
                  </button>
                {:else}
                  <button class="vcs-btn" disabled={locked} onclick={() => playBuild(build.id)} onmousedown={(e) => e.stopPropagation()}>
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 3h6l-1 6 3 3H7l3-3zM12 12v9" /></svg><span>&nbsp;{t('horizon.playThis')}</span>
                  </button>
                {/if}
                <details class="cv-more" onmousedown={(e) => e.stopPropagation()} onclick={(e) => e.stopPropagation()}>
                  <summary aria-label="More actions" title="More actions"><svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.75" /><circle cx="12" cy="12" r="1.75" /><circle cx="19" cy="12" r="1.75" /></svg></summary>
                  <div class="cv-menu">
                    <button type="button" disabled={locked} onclick={() => removeBuild(build)}>Remove from disk</button>
                    <button type="button" onclick={() => (notesFor = notesFor === build.id ? null : build.id)}>Patch notes</button>
                  </div>
                </details>
              </div>
            </div>
          </article>
        {/each}
      </div>
      {#if horizon.selectedBuild}
        <button type="button" class="btn-sm" disabled={locked} onclick={() => playBuild(null)}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" /></svg> {t('horizon.followNewest')}
        </button>
      {/if}
    {:else}
      <div class="empty-state">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 4h18v4H3zM5 8v12h14V8M10 12h4" /></svg>
        <span>Horizon isn't installed</span>
        <small>It plays Minecraft Java{horizonGame.version ? ` ${horizonGame.version}` : ''} natively and needs a Microsoft account that owns Java Edition. Install a build below.</small>
      </div>
    {/if}


    {#if releasesError || available.length > 0}
      {#if releasesError}
        <div class="cache-notice"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v5M12 18v.01" /></svg><span>{releasesError}</span></div>
      {/if}
      {#if available.length > 0}
        <span class="panel-section-label">Available · {available.length}</span>
        <div class="client-card-cols">
          {#each availableShown as release (release.tag)}
            <div class="client-card">
              <div class="client-card-header">
                <div class="client-card-icon"><img class="chip-icon" src={MARK} alt="" /></div>
                <div class="client-card-meta">
                  <span class="client-card-name" title={release.name}>{release.name}</span>
                  <span class="client-card-sub">{dateLabel(release.publishedAt) || 'Nightly'}</span>
                </div>
                <div class="client-card-actions">
                  {#if versionBusy === release.tag}
                    <InlineProgress progress={downloadProgress || horizonStageProgress / 100} showSpinner={false} />
                  {:else}
                    <button
                      class="vcs-btn"
                      disabled={locked}
                      onclick={() => installRelease(release)}
                      onmousedown={(e) => e.stopPropagation()}
                      data-tooltip={t('tt.install')}
                    >
                      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m-5-5l5 5 5-5M4 20h16" /></svg>&nbsp;Install
                    </button>
                  {/if}
                </div>
              </div>
            </div>
          {/each}
        </div>
        {#if available.length > availableShown.length}
          <button type="button" class="btn-sm" onclick={() => (releasesLimit += 24)}>
            Show more ({available.length - availableShown.length} left)
          </button>
        {/if}
      {/if}
    {/if}
    </div>
    <aside class="hv-aside" aria-label="Patch notes">
      {#if true}
        {@const nid = notesFor ?? (horizon.officialBuild ? 'official' : (playingId ?? ''))}
        {@const notes = nid ? notesOf(nid) : { name: '', text: '' }}
        <section class="horizon-notes">
          <div class="hv-notes-head"><strong>Patch notes</strong></div>
          {#if notes.name || notes.text}
            <b>{notes.name}</b>
            <p>{notes.text}</p>
          {:else}
            <p>No build selected.</p>
          {/if}
        </section>
      {/if}
      <div class="hv-info">
        <strong>Needs a Java Edition account</strong>
        <span>{horizonGame.error || `Horizon plays Minecraft Java${horizonGame.version ? ` ${horizonGame.version}` : ''} natively. Removing a build keeps your worlds and options.`}</span>
      </div>
    </aside>
    </div>
  {/if}
</div>

<style>
  /* Board: flat cards, no cover art, one accent action (Launch on the active build). */
  .horizon-view .panel-section-label {
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text-dim);
  }
  .horizon-view .cv-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
  }
  .horizon-view .cv-card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .horizon-view .cv-card.is-active {
    border-color: var(--accent);
  }
  .horizon-view .cv-pillrow {
    display: flex;
    min-height: 0;
  }
  .horizon-view .cv-pill {
    font-size: 11px;
    font-weight: 500;
    color: var(--ok-text);
    padding: 0;
    background: none;
  }
  .horizon-view .cv-icon {
    position: static;
    width: 18px;
    height: 18px;
    margin: 0;
    padding: 0;
    background: none;
    border: 0;
    box-shadow: none;
  }
  .horizon-view .cv-icon img {
    width: 18px;
    height: 18px;
  }
  .horizon-view .cv-body {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 0;
  }
  .horizon-view .cv-title {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .horizon-view .cv-sub {
    font-size: 12px;
    color: var(--text-dim);
  }
  .horizon-view .cv-desc {
    font-size: 12px;
    color: var(--text-muted);
  }
  .horizon-view .cv-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: auto;
    padding-top: 8px;
  }
  .horizon-view .cv-actions .vcs-btn:not(.vcs-btn-ghost) {
    height: 36px;
    padding: 0 16px;
    background: var(--bg-raised);
    color: var(--text);
    font-weight: 600;
  }
  .horizon-view .cv-card.is-active .cv-actions .vcs-btn:not(.vcs-btn-ghost) {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .horizon-view .cv-actions .vcs-btn-ghost {
    margin-left: auto;
  }
  .horizon-view .client-card-cols {
    display: flex;
    flex-direction: column;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .horizon-view .client-card-cols .client-card {
    width: 100%;
    min-height: 56px;
    box-sizing: border-box;
    padding: 12px 16px;
    border-top: 1px solid var(--line);
    border-radius: 0;
    background: none;
    border-left: 0;
    border-right: 0;
    border-bottom: 0;
  }
  .horizon-view .client-card-cols .client-card:first-child {
    border-top: 0;
  }
  .horizon-view .client-card-cols .client-card-header {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .horizon-view .client-card-cols .client-card-icon {
    flex: none;
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 10px;
    background: var(--bg-inset);
  }
  .horizon-view .client-card-cols .client-card-icon .chip-icon {
    width: 16px;
    height: 16px;
    flex: none;
    object-fit: contain;
  }
  .horizon-view .client-card-cols .client-card-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .horizon-view .client-card-cols .client-card-actions {
    flex: none;
    margin-left: auto;
    display: flex;
    align-items: center;
  }
  .horizon-view .client-card-cols .client-card-name {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .horizon-view .client-card-cols .client-card-sub {
    font-size: 12px;
    color: var(--text-dim);
  }
  .horizon-view .client-card-cols .vcs-btn {
    flex: none;
    height: 36px;
    padding: 0 14px;
    background: var(--bg-raised);
    color: var(--text);
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
  }
  .hv-layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 304px;
    gap: 20px;
    align-items: start;
  }
  .hv-main {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .hv-aside {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .hv-notes-head strong {
    font-size: 15px;
  }
  .horizon-view .horizon-notes b {
    font-size: 13px;
  }
  .horizon-view .horizon-notes p {
    margin: 0;
  }
  .horizon-view .horizon-notes b,
  .horizon-view .horizon-notes p {
    overflow-wrap: anywhere;
  }
  .hv-layout > .hv-aside {
    min-width: 0;
  }
  .hv-info {
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .hv-info strong {
    font-size: 13px;
  }
  .hv-info span {
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-dim);
  }
  @media (max-width: 900px) {
    .hv-layout {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .horizon-view .horizon-notes {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    overflow-wrap: anywhere;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    font-size: 13px;
    line-height: 1.6;
    color: var(--text-muted);
    white-space: pre-line;
  }

  .cv-more {
    position: relative;
    margin-left: auto;
  }
  .cv-more summary {
    list-style: none;
    width: 36px;
    height: 36px;
    border-radius: 10px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    cursor: pointer;
  }
  .cv-more summary::-webkit-details-marker {
    display: none;
  }
  .cv-more summary:hover {
    background: var(--bg-raised);
  }
  .cv-menu {
    position: absolute;
    right: 0;
    bottom: calc(100% + 4px);
    z-index: 5;
    min-width: 180px;
    padding: 4px;
    display: flex;
    flex-direction: column;
    border-radius: 10px;
    background: var(--bg-raised);
    border: 1px solid var(--line-strong);
  }
  .cv-menu button {
    height: 34px;
    padding: 0 12px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    font: 400 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif;
    text-align: left;
    cursor: pointer;
  }
  .cv-menu button:hover:not(:disabled) {
    background: var(--bg-panel);
    color: var(--text);
  }
  .cv-menu button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  @media (max-width: 900px) {
    .horizon-view .cv-grid {
      grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    }
  }
</style>
