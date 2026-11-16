<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { onMount, onDestroy } from 'svelte'
  import { convertFileSrc, invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import HorizonDataPacks from './horizon/HorizonDataPacks.svelte'
  import { routeHorizonDrops } from './horizon/dropRoute'
  import { createHorizonRunState } from './horizon/runState.svelte'
  import './horizon/horizon.css'

  /**
   * Horizon's Worlds panel, laid out like Bedrock's: a cover card per world
   * (its own icon.png as the cover) with open folder, back up and data packs
   * actions, and the chosen world's data packs below.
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

  const run = createHorizonRunState()

  type HorizonWorld = { name: string; path: string; size: number; modified_at: string }

  let worlds = $state<HorizonWorld[]>([])
  let worldsError = $state('')
  let loading = $state(true)
  let worldBusy = $state('')
  /** The world whose data packs are shown below the cards. */
  let packsWorld = $state<HorizonWorld | null>(null)

  function formatSize(bytes: number): string {
    if (bytes >= 1073741824) return `${(bytes / 1073741824).toFixed(1)} GB`
    if (bytes >= 1048576) return `${(bytes / 1048576).toFixed(1)} MB`
    return `${Math.max(1, Math.round(bytes / 1024))} KB`
  }

  function formatDate(value: string): string {
    const n = Number(value)
    const d = new Date(Number.isFinite(n) && n > 0 ? (n < 1e12 ? n * 1000 : n) : value)
    return Number.isNaN(d.getTime()) ? '' : d.toLocaleDateString(undefined, { month: 'short', day: 'numeric' })
  }

  function tint(name: string): string {
    let h = 0
    for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0
    return `hsl(${(h % 8) * 45} 55% 55%)`
  }

  /** Worlds whose icon.png is missing or broken show their letter instead. */
  let brokenIcons = $state<Record<string, true>>({})

  function iconOf(world: HorizonWorld): string {
    return convertFileSrc(`${world.path.replace(/[\\/]+$/, '')}/icon.png`)
  }

  async function loadWorlds() {
    loading = true
    try {
      worlds = await invoke<HorizonWorld[]>('horizon_worlds')
      worldsError = ''
      if (packsWorld && !worlds.some((w) => w.path === packsWorld!.path)) packsWorld = null
      if (!packsWorld && worlds.length > 0) packsWorld = worlds[0]
    } catch (e) {
      worldsError = String(e)
    } finally {
      loading = false
    }
  }

  async function backupWorld(world: HorizonWorld) {
    if (worldBusy || run.running) return
    worldBusy = world.path
    try {
      await invoke<string>('horizon_backup_world', { path: world.path })
      onToast(`Backed up ${world.name} to the game's backups folder`, 'success')
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      worldBusy = ''
    }
  }

  async function openFolder(path: string) {
    try {
      await invoke('open_path', { path })
    } catch (e) {
      onToast(String(e), 'error')
    }
  }

  async function openSavesFolder() {
    const first = worlds[0]?.path
    if (first) await openFolder(first.replace(/[\\/][^\\/]+[\\/]?$/, ''))
  }

  const unlisten: UnlistenFn[] = []
  onMount(() => {
    void run.start()
    listen<{ instance_id: string; status: string }>('java-process-changed', (e) => {
      if (e.payload.instance_id === 'horizon' && e.payload.status === 'exited') void loadWorlds()
    }).then((fn) => unlisten.push(fn))
    // Drops go to the data packs section; anywhere else says where they can go.
    routeHorizonDrops((paths) => {
      if (paths.length > 0) onToast('Drop data packs (.zip or a folder) onto the Data packs section.', 'info')
    })
      .then((fn) => unlisten.push(fn))
      .catch((e) => onToast(String(e), 'error'))
  })
  onDestroy(() => {
    run.destroy()
    unlisten.forEach((fn) => fn())
  })

  void loadWorlds()
</script>

{#snippet headerActions()}
  <button
    type="button"
    class="panel-icon-btn"
    disabled={worlds.length === 0}
    onclick={openSavesFolder}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip="Open saves folder"
    aria-label="Open saves folder"
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v1H3zM3 10h18l-2 9H5z" /></svg>
  </button>
  <button
    type="button"
    class="panel-icon-btn {loading ? 'spinning' : ''}"
    disabled={loading}
    onclick={loadWorlds}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip={t('tt.refresh')}
    aria-label={t('tt.refresh')}
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" /></svg>
  </button>
{/snippet}

<PanelHeader subtitle="Horizon" title="Worlds" {onBack} extraActions={headerActions} />

<SubTabs strip="horizon-content" active="worlds" onNavigate={(k) => onNavigate?.(k)} />

<div class="panel-body horizon-view">
  {#if loading && worlds.length === 0}
    <div class="cv-grid">
      {#each Array(3) as _, i (i)}
        <div class="cv-card is-skeleton">
          <div class="cv"></div>
          <div class="cv-body">
            <div class="skeleton-block skeleton-line"></div>
            <div class="skeleton-block skeleton-line skeleton-line-sm"></div>
          </div>
        </div>
      {/each}
    </div>
  {:else if worldsError}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v5M12 18v.01" /></svg>
      <span>Could not load Horizon's worlds</span>
      <small>{worldsError}</small>
      <button type="button" class="btn-sm" onclick={loadWorlds}>{t('common.retry')}</button>
    </div>
  {:else if worlds.length === 0}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18" /></svg>
      <span>No worlds yet</span>
      <small>Worlds you make in Horizon show up here, with backups and data packs.</small>
    </div>
  {:else}
    {#if run.running}
      <div class="cache-notice"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M12 11v6M12 7v.01" /></svg><span>Horizon is running. Close it to back up worlds or change their data packs.</span></div>
    {/if}
    <div class="cv-grid">
      {#each worlds as world (world.path)}
        {@const sub = `${formatSize(world.size)}${formatDate(world.modified_at) ? ` · ${formatDate(world.modified_at)}` : ''}`}
        <article class="cv-card {packsWorld?.path === world.path ? 'is-active' : ''}">
          <div class="cv-body">
            <div class="cv-head">
            {#if iconOf(world) && !brokenIcons[world.path]}
              <div class="cv-icon" aria-hidden="true">
                <img src={iconOf(world)} alt="" loading="lazy" decoding="async" onerror={() => (brokenIcons[world.path] = true)} />
              </div>
            {:else}
              <div class="cv-icon wd-fallback" aria-hidden="true">
                {world.name.trim().charAt(0).toUpperCase() || 'W'}
              </div>
            {/if}
            <div class="cv-title" title={world.name}>{world.name}</div>
            </div>
            <div class="cv-sub" title={sub}>{sub}</div>
            <div class="cv-actions">
              <button
                type="button"
                class="vcs-btn"
                data-tooltip="Data packs"
                aria-label="Data packs of {world.name}"
                aria-pressed={packsWorld?.path === world.path}
                onclick={() => (packsWorld = world)}
                onmousedown={(e) => e.stopPropagation()}
              >
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9zM12 12l8-4.5M12 12v9M12 12L4 7.5" /></svg><span>&nbsp;Data packs</span>
              </button>
              <details class="cv-more" onmousedown={(e) => e.stopPropagation()} onclick={(e) => e.stopPropagation()}>
                <summary aria-label="More actions" title="More actions"><svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.75" /><circle cx="12" cy="12" r="1.75" /><circle cx="19" cy="12" r="1.75" /></svg></summary>
                <div class="cv-menu">
                  <button type="button" onclick={() => openFolder(world.path)}>Open folder</button>
                  <button type="button" disabled={worldBusy !== '' || run.running} onclick={() => backupWorld(world)}>{run.running ? 'Close Horizon to back up' : 'Back up as .zip'}</button>
                </div>
              </details>
            </div>
          </div>
        </article>
      {/each}
    </div>

    <HorizonDataPacks world={packsWorld} {onToast} />
  {/if}
</div>

<style>
  /* Board: flat neutral cards, world icon as the tile, one accent action (data packs of the selected world). */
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
    gap: 10px;
    padding: 14px 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .horizon-view .cv-card.is-active {
    border-color: var(--accent);
  }
  .horizon-view .cv-head {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .horizon-view .cv-icon {
    position: static;
    flex: none;
    width: 18px;
    height: 18px;
    margin: 0;
    border-radius: 4px;
    background: var(--bg-raised);
    color: var(--text-muted);
    overflow: hidden;
    border: 0;
    box-shadow: none;
  }
  .horizon-view .cv-icon img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    image-rendering: pixelated;
  }
  .horizon-view .wd-fallback {
    display: grid;
    place-items: center;
    font-size: 10px;
    font-weight: 600;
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
    font-variant-numeric: tabular-nums;
  }
  .horizon-view .cv-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: auto;
    padding-top: 4px;
  }
  .horizon-view.panel-body {
    gap: 20px;
  }
  .horizon-view .cv-actions .vcs-btn {
    height: 36px;
    padding: 0 14px;
    border-radius: 10px;
    border: 0;
    background: var(--bg-raised);
    color: var(--text);
    font: 500 12px var(--font-body);
  }
  .horizon-view .cv-actions .vcs-btn[aria-pressed='true'] {
    background: var(--accent);
    color: var(--on-accent);
  }
  .horizon-view .cv-actions .lib-more {
    width: 36px;
    height: 36px;
    border-radius: 10px;
    border: 0;
    background: transparent;
    color: var(--text-muted);
  }
  .horizon-view .cv-actions .lib-more[aria-pressed='true'] {
    background: var(--bg-raised);
    color: var(--text);
  }
  .horizon-view .cv-card.is-skeleton .cv {
    display: none;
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
