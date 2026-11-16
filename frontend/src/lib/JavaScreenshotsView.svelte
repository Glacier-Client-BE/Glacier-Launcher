<script lang="ts">
  import { untrack } from 'svelte'
  import { t } from './i18nStore.svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { convertFileSrc } from '@tauri-apps/api/core'
  import PanelHeader from './components/PanelHeader.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import { formatRelativeTime } from './format'
  import { swr, peek, invalidate } from './ui/swr'
  import { deferDelete } from './ui/undo'
  import IconBtn from './components/IconBtn.svelte'
  import type { JavaInstance } from './settings'

  // Ported from Home.razor lines 5357-5407 ("Java Screenshots" panel).
  // Java's screenshot source is simpler than Bedrock's (one folder,
  // `<instance>/screenshots/*.png`, vs. Bedrock's two-source merge in
  // BedrockScreenshotService) so this is a small standalone command
  // (java_screenshots.rs) rather than reusing gl_bedrock's service.
  let {
    onBack,
    onNavigate,
    embedded = false,
    instanceId,
  }: {
    onBack?: () => void
    onNavigate?: (view: string) => void
    /** Phase 8: hosted inside `InstanceDetailView`'s Screenshots tab —
     * suppress the standalone PanelHeader/back-button. */
    embedded?: boolean
    /** When embedded, pin the instance selector to this id instead of
     * letting the user pick from the multi-instance dropdown. */
    instanceId?: string
  } = $props()

  type ScreenshotFile = { name: string; path: string; kind: string; size_bytes: number; modified_at: string }

  let instances = $state<JavaInstance[]>([])
  let activeInstanceId = $state('')
  let shots = $state<ScreenshotFile[]>([])
  let loading = $state(true)
  let error = $state('')

  // Sort: newest first by default, persisted per device.
  type ShotSort = 'newest' | 'oldest'
  const SHOTS_SORT_KEY = 'glacier.shots.sort'
  function loadShotSort(): ShotSort {
    try {
      return localStorage.getItem(SHOTS_SORT_KEY) === 'oldest' ? 'oldest' : 'newest'
    } catch {
      return 'newest'
    }
  }
  let shotSort = $state<ShotSort>(loadShotSort())
  function setShotSort(s: ShotSort) {
    shotSort = s
    try {
      localStorage.setItem(SHOTS_SORT_KEY, s)
    } catch {
      // Storage unavailable: keep the choice for this session only.
    }
  }

  function shotTime(s: ScreenshotFile): number {
    const n = Date.parse(s.modified_at)
    return Number.isNaN(n) ? 0 : n
  }

  const visibleShots = $derived.by(() => {
    const list = [...shots]
    list.sort((a, b) => {
      const diff = shotSort === 'newest' ? shotTime(b) - shotTime(a) : shotTime(a) - shotTime(b)
      return diff || a.name.localeCompare(b.name)
    })
    return list
  })

  // Multi-select (checkbox on each tile). Holds file paths.
  let selected = $state<string[]>([])
  let bulkBusy = $state(false)
  let confirmBulkDelete = $state(false)
  let notice = $state('')
  const allShownSelected = $derived(
    visibleShots.length > 0 && visibleShots.every((s) => selected.includes(s.path)),
  )

  function toggleSelected(path: string) {
    confirmBulkDelete = false
    selected = selected.includes(path) ? selected.filter((p) => p !== path) : [...selected, path]
  }

  function toggleSelectAllShown() {
    confirmBulkDelete = false
    selected = allShownSelected ? [] : visibleShots.map((s) => s.path)
  }

  function clearSelection() {
    selected = []
    confirmBulkDelete = false
  }

  function applyInstances(list: JavaInstance[]) {
    instances = list
    if (instanceId && list.some((i) => i.id === instanceId)) {
      activeInstanceId = instanceId
    } else if (!activeInstanceId || !list.some((i) => i.id === activeInstanceId)) {
      activeInstanceId = list[0]?.id ?? ''
    }
  }

  async function loadInstances() {
    const cached = peek<JavaInstance[]>('java-instances')
    if (cached) applyInstances(cached)
    try {
      applyInstances(
        await swr<JavaInstance[]>('java-instances', () => invoke<JavaInstance[]>('list_java_instances'), {
          ttlMs: 0,
          onUpdate: applyInstances,
        }),
      )
    } catch (e) {
      error = String(e)
    }
  }

  const shotsKey = (id: string) => `java-shots:${id}`
  /** Paths whose delete is still inside its Undo window: reloads keep them hidden. */
  const pendingDeletes = new Set<string>()
  function applyShots(id: string, list: ScreenshotFile[]) {
    if (id !== activeInstanceId) return
    shots = list.filter((s) => !pendingDeletes.has(s.path))
    // Drop selections for files that no longer exist (or belong to another instance).
    selected = selected.filter((p) => shots.some((s) => s.path === p))
  }

  /** `force` drops the cache first (after a mutation); otherwise cached shots paint instantly and revalidate. */
  async function loadShots(force = false) {
    const id = activeInstanceId
    if (!id) {
      shots = []
      loading = false
      return
    }
    if (force) invalidate(shotsKey(id))
    const cached = force ? undefined : peek<ScreenshotFile[]>(shotsKey(id))
    if (cached) {
      applyShots(id, cached)
      loading = false
    } else {
      loading = true
    }
    error = ''
    try {
      applyShots(
        id,
        await swr<ScreenshotFile[]>(
          shotsKey(id),
          () => invoke<ScreenshotFile[]>('list_java_screenshots', { instanceId: id }),
          { ttlMs: 0, onUpdate: (fresh) => applyShots(id, fresh) },
        ),
      )
    } catch (e) {
      error = String(e)
    } finally {
      if (id === activeInstanceId) loading = false
    }
  }

  function remove(shot: ScreenshotFile) {
    pendingDeletes.add(shot.path)
    deferDelete({
      label: `Deleted ${shot.name}`,
      hide: () => {
        shots = shots.filter((s) => s.path !== shot.path)
        selected = selected.filter((p) => p !== shot.path)
      },
      restore: () => {
        pendingDeletes.delete(shot.path)
        void loadShots(true)
      },
      commit: async () => {
        try {
          await invoke('delete_java_screenshot', { path: shot.path })
        } finally {
          pendingDeletes.delete(shot.path)
        }
        await loadShots(true)
      },
    })
  }

  /** Deletes every selected file via `delete_java_screenshot` (one call per
   *  file), then reloads the list once and reports the outcome inline. */
  async function bulkDelete() {
    if (bulkBusy || selected.length === 0) return
    if (!confirmBulkDelete) {
      confirmBulkDelete = true
      return
    }
    confirmBulkDelete = false
    notice = ''
    const paths = [...selected]
    for (const p of paths) pendingDeletes.add(p)
    selected = []
    deferDelete({
      label: `${paths.length} ${paths.length === 1 ? 'screenshot' : 'screenshots'} deleted`,
      hide: () => {
        shots = shots.filter((s) => !paths.includes(s.path))
      },
      restore: () => {
        for (const p of paths) pendingDeletes.delete(p)
        void loadShots(true)
      },
      commit: async () => {
        let failed = 0
        for (const path of paths) {
          try {
            await invoke('delete_java_screenshot', { path })
          } catch {
            failed++
          }
          pendingDeletes.delete(path)
        }
        await loadShots(true)
        if (failed) error = `${paths.length - failed} deleted, ${failed} failed.`
      },
    })
  }

  function onShotsKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && selected.length > 0) {
      e.stopPropagation()
      clearSelection()
    }
  }

  async function openFolder() {
    try {
      await invoke('open_java_screenshots_folder', { instanceId: activeInstanceId })
    } catch (e) {
      error = String(e)
    }
  }

  loadInstances()

  $effect(() => {
    activeInstanceId
    untrack(() => loadShots())
  })
</script>

{#if !embedded}
  <PanelHeader title={t('panel.javaScreenshots')} {onBack}>
    {#snippet extraActions()}
      {#if shots.length > 0}<span class="shots-count">{shots.length} {shots.length === 1 ? 'screenshot' : 'screenshots'}</span>{/if}
      <button
        type="button"
        class="panel-icon-btn"
        onclick={openFolder}
        onmousedown={(e) => e.stopPropagation()}
        data-tooltip={t('tt.openScreenshotsFolder')}
        aria-label={t('tt.openScreenshotsFolder')}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
      </button>
    {/snippet}
  </PanelHeader>
{/if}

<div class="panel-body" class:standalone={!embedded}>
  {#if error}<p class="error-text">{error}</p>{/if}

  {#if instances.length > 1}
    <select class="setting-select shots-instance-select" bind:value={activeInstanceId} aria-label="Instance">
      {#each instances as inst (inst.id)}
        <option value={inst.id}>{inst.name}</option>
      {/each}
    </select>
  {/if}

  {#if notice}<p class="shots-notice" role="status">{notice}</p>{/if}

  {#if loading}
    <ListSkeleton rows={3} />
  {:else if shots.length === 0}
    <div class="empty-state">
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="2"/><path d="M21 16l-5-5-8 8"/></svg>
      <span>{t('empty.noScreenshots')}</span>
      <small>{t('empty.pressF2GameTakeOneThey')}</small>
    </div>
  {:else}
    <div class="shots-toolbar">
      <div class="inst-seg" role="group" aria-label="Sort screenshots">
        <button
          type="button"
          class:active={shotSort === 'newest'}
          aria-pressed={shotSort === 'newest'}
          onclick={() => setShotSort('newest')}
        >Newest first</button>
        <button
          type="button"
          class:active={shotSort === 'oldest'}
          aria-pressed={shotSort === 'oldest'}
          onclick={() => setShotSort('oldest')}
        >Oldest first</button>
      </div>
      <button type="button" class="lib-chip" onclick={toggleSelectAllShown} disabled={visibleShots.length === 0 || bulkBusy}>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={allShownSelected ? 'M6 12h12' : 'M4 12l5 5 11-11'}/></svg>
        <span>{allShownSelected ? 'Clear selection' : 'Select all shown'}</span>
      </button>
    </div>

    <div class="shot-grid">
    {#each visibleShots as shot (shot.path)}
      <div class="shot-tile" class:is-picked={selected.includes(shot.path)}>
        <div class="shot-thumb-wrap">
          <img class="shot-thumb" src={convertFileSrc(shot.path)} alt={shot.name} loading="lazy" decoding="async" />
          <label class="inst-check shot-check" data-tooltip="Select screenshot">
            <input
              type="checkbox"
              checked={selected.includes(shot.path)}
              onchange={() => toggleSelected(shot.path)}
              aria-label={`Select ${shot.name}`}
            />
            <span aria-hidden="true"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12l5 5 9-10"/></svg></span>
          </label>
        </div>
        <div class="shot-foot">
          <div class="version-meta">
            <span class="version-name" title={shot.name}>{shot.name}</span>
            <span class="version-sub">{(shot.size_bytes / 1024).toFixed(0)} KB{shot.modified_at ? ` · ${formatRelativeTime(shot.modified_at)}` : ''}</span>
          </div>
          <button type="button" class="shot-del" onclick={() => remove(shot)} aria-label="Delete {shot.name}" title="Delete">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/></svg>
          </button>
        </div>
      </div>
    {/each}
    </div>


    {#if selected.length > 0}
      <div class="inst-bulk" role="toolbar" aria-label="Selected screenshots">
        <span class="inst-bulk-count">{selected.length} selected</span>
        <button
          type="button"
          class="btn-sm lib-btn-danger"
          disabled={bulkBusy}
          onclick={bulkDelete}
          onblur={() => (confirmBulkDelete = false)}
        >
          <svg class={bulkBusy ? 'spin' : ''} width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={bulkBusy ? 'M12 3a9 9 0 1 0 9 9' : 'M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3'}/></svg>
          {confirmBulkDelete ? `Delete ${selected.length}?` : 'Delete'}
        </button>
        <button
          type="button"
          class="lib-more"
          disabled={bulkBusy}
          onclick={clearSelection}
          data-tooltip="Clear selection (Esc)"
          data-tooltip-pos="top"
          aria-label="Clear selection"
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
        </button>
      </div>
    {/if}
  {/if}
</div>

<svelte:window onkeydown={onShotsKey} />

<style>
  .shots-count {
    font-size: 12px;
    color: var(--text-dim);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  /* Screenshots rhythm: band gaps between rows, row padding per row, thumb
     spaced by the row gutter, hover on row buttons, dimmed disabled state. */
  .panel-body {
    gap: 16px;
  }
  .shots-instance-select {
    width: 100%;
    margin-bottom: 0;
  }
  .panel-body :global(.version-list) {
    gap: var(--panel-band);
  }
  .version-row {
    gap: var(--row-pad-x);
    font-variant-numeric: tabular-nums;
  }
  .shot-thumb {
    width: 64px;
    height: 36px;
    object-fit: cover;
    border-radius: var(--r-sm);
    margin-right: 0;
    flex-shrink: 0;
  }
  .version-row :global(button:not(.btn-primary):hover:not(:disabled)) {
    background: var(--bg-item-hover);
  }
  .version-row :global(button:disabled) {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .shot-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
  }
  .shot-tile {
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .shot-tile.is-picked {
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  }
  .shot-tile .shot-thumb-wrap {
    width: 100%;
    position: relative;
    height: 144px;
    background: var(--bg-raised);
  }
  .shot-tile .shot-thumb {
    width: 100%;
    height: 100%;
    border-radius: 0;
    background: none;
  }
  .shot-foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 8px 12px 16px;
  }
  .shot-foot .version-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .shot-foot .version-name {
    font-size: 13px;
    font-weight: 500;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .shot-foot .version-sub {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .shot-del {
    width: 32px;
    height: 32px;
    flex: none;
    border-radius: 8px;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .shot-del:hover {
    color: var(--text);
    background: var(--line);
  }
  .shots-toolbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .shots-notice {
    margin: 0;
    font-size: 12px;
    color: var(--text-dim);
  }
  .shot-row.is-picked {
    background: var(--accent-bg);
  }
  .shot-thumb-wrap {
    position: relative;
    flex-shrink: 0;
  }
  /* Checkbox sits over the thumbnail's top-left corner: faint at rest,
     full strength on hover, focus or when ticked. */
  .shot-check {
    position: absolute;
    top: 8px;
    left: 8px;
    width: 24px;
    height: 24px;
    opacity: 0.6;
  }
  .shot-row:hover .shot-check,
  .shot-check:focus-within {
    opacity: 1;
  }
  .shot-check span {
    background-color: rgba(0, 0, 0, 0.5);
  }
  .shot-check input:checked + span {
    background-color: var(--accent);
  }
  .shot-check:has(input:checked) {
    opacity: 1;
  }
  .shot-row {
    min-height: 56px;
    padding: 8px 12px 8px 8px;
    box-sizing: border-box;
  }
  .shot-thumb {
    width: 64px;
    height: 40px;
    border-radius: 8px;
    background: var(--bg-raised);
  }
  .shot-row :global(.version-name) {
    font-size: 14px;
    font-weight: 500;
    color: var(--text);
  }
  .shot-row :global(.version-sub) {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .shot-row.is-picked {
    background: var(--accent-bg);
  }
  .shots-toolbar :global(.lib-chip) {
    height: 36px;
    border-radius: 10px;
    font-weight: 600;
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
    .shot-grid {
      grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    }
  }
  /* Standalone panel only: tile foot, name size and the selection bar's
     Delete placement follow the Photos mockup. Embedded tabs are unchanged. */
  .panel-body.standalone .shot-foot {
    padding: 12px 12px 12px 16px;
  }
  .panel-body.standalone .shot-foot .version-name {
    font-size: 13px;
  }
  .panel-body.standalone .inst-bulk {
    height: 52px;
    padding: 0 8px 0 16px;
    border-radius: 16px;
  }
  .panel-body.standalone .inst-bulk {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 12px;
  }
  .panel-body.standalone .inst-bulk .lib-more {
    margin-left: 0;
  }
  .panel-body.standalone .inst-bulk .lib-btn-danger {
    margin-left: auto;
    height: 36px;
    padding: 0 14px;
    border-radius: 10px;
  }
</style>

<!-- Home.razor:5400-5403: this panel ends with `JavaTabs("photos")`. It had no
     bottom strip at all, which made it a dead end. -->

