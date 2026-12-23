<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { onMount, onDestroy } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import PanelHeader from './components/PanelHeader.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import InlineProgress from './components/InlineProgress.svelte'
  import Cover from './components/Cover.svelte'
  import { swr, invalidate } from './ui/swr'
  import { once, isBusy } from './ui/once'
  import { deferDelete } from './ui/undo'

  const MANIFEST_KEY = 'glacier-manifest'
  const MANIFEST_TTL = 10 * 60_000

  /**
   * 1:1 port of the `javaclients` panel - `Pages/Home.razor:4849-5017`
   * ("Launchers"). Driving code-behind: `RefreshJavaClients` /
   * `LaunchLunar` / `LaunchLunarDirect` (Pages/Home.Panels.cs:529-572) and
   * the whole of `Pages/Home.Glacier.cs`.
   *
   * Structure follows the original exactly: info bar, a "Built-in" section
   * with the Vanilla card and the Glacier Client card, then a "Third-party"
   * section with the single combined Lunar/Badlion card, then the Java
   * bottom tab strip with `launchers` active. The original has NO separate
   * Badlion card and NO empty state - a previous rewrite invented both.
   *
   * `detect_lunar_badlion`, `launch_client_exe`, `launch_lunar_direct`, and
   * now `get_glacier_manifest`/`install_glacier_client`/
   * `uninstall_glacier_client`/`launch_glacier_client` all exist in
   * `src-tauri/src/lib.rs`.
   */
  let {
    onBack,
    onNavigate = () => {},
    onToast = () => {},
    activeClient = 'Vanilla',
    onSelectClient = () => {},
  }: {
    onBack?: () => void
    onNavigate?: (view: string) => void
    onToast?: (message: string, kind?: string) => void
    /** The Java client the top-bar chip shows (App's `activeJavaClient`). */
    activeClient?: string
    /** Sets the Java client choice, the same one the top-bar dropdown sets. */
    onSelectClient?: (name: string) => void
  } = $props()

  /** Standalone mods App installs into the active instance on launch (MOD_CLIENTS). */
  const MOD_CARDS = [
    { id: 'Essential', logo: '/images/clients/essential.svg', desc: 'Social, cosmetics and screenshots mod — installed into your instance' },
    { id: 'Dawn', logo: '/images/clients/dawn.png', desc: "Feather's successor — standalone Fabric mod (1.17.1+)" },
    { id: 'NoRisk', logo: '/images/clients/norisk.svg', desc: 'PvP client — standalone mod for Fabric, Forge and NeoForge' },
  ] as const

  /** Stable generated cover colour from a name: one of 8 hues. */
  function coverTint(name: string): string {
    let h = 0
    for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0
    return `hsl(${(h % 8) * 45} 55% 55%)`
  }

  type GlacierVersion = {
    id: string
    name: string
    releaseDate: string
    tag: string
    url: string
    sha256: string
    fabric: boolean
    forge: boolean
    javaVersion: number
    changelog: string
  }
  type GlacierManifest = {
    schemaVersion: number
    latestRelease: string
    releaseDate: string
    versions: GlacierVersion[]
  }

  let glacierManifest = $state<GlacierManifest | null>(null)
  let glacierLoading = $state(false)
  let glacierError = $state('')

  /** The raw reqwest text ("network request failed: HTTP status client
   *  error (404 Not Found) for url (...)") is noise on a card; say what it
   *  means instead. The full error still goes to the console. */
  function friendlyGlacierError(e: unknown): string {
    const raw = String(e)
    console.warn('Glacier Client:', raw)
    if (/404/.test(raw)) return 'No Glacier Client build is published yet.'
    if (/timed? ?out|dns|connect|network|offline/i.test(raw)) return "Couldn't reach the Glacier servers. Check your connection."
    return raw.length > 120 ? `${raw.slice(0, 117)}…` : raw
  }
  let glacierBusy = $state(false)
  let glacierInstalled = $state(false)
  /** Live per-version download counts from glacierclient.xyz's own public
   * counter (the same one the website displays) — best-effort, keyed by
   * `tag`. Empty map just means "don't show a count," not an error. */
  let glacierDownloadCounts = $state<Record<string, number>>({})

  const glacierLatest = $derived.by(() => {
    if (!glacierManifest) return null
    return (
      glacierManifest.versions.find((v) => v.id === glacierManifest!.latestRelease) ??
      glacierManifest.versions[0] ??
      null
    )
  })

  /** Live download queue, for real progress on the Glacier install. */
  type QueueEntry = { id: string; label: string; status: string; progress: number }
  let queue = $state<QueueEntry[]>([])
  let unlistenQueue: UnlistenFn | undefined
  const glacierProgress = $derived(
    glacierLatest
      ? (queue.find((e) => e.label === `Glacier ${glacierLatest!.name}` && e.status === 'Downloading')
          ?.progress ?? 0)
      : 0,
  )

  onMount(() => {
    listen<QueueEntry[]>('downloads-changed', (e) => {
      queue = e.payload
    }).then((fn) => {
      unlistenQueue = fn
    })
  })
  onDestroy(() => unlistenQueue?.())

  /** Port of `EnsureGlacierManifestAsync`. */
  async function loadGlacierManifest(force = false) {
    if (glacierManifest && !force) return
    if (glacierLoading) return
    glacierLoading = true
    glacierError = ''
    try {
      if (force) invalidate(MANIFEST_KEY)
      glacierManifest = await swr<GlacierManifest>(
        MANIFEST_KEY,
        () => invoke<GlacierManifest>('get_glacier_manifest', { forceRefresh: force }),
        {
          ttlMs: MANIFEST_TTL,
          onUpdate: (fresh) => {
            glacierManifest = fresh
          },
        },
      )
      await refreshGlacierInstalled()
    } catch (e) {
      glacierError = friendlyGlacierError(e)
    } finally {
      glacierLoading = false
    }
    // Best-effort, never blocks the manifest load or shows an error of its
    // own — an empty result just means no count badge renders.
    try {
      glacierDownloadCounts = await invoke<Record<string, number>>('get_glacier_download_counts')
    } catch {
      glacierDownloadCounts = {}
    }
  }

  async function refreshGlacierInstalled() {
    if (!glacierLatest) {
      glacierInstalled = false
      return
    }
    try {
      const size = await invoke<number>('glacier_installed_size_bytes')
      // No per-version installed probe exists; a nonzero total is a good
      // enough signal for the single "latest" card this panel shows.
      glacierInstalled = size > 0
    } catch {
      glacierInstalled = false
    }
  }

  /** Port of `InstallGlacierAsync`. */
  function installGlacier() {
    return once('glacier-install', async () => {
      const ver = glacierLatest
      if (glacierBusy || glacierRemoving || !ver) return
      glacierBusy = true
      glacierError = ''
      try {
        await invoke('install_glacier_client', { version: ver })
        glacierInstalled = true
        onToast(`Glacier ${ver.name} installed`, 'success')
      } catch (e) {
        glacierError = friendlyGlacierError(e)
        onToast(t('toast.installFailed', { error: String(e) }), 'error')
      } finally {
        glacierBusy = false
      }
    })
  }

  /** True while the uninstall is in its Undo window: blocks install/launch so the pending commit cannot hit a fresh copy. */
  let glacierRemoving = $state(false)

  /** Port of `UninstallGlacier`, with Undo. */
  function uninstallGlacier() {
    const ver = glacierLatest
    if (!ver || glacierRemoving || glacierBusy) return
    deferDelete({
      label: `Removed Glacier ${ver.name}`,
      hide: () => {
        glacierRemoving = true
        glacierInstalled = false
      },
      restore: () => {
        glacierRemoving = false
        glacierInstalled = true
      },
      commit: async () => {
        try {
          await invoke('uninstall_glacier_client', { version: ver })
        } finally {
          glacierRemoving = false
        }
      },
      onError: () => {
        refreshGlacierInstalled().catch(() => {})
      },
    })
  }

  /** Port of `LaunchGlacierAsync`. */
  function launchGlacier() {
    return once('glacier-launch', async () => {
      const ver = glacierLatest
      if (glacierBusy || glacierRemoving || !ver) return
      glacierBusy = true
      glacierError = ''
      try {
        await invoke('launch_glacier_client', { version: ver })
        onToast(`Glacier ${ver.name} launching…`, 'success')
      } catch (e) {
        glacierError = friendlyGlacierError(e)
        onToast(String(e), 'error')
      } finally {
        glacierBusy = false
      }
    })
  }

  loadGlacierManifest()

  type LunarBadlionStatus = {
    lunar_installed: boolean
    badlion_installed: boolean
    can_direct_launch_lunar: boolean
    lunar_installed_versions: string[]
    lunar_exe_path: string | null
    badlion_exe_path: string | null
  }

  let status = $state<LunarBadlionStatus | null>(null)

  const lbInstalled = $derived(!!status && (status.lunar_installed || status.badlion_installed))

  /** Port of `RefreshJavaClients` (and the detect half of `OpenJavaClientsAsync`). */
  async function refreshJavaClients() {
    try {
      const next = await invoke<LunarBadlionStatus>('detect_lunar_badlion')
      status = next
    } catch (e) {
      onToast(String(e), 'error')
    }
  }

  /** Port of `LaunchLunar` - starts the installed Lunar launcher app. */
  function launchLunar() {
    return once('lunar-launch', async () => {
      const exe = status?.lunar_exe_path ?? status?.badlion_exe_path
      if (!exe) {
        onToast(t('toast.lunarClientIsnTInstalledGet'), 'error')
        return
      }
      try {
        await invoke('launch_client_exe', { exePath: exe })
        onToast(t('toast.lunarClientLaunching'), 'success')
      } catch (e) {
        onToast(String(e), 'error')
      }
    })
  }

  function openUrl(url: string) {
    invoke('open_url', { url }).catch((e) => onToast(String(e), 'error'))
  }

  refreshJavaClients()
</script>

<style>
  .client-variant {
    color: var(--text-dim);
    font-weight: 500;
  }
  .client-card-note {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--danger-text);
  }
  .client-update-flag {
    color: var(--accent-hover);
    font-weight: 500;
  }

  /* Board: a note card, then 16px client cards with a 40px icon header. */
  .mcv-info-bar {
    margin: 16px 24px 0;
    padding: 12px 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    color: var(--text-dim);
    font-size: 12px;
    line-height: 1.5;
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .panel-section-label {
    display: block;
    margin: 8px 0 0;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text-dim);
  }

  .cv-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
    align-items: start;
  }
  .cv-grid.cv-grid-2 {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  @media (max-width: 760px) {
    .cv-grid.cv-grid-2 {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .cv-card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 176px;
    box-sizing: border-box;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    box-shadow: none;
    overflow: visible;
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

  .cv-head {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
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
  }
  .cv-icon img {
    width: 100%;
    height: 100%;
    padding: 8px;
    box-sizing: border-box;
    object-fit: contain;
  }
  .cv-head-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .cv-title {
    font-size: 14px;
    font-weight: 600;
    line-height: 1.3;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cv-sub {
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-dim);
    margin: 0;
    min-height: 0;
    font-variant-numeric: tabular-nums;
  }
  .cv-desc {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  .cv-actions {
    margin-top: auto;
    padding-top: 0;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  /* 36px controls, radius 10; accent only on the single primary action. */
  .vcs-btn {
    height: 36px;
    padding: 0 16px;
    border: 1px solid transparent;
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text);
    font: 600 12px var(--font-body);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    cursor: pointer;
    box-shadow: none;
    transition: background-color var(--t), color var(--t);
  }
  .vcs-btn:hover:not(:disabled) {
    background: var(--bg-raised);
  }
  .vcs-btn.is-primary {
    background: var(--accent);
    color: var(--on-accent);
  }
  .vcs-btn.is-primary:hover:not(:disabled) {
    background: var(--accent-hover);
    color: var(--on-accent);
  }
  .vcs-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .cv-actions .vcs-btn-ghost {
    width: 36px;
    padding: 0;
  }
  .cv-actions .vcs-btn-ghost:disabled {
    width: auto;
    padding: 0 14px;
    background: transparent;
    color: var(--text-dim);
    opacity: 1;
  }
  .cv-grid-2 .cv-icon {
    width: 44px;
    height: 44px;
  }
  .cv-grid-2 .cv-icon img {
    padding: 9px;
  }
  .cv-grid-2 .cv-title {
    font-size: 15px;
  }
  .cv-actions .vcs-btn:active:not(:disabled) {
    transform: none;
  }
  .cv-actions .vcs-btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  /* Mockup: built-in cards are compact, with actions tucked under the head
     and left-aligned; third-party cards keep their action button at its
     natural width instead of stretching the full card. */
  .panel-body > .cv-card {
    min-height: 0;
  }
  .panel-body > .cv-card .cv-actions {
    margin-top: 0;
    justify-content: flex-start;
  }
  .cv-grid .cv-actions {
    margin-top: 4px;
  }
  .cv-grid .cv-actions .vcs-btn {
    flex: 0 0 auto;
    width: auto;
    padding: 0 14px;
  }
  @media (max-width: 900px) {
    .cv-grid {
      grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    }
  }
</style>

<PanelHeader title={t('panel.launchers')} {onBack}>
  {#snippet extraActions()}
    <button
      type="button"
      class="panel-icon-btn"
      data-tooltip={t('tt.reDetect')}
      aria-label={t('tt.reDetect')}
      onmousedown={(e) => e.stopPropagation()}
      onclick={refreshJavaClients}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg>
    </button>
  {/snippet}
</PanelHeader>

<div class="mcv-info-bar">
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true" style="flex: none"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/></svg>
  <span
    >Vanilla launches through Glacier directly. Lunar and Badlion launch via their own installed apps
    — we don't proxy through them.</span
  >
</div>

<div class="panel-body">
  <span class="panel-section-label">{t('x.builtIn')}</span>
  <div class="cv-grid cv-grid-2">
  <article class="cv-card" class:is-active={activeClient === 'Vanilla'} style="--cv-tint:{coverTint('Vanilla')}">
    <div class="cv-head">
      <span class="cv-icon"><img src="images/mc-java-logo.png" alt="" loading="lazy" decoding="async" /></span>
      <div class="cv-head-text">
        <div class="cv-title" title="Vanilla (Glacier built-in)">Vanilla (Glacier built-in)</div>
        <div class="cv-sub" title="Launches Mojang's Java client directly. Pick a version in the Versions panel.">Launches Mojang's Java client directly. Pick a version in the Versions panel.</div>
      </div>
    </div>
    <div class="cv-actions">
      <button
        class="vcs-btn"
        onmousedown={(e) => e.stopPropagation()}
        onclick={() => onNavigate('versions')}
      >
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7h18v13H3zM3 7l2-3h14l2 3M9 12h6"/></svg> Versions
      </button>
    </div>
  </article>

  <article class="cv-card" style="--cv-tint:{coverTint('Glacier Client')}">
    <div class="cv-head">
      <span class="cv-icon"><img src="images/icon.svg" alt="" loading="lazy" decoding="async" /></span>
      <div class="cv-head-text">
        <div class="cv-title" title="Glacier Client">Glacier Client</div>
        <div class="cv-sub" title={glacierError || glacierLatest?.name || ''}>
          {#if glacierLoading}
            <ListSkeleton rows={1} />
          {:else if glacierError}
            <span class="client-card-note">{glacierError}</span>
          {:else if glacierLatest}
            {glacierLatest.name} · {glacierLatest.fabric ? 'Fabric' : glacierLatest.forge ? 'Forge' : 'Unknown'}
            {glacierInstalled ? '· Installed' : ''}
            {#if glacierDownloadCounts[glacierLatest.tag] > 0}
              · {glacierDownloadCounts[glacierLatest.tag].toLocaleString()} downloads
            {/if}
          {:else}
            No Glacier Client releases published yet
          {/if}
        </div>
      </div>
    </div>
    <div class="cv-actions">
      {#if glacierBusy}
        <InlineProgress progress={glacierProgress} showSpinner />
      {:else if glacierError}
        <button class="vcs-btn vcs-btn-ghost" onclick={() => loadGlacierManifest(true)}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg> {t('common.retry')}
        </button>
      {:else if glacierLatest}
        {#if glacierInstalled}
          <button class="vcs-btn is-primary" disabled={isBusy('glacier-launch')} onmousedown={(e) => e.stopPropagation()} onclick={launchGlacier}>
            <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 5l12 7-12 7z"/></svg> {t('common.launch')}
          </button>
          <button
            class="vcs-btn vcs-btn-ghost"
            onmousedown={(e) => e.stopPropagation()}
            onclick={uninstallGlacier}
            data-tooltip={t('tt.uninstall')} aria-label={t('tt.uninstall')}
          ><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/></svg></button>
        {:else}
          <button class="vcs-btn is-primary" disabled={isBusy('glacier-install') || glacierRemoving} onmousedown={(e) => e.stopPropagation()} onclick={installGlacier}>
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m-5-5l5 5 5-5M4 20h16"/></svg> {t('common.install')}
          </button>
        {/if}
      {/if}
    </div>
  </article>
  </div>

  <span class="panel-section-label">{t('x.thirdParty')}</span>
  <div class="cv-grid">

  {#if lbInstalled}
  <article class="cv-card" style="--cv-tint:{coverTint('Lunar Client')}">
    <div class="cv-head">
      <span class="cv-icon"><img src="/images/clients/lunar.png" alt="" loading="lazy" decoding="async" /></span>
      <div class="cv-head-text">
        <div class="cv-title" title="Lunar Client incl. Badlion">Lunar Client <span class="client-variant">incl. Badlion</span></div>
        <div class="cv-sub" title={status?.lunar_exe_path ?? status?.badlion_exe_path ?? ''}>
          Opens the Lunar launcher, which signs you in and starts the game
        </div>
      </div>
    </div>
    <div class="cv-actions">
      <button class="vcs-btn" disabled={isBusy('lunar-launch')} onmousedown={(e) => e.stopPropagation()} onclick={launchLunar}>
        <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 5l12 7-12 7z"/></svg> {t('common.launch')}
      </button>
    </div>
  </article>
  {/if}


  {#each MOD_CARDS as card (card.id)}
  <article class="cv-card" class:is-active={activeClient === card.id} style="--cv-tint:{coverTint(card.id)}">
    <div class="cv-head">
      <span class="cv-icon"><img src={card.logo} alt="" loading="lazy" decoding="async" /></span>
      <div class="cv-head-text">
        <div class="cv-title" title={card.id}>{card.id}</div>
      </div>
    </div>
    <p class="cv-desc">{card.desc}</p>
    <div class="cv-actions">
      {#if activeClient === card.id}
        <button class="vcs-btn vcs-btn-ghost" disabled>
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg> Active
        </button>
      {:else}
        <button class="vcs-btn" onmousedown={(e) => e.stopPropagation()} onclick={() => onSelectClient(card.id)}>
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg> Use
        </button>
      {/if}
    </div>
  </article>
  {/each}
  </div>
</div>

