<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { onMount, onDestroy } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { open } from '@tauri-apps/plugin-dialog'
  import PanelHeader from './components/PanelHeader.svelte'
  import InlineProgress from './components/InlineProgress.svelte'
  import type { LauncherSettings } from './settings'
  import { swr, invalidate } from './ui/swr'
  import { once, isBusy } from './ui/once'
  import { deferDelete } from './ui/undo'

  /**
   * 1:1 port of the `clients` panel - Home.razor lines 1932-2188, with
   * behaviour from Pages/Home.Clients.cs.
   *
   * Client downloads go through the same `state.downloads` queue as every
   * other panel, so they already carry real progress + cancel support at
   * the backend - this panel just wasn't listening to `downloads-changed`
   * yet (see LeviLaminaModsView/TweaksView for the same pattern), so
   * InlineProgress rendered its spinner-only form.
   */
  let {
    settings,
    onChange,
    onBack,
    onOpenVersions,
    onNavigate,
    versionsHasBadge = false,
    breadcrumb = [],
    onBreadcrumbJump,
  }: {
    settings: LauncherSettings
    onChange: (s: LauncherSettings) => void
    onBack?: () => void
    onOpenVersions?: () => void
    onNavigate?: (view: string) => void
    versionsHasBadge?: boolean
    breadcrumb?: string[]
    onBreadcrumbJump?: (index: number) => void
  } = $props()

  type ClientState = {
    downloaded: boolean
    upToDate: boolean
    downloading: boolean
    /** True while the update check runs, so the card never shows a guess. */
    checking: boolean
    error: string
    /** False until the first installed-state check finished (drives the skeleton). */
    loaded: boolean
  }

  function freshState(loaded = true): ClientState {
    return { downloaded: false, upToDate: false, downloading: false, checking: false, error: '', loaded }
  }

  let flarial = $state(freshState(false))
  let oderso = $state(freshState(false))
  let levilamina = $state(freshState(false))
  /** Clients whose delete is in its Undo window: block re-download so the pending commit cannot hit the new files. */
  let deleting = $state<Record<string, boolean>>({})

  const UPTODATE_TTL = 5 * 60_000
  const UPTODATE_KEY = (k: string) => `client-uptodate:${k}`
  /** Which client's delete is waiting for a second click ('' when none). */
  let pendingDelete = $state<'' | 'flarial' | 'oderso' | 'levilamina'>('')

  /**
   * Feature 26 — client compatibility matrix.
   *
   * Static, hand-maintained (client version, MC version) pairs known to
   * work together. This is informational only (a tooltip/badge), never a
   * launch gate — clients are notoriously fast-moving and a stale entry
   * here must never block a play session.
   *
   * NOTE: the specific version numbers below are PLACEHOLDERS, not
   * verified compatibility data. Replace with real (client version, MC
   * version) pairs sourced from each client's own changelog/Discord before
   * relying on this for anything user-facing.
   */
  type CompatEntry = { clientVersion: string; mcVersion: string; note?: string }
  const COMPAT_MATRIX: Record<string, CompatEntry[]> = {
    // Intentionally empty until real, verified pairs exist: placeholder rows
    // made every client show a permanent warning icon.
  }

  let installedMcVersion = $state('')

  /** Known-good if the matrix has no entries for this client (nothing to warn about yet), or an entry names the currently-installed MC version. */
  function isKnownCompatible(clientName: string): boolean {
    const entries = COMPAT_MATRIX[clientName]
    if (!entries || entries.length === 0) return true
    if (!installedMcVersion) return true
    return entries.some((e) => e.mcVersion === installedMcVersion)
  }

  function compatTooltip(clientName: string): string {
    const entries = COMPAT_MATRIX[clientName]
    if (!entries || entries.length === 0) return ''
    if (isKnownCompatible(clientName)) return ''
    const known = entries.map((e) => `${e.clientVersion} ↔ MC ${e.mcVersion}`).join(', ')
    return t('client.compatNotInList', { mc: installedMcVersion || '?', pairs: known })
  }

  async function refreshInstalledMcVersion() {
    try {
      const v = await invoke<{ installed: boolean; display_version: string; is_preview: boolean }>(
        'installed_bedrock_version',
      )
      installedMcVersion = v.installed ? v.display_version : ''
    } catch {
      installedMcVersion = ''
    }
  }

  const customDllPath = $derived(settings.CustomDllPath ?? '')
  let copiedDllPath = $state(false)

  /** Brand colour per Bedrock client for the generated cover (no banner data exists for these). */
  const CLIENT_TINT: Record<string, string> = {
    Vanilla: 'hsl(110 45% 48%)',
    Flarial: 'hsl(265 70% 62%)',
    Latite: 'hsl(355 65% 56%)',
    OderSo: 'hsl(180 55% 45%)',
    LeviLamina: 'hsl(35 85% 55%)',
    Custom: 'hsl(210 25% 55%)',
  }

  function fileName(p: string): string {
    return p.split(/[\\/]/).pop() ?? p
  }

  function openVersions() {
    if (onOpenVersions) onOpenVersions()
    else onNavigate?.('versions')
  }

  function openLeviLaminaMods() {
    onNavigate?.('levilaminamods')
  }

  async function refreshFlarial() {
    // Clear any stale error from a previous failed action before
    // re-checking state — otherwise a successful refresh can leave a
    // contradictory "Up to date" badge sitting next to an old red error.
    flarial.error = ''
    try {
      const path = await invoke<string>('flarial_client_path')
      const downloaded = await invoke<boolean>('path_exists', { path }).catch(() => false)
      flarial.downloaded = downloaded
      flarial.checking = downloaded
      if (!downloaded) {
        invalidate(UPTODATE_KEY('flarial'))
        flarial.upToDate = false
      } else {
        flarial.upToDate = await swr<boolean>(
          UPTODATE_KEY('flarial'),
          () => invoke<boolean>('check_flarial_dll_up_to_date', { dllPath: path }),
          { ttlMs: UPTODATE_TTL, onUpdate: (v) => (flarial.upToDate = v) },
        )
      }
    } catch (e) {
      // A failed check is not "outdated": keep the installed copy marked current.
      flarial.upToDate = flarial.downloaded
    } finally {
      flarial.checking = false
      flarial.loaded = true
    }
  }

  async function refreshOderso() {
    oderso.error = ''
    try {
      oderso.downloaded = await invoke<boolean>('oderso_client_installed')
      oderso.checking = oderso.downloaded
      if (!oderso.downloaded) {
        invalidate(UPTODATE_KEY('oderso'))
        oderso.upToDate = false
      } else {
        oderso.upToDate = await swr<boolean>(
          UPTODATE_KEY('oderso'),
          () => invoke<boolean>('check_oderso_up_to_date'),
          { ttlMs: UPTODATE_TTL, onUpdate: (v) => (oderso.upToDate = v) },
        )
      }
    } catch (e) {
      oderso.upToDate = oderso.downloaded
    } finally {
      oderso.checking = false
      oderso.loaded = true
    }
  }

  async function refreshLevilamina() {
    levilamina.error = ''
    try {
      levilamina.downloaded = await invoke<boolean>('levilamina_client_installed')
      levilamina.checking = levilamina.downloaded
      if (!levilamina.downloaded) {
        invalidate(UPTODATE_KEY('levilamina'))
        levilamina.upToDate = false
      } else {
        levilamina.upToDate = await swr<boolean>(
          UPTODATE_KEY('levilamina'),
          () => invoke<boolean>('check_levilamina_up_to_date'),
          { ttlMs: UPTODATE_TTL, onUpdate: (v) => (levilamina.upToDate = v) },
        )
      }
    } catch (e) {
      levilamina.upToDate = levilamina.downloaded
    } finally {
      levilamina.checking = false
      levilamina.loaded = true
    }
  }

  function selectClient(name: string) {
    onChange({ ...settings, SelectedClient: name })
  }

  /** Live download queue, for real per-download progress and cancel. */
  type QueueEntry = { id: string; label: string; status: string; progress: number }
  let queue = $state<QueueEntry[]>([])
  let unlistenQueue: UnlistenFn | undefined

  function activeEntry(label: string): QueueEntry | undefined {
    return queue.find((e) => e.label === label && e.status === 'Downloading')
  }

  async function cancelDownload(label: string) {
    const entry = activeEntry(label)
    if (entry) await invoke('cancel_download', { id: entry.id }).catch(() => {})
  }

  let queueDisposed = false
  onMount(() => {
    listen<QueueEntry[]>('downloads-changed', (e) => {
      queue = e.payload
    }).then((fn) => {
      if (queueDisposed) fn()
      else unlistenQueue = fn
    })
  })
  onDestroy(() => {
    queueDisposed = true
    unlistenQueue?.()
  })

  function handleFlarialDownload() {
    return once('client-dl:flarial', async () => {
      if (flarial.downloading || deleting.flarial) return
      flarial.downloading = true
      flarial.error = ''
      // A previous attempt's error must not linger once the user retries.
      try {
        await invoke('download_flarial_client')
        invalidate(UPTODATE_KEY('flarial'))
        await refreshFlarial()
      } catch (e) {
        flarial.error = String(e)
      } finally {
        flarial.downloading = false
      }
    })
  }

  /** Delete with Undo: UI hides at once, the real delete runs after the Undo window. */
  const DELETE_CMD = { flarial: 'delete_flarial_client', oderso: 'delete_oderso_client', levilamina: 'delete_levilamina_client' } as const
  const DELETE_SELECTED = { flarial: 'Flarial Client', oderso: 'OderSo Client', levilamina: 'LeviLamina' } as const
  const DELETE_LABEL = { flarial: 'Flarial Client', oderso: 'OderSo Client', levilamina: 'LeviLamina' } as const

  function deferClientDelete(key: 'flarial' | 'oderso' | 'levilamina') {
    pendingDelete = ''
    if (deleting[key] || isBusy('client-dl:' + key)) return
    const read = () => (key === 'flarial' ? flarial : key === 'oderso' ? oderso : levilamina)
    const write = (s: ClientState) => {
      if (key === 'flarial') flarial = s
      else if (key === 'oderso') oderso = s
      else levilamina = s
    }
    const cur = read()
    if (cur.downloading) return
    const prev: ClientState = $state.snapshot(cur)
    prev.error = ''
    const wasSelected = settings.SelectedClient === DELETE_SELECTED[key]
    deferDelete({
      label: `Removed ${DELETE_LABEL[key]}`,
      hide: () => {
        deleting[key] = true
        write(freshState())
        if (wasSelected && key !== 'flarial') selectClient('Latite Client')
      },
      restore: () => {
        deleting[key] = false
        write(prev)
        if (wasSelected && key !== 'flarial' && settings.SelectedClient === 'Latite Client') selectClient(DELETE_SELECTED[key])
      },
      commit: async () => {
        try {
          await invoke(DELETE_CMD[key])
          invalidate(UPTODATE_KEY(key))
        } finally {
          deleting[key] = false
        }
      },
      onError: (e) => {
        read().error = String(e)
      },
    })
  }

  const handleFlarialDelete = () => deferClientDelete('flarial')
  const handleOderSoDelete = () => deferClientDelete('oderso')
  const handleLeviLaminaDelete = () => deferClientDelete('levilamina')

  function handleOderSoDownload() {
    return once('client-dl:oderso', async () => {
      if (oderso.downloading || deleting.oderso) return
      oderso.downloading = true
      oderso.error = ''
      try {
        await invoke('download_oderso_client')
        invalidate(UPTODATE_KEY('oderso'))
        oderso.downloaded = true
        oderso.upToDate = true
      } catch (e) {
        oderso.error = String(e)
      } finally {
        oderso.downloading = false
      }
    })
  }

  function handleLeviLaminaDownload() {
    return once('client-dl:levilamina', async () => {
      if (levilamina.downloading || deleting.levilamina) return
      levilamina.downloading = true
      levilamina.error = ''
      try {
        await invoke('download_levilamina_client')
        invalidate(UPTODATE_KEY('levilamina'))
        levilamina.downloaded = true
        levilamina.upToDate = true
      } catch (e) {
        levilamina.error = String(e)
      } finally {
        levilamina.downloading = false
      }
    })
  }

  function clearCustomDll() {
    const next = { ...settings, CustomDllPath: '' }
    if (settings.SelectedClient === 'Custom DLL') next.SelectedClient = 'Latite Client'
    onChange(next)
  }

  async function copyDllPath() {
    await navigator.clipboard?.writeText(customDllPath)
    copiedDllPath = true
    setTimeout(() => (copiedDllPath = false), 1500)
  }

  async function pickDllFile() {
    const path = await open({ multiple: false, filters: [{ name: 'DLL files', extensions: ['dll'] }] })
    if (typeof path === 'string' && path) {
      onChange({ ...settings, SelectedClient: 'Custom DLL', CustomDllPath: path })
    }
  }

  refreshFlarial()
  refreshOderso()
  refreshLevilamina()
  refreshInstalledMcVersion()
</script>
<style>
  .cv-end { margin-left: auto; }

  .cv-layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 290px;
    gap: 16px;
    align-items: start;
  }
  .cv-main { min-width: 0; display: flex; flex-direction: column; gap: 12px; }
  .cv-aside { min-width: 0; display: flex; flex-direction: column; gap: 12px; }
  .cv-inj {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line, var(--line));
  }
  .cv-inj > strong { font-size: 15px; font-weight: 600; color: var(--text); }
  .cv-inj-sub { font-size: 12px; color: var(--text-dim); }
  .cv-inj-list { margin-top: 12px; display: flex; flex-direction: column; }
  .cv-inj-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 0;
    border-bottom: 1px solid var(--line, var(--line));
  }
  .cv-inj-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .cv-inj-meta strong { font-size: 13px; font-weight: 600; color: var(--text); }
  .cv-inj-meta span { font-size: 12px; color: var(--text-dim); }
  .cv-sw {
    flex: none;
    width: 44px;
    height: 28px;
    padding: 4px;
    border: 0;
    border-radius: 999px;
    background: var(--bg-raised);
    display: flex;
    justify-content: flex-start;
    cursor: pointer;
    transition: background-color var(--t);
  }
  .cv-sw span { width: 20px; height: 20px; border-radius: 999px; background: var(--text); transition: transform var(--t); }
  .cv-sw.on { background: var(--accent); }
  .cv-sw.on span { transform: translateX(16px); }
  .cv-inj-delay { padding: 12px 0 4px; display: flex; flex-direction: column; gap: 8px; }
  .cv-inj-delay-top { display: flex; align-items: center; }
  .cv-inj-delay-top strong { font-size: 13px; font-weight: 600; color: var(--text); }
  .cv-inj-delay-top span { margin-left: auto; font-size: 12px; font-weight: 500; font-variant-numeric: tabular-nums; color: var(--text); }
  .cv-inj-delay input[type='range'] { width: 100%; accent-color: var(--accent); cursor: pointer; }
  .cv-inj-range { display: flex; justify-content: space-between; font-size: 11px; color: var(--text-dim); }
  @media (max-width: 900px) {
    .cv-layout { grid-template-columns: minmax(0, 1fr); }
  }

  /* Board: 16px cards on var(--bg-panel), a 40px icon header, one accent action per
     card (Download / Select), everything else in the header's more menu. */
  .cv-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
    align-items: start;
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

  /* Header row: 40px rounded tile, name over meta, trailing action. */
  .cv-head {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .cv-icon {
    width: 48px;
    height: 48px;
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
  .cv-icon img {
    width: 100%;
    height: 100%;
    padding: 8px;
    box-sizing: border-box;
    object-fit: contain;
  }
  .cv-glyph {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 12px;
    background: var(--bg-raised);
    color: var(--text-muted);
  }
  .cv-head-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .cv-title {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: 16px;
    font-weight: 600;
    line-height: 1.3;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cv-sub {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cv-desc {
    margin: 0;
    font-size: 13px;
    line-height: 1.45;
    color: var(--text-muted);
  }
  .cv-foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-height: 36px;
    margin-top: auto;
    padding-top: 0;
    border-top: 0;
  }
  .cv-foot-tools {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-left: 0;
    min-width: 0;
  }
  .cv-foot .cv-select,
  .cv-foot .cv-selected {
    flex: 0 0 auto;
  }

  /* 36px controls, radius 10. Accent is the primary action only. */
  .cv-select,
  .cv-selected {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 36px;
    padding: 0 16px;
    border: 1px solid transparent;
    border-radius: 10px;
    font: 600 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif;
    white-space: nowrap;
    cursor: pointer;
    transition: background-color var(--t), color var(--t);
  }
  .cv-select {
    background: var(--bg-raised);
    color: var(--text);
  }
  .cv-select:hover:not(:disabled) {
    background: var(--bg-raised);
  }
  .cv-select.is-primary {
    background: var(--accent);
    color: var(--on-accent);
  }
  .cv-select.is-primary:hover:not(:disabled) {
    background: var(--accent-hover);
    color: var(--on-accent);
    filter: none;
  }
  .cv-select:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .cv-selected {
    padding: 0;
    background: transparent;
    color: var(--text-muted);
    cursor: default;
  }
  .cv-selected.is-busy {
    color: var(--text-dim);
  }

  /* More actions: a native details menu, no script; it opens below the
     header control instead of above the footer. */
  .cv-more {
    position: relative;
    flex: none;
  }
  .cv-more > summary {
    list-style: none;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 10px;
    color: var(--text-dim);
    cursor: pointer;
    transition: background-color var(--t), color var(--t);
  }
  .cv-more > summary::-webkit-details-marker {
    display: none;
  }
  .cv-more > summary:hover,
  .cv-more[open] > summary {
    background: var(--bg-raised);
    color: var(--text);
  }
  .cv-card.is-active .cv-more > summary:hover,
  .cv-card.is-active .cv-more[open] > summary {
    background: var(--line);
  }
  .cv-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    z-index: 20;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 176px;
    padding: 4px;
    border-radius: 12px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.4);
  }
  .cv-menu-item {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    font: 500 12px 'Plus Jakarta Sans', 'Segoe UI', sans-serif;
    text-align: left;
    cursor: pointer;
    white-space: nowrap;
  }
  .cv-menu-item:hover:not(:disabled) {
    background: var(--bg-raised);
    color: var(--text);
  }
  .cv-menu-item.is-accent {
    color: var(--accent);
  }
  .cv-menu-item.is-danger {
    color: #ff8a8a;
  }
  .cv-menu-item:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .cv-menu .notification-badge {
    margin-left: auto;
  }

  /* Add-custom affordance: a dashed 16px card, not a coloured strip. */
  .drop-hint-row {
    margin-top: 4px;
    padding: 12px 16px;
    border: 1px dashed var(--line-strong);
    border-radius: 16px;
    background: transparent;
    color: var(--text-dim);
    font-size: 12px;
  }
  .drop-hint-row:hover {
    border-color: var(--accent);
    background: var(--accent-bg);
    color: var(--text-muted);
  }
</style>

{#snippet ico(d: string)}
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={d} /></svg>
{/snippet}

{#snippet deleteControl(key: 'flarial' | 'oderso' | 'levilamina', onConfirm: () => void)}
  {#if pendingDelete === key}
    <button
      type="button"
      class="cv-menu-item is-danger"
      aria-label={t('tt.confirmDelete')}
      onclick={onConfirm}
      onmousedown={(e) => e.stopPropagation()}
    >
      {@render ico('M5 12l5 5 9-10')} {t('tt.confirmDelete')}
    </button>
    <button
      type="button"
      class="cv-menu-item"
      aria-label={t('tt.cancel')}
      onclick={() => (pendingDelete = '')}
      onmousedown={(e) => e.stopPropagation()}
    >
      {@render ico('M6 6l12 12M18 6L6 18')} {t('tt.cancel')}
    </button>
  {:else}
    <button
      type="button"
      class="cv-menu-item"
      aria-label={t('tt.delete')}
      onclick={() => (pendingDelete = key)}
      onmousedown={(e) => e.stopPropagation()}
    >
      {@render ico('M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13')} {t('tt.delete')}
    </button>
  {/if}
{/snippet}

{#snippet selectCtl(name: string, enabled: boolean)}
  {#if settings.SelectedClient === name}
    <span class="cv-selected">{@render ico('M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0zM8 12l3 3 5-6')} Selected</span>
  {:else}
    <button type="button" class="cv-select" disabled={!enabled} onclick={() => selectClient(name)} onmousedown={(e) => e.stopPropagation()}>
      Select
    </button>
  {/if}
{/snippet}

{#snippet compatNotice(name: string)}
  <span class="compat-warn-icon" data-tooltip={compatTooltip(name)} aria-label={t('tt.compatibilityNotice')}>{@render ico('M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 8v.5M12 11v5')}</span>
{/snippet}

<PanelHeader title={t('panel.clients')} {onBack} {breadcrumb} {onBreadcrumbJump} />

{#snippet injSwitch(on: boolean, label: string, flip: () => void)}
  <button type="button" role="switch" class="cv-sw" class:on aria-checked={on} aria-label={label} onclick={flip} onmousedown={(e) => e.stopPropagation()}><span></span></button>
{/snippet}

<div class="panel-body">
  <div class="cv-layout">
  <div class="cv-main">
  <div class="cv-grid">
  <article class="cv-card" class:is-active={settings.SelectedClient === 'Vanilla'} style="--cv-tint:{CLIENT_TINT.Vanilla}">
    <div class="cv-head">
      <span class="cv-icon"><img src="/images/mc-logo.png" alt="Vanilla" loading="lazy" decoding="async" /></span>
      <div class="cv-head-text">
        <div class="cv-title" title={t('x.vanilla')}>{t('x.vanilla')}</div>
        <div class="cv-sub" title="Launches Minecraft with no DLL injection">Launches Minecraft with no DLL injection</div>
      </div>
    </div>
    <p class="cv-desc">{t('client.vanillaDesc')}</p>
    <div class="cv-foot">
      {@render selectCtl('Vanilla', true)}
    </div>
  </article>

  <article class="cv-card" class:is-active={settings.SelectedClient === 'Flarial Client'} style="--cv-tint:{CLIENT_TINT.Flarial}">
    <div class="cv-head">
      <span class="cv-icon"><img src="/images/clients/flarial.svg" alt="Flarial Client" loading="lazy" decoding="async" /></span>
      <div class="cv-head-text">
        <div class="cv-title" title="Flarial Client">
          Flarial Client
          {#if flarial.downloaded && !isKnownCompatible('Flarial Client')}
            {@render compatNotice('Flarial Client')}
          {/if}
        </div>
        <div class="cv-sub">
          {#if !flarial.loaded}
            <span class="skeleton skeleton-line" style="display:inline-block;width:96px"></span>
          {:else if flarial.downloaded}
            {#if flarial.checking}
              <span class="client-card-note">{@render ico('M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7')} Checking…</span>
            {:else if flarial.upToDate}
              <span class="tag-uptodate">{@render ico('M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0zM8 12l3 3 5-6')} Up to date</span>
            {:else if flarial.downloading}
              <span class="tag-uptodate">{@render ico('M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7')} Updating…</span>
            {:else}
              <span class="tag-outdated">{@render ico('M12 4l9 16H3zM12 10v4M12 17.5v.5')} Update available</span>
            {/if}
          {:else}
            <span class="client-card-note">{t('x.notDownloaded')}</span>
          {/if}
        </div>
      </div>
      {#if flarial.downloaded && !flarial.downloading}
        <details class="cv-more">
          <summary aria-label="More actions" onmousedown={(e) => e.stopPropagation()}>{@render ico('M6 12h.01M12 12h.01M18 12h.01')}</summary>
          <div class="cv-menu">
            {#if !flarial.upToDate && !flarial.checking}
              <button type="button" class="cv-menu-item is-accent" aria-label={t('tt.update')} disabled={isBusy('client-dl:flarial')} onclick={handleFlarialDownload} onmousedown={(e) => e.stopPropagation()}>{@render ico('M12 19V5M5 12l7-7 7 7')} Update</button>
            {/if}
            {@render deleteControl('flarial', handleFlarialDelete)}
          </div>
        </details>
      {/if}
    </div>
    <p class="cv-desc">Feature-rich Bedrock client with modules, HUD customization, and active development.</p>
    {#if flarial.error}<span class="error-text">{flarial.error}</span>{/if}
    <div class="cv-foot">
      {#if !flarial.loaded}
        <span class="skeleton skeleton-line" style="display:inline-block;width:72px;height:28px"></span>
      {:else if !flarial.downloaded && !flarial.downloading}
        <button type="button" class="cv-select is-primary" disabled={isBusy('client-dl:flarial') || !!deleting.flarial} onclick={handleFlarialDownload} onmousedown={(e) => e.stopPropagation()}>{@render ico('M12 3v12M7 10l5 5 5-5M4 20h16')} Download</button>
      {:else if flarial.downloaded}
        {@render selectCtl('Flarial Client', true)}
      {:else}
        <span class="cv-selected is-busy">{@render ico('M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7')} Installing…</span>
      {/if}
      {#if flarial.downloading}
        <div class="cv-foot-tools">
          <InlineProgress progress={activeEntry('Flarial Client')?.progress ?? 0} showSpinner onCancel={() => cancelDownload('Flarial Client')} />
        </div>
      {/if}
    </div>
  </article>

  <article class="cv-card" class:is-active={settings.SelectedClient === 'Latite Client'} style="--cv-tint:{CLIENT_TINT.Latite}">
    <div class="cv-head">
      <span class="cv-icon"><img src="/images/clients/latite.png" alt="Latite Client" loading="lazy" decoding="async" /></span>
      <div class="cv-head-text">
        <div class="cv-title" title="Latite Client">Latite Client</div>
        <div class="cv-sub" title="Versioned GitHub releases">Versioned GitHub releases</div>
      </div>
      <details class="cv-more">
        <summary aria-label="More actions" onmousedown={(e) => e.stopPropagation()}>{@render ico('M6 12h.01M12 12h.01M18 12h.01')}</summary>
        <div class="cv-menu">
          <button type="button" class="cv-menu-item" aria-label={t('tt.viewVersions')} onclick={openVersions} onmousedown={(e) => e.stopPropagation()}>{@render ico('M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2')} Versions{#if versionsHasBadge}<span class="notification-badge"></span>{/if}</button>
        </div>
      </details>
    </div>
    <p class="cv-desc">Classic Minecraft Bedrock client. Choose a specific release from the Versions panel.</p>
    <div class="cv-foot">
      {@render selectCtl('Latite Client', true)}
    </div>
  </article>

  <article class="cv-card" class:is-active={settings.SelectedClient === 'OderSo Client'} style="--cv-tint:{CLIENT_TINT.OderSo}">
    <div class="cv-head">
      <span class="cv-icon"><img src="/images/clients/oderso.png" alt="OderSo Client" loading="lazy" decoding="async" /></span>
      <div class="cv-head-text">
        <div class="cv-title" title="OderSo Client">
          OderSo Client
          {#if oderso.downloaded && !isKnownCompatible('OderSo Client')}
            {@render compatNotice('OderSo Client')}
          {/if}
        </div>
        <div class="cv-sub">
          {#if !oderso.loaded}
            <span class="skeleton skeleton-line" style="display:inline-block;width:96px"></span>
          {:else if oderso.downloaded}
            {#if oderso.checking}
              <span class="client-card-note">{@render ico('M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7')} Checking…</span>
            {:else if oderso.upToDate}
              <span class="tag-uptodate">{@render ico('M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0zM8 12l3 3 5-6')} Up to date</span>
            {:else if oderso.downloading}
              <span class="tag-uptodate">{@render ico('M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7')} Updating…</span>
            {:else}
              <span class="tag-outdated">{@render ico('M12 4l9 16H3zM12 10v4M12 17.5v.5')} Update available</span>
            {/if}
          {:else}
            <span class="client-card-note">{t('x.notDownloaded')}</span>
          {/if}
        </div>
      </div>
      {#if !oderso.downloading}
        <details class="cv-more">
          <summary aria-label="More actions" onmousedown={(e) => e.stopPropagation()}>{@render ico('M6 12h.01M12 12h.01M18 12h.01')}</summary>
          <div class="cv-menu">
            <button type="button" class="cv-menu-item" aria-label={t('tt.viewVersions')} onclick={openVersions} onmousedown={(e) => e.stopPropagation()}>{@render ico('M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2')} Versions{#if versionsHasBadge}<span class="notification-badge"></span>{/if}</button>
            {#if oderso.downloaded && !oderso.upToDate && !oderso.checking}
              <button type="button" class="cv-menu-item is-accent" aria-label={t('tt.update')} disabled={isBusy('client-dl:oderso')} onclick={handleOderSoDownload} onmousedown={(e) => e.stopPropagation()}>{@render ico('M12 19V5M5 12l7-7 7 7')} Update</button>
            {/if}
            {#if oderso.downloaded}
              {@render deleteControl('oderso', handleOderSoDelete)}
            {/if}
          </div>
        </details>
      {/if}
    </div>
    <p class="cv-desc">{t('client.oderSoDesc')}</p>
    {#if oderso.error}<span class="error-text">{oderso.error}</span>{/if}
    <div class="cv-foot">
      {#if !oderso.loaded}
        <span class="skeleton skeleton-line" style="display:inline-block;width:72px;height:28px"></span>
      {:else if !oderso.downloaded && !oderso.downloading}
        <button type="button" class="cv-select is-primary" disabled={isBusy('client-dl:oderso') || !!deleting.oderso} onclick={handleOderSoDownload} onmousedown={(e) => e.stopPropagation()}>{@render ico('M12 3v12M7 10l5 5 5-5M4 20h16')} Download</button>
      {:else if oderso.downloaded}
        {@render selectCtl('OderSo Client', true)}
      {:else}
        <span class="cv-selected is-busy">{@render ico('M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7')} Installing…</span>
      {/if}
      {#if oderso.downloading}
        <div class="cv-foot-tools">
          <InlineProgress progress={activeEntry('OderSo Client')?.progress ?? 0} showSpinner onCancel={() => cancelDownload('OderSo Client')} />
        </div>
      {/if}
    </div>
  </article>

  <article class="cv-card" class:is-active={settings.SelectedClient === 'LeviLamina'} style="--cv-tint:{CLIENT_TINT.LeviLamina}">
    <div class="cv-head">
      <span class="cv-icon"><img src="/images/clients/levi-lamina.svg" alt="LeviLamina" loading="lazy" decoding="async" /></span>
      <div class="cv-head-text">
        <div class="cv-title" title="LeviLamina">
          LeviLamina
          {#if levilamina.downloaded && !isKnownCompatible('LeviLamina')}
            {@render compatNotice('LeviLamina')}
          {/if}
        </div>
        <div class="cv-sub">
          {#if !levilamina.loaded}
            <span class="skeleton skeleton-line" style="display:inline-block;width:96px"></span>
          {:else if levilamina.downloaded}
            {#if levilamina.checking}
              <span class="client-card-note">{@render ico('M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7')} Checking…</span>
            {:else if levilamina.upToDate}
              <span class="tag-uptodate">{@render ico('M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0zM8 12l3 3 5-6')} Up to date</span>
            {:else if levilamina.downloading}
              <span class="tag-uptodate">{@render ico('M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7')} Updating…</span>
            {:else}
              <span class="tag-outdated">{@render ico('M12 4l9 16H3zM12 10v4M12 17.5v.5')} Update available</span>
            {/if}
          {:else}
            <span class="client-card-note">{t('x.notDownloaded')}</span>
          {/if}
        </div>
      </div>
      {#if levilamina.downloaded && !levilamina.downloading}
        <details class="cv-more">
          <summary aria-label="More actions" onmousedown={(e) => e.stopPropagation()}>{@render ico('M6 12h.01M12 12h.01M18 12h.01')}</summary>
          <div class="cv-menu">
            <button type="button" class="cv-menu-item" aria-label={t('tt.browseLevilaminaMods')} onclick={openLeviLaminaMods} onmousedown={(e) => e.stopPropagation()}>{@render ico('M10 3h4v3a2 2 0 1 0 4 0V3h3v7h-3a2 2 0 1 0 0 4h3v7h-7v-3a2 2 0 1 0-4 0v3H3v-7h3a2 2 0 1 0 0-4H3V3z')} Mods</button>
            {#if !levilamina.upToDate && !levilamina.checking}
              <button type="button" class="cv-menu-item is-accent" aria-label={t('tt.update')} disabled={isBusy('client-dl:levilamina')} onclick={handleLeviLaminaDownload} onmousedown={(e) => e.stopPropagation()}>{@render ico('M12 19V5M5 12l7-7 7 7')} Update</button>
            {/if}
            {@render deleteControl('levilamina', handleLeviLaminaDelete)}
          </div>
        </details>
      {/if}
    </div>
    <p class="cv-desc">{t('client.leviLaminaDesc')}</p>
    {#if levilamina.error}<span class="error-text">{levilamina.error}</span>{/if}
    <div class="cv-foot">
      {#if !levilamina.loaded}
        <span class="skeleton skeleton-line" style="display:inline-block;width:72px;height:28px"></span>
      {:else if !levilamina.downloaded && !levilamina.downloading}
        <button type="button" class="cv-select is-primary" disabled={isBusy('client-dl:levilamina') || !!deleting.levilamina} onclick={handleLeviLaminaDownload} onmousedown={(e) => e.stopPropagation()}>{@render ico('M12 3v12M7 10l5 5 5-5M4 20h16')} Download</button>
      {:else if levilamina.downloaded}
        {@render selectCtl('LeviLamina', true)}
      {:else}
        <span class="cv-selected is-busy">{@render ico('M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7')} Installing…</span>
      {/if}
      {#if levilamina.downloading}
        <div class="cv-foot-tools">
          <InlineProgress progress={activeEntry('LeviLamina')?.progress ?? 0} showSpinner onCancel={() => cancelDownload('LeviLamina')} />
        </div>
      {/if}
    </div>
  </article>

  {#if customDllPath}
    <article
      class="cv-card"
      class:is-active={settings.SelectedClient === 'Custom DLL'}
      style="--cv-tint:{CLIENT_TINT.Custom}"
    >
      <div class="cv-head">
        <span class="cv-icon"><span class="cv-glyph">{@render ico('M14 3H6v18h12V7zM14 3v4h4M10 13l-2 2 2 2M14 13l2 2-2 2')}</span></span>
        <div class="cv-head-text">
          <div class="cv-title" title={customDllPath}>{fileName(customDllPath)}</div>
          <div class="cv-sub" title={customDllPath}>{customDllPath}</div>
        </div>
        <details class="cv-more">
          <summary aria-label="More actions" onmousedown={(e) => e.stopPropagation()}>{@render ico('M6 12h.01M12 12h.01M18 12h.01')}</summary>
          <div class="cv-menu">
            <button type="button" class="cv-menu-item" aria-label={t('tt.copyPath')} onclick={copyDllPath} onmousedown={(e) => e.stopPropagation()}>{@render ico(copiedDllPath ? 'M5 12l5 5 9-10' : 'M9 9h11v11H9zM5 15V4h11')} {t('tt.copyPath')}</button>
            <button type="button" class="cv-menu-item" aria-label={t('tt.remove')} onclick={clearCustomDll} onmousedown={(e) => e.stopPropagation()}>{@render ico('M6 6l12 12M18 6L6 18')} {t('tt.remove')}</button>
          </div>
        </details>
      </div>
      <p class="cv-desc">{t('x.customDllLoadedViaDragAndDropOrFilePicke')}</p>
      <div class="cv-foot">
        {@render selectCtl('Custom DLL', true)}
      </div>
    </article>
  {/if}
  </div>

  <div class="drop-hint-row">
    {@render ico('M14 3H6v18h12V9zM12 11v6m-3-3 3 3 3-3')}
    <span>{t('client.dragDllHint')}</span>
    <button
      class="btn-sm cv-end"
      onclick={pickDllFile}
      onmousedown={(e) => e.stopPropagation()}
    >
      {@render ico('M3 7a2 2 0 0 1 2-2h4l2 2h8v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z')} {t('common.browse')}
    </button>
  </div>

  </div>

  <aside class="cv-aside" aria-label="Injection">
    <div class="cv-inj">
      <strong>Injection</strong>
      <span class="cv-inj-sub">Applies to every Bedrock DLL client</span>
      <div class="cv-inj-list">
        <div class="cv-inj-row">
          <div class="cv-inj-meta"><strong>Auto-inject</strong><span>Inject as soon as Minecraft opens</span></div>
          {@render injSwitch(!!settings.AutoInject, 'Auto-inject', () => onChange({ ...settings, AutoInject: !settings.AutoInject }))}
        </div>
        <div class="cv-inj-row">
          <div class="cv-inj-meta"><strong>Verify injection</strong><span>Confirm the DLL loaded before the game continues</span></div>
          {@render injSwitch(!!settings.VerifyInjection, 'Verify injection', () => onChange({ ...settings, VerifyInjection: !settings.VerifyInjection }))}
        </div>
        <div class="cv-inj-row">
          <div class="cv-inj-meta"><strong>Prevent game suspend</strong><span>Keep Minecraft running in the background</span></div>
          {@render injSwitch(!!settings.PreventGameSuspend, 'Prevent game suspend', () => onChange({ ...settings, PreventGameSuspend: !settings.PreventGameSuspend }))}
        </div>
        <div class="cv-inj-delay">
          <div class="cv-inj-delay-top"><strong>Injection delay</strong><span>{settings.InjectionDelayMs / 1000}s</span></div>
          <input
            type="range"
            min="500"
            max="15000"
            step="500"
            value={settings.InjectionDelayMs}
            aria-label="Injection delay"
            oninput={(e) => onChange({ ...settings, InjectionDelayMs: Number((e.currentTarget as HTMLInputElement).value) })}
            onmousedown={(e) => e.stopPropagation()}
          />
          <div class="cv-inj-range"><span>0.5s</span><span>15s</span></div>
        </div>
      </div>
    </div>
  </aside>
  </div>
</div>
