<script lang="ts">
  import { t } from './i18nStore.svelte'
  // Ported from the "downloads" panel in Home.razor (lines 4561-4652) /
  // Home.Downloads.cs. Backed by `gl_download::DownloadQueue`'s
  // `active_entries()` registry (see src-tauri/src/commands/downloads.rs) —
  // every download submitted anywhere in the app through `state.downloads`
  // shows up here.
  //
  // The original re-rendered on `DownloadService.Changed`
  // (`OnDownloadsChanged` in Home.Downloads.cs); that event is now bridged to
  // the `downloads-changed` Tauri event, which carries the whole snapshot. So
  // this listens rather than polling on a timer — the poll was both a
  // divergence and needless wake-ups on the N5100 target.
  import { invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { onDestroy, onMount } from 'svelte'
  import IconBtn from './components/IconBtn.svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import PanelTabs from './components/PanelTabs.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import { once } from './ui/once'
  import { deferDelete } from './ui/undo'

  let { onBack, onOpenSettings, onOpenCredits }: {
    onBack?: () => void
    onOpenSettings?: () => void
    onOpenCredits?: () => void
  } = $props()

  type DownloadEntry = {
    id: string
    label: string
    status: 'Queued' | 'Downloading' | 'Completed' | 'Failed' | 'Cancelled' | 'Paused'
    progress: number
    downloaded_bytes: number
    total_bytes: number
    error: string | null
    finished_at_unix_ms: number | null
  }

  let entries = $state<DownloadEntry[]>([])
  let loaded = $state(false)
  let unlisten: UnlistenFn | undefined
  let listenerDisposed = false

  /// Port of `FormatSize` (Home.razor.cs:692). The C# format string is
  /// `0.##`: up to two decimals with trailing zeros trimmed, applied at every
  /// unit including bytes.
  function formatSize(bytes: number): string {
    if (!bytes || bytes <= 0) return '0 B'
    const units = ['B', 'KB', 'MB', 'GB']
    let v = bytes
    let i = 0
    while (v >= 1024 && i < units.length - 1) {
      v /= 1024
      i++
    }
    const rounded = Math.round(v * 100) / 100
    return `${rounded} ${units[i]}`
  }

  /// Translated display text for a backend status enum value.
  function statusLabel(status: DownloadEntry['status']): string {
    switch (status) {
      case 'Downloading': return t('status.downloading')
      case 'Completed': return t('status.completed')
      case 'Failed': return t('status.failed')
      case 'Cancelled': return t('status.cancelled')
      case 'Paused': return t('label.paused')
      case 'Queued': return t('status.queued')
    }
    return status
  }

  /// When a finished entry settled, as a local date/time. Empty while in flight.
  function formatWhen(ms: number | null): string {
    if (!ms) return ''
    return new Date(ms).toLocaleString(undefined, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })
  }

  function statusIcon(status: DownloadEntry['status']) {
    switch (status) {
      case 'Downloading': return 'fa-solid fa-arrow-down'
      case 'Completed': return 'fa-solid fa-circle-check'
      case 'Failed': return 'fa-solid fa-circle-xmark'
      case 'Cancelled': return 'fa-solid fa-ban'
      case 'Paused': return 'fa-solid fa-pause'
      default: return 'fa-solid fa-circle-question'
    }
  }

  async function refresh() {
    try {
      entries = await invoke<DownloadEntry[]>('list_downloads')
    } catch {
      // Non-fatal — keep showing the last known list.
    } finally {
      loaded = true
    }
  }

  // Each action is a fire-and-forget button; failures are logged rather than
  // left as unhandled promise rejections.
  const logFailure = (e: unknown) => console.warn('download action failed:', e)

  // Every action is keyed per entry so a double-click sends one command only.
  function cancel(entry: DownloadEntry) {
    return once('dl-act:' + entry.id, () => invoke('cancel_download', { id: entry.id }).catch(logFailure))
  }

  /** Entries removed optimistically (Undo window): hidden even if a downloads-changed snapshot still lists them. */
  let hiddenIds = $state<Set<string>>(new Set())
  function setHidden(id: string, on: boolean) {
    const next = new Set(hiddenIds)
    if (on) next.add(id)
    else next.delete(id)
    hiddenIds = next
  }

  function remove(entry: DownloadEntry) {
    if (hiddenIds.has(entry.id)) return
    deferDelete({
      label: `Removed "${entry.label}" from the list`,
      hide: () => setHidden(entry.id, true),
      restore: () => setHidden(entry.id, false),
      commit: async () => {
        try {
          await invoke('remove_download', { id: entry.id })
        } finally {
          setHidden(entry.id, false)
        }
        // The backend event may have fired before the id was un-hidden; resync.
        refresh()
      },
    })
  }

  function retryOne(entry: DownloadEntry) {
    return once('dl-act:' + entry.id, () => invoke('retry_download', { id: entry.id }).catch(logFailure))
  }

  // QOL: pause/resume — pausing keeps the partial file on disk so resume
  // continues via a Range request instead of restarting from zero.
  function pauseOne(entry: DownloadEntry) {
    return once('dl-act:' + entry.id, () => invoke('pause_download', { id: entry.id }).catch(logFailure))
  }
  function resumeOne(entry: DownloadEntry) {
    return once('dl-act:' + entry.id, () => invoke('resume_download', { id: entry.id }).catch(logFailure))
  }

  function clearFinished() {
    return once('dl-clear', () => invoke('clear_finished_downloads').catch(logFailure))
  }

  let retrying = $state(false)
  function retryAllFailed() {
    return once('dl-retry-all', async () => {
      retrying = true
      try {
        await invoke('retry_failed_downloads')
      } catch (e) {
        logFailure(e)
      } finally {
        retrying = false
      }
    })
  }

  onMount(() => {
    // One read for whatever was already in flight before the panel opened,
    // then live updates.
    refresh()
    listen<DownloadEntry[]>('downloads-changed', (e) => {
      entries = e.payload
    }).then((fn) => {
      if (listenerDisposed) fn()
      else unlisten = fn
    })
  })
  onDestroy(() => {
    listenerDisposed = true
    unlisten?.()
  })

  // `Paused` counts as neither active nor finished — it has its own section
  // below, and (matching the backend's `clear_finished`, which deliberately
  // keeps Paused entries so `resume` still has something to resume) isn't
  // touched by "Clear finished" either.
  let visible = $derived(hiddenIds.size === 0 ? entries : entries.filter((e) => !hiddenIds.has(e.id)))
  let hasFinished = $derived(visible.some((e) => e.status !== 'Downloading' && e.status !== 'Queued' && e.status !== 'Paused'))
  let hasFailed = $derived(visible.some((e) => e.status === 'Failed'))
  let active = $derived(visible.filter((e) => e.status === 'Downloading' || e.status === 'Queued'))
  let paused = $derived(visible.filter((e) => e.status === 'Paused'))
  let finished = $derived(visible.filter((e) => e.status !== 'Downloading' && e.status !== 'Queued' && e.status !== 'Paused'))
</script>

{#snippet ico(d: string)}
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={d} /></svg>
{/snippet}

{#snippet glyph(status: string)}
  {#if status === 'Downloading'}
    {@render ico('M12 5v14m-6-6 6 6 6-6')}
  {:else if status === 'Completed'}
    {@render ico('M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0zM8 12l3 3 5-6')}
  {:else if status === 'Failed'}
    {@render ico('M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0zM9 9l6 6M15 9l-6 6')}
  {:else if status === 'Cancelled'}
    {@render ico('M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0zM5.6 5.6l12.8 12.8')}
  {:else if status === 'Paused'}
    {@render ico('M9 5v14M15 5v14')}
  {:else}
    {@render ico('M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0zM9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .9-1 1.6M12 17v.5')}
  {/if}
{/snippet}

<PanelHeader title={t('panel.downloads')} {onBack}>
  {#snippet extraActions()}
    {#if hasFailed}
      <button
        type="button"
        class="panel-icon-btn {retrying ? 'spinning' : ''}"
        data-tooltip={t('tt.retryAllFailed')}
        aria-label={t('tt.retryAllFailed')}
        disabled={retrying}
        onclick={retryAllFailed}
      >
        {@render ico('M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7')}
      </button>
    {/if}
  {/snippet}
</PanelHeader>

<div class="panel-body dl-body">
  {#if !loaded}
    <ListSkeleton rows={4} />
  {:else if visible.length === 0}
    <div class="empty-state">
      {@render ico('M12 3v12m-5-5 5 5 5-5M4 20h16')}
      <span>{t('empty.noDownloadsYet')}</span>
      <small>{t('empty.versionsModsPacksYouDownloadThis')}</small>
    </div>
  {:else}
    {#if active.length > 0}
      <section class="dl-section" aria-label={t('label.active')}>
        <div class="dl-head">
          <h2>{t('label.active')} ({active.length})</h2>
        </div>
        <div class="dl-list">
          {#each active as entry (entry.id)}
            <div class="dl-row dl-row-active">
              <span class="dl-glyph">{@render glyph(entry.status)}</span>
              <div class="dl-main">
                <span class="dl-name" title={entry.label}>{entry.label}</span>
                <div class="progress-bar-wrap">
                  <div class="progress-bar-fill" style="width:100%;transform:scaleX({Math.max(0, Math.min(1, entry.progress))});transform-origin:left;transition:transform .25s linear"></div>
                </div>
              </div>
              <div class="dl-meter">
                <strong class="dl-num-strong">{entry.status === 'Downloading' ? `${(entry.progress * 100).toFixed(0)}%` : statusLabel(entry.status)}</strong>
                {#if entry.total_bytes > 0}
                  <span class="dl-num">{formatSize(entry.downloaded_bytes)} / {formatSize(entry.total_bytes)}</span>
                {/if}
              </div>
              <div class="dl-actions">
                {#if entry.status === 'Downloading'}
                  <button type="button" class="dl-act" aria-label={t('tt.pause')} title={t('tt.pause')} onclick={() => pauseOne(entry)}>
                    {@render ico('M9 5v14M15 5v14')}
                  </button>
                {/if}
                <details class="dl-more">
                  <summary aria-label="More actions">{@render ico('M6 12h.01M12 12h.01M18 12h.01')}</summary>
                  <div class="dl-menu">
                    <button type="button" class="dl-menu-item is-danger" onclick={() => cancel(entry)}>{@render ico('M6 6l12 12M18 6L6 18')} {t('common.cancel')}</button>
                  </div>
                </details>
              </div>
            </div>
          {/each}
        </div>
      </section>
    {/if}

    {#if paused.length > 0 || finished.length > 0}
      <section class="dl-section" aria-label={t('label.finished')}>
        <div class="dl-head">
          <h2>{t('label.finished')} ({paused.length + finished.length})</h2>
          {#if hasFinished}
            <button type="button" class="dl-clear" onclick={clearFinished}>
              {@render ico('M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13')}
              {t('tt.clearFinished')}
            </button>
          {/if}
        </div>
        <div class="dl-list">
          {#each visible.filter((e) => e.status !== 'Downloading' && e.status !== 'Queued') as entry (entry.id)}
            <div
              class="dl-row dl-row-hist"
              class:is-done={entry.status === 'Completed'}
              class:is-failed={entry.status === 'Failed'}
              class:is-paused={entry.status === 'Paused'}
            >
              <span class="dl-dot" aria-hidden="true"></span>
              <div class="dl-main">
                <span class="dl-name" title={entry.label}>{entry.label}</span>
                <span class="dl-sub">
                  {#if entry.status === 'Failed'}
                    {t('status.failed')}{entry.error ? `: ${entry.error}` : ''}
                  {:else if entry.status === 'Paused'}
                    {t('label.paused')}{entry.total_bytes > 0 ? ` · ${(entry.progress * 100).toFixed(0)}%` : ''}
                  {:else}
                    {statusLabel(entry.status)}{entry.status === 'Completed' && entry.total_bytes > 0 ? ` · ${formatSize(entry.total_bytes)}` : ''}
                  {/if}
                </span>
              </div>
              <div class="dl-when">{entry.finished_at_unix_ms ? formatWhen(entry.finished_at_unix_ms) : ''}</div>
              <div class="dl-actions">
                {#if entry.status === 'Failed' || entry.status === 'Cancelled'}
                  <button type="button" class="dl-btn" onclick={() => retryOne(entry)}>{t('common.retry')}</button>
                {:else if entry.status === 'Paused'}
                  <button type="button" class="dl-btn" onclick={() => resumeOne(entry)}>{t('tt.resume')}</button>
                {/if}
                {#if entry.status === 'Failed' || entry.status === 'Paused'}
                  <details class="dl-more">
                    <summary aria-label="More actions">{@render ico('M6 12h.01M12 12h.01M18 12h.01')}</summary>
                    <div class="dl-menu">
                      {#if entry.status === 'Paused'}
                        <button type="button" class="dl-menu-item is-danger" onclick={() => cancel(entry)}>{@render ico('M6 6l12 12M18 6L6 18')} {t('common.cancel')}</button>
                      {:else}
                        <button type="button" class="dl-menu-item is-danger" onclick={() => remove(entry)}>{@render ico('M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13')} {t('tt.remove')}</button>
                      {/if}
                    </div>
                  </details>
                {:else}
                  <button type="button" class="dl-act" aria-label={t('tt.remove')} title={t('tt.remove')} onclick={() => remove(entry)}>
                    {@render ico('M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13')}
                  </button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      </section>
    {/if}
  {/if}
</div>

<style>
  /* Two sections, like the mock: Active rows are 72px with a progress rail
     under the name and a right-aligned meter; Finished rows are 56px with a
     status dot, a coloured state line and a trailing action. Every surface is
     a flat card on var(--bg-panel) with a 16px radius. */
  .dl-body {
    padding: 16px 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    overflow-y: auto;
  }
  .dl-section {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .dl-head {
    display: flex;
    align-items: center;
    min-height: 20px;
  }
  .dl-head h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .dl-clear {
    margin-left: auto;
    height: 32px;
    padding: 0 12px;
    display: flex;
    align-items: center;
    gap: 6px;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    background: transparent;
    color: var(--text-muted);
    font: 600 12px 'Plus Jakarta Sans', 'Segoe UI', sans-serif;
    cursor: pointer;
  }
  .dl-clear svg {
    width: 13px;
    height: 13px;
  }
  .dl-clear:hover {
    color: var(--text);
    background: var(--line);
  }

  .dl-list {
    display: flex;
    flex-direction: column;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    overflow: hidden;
  }
  .dl-row {
    display: flex;
    align-items: center;
    gap: 12px;
    box-sizing: border-box;
    padding: 0 16px;
    border-bottom: 1px solid var(--line-strong);
  }
  .dl-row:last-child {
    border-bottom: 0;
  }
  .dl-row-active {
    height: 72px;
  }
  .dl-row-hist {
    height: 56px;
  }

  .dl-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .dl-row-hist .dl-main {
    gap: 4px;
  }
  .dl-name {
    display: block;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
    line-height: 1.35;
  }
  .dl-row-hist .dl-name {
    font-size: 13px;
  }
  .dl-sub {
    display: block;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    line-height: 1.35;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .dl-row-hist.is-failed .dl-sub {
    color: var(--red);
  }
  .dl-row-hist.is-paused .dl-sub {
    color: var(--orange);
  }

  .dl-glyph {
    width: 18px;
    height: 18px;
    flex: none;
    display: grid;
    place-items: center;
    color: var(--text-dim);
  }
  .dl-glyph svg {
    width: 16px;
    height: 16px;
  }
  .dl-dot {
    width: 8px;
    height: 8px;
    border-radius: 999px;
    background: var(--text-dim);
    flex: none;
  }
  .dl-row-hist.is-done .dl-dot {
    background: var(--green);
  }
  .dl-row-hist.is-failed .dl-dot {
    background: var(--red);
  }
  .dl-row-hist.is-paused .dl-dot {
    background: var(--orange);
  }

  .dl-meter {
    width: 176px;
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 2px;
    font-variant-numeric: tabular-nums;
  }
  .dl-num-strong {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }
  .dl-num {
    font-size: 12px;
    color: var(--text-dim);
  }
  .dl-when {
    min-width: 112px;
    flex: none;
    font-size: 12px;
    color: var(--text-dim);
    text-align: right;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .dl-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    flex: none;
    width: 104px;
  }
  .dl-row-active .dl-actions {
    width: auto;
  }

  .dl-act,
  .dl-more > summary {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text-muted);
    cursor: pointer;
    list-style: none;
  }
  .dl-act:hover,
  .dl-more > summary:hover,
  .dl-more[open] > summary {
    background: var(--bg-item-hover);
    border-color: color-mix(in srgb, var(--text) 16%, transparent);
    color: var(--text);
  }
  .dl-btn {
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text);
    font: 600 12px 'Plus Jakarta Sans', 'Segoe UI', sans-serif;
    cursor: pointer;
    white-space: nowrap;
  }
  .dl-btn:hover {
    background: var(--bg-item-hover);
  }
  .dl-more {
    position: relative;
  }
  .dl-more > summary::-webkit-details-marker {
    display: none;
  }
  .dl-more > summary svg {
    width: 15px;
    height: 15px;
  }

  .progress-bar-wrap {
    width: 100%;
    height: 6px;
    border-radius: 999px;
    background: var(--bg-inset);
    overflow: hidden;
  }
  .progress-bar-fill {
    height: 100%;
    border-radius: 999px;
    background: var(--text-muted);
    transition: none !important;
  }

  .dl-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 5;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 152px;
    padding: 4px;
    border-radius: 12px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
  }
  .dl-menu-item {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 8px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    font: 500 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif;
    text-align: left;
    cursor: pointer;
    white-space: nowrap;
  }
  .dl-menu-item:hover {
    background: var(--bg-item-hover);
    color: var(--text);
  }
  .dl-menu-item.is-danger:hover {
    color: var(--red);
  }
</style>
