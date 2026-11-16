<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * Port of the "versions" panel — Home.razor:2189-2361, with its code-behind
   * in Home.Clients.cs (BackFromVersions:180, RefreshVersionsAsync:193,
   * SwitchVersionsClient:199, IsPinned:218, TogglePin:220, CopyVersionTag:229,
   * VersionActions:235, LoadOderSoVersionsAsync:353, the OderSo entry handlers
   * :367-424, OderSoVersionActions:426, the sort options :477-518 and
   * ToggleShowOnlyDownloaded:521), plus FilteredVersions in Home.razor.cs:34
   * and OderSoDllState in Home.razor.cs:58.
   *
   * Two real clients live here: Latite (per-release picker, with pinning, sort
   * and an only-downloaded filter) and OderSo (per-DLL picker off the repo
   * listing, with one entry marked active). The panel has no `.panel-tabs`
   * strip — the original ends at `.panel-body`.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { onDestroy, onMount, untrack } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import { loadViewMode, saveViewMode, type ViewMode } from './viewMode'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import type { LauncherSettings } from './settings'
  import { swr, invalidate } from './ui/swr'
  import { once, isBusy } from './ui/once'
  import { deferDelete } from './ui/undo'

  const LATITE_KEY = 'latite-versions'
  const ODERSO_KEY = 'oderso-dlls'
  const LIST_TTL = 10 * 60_000
  /** Rows whose delete is in its Undo window (download blocked meanwhile): 'lat:<tag>' / 'oso:<name>'. */
  let removing = $state<Set<string>>(new Set())
  function setRemoving(key: string, on: boolean) {
    const next = new Set(removing)
    if (on) next.add(key)
    else next.delete(key)
    removing = next
  }

  let {
    settings,
    onBack,
    onSaveSettings,
    onSelectClient,
    onLaunchDll,
    onToast,
    breadcrumb = [],
    onBreadcrumbJump,
  }: {
    settings: LauncherSettings | null
    onBack?: () => void
    onSaveSettings?: (next: LauncherSettings) => void
    onSelectClient?: (name: string) => void
    /** Home's `HandleVersionLaunch` / `HandleOderSoEntryLaunch` tail: go home, inject, report. */
    onLaunchDll?: (dllPath: string, label: string) => void
    onToast?: (message: string, kind?: string) => void
    breadcrumb?: string[]
    onBreadcrumbJump?: (index: number) => void
  } = $props()

  type LatiteVersion = {
    tag: string
    display_name: string
    download_url: string
    asset_size: number
    published_at: string | null
    variant: string
  }

  type LatiteRow = LatiteVersion & {
    downloaded: boolean
    downloading: boolean
    error: string
  }

  /** Port of `OderSoService.DllEntry`. */
  type OderSoEntry = { name: string; sha: string; size: number }

  /** Port of the `OderSoDllState` wrapper (Home.razor.cs:58). */
  type OderSoRow = OderSoEntry & {
    downloaded: boolean
    downloading: boolean
    active: boolean
    error: string
  }

  let versionsClient = $state<'Latite' | 'OderSo'>('Latite')
  /** Bound to the filter input. The lists filter on `debouncedQuery`, which
   *  trails `query` by 150ms so typing does not re-sort on every keystroke. */
  let query = $state('')
  let debouncedQuery = $state('')
  let queryTimer: ReturnType<typeof setTimeout> | undefined
  function onQueryInput() {
    clearTimeout(queryTimer)
    queryTimer = setTimeout(() => {
      debouncedQuery = query
    }, 150)
  }
  let versionsViewMode = $state<ViewMode>(loadViewMode('client-versions'))
  function setVersionsViewMode(m: ViewMode) {
    versionsViewMode = m
    saveViewMode('client-versions', m)
  }

  let isLoadingVersions = $state(false)
  let latiteFetchError = $state('')
  let versions = $state<LatiteRow[]>([])

  let isLoadingOderSoVersions = $state(false)
  let oderSoFetchError = $state('')
  let oderSoVersions = $state<OderSoRow[]>([])

  /** Port of `_sortOptions` (Home.Clients.cs:478) — order matters, it's a cycle. */
  const SORT_OPTIONS = [
    { key: 'newest', label: 'Newest first', icon: 'fa-arrow-down-9-1' },
    { key: 'oldest', label: 'Oldest first', icon: 'fa-arrow-up-9-1' },
    { key: 'name', label: 'Name A–Z', icon: 'fa-arrow-down-a-z' },
    { key: 'downloaded', label: 'Downloaded first', icon: 'fa-circle-down' },
  ]

  const sortMode = $derived(settings?.VersionSortMode || 'newest')
  const showOnlyDownloaded = $derived(settings?.ShowOnlyDownloaded ?? false)
  const pinnedVersions = $derived(settings?.PinnedVersions ?? [])

  /** Port of `CurrentSortLabel` — falls back to "Newest first" on an unknown mode. */
  const currentSortLabel = $derived(
    SORT_OPTIONS.find((o) => o.key === sortMode)?.label ?? 'Newest first',
  )
  /** Port of `CurrentSortIcon` — note the fallback icon differs from the label's. */
  const currentSortIcon = $derived(
    SORT_OPTIONS.find((o) => o.key === sortMode)?.icon ?? 'fa-arrow-down-wide-short',
  )

  function isPinned(tag: string) {
    return pinnedVersions.includes(tag)
  }

  /** Port of `TogglePin` — an unpin removes, a pin inserts at the FRONT. */
  function togglePin(row: LatiteRow) {
    if (!settings) return
    const pins = [...pinnedVersions]
    const at = pins.indexOf(row.tag)
    if (at >= 0) pins.splice(at, 1)
    else pins.unshift(row.tag)
    onSaveSettings?.({ ...settings, PinnedVersions: pins })
  }

  /** Port of `CycleVersionSort` — advances one step, wrapping. */
  function cycleVersionSort() {
    if (!settings) return
    const idx = SORT_OPTIONS.findIndex((o) => o.key === sortMode)
    const next = SORT_OPTIONS[(idx + 1) % SORT_OPTIONS.length]
    onSaveSettings?.({ ...settings, VersionSortMode: next.key })
  }

  function toggleShowOnlyDownloaded() {
    if (!settings) return
    onSaveSettings?.({ ...settings, ShowOnlyDownloaded: !showOnlyDownloaded })
  }

  /** Port of `CopyVersionTag` — same toast text, quotes included. */
  async function copyVersionTag(row: LatiteRow) {
    await window.copyToClipboard?.(row.tag)
    onToast?.(t('toast.copiedQuotedTag', { tag: row.tag }), 'info')
  }

  /** Port of `SortedVersions` (Home.Clients.cs:494). */
  function sortedVersions(src: LatiteRow[]): LatiteRow[] {
    switch (sortMode) {
      case 'oldest':
        return [...src].reverse()
      case 'name':
        return [...src].sort((a, b) =>
          a.display_name.localeCompare(b.display_name, undefined, { sensitivity: 'accent' }),
        )
      case 'downloaded':
        // C#: OrderByDescending(IsDownloaded).ThenBy(0) — a stable partition,
        // downloaded first, original order preserved inside each group.
        return [...src.filter((v) => v.downloaded), ...src.filter((v) => !v.downloaded)]
      default:
        return src
    }
  }

  /** Port of `FilteredVersions` (Home.razor.cs:34) — filter matches name OR tag. */
  const filteredVersions = $derived.by(() => {
    let q = versions
    const filter = debouncedQuery.trim()
    if (filter) {
      const needle = filter.toLowerCase()
      q = q.filter(
        (v) =>
          v.display_name.toLowerCase().includes(needle) || v.tag.toLowerCase().includes(needle),
      )
    }
    if (showOnlyDownloaded) q = q.filter((v) => v.downloaded)
    return sortedVersions(q)
  })

  // QOL: pinned rows now actually follow `PinnedVersions`' own order (drag-
  // reorderable below) instead of always tracking `filteredVersions`' order,
  // which made `togglePin`'s "unshift to front" have no visible effect.
  const pinnedList = $derived(
    pinnedVersions
      .map((tag) => filteredVersions.find((v) => v.tag === tag))
      .filter((v): v is LatiteRow => !!v),
  )
  const unpinnedList = $derived(filteredVersions.filter((v) => !isPinned(v.tag)))

  let moreOpen = $state<string | null>(null)

  /** Status line for a not-yet-downloaded Latite row. */
  function releasedLabel(iso: string | null, size: number): string {
    const ms = iso ? Date.parse(iso) : NaN
    if (Number.isNaN(ms)) return sizeLabel(size)
    const days = Math.max(0, Math.floor((Date.now() - ms) / 86_400_000))
    if (days < 1) return 'Released today'
    if (days < 30) return `Released ${days} day${days === 1 ? '' : 's'} ago`
    if (days < 365) {
      const m = Math.floor(days / 30)
      return `Released ${m} month${m === 1 ? '' : 's'} ago`
    }
    const y = Math.floor(days / 365)
    return `Released ${y} year${y === 1 ? '' : 's'} ago`
  }

  let dragTag = $state<string | null>(null)
  function handlePinDragStart(tag: string) {
    dragTag = tag
  }
  function handlePinDragOver(e: DragEvent) {
    e.preventDefault()
  }
  function handlePinDrop(targetTag: string) {
    if (!settings || !dragTag || dragTag === targetTag) return
    const pins = [...pinnedVersions]
    const from = pins.indexOf(dragTag)
    const to = pins.indexOf(targetTag)
    if (from < 0 || to < 0) return
    pins.splice(from, 1)
    pins.splice(to, 0, dragTag)
    onSaveSettings?.({ ...settings, PinnedVersions: pins })
    dragTag = null
  }

  /** Port of `SizeLabel` on `OderSoDllState` — F1 in MB, F0 in KB, empty at 0. */
  function sizeLabel(bytes: number): string {
    if (!bytes || bytes <= 0) return ''
    return bytes >= 1_048_576
      ? `${(bytes / 1_048_576).toFixed(1)} MB`
      : `${Math.round(bytes / 1024)} KB`
  }

  /** OderSo's list is already newest-first from the backend; only filtering here. */
  const filteredOderSo = $derived(
    debouncedQuery.trim()
      ? oderSoVersions.filter((s) =>
          displayName(s).toLowerCase().includes(debouncedQuery.trim().toLowerCase()),
        )
      : oderSoVersions,
  )

  /** Both version lists render 100 rows at a time; "Show more" adds 100. */
  let visibleLimit = $state(100)
  $effect(() => {
    void `${debouncedQuery}|${showOnlyDownloaded}|${sortMode}|${versionsClient}`
    untrack(() => {
      visibleLimit = 100
    })
  })
  const unpinnedShown = $derived(unpinnedList.slice(0, visibleLimit))
  const oderSoShown = $derived(filteredOderSo.slice(0, visibleLimit))

  /** Port of `OderSoDllState.DisplayName` — the file name without `.dll`. */
  function displayName(entry: OderSoEntry): string {
    return entry.name.replace(/\.dll$/i, '')
  }

  /** Builds rows from the (cached) release list; installed state is ALWAYS probed live. */
  async function buildLatiteRows(list: LatiteVersion[]): Promise<LatiteRow[]> {
    // Per-version installed checks run concurrently; a sequential loop costs
    // one IPC round trip per version before the list can render.
    const inflight = new Map(versions.filter((r) => r.downloading).map((r) => [r.tag, r]))
    return Promise.all(
      list.map(async (v) => {
        const live = inflight.get(v.tag)
        if (live) return live
        const downloaded = await invoke<boolean>('latite_version_installed', { tag: v.tag }).catch(
          () => false,
        )
        return { ...v, downloaded: downloaded && !removing.has('lat:' + v.tag), downloading: false, error: '' }
      }),
    )
  }

  async function loadVersions(force: unknown = false) {
    if (isLoadingVersions) return
    isLoadingVersions = true
    latiteFetchError = ''
    try {
      if (force === true) invalidate(LATITE_KEY)
      const list = await swr<LatiteVersion[]>(LATITE_KEY, () => invoke<LatiteVersion[]>('list_latite_versions'), {
        ttlMs: LIST_TTL,
        onUpdate: (fresh) => {
          buildLatiteRows(fresh).then((rows) => (versions = rows)).catch(() => {})
        },
      })
      versions = await buildLatiteRows(list)
    } catch (e) {
      latiteFetchError = String(e)
    } finally {
      isLoadingVersions = false
    }
  }

  async function buildOderSoRows(entries: OderSoEntry[]): Promise<OderSoRow[]> {
    const active = await invoke<string | null>('active_oderso_dll').catch(() => null)
    const inflight = new Map(oderSoVersions.filter((r) => r.downloading).map((r) => [r.name, r]))
    return Promise.all(
      entries.map(async (e) => {
        const live = inflight.get(e.name)
        if (live) return live
        const downloaded = await invoke<boolean>('oderso_dll_installed', { name: e.name }).catch(
          () => false,
        )
        const gone = removing.has('oso:' + e.name)
        return { ...e, downloaded: downloaded && !gone, downloading: false, active: active === e.name && !gone, error: '' }
      }),
    )
  }

  /** Port of `LoadOderSoVersionsAsync` — list, then mark downloaded/active. */
  async function loadOderSoVersions(force: unknown = false) {
    if (isLoadingOderSoVersions) return
    isLoadingOderSoVersions = true
    oderSoFetchError = ''
    try {
      if (force === true) invalidate(ODERSO_KEY)
      const entries = await swr<OderSoEntry[]>(ODERSO_KEY, () => invoke<OderSoEntry[]>('list_oderso_dlls'), {
        ttlMs: LIST_TTL,
        onUpdate: (fresh) => {
          buildOderSoRows(fresh).then((rows) => (oderSoVersions = rows)).catch(() => {})
        },
      })
      oderSoVersions = await buildOderSoRows(entries)
    } catch (e) {
      oderSoFetchError = String(e)
    } finally {
      isLoadingOderSoVersions = false
    }
  }

  /** Port of `RefreshVersionsAsync`. */
  function refreshVersions() {
    if (versionsClient === 'Latite') loadVersions(true)
    else loadOderSoVersions(true)
  }

  /**
   * Port of `SwitchVersionsClient` — clears the filter, and only loads the
   * newly selected client's list if it hasn't been loaded yet.
   */
  function switchVersionsClient(client: 'Latite' | 'OderSo') {
    versionsClient = client
    clearTimeout(queryTimer)
    query = ''
    debouncedQuery = ''
    if (client === 'Latite' && versions.length === 0) loadVersions()
    else if (client === 'OderSo' && oderSoVersions.length === 0) loadOderSoVersions()
  }

  /** Port of `HandleVersionDownload` — same toast text. */
  function handleVersionDownload(row: LatiteRow) {
    return once('lat-dl:' + row.tag, async () => {
      if (row.downloading || removing.has('lat:' + row.tag)) return
      row.downloading = true
      row.error = ''
      try {
        await invoke('download_latite_version', { tag: row.tag, downloadUrl: row.download_url })
        row.downloaded = true
        onToast?.(t('toast.nameDownloaded', { name: row.display_name }), 'success')
      } catch (e) {
        row.error = String(e)
      } finally {
        row.downloading = false
      }
    })
  }

  function handleVersionDelete(row: LatiteRow) {
    const key = 'lat:' + row.tag
    if (removing.has(key) || row.downloading) return
    const find = () => versions.find((r) => r.tag === row.tag)
    deferDelete({
      label: `Deleted ${row.display_name}`,
      hide: () => {
        setRemoving(key, true)
        const r = find()
        if (r) r.downloaded = false
      },
      restore: () => {
        setRemoving(key, false)
        const r = find()
        if (r) r.downloaded = true
      },
      commit: async () => {
        try {
          await invoke('delete_latite_version', { tag: row.tag })
        } finally {
          setRemoving(key, false)
        }
      },
      onError: (e) => {
        const r = find()
        if (r) r.error = String(e)
      },
    })
  }

  /** Port of `HandleVersionLaunch`'s head; the shell owns the launch itself. */
  function handleVersionLaunch(row: LatiteRow) {
    return once('lat-launch:' + row.tag, async () => {
      try {
        const dllPath = await invoke<string>('latite_version_dll_path', { tag: row.tag })
        onSelectClient?.('Latite Client')
        onLaunchDll?.(dllPath, row.display_name)
      } catch (e) {
        row.error = String(e)
      }
    })
  }

  /** Port of `HandleOderSoEntryDownload`. */
  function handleOderSoDownload(row: OderSoRow) {
    return once('oso-dl:' + row.name, async () => {
      if (row.downloading || removing.has('oso:' + row.name)) return
      row.downloading = true
      row.error = ''
      try {
        await invoke('download_oderso_dll', { name: row.name })
        row.downloaded = true
        onToast?.(t('toast.nameDownloaded', { name: displayName(row) }), 'success')
      } catch (e) {
        row.error = String(e)
      } finally {
        row.downloading = false
      }
    })
  }

  /**
   * Port of `HandleOderSoEntryDelete`. The original also falls back to Latite
   * when the deleted DLL was the selected client's only install; the backend's
   * `delete_oderso_dll` clears the active marker, and the fallback is left to
   * the shell's client selection, same as `ClientsView` does.
   */
  function handleOderSoDelete(row: OderSoRow) {
    const key = 'oso:' + row.name
    if (removing.has(key) || row.downloading) return
    const find = () => oderSoVersions.find((r) => r.name === row.name)
    const wasActive = row.active
    deferDelete({
      label: `Deleted ${displayName(row)}`,
      hide: () => {
        setRemoving(key, true)
        const r = find()
        if (r) {
          r.downloaded = false
          r.active = false
        }
      },
      restore: () => {
        setRemoving(key, false)
        const r = find()
        if (r) {
          r.downloaded = true
          r.active = wasActive
        }
      },
      commit: async () => {
        try {
          await invoke('delete_oderso_dll', { name: row.name })
        } finally {
          setRemoving(key, false)
        }
      },
      onError: (e) => {
        const r = find()
        if (r) r.error = String(e)
      },
    })
  }

  /** Port of `HandleOderSoEntryLaunch` — set active, then launch. */
  function handleOderSoLaunch(row: OderSoRow) {
    return once('oso-launch:' + row.name, async () => {
      try {
        const dllPath = await invoke<string>('set_active_oderso_dll', { name: row.name })
        for (const s of oderSoVersions) s.active = s.name === row.name
        onSelectClient?.('OderSo Client')
        onLaunchDll?.(dllPath, `OderSo ${row.name}`)
      } catch (e) {
        row.error = String(e)
      }
    })
  }

  const refreshing = $derived(
    versionsClient === 'Latite' ? isLoadingVersions : isLoadingOderSoVersions,
  )

  /**
   * Live progress for the rows currently downloading, keyed by the queue label
   * the backend attaches (`Latite <tag>` / `OderSo <file>.dll`). This replaces
   * the original's per-`MinecraftVersion` `Progress` field + `ThrottledProgress`:
   * the queue is the single source of truth now, and `downloads-changed`
   * (the port of `DownloadService.Changed`) pushes it.
   */
  type QueueEntry = { id: string; label: string; status: string; progress: number }
  let queue = $state<QueueEntry[]>([])
  let unlisten: UnlistenFn | undefined

  function queueEntry(label: string): QueueEntry | undefined {
    return queue.find((e) => e.label === label && e.status === 'Downloading')
  }

  function progressFor(label: string): number {
    return queueEntry(label)?.progress ?? 0
  }

  function cancelFor(label: string) {
    const entry = queueEntry(label)
    if (entry) invoke('cancel_download', { id: entry.id }).catch(() => {})
  }

  let versionsDisposed = false
  onMount(() => {
    listen<QueueEntry[]>('downloads-changed', (e) => {
      queue = e.payload
    }).then((fn) => {
      // Unmounted before the listener registered: drop it immediately.
      if (versionsDisposed) fn()
      else unlisten = fn
    })
  })
  onDestroy(() => {
    versionsDisposed = true
    unlisten?.()
    clearTimeout(queryTimer)
  })

  loadVersions()
</script>


<svelte:window onclick={() => (moreOpen = null)} />

{#snippet moreMenu(key: string, items: { label: string; danger?: boolean; run: () => void }[])}
  {#if items.length > 0}
    <div class="vr-more-wrap">
      <button
        type="button"
        class="vr-icon-btn"
        aria-label="More actions"
        aria-haspopup="menu"
        aria-expanded={moreOpen === key}
        onclick={(e) => {
          e.stopPropagation()
          moreOpen = moreOpen === key ? null : key
        }}
        onmousedown={(e) => e.stopPropagation()}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" aria-hidden="true"><path d="M5 12h.01M12 12h.01M19 12h.01"/></svg>
      </button>
      {#if moreOpen === key}
        <div class="vr-menu" role="menu">
          {#each items as it}
            <button
              type="button"
              role="menuitem"
              class="vr-menu-item {it.danger ? 'danger' : ''}"
              onclick={(e) => {
                e.stopPropagation()
                moreOpen = null
                it.run()
              }}
            >{it.label}</button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet progressBlock(label: string, name: string)}
  <div class="vr-progress">
    <div class="vr-bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(progressFor(label) * 100)}>
      <div class="vr-bar-fill" style="transform:scaleX({Math.max(0, Math.min(1, progressFor(label)))})"></div>
    </div>
    <button type="button" class="vr-icon-btn" aria-label="Cancel download {name}" onclick={() => cancelFor(label)} onmousedown={(e) => e.stopPropagation()}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
    </button>
  </div>
{/snippet}

{#snippet latiteRow(v: LatiteRow, pinned: boolean, primary: boolean)}
  {@const label = `Latite ${v.tag}`}
  <div
    class="vr-row {v.error ? 'error-row' : ''} {pinned ? 'pinned' : ''} {dragTag === v.tag ? 'dragging' : ''}"
    draggable={pinned ? 'true' : undefined}
    ondragstart={pinned ? () => handlePinDragStart(v.tag) : undefined}
    ondragover={pinned ? handlePinDragOver : undefined}
    ondrop={pinned ? () => handlePinDrop(v.tag) : undefined}
    ondragend={pinned ? () => (dragTag = null) : undefined}
  >
    {#if pinned}
      <svg class="vr-grip" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" aria-hidden="true"><path d="M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01"/></svg>
    {/if}
    <img class="vr-ico vr-client-img" src="/images/clients/latite.png" alt="" width="18" height="18" loading="lazy" decoding="async" />
    <div class="vr-meta">
      <span class="vr-name" title={v.display_name}>{v.display_name}</span>
      <span class="vr-sub {v.error ? 'err' : ''}" title={v.error || undefined}>
        {#if v.downloading}Downloading, {Math.round(progressFor(label) * 100)}%
        {:else if v.error}{v.error}
        {:else if v.downloaded}{t('label.ready')}
        {:else}{releasedLabel(v.published_at, v.asset_size)}{/if}
      </span>
    </div>
    {#if pinned}
      <svg class="vr-pin" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" role="img" aria-label="Pinned"><path d="M9 3h6l-1 6 3 3v2H7v-2l3-3zM12 14v7"/></svg>
    {/if}
    {#if v.downloading}
      {@render progressBlock(label, v.display_name)}
    {:else}
      <div class="vr-actions">
        {#if v.downloaded}
          <button type="button" class="vr-cta {primary ? 'primary' : ''}" aria-label="Launch {v.display_name}" disabled={isBusy('lat-launch:' + v.tag)} onclick={() => handleVersionLaunch(v)}>Launch</button>
        {:else if v.error}
          <button type="button" class="vr-cta" aria-label="Retry {v.display_name}" disabled={isBusy('lat-dl:' + v.tag)} onclick={() => handleVersionDownload(v)}>Retry</button>
        {:else}
          <button type="button" class="vr-cta" aria-label="Download {v.display_name}" disabled={isBusy('lat-dl:' + v.tag) || removing.has('lat:' + v.tag)} onclick={() => handleVersionDownload(v)}>Download</button>
        {/if}
        {@render moreMenu('lat:' + v.tag, [
          { label: isPinned(v.tag) ? 'Unpin' : 'Pin', run: () => togglePin(v) },
          { label: 'Copy tag', run: () => copyVersionTag(v) },
          ...(v.downloaded ? [{ label: 'Delete', danger: true, run: () => handleVersionDelete(v) }] : []),
        ])}
      </div>
    {/if}
  </div>
{/snippet}

<PanelHeader title={t('panel.versions')} {onBack} {breadcrumb} {onBreadcrumbJump} />

<div class="vs-body">
  <div class="vs-clients switcher-wrap" role="group" aria-label="Client">
    <button type="button" class="vs-client {versionsClient === 'Latite' ? 'active' : ''}" aria-pressed={versionsClient === 'Latite'} onclick={() => switchVersionsClient('Latite')} onmousedown={(e) => e.stopPropagation()}>
      <img class="vs-client-logo" src="/images/clients/latite.png" alt="" width="16" height="16" decoding="async" />Latite
    </button>
    <button type="button" class="vs-client {versionsClient === 'OderSo' ? 'active' : ''}" aria-pressed={versionsClient === 'OderSo'} onclick={() => switchVersionsClient('OderSo')} onmousedown={(e) => e.stopPropagation()}>
      <img class="vs-client-logo" src="/images/clients/oderso.png" alt="" width="16" height="16" decoding="async" />OderSo
    </button>
  </div>

  <div class="vs-filters">
    <label class="vs-search">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
      <input
        aria-label={versionsClient === 'Latite' ? 'Filter Latite versions' : 'Filter OderSo versions'}
        placeholder={versionsClient === 'Latite' ? 'Filter Latite versions' : 'Filter OderSo versions'}
        bind:value={query}
        oninput={onQueryInput}
        onkeydown={(e) => e.stopPropagation()}
      />
    </label>
    {#if versionsClient === 'Latite'}
      <button type="button" class="vs-sort" onclick={cycleVersionSort} onmousedown={(e) => e.stopPropagation()} data-tooltip={`Click to cycle sort (${currentSortLabel})`}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h10M3 12h7M3 18h4M17 4v16m0 0l-3-3m3 3l3-3"/></svg>{currentSortLabel}
      </button>
      <button type="button" class="vs-sq {showOnlyDownloaded ? 'active' : ''}" aria-label="Only downloaded" aria-pressed={showOnlyDownloaded} data-tooltip={showOnlyDownloaded ? 'Show all' : 'Only downloaded'} onclick={toggleShowOnlyDownloaded} onmousedown={(e) => e.stopPropagation()}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 8v6m-3-3l3 3 3-3"/></svg>
      </button>
    {/if}
    <button type="button" class="vs-sq {refreshing ? 'spinning' : ''}" aria-label={t('tt.refresh')} data-tooltip={t('tt.refresh')} disabled={refreshing} onclick={refreshVersions} onmousedown={(e) => e.stopPropagation()}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg>
    </button>
    <div class="vs-view" role="group" aria-label={t('tt.toggleViewLayout')}>
      <button type="button" class="vs-view-btn {versionsViewMode === 'list' ? 'active' : ''}" aria-label={t('tt.listView')} aria-pressed={versionsViewMode === 'list'} onclick={() => setVersionsViewMode('list')} onmousedown={(e) => e.stopPropagation()}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01"/></svg>
      </button>
      <button type="button" class="vs-view-btn {versionsViewMode === 'grid' ? 'active' : ''}" aria-label={t('tt.gridView')} aria-pressed={versionsViewMode === 'grid'} onclick={() => setVersionsViewMode('grid')} onmousedown={(e) => e.stopPropagation()}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true"><path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z"/></svg>
      </button>
    </div>
  </div>

  {#if versionsClient === 'Latite'}
    {#if latiteFetchError && versions.length > 0}
      <div class="cache-notice"><i class="fa-solid fa-circle-info"></i><span>{latiteFetchError}</span></div>
    {/if}
    {#if isLoadingVersions}
      <ListSkeleton rows={6} />
    {:else if versions.length === 0 && latiteFetchError}
      <div class="versions-loading versions-error">
        <i class="fa-solid fa-triangle-exclamation"></i>
        <span>{latiteFetchError}</span>
        <button class="btn-sm" onclick={loadVersions}>
          <i class="fa-solid fa-rotate"></i> {t('common.retry')}
        </button>
      </div>
    {:else if versions.length === 0}
      <div class="empty-state">
        <i class="fa-solid fa-box-open"></i>
        <span>{t('x.noVersionsFound')}</span>
        <small>Refresh to check for new Latite builds.</small>
      </div>
    {:else}
      {#if pinnedList.length > 0}
        <span class="vs-label">{t('label.pinned')}</span>
        <div class="vr-list {versionsViewMode === 'grid' ? 'grid-view' : ''}">
          {#each pinnedList as v, i (v.tag)}
            {@render latiteRow(v, true, i === 0)}
          {/each}
        </div>
        <span class="vs-label">{t('x.allVersions')}</span>
      {/if}

      {#if unpinnedList.length === 0 && pinnedList.length === 0}
        <div class="empty-state">
          <i class="fa-solid fa-box-open"></i>
          <span>{t('empty.noResultsFound')}</span>
          <small>Try a different filter, or turn off "Only downloaded".</small>
        </div>
      {/if}

      <div class="vr-list {versionsViewMode === 'grid' ? 'grid-view' : ''}">
        {#each unpinnedShown as v (v.tag)}
          {@render latiteRow(v, false, false)}
        {/each}
      </div>
      {#if unpinnedList.length > unpinnedShown.length}
        <button type="button" class="vs-more" onclick={() => (visibleLimit += 100)}>
          Show more ({unpinnedList.length - unpinnedShown.length} left)
        </button>
      {/if}
    {/if}
  {/if}

  {#if versionsClient === 'OderSo'}
    {#if oderSoFetchError && oderSoVersions.length > 0}
      <div class="cache-notice"><i class="fa-solid fa-circle-info"></i><span>{oderSoFetchError}</span></div>
    {/if}
    {#if isLoadingOderSoVersions}
      <ListSkeleton rows={5} />
    {:else if oderSoFetchError && oderSoVersions.length === 0}
      <div class="versions-loading versions-error">
        <i class="fa-solid fa-triangle-exclamation"></i>
        <span>{oderSoFetchError}</span>
        <button class="btn-sm" onclick={loadOderSoVersions}>
          <i class="fa-solid fa-rotate"></i> {t('common.retry')}
        </button>
      </div>
    {:else if oderSoVersions.length === 0}
      <div class="empty-state">
        <i class="fa-solid fa-box-open"></i>
        <span>{t('x.noDllsFoundInRepo')}</span>
        <small>Refresh to check the OderSo repository again.</small>
      </div>
    {:else}
      {#if filteredOderSo.length === 0}
        <div class="empty-state">
          <i class="fa-solid fa-box-open"></i>
          <span>{t('empty.noResultsFound')}</span>
          <small>Try a different filter.</small>
        </div>
      {/if}

      <div class="vr-list {versionsViewMode === 'grid' ? 'grid-view' : ''}">
        {#each oderSoShown as state (state.name)}
          {@const label = `OderSo ${state.name}`}
          <div class="vr-row {state.error ? 'error-row' : ''} {state.active ? 'oderso-active-row' : ''}">
            <img class="vr-ico vr-client-img" src="/images/clients/oderso.png" alt="" width="18" height="18" loading="lazy" decoding="async" />
            <div class="vr-meta">
              <span class="vr-name" title={displayName(state)}>{displayName(state)}</span>
              <span class="vr-sub {state.error ? 'err' : ''}" title={state.error || undefined}>
                {#if state.downloading}Downloading, {Math.round(progressFor(label) * 100)}%
                {:else if state.error}{state.error}
                {:else if state.active}{t('label.active')}{state.size > 0 ? ` · ${sizeLabel(state.size)}` : ''}
                {:else if state.downloaded}Ready{state.size > 0 ? ` · ${sizeLabel(state.size)}` : ''}
                {:else}{sizeLabel(state.size)}{/if}
              </span>
            </div>
            {#if state.downloading}
              {@render progressBlock(label, displayName(state))}
            {:else}
              <div class="vr-actions">
                {#if state.downloaded}
                  <button type="button" class="vr-cta {state.active ? 'primary' : ''}" aria-label="Launch {displayName(state)}" disabled={isBusy('oso-launch:' + state.name)} onclick={() => handleOderSoLaunch(state)}>Launch</button>
                {:else if state.error}
                  <button type="button" class="vr-cta" aria-label="Retry {displayName(state)}" disabled={isBusy('oso-dl:' + state.name)} onclick={() => handleOderSoDownload(state)}>Retry</button>
                {:else}
                  <button type="button" class="vr-cta" aria-label="Download {displayName(state)}" disabled={isBusy('oso-dl:' + state.name) || removing.has('oso:' + state.name)} onclick={() => handleOderSoDownload(state)}>Download</button>
                {/if}
                {@render moreMenu('oso:' + state.name, state.downloaded ? [{ label: 'Delete', danger: true, run: () => handleOderSoDelete(state) }] : [])}
              </div>
            {/if}
          </div>
        {/each}
      </div>
      {#if filteredOderSo.length > oderSoShown.length}
        <button type="button" class="vs-more" onclick={() => (visibleLimit += 100)}>
          Show more ({filteredOderSo.length - oderSoShown.length} left)
        </button>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .vs-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px 24px 20px;
  }
  .vs-clients { display: flex; gap: 8px; align-self: flex-start; flex: none; }
  .vs-client {
    height: 36px; padding: 0 16px; display: flex; align-items: center; gap: 8px;
    border-radius: 10px; border: 1px solid var(--line-strong); background: transparent;
    color: var(--text-muted); font: 600 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer;
  }
  .vs-client.active { background: var(--bg-raised); border-color: var(--accent); color: var(--text); }
  .vs-filters { display: flex; align-items: center; gap: 8px; flex: none; }
  .vs-search {
    flex: 1; min-width: 0; height: 40px; display: flex; align-items: center; gap: 8px; padding: 0 12px;
    border-radius: 10px; background: var(--bg-panel); border: 1px solid var(--line-strong);
    color: var(--text-dim);
  }
  .vs-search:focus-within { border-color: var(--accent); }
  .vs-search svg { flex: none; }
  .vs-search input {
    flex: 1; min-width: 0; background: none; border: 0; padding: 0; box-shadow: none;
    color: var(--text); font: inherit; outline: none;
  }
  .vs-sort {
    height: 40px; padding: 0 12px; display: flex; align-items: center; gap: 8px; flex: none;
    border-radius: 10px; background: var(--bg-panel); border: 1px solid var(--line-strong);
    color: var(--text-muted); font: 500 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer;
  }
  .vs-sq {
    width: 40px; height: 40px; flex: none; border-radius: 10px; background: var(--bg-panel);
    border: 1px solid var(--line-strong); color: var(--text-muted);
    display: flex; align-items: center; justify-content: center; cursor: pointer;
  }
  .vs-sq.active { background: var(--bg-raised); border-color: var(--accent); color: var(--text); }
  .vs-sq:disabled { opacity: 0.6; cursor: default; }
  .vs-sq.spinning svg { animation: vs-spin 0.8s linear infinite; }
  @keyframes vs-spin { to { transform: rotate(360deg); } }
  .vs-view {
    display: flex; gap: 2px; padding: 2px; border-radius: 10px; flex: none;
    background: var(--bg-panel); border: 1px solid var(--line-strong);
  }
  .vs-view-btn {
    width: 36px; height: 36px; border-radius: 8px; background: transparent; border: 0;
    color: var(--text-dim); display: flex; align-items: center; justify-content: center; cursor: pointer;
  }
  .vs-view-btn.active { background: var(--bg-raised); color: var(--text); }
  .vs-label { font-size: 12px; font-weight: 600; color: var(--text-dim); flex: none; }
  .vr-list { display: flex; flex-direction: column; gap: 8px; min-width: 0; flex: none; }
  .vr-list.grid-view { display: grid; grid-template-columns: repeat(auto-fill, minmax(300px, 1fr)); }
  .vr-row {
    display: flex; align-items: center; gap: 12px; box-sizing: border-box; height: 64px;
    padding: 0 8px 0 16px; border-radius: 16px; background: var(--bg-panel);
    border: 1px solid var(--line); min-width: 0;
  }
  .vr-row.pinned { padding-left: 4px; }
  .vr-row.dragging, .vr-row.dragging * { transition: none; animation: none; opacity: 0.7; }
  .vr-grip { flex: none; margin-left: 8px; color: var(--text-dim); cursor: grab; }
  .vr-grip:active { cursor: grabbing; }
  .vr-ico { flex: none; color: var(--text-muted); }
  .vr-pin { flex: none; color: var(--text-muted); }
  .vr-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .vr-name, .vr-sub { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-variant-numeric: tabular-nums; }
  .vr-name { font-size: 14px; font-weight: 600; }
  .vr-sub { font-size: 12px; color: var(--text-dim); }
  .vr-sub.err { color: var(--red); }
  .vr-actions { display: flex; align-items: center; gap: 4px; flex: none; }
  .vr-cta {
    height: 36px; padding: 0 16px; border-radius: 8px; border: 0; background: var(--bg-raised); color: var(--text);
    font: 600 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer;
  }
  .vr-cta.primary { background: var(--accent); color: var(--on-accent); }
  .vr-cta:disabled { opacity: 0.6; cursor: default; }
  .vs-client-logo { width: 16px; height: 16px; object-fit: contain; border-radius: 3px; flex: none; }
  .vr-client-img { width: 18px; height: 18px; flex: none; object-fit: contain; border-radius: 4px; }
  .vr-icon-btn {
    width: 36px; height: 36px; border-radius: 8px; background: transparent; border: 0; color: var(--text-dim);
    display: flex; align-items: center; justify-content: center; cursor: pointer;
  }
  .vr-icon-btn:hover { color: var(--text); }
  .vr-progress { display: flex; align-items: center; gap: 8px; flex: none; }
  .vr-bar { width: 160px; height: 4px; border-radius: 4px; background: var(--bg-inset); overflow: hidden; }
  .vr-bar-fill { width: 100%; height: 4px; background: var(--text-muted); transform-origin: left; transition: transform 0.25s linear; }
  .vr-more-wrap { position: relative; }
  .vr-menu {
    position: absolute; right: 0; top: 40px; z-index: 20; min-width: 140px; padding: 4px;
    border-radius: 10px; background: var(--bg-panel); border: 1px solid var(--line-strong);
    display: flex; flex-direction: column;
  }
  .vr-menu-item {
    height: 32px; padding: 0 12px; border: 0; border-radius: 8px; background: transparent; color: var(--text);
    text-align: left; font: 500 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer;
  }
  .vr-menu-item:hover { background: var(--bg-raised); }
  .vr-menu-item.danger { color: var(--red); }
  .vs-more {
    align-self: flex-start; flex: none; height: 36px; padding: 0 16px; border-radius: 8px;
    border: 1px solid var(--line-strong); background: transparent; color: var(--text-muted);
    font: 600 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer;
  }
</style>
