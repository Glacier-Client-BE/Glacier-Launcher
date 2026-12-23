<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * Port of `Components/BackupsPanel.razor` (140 lines) — the "World Backups"
   * panel, reached from `currentView == "backups"` (Home.razor:1008).
   *
   * This panel had **no counterpart at all** in the rewrite: no view, no route,
   * and no backend. `JavaInstanceService`'s worlds/backups half was never
   * ported either, so it is now `gl_java::worlds` behind the
   * `list_java_worlds` / `list_java_backups` / `backup_java_world` /
   * `restore_java_backup` / `delete_java_backup` commands.
   */
  import { invoke } from '@tauri-apps/api/core'
  import PanelHeader from './components/PanelHeader.svelte'
  import Cover from './components/Cover.svelte'
  import ViewModeToggle from './components/ViewModeToggle.svelte'
  import { loadViewMode, saveViewMode, type ViewMode } from './viewMode'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import { formatRelativeTime } from './format'
  import { once } from './ui/once'
  import { deferDelete } from './ui/undo'

  let {
    instanceName,
    onBack,
    onToast,
    embedded = false,
  }: {
    /** `Instances.ActiveInstance.Name`, used only in the section label. */
    instanceName: string
    onBack?: () => void
    onToast?: (message: string, kind?: string) => void
    /** Phase 8: hosted inside `InstanceDetailView`'s Worlds tab — suppress
     * the standalone PanelHeader/back-button. */
    embedded?: boolean
  } = $props()

  type JavaWorld = { name: string; path: string; size: number; modified_at: string }
  type BackupFile = { name: string; path: string; size_bytes: number; modified_at: string }

  let worlds = $state<JavaWorld[]>([])
  let backups = $state<BackupFile[]>([])
  /** Port of `_confirmRestore` — the path awaiting a second click, or null. */
  let confirmRestore = $state<string | null>(null)
  let busy = $state(false)
  let isLoading = $state(true)
  let backupsViewMode = $state<ViewMode>(loadViewMode('java-backups', 'grid'))
  function setBackupsViewMode(m: ViewMode) {
    backupsViewMode = m
    saveViewMode('java-backups', m)
  }

  // Worlds list: name search + sort. Sort choice persists per device.
  type WorldSort = 'recent' | 'name'
  const WORLDS_SORT_KEY = 'glacier.worlds.sort'
  function loadWorldSort(): WorldSort {
    try {
      return localStorage.getItem(WORLDS_SORT_KEY) === 'name' ? 'name' : 'recent'
    } catch {
      return 'recent'
    }
  }
  let worldSort = $state<WorldSort>(loadWorldSort())
  function setWorldSort(s: WorldSort) {
    worldSort = s
    try {
      localStorage.setItem(WORLDS_SORT_KEY, s)
    } catch {
      // Storage unavailable: keep the choice for this session only.
    }
  }
  let worldQuery = $state('')

  /** Last-modified time of a world as epoch ms (RFC3339 from the backend). */
  function worldTime(w: JavaWorld): number {
    const n = Date.parse(w.modified_at)
    return Number.isNaN(n) ? 0 : n
  }

  const visibleWorlds = $derived.by(() => {
    const needle = worldQuery.trim().toLowerCase()
    const list = worlds.filter((w) => !needle || w.name.toLowerCase().includes(needle))
    list.sort((a, b) =>
      worldSort === 'recent'
        ? worldTime(b) - worldTime(a) || a.name.localeCompare(b.name)
        : a.name.localeCompare(b.name),
    )
    return list
  })

  /** Stable generated cover colour from a name: one of 8 hues. */
  function coverTint(name: string): string {
    let h = 0
    for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0
    return `hsl(${(h % 8) * 45} 55% 55%)`
  }

  /** Port of `FormatSize` — note this one is `0.#` (ONE decimal), not the
   *  `0.##` used elsewhere in the app. Kept as the original has it. */
  function formatSize(bytes: number): string {
    if (!bytes || bytes <= 0) return '0 B'
    const u = ['B', 'KB', 'MB', 'GB']
    let v = bytes
    let i = 0
    while (v >= 1024 && i < u.length - 1) {
      v /= 1024
      i++
    }
    return `${Math.round(v * 10) / 10} ${u[i]}`
  }

  /** Port of `Reload` — reloads both lists and drops any pending confirm. */
  async function reload() {
    try {
      worlds = await invoke<JavaWorld[]>('list_java_worlds')
      const list = await invoke<BackupFile[]>('list_java_backups')
      backups = list.filter((b) => !pendingDeletes.has(b.path))
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      confirmRestore = null
      isLoading = false
    }
  }

  /** Port of `BackupWorld`. */
  async function backupWorld(worldDir: string) {
    if (busy) return
    await once('java-backup:' + worldDir, async () => {
      busy = true
      try {
        await invoke('backup_java_world', { worldDir })
        await reload()
        onToast?.(t('toast.worldBackedUp'), 'success')
      } catch (e) {
        onToast?.(String(e), 'error')
      } finally {
        busy = false
      }
    })
  }

  /** Port of `RestoreBackup` — clears the confirm before starting, as the
   *  original does, so a second click can't re-enter. */
  async function restoreBackup(zipPath: string) {
    if (busy) return
    confirmRestore = null
    await once('java-restore:' + zipPath, async () => {
      busy = true
      try {
        await invoke('restore_java_backup', { zipPath })
        await reload()
        onToast?.(t('toast.backupRestored'), 'success')
      } catch (e) {
        onToast?.(String(e), 'error')
      } finally {
        busy = false
      }
    })
  }

  /** Backups whose delete is still inside its Undo window: reloads keep them hidden. */
  const pendingDeletes = new Set<string>()

  /** Port of `Delete`: hidden at once, really deleted after the Undo window; failures restore it. */
  function deleteBackup(zipPath: string) {
    const b = backups.find((x) => x.path === zipPath)
    if (!b) return
    pendingDeletes.add(zipPath)
    deferDelete({
      label: t('toast.backupDeleted'),
      hide: () => {
        backups = backups.filter((x) => x.path !== zipPath)
        if (confirmRestore === zipPath) confirmRestore = null
      },
      restore: () => {
        pendingDeletes.delete(zipPath)
        void reload()
      },
      commit: async () => {
        try {
          await invoke('delete_java_backup', { zipPath })
        } finally {
          pendingDeletes.delete(zipPath)
        }
        await reload()
      },
    })
  }

  reload()
</script>

{#if !embedded}
  <PanelHeader title={t('panel.worldBackups')} {onBack}>
    {#snippet lead()}
      {#if instanceName}<span class="bk-for">for <strong>{instanceName}</strong></span>{/if}
    {/snippet}
    {#snippet extraActions()}
      <button
        type="button"
        class="panel-icon-btn {isLoading ? 'spinning' : ''}"
        disabled={isLoading}
        onclick={reload}
        onmousedown={(e) => e.stopPropagation()}
        data-tooltip={t('tt.refresh')}
        aria-label={t('tt.refresh')}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg>
      </button>
      <ViewModeToggle mode={backupsViewMode} onChange={setBackupsViewMode} />
    {/snippet}
  </PanelHeader>
{:else}
  <div class="panel-body-inline-actions">
    <button
      type="button"
      class="panel-icon-btn {isLoading ? 'spinning' : ''}"
      disabled={isLoading}
      onclick={reload}
      data-tooltip={t('tt.refresh')}
      aria-label={t('tt.refresh')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg>
    </button>
    <ViewModeToggle mode={backupsViewMode} onChange={setBackupsViewMode} />
  </div>
{/if}

{#snippet worldAction(w: JavaWorld)}
  <button
    class="btn-sm"
    onclick={() => backupWorld(w.path)}
    disabled={busy}
    onmousedown={(e) => e.stopPropagation()}
  >
    <svg class={busy ? 'spin' : ''} width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={busy ? 'M12 3a9 9 0 1 0 9 9' : 'M3 4h18v4H3zM5 8v11h14V8M10 12h4'}/></svg>{busy ? 'Backing up…' : 'Back up'}
  </button>
{/snippet}

{#snippet backupActions(b: BackupFile)}
  {#if confirmRestore === b.path}
    <button
      class="btn-sm btn-primary"
      onclick={() => restoreBackup(b.path)}
      disabled={busy}
      onmousedown={(e) => e.stopPropagation()}
    >
      <svg class={busy ? 'spin' : ''} width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={busy ? 'M12 3a9 9 0 1 0 9 9' : 'M5 12l5 5 9-9'}/></svg>{busy ? 'Restoring…' : 'Restore backup'}
    </button>
    <button
      class="btn-sm"
      onclick={() => (confirmRestore = null)}
      onmousedown={(e) => e.stopPropagation()}>{t('common.cancel')}</button
    >
  {:else}
    <button
      class="btn-sm"
      onclick={() => (confirmRestore = b.path)}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.replacesCurrentWorldWithThisBackup')}
    >
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2"/></svg>&nbsp;Restore
    </button>
    <button
      class="btn-sm"
      onclick={() => deleteBackup(b.path)}
      onmousedown={(e) => e.stopPropagation()}
      aria-label={t('tt.deleteBackup')}
    >
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/></svg>
    </button>
  {/if}
{/snippet}

<div class="panel-body">
  <div class="bk-layout">
  <div class="bk-main">
  {#if isLoading}
    <ListSkeleton rows={4} />
  {:else}
  <span class="panel-section-label">Worlds · {worlds.length}</span>
  {#if worlds.length === 0}
    <div class="empty-state">
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/></svg>
      <span>{t('empty.noWorldsThisInstanceSSaves')}</span>
    </div>
  {:else}
    <div class="bk-toolbar">
      <label class="lib-search">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
        <input
          bind:value={worldQuery}
          placeholder="Search worlds"
          aria-label="Search worlds"
          onkeydown={(e) => {
            if (e.key === 'Escape' && worldQuery) {
              e.stopPropagation()
              worldQuery = ''
            }
          }}
        />
        {#if worldQuery}
          <button type="button" class="lib-search-clear" aria-label="Clear search" onclick={() => (worldQuery = '')}>
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
          </button>
        {/if}
      </label>
      <div class="inst-seg" role="group" aria-label="Sort worlds">
        <button
          type="button"
          class:active={worldSort === 'recent'}
          aria-pressed={worldSort === 'recent'}
          onclick={() => setWorldSort('recent')}
        >Recent</button>
        <button
          type="button"
          class:active={worldSort === 'name'}
          aria-pressed={worldSort === 'name'}
          onclick={() => setWorldSort('name')}
        >Name</button>
      </div>
    </div>
    {#if visibleWorlds.length === 0}
      <div class="empty-state">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
        <span>No world matches "{worldQuery}"</span>
        <button type="button" class="btn-sm" onclick={() => (worldQuery = '')}>Clear search</button>
      </div>
    {:else}
    {#if backupsViewMode === 'grid'}
    <div class="cv-grid">
    {#each visibleWorlds as w (w.path)}
      {@const tint = coverTint(w.name)}
      <article class="cv-card" style="--cv-tint:{tint}">
        <div class="cv-cover"><img src="/images/mc-java-logo.png" alt="" /></div>
        <div class="cv-body">
          <div class="cv-title" title={w.name}>{w.name}</div>
          <div class="cv-sub">{formatSize(w.size)}{w.modified_at ? ` · ${formatRelativeTime(w.modified_at)}` : ''}</div>
          <div class="cv-actions">{@render worldAction(w)}</div>
        </div>
      </article>
    {/each}
    </div>
    {:else}
    <div class="version-list">
    {#each visibleWorlds as w (w.path)}
      <div class="version-row">
        <div class="version-meta">
          <span class="version-name" title={w.name}>{w.name}</span>
          <span class="version-sub">{formatSize(w.size)}{w.modified_at ? ` · ${formatRelativeTime(w.modified_at)}` : ''}</span>
        </div>
        {@render worldAction(w)}
      </div>
    {/each}
    </div>
    {/if}
    {/if}
  {/if}
  {/if}
  </div>

  <aside class="bk-aside">
  <span class="panel-section-label">{t('label.backups')} · {backups.length}</span>
  {#if backups.length === 0}
    <div class="empty-state">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2"/></svg>
      <span>{t('empty.noBackupsYetBackingUpWorld')}</span>
    </div>
  {:else}
    <div class="bk-list">
    {#each backups as b (b.path)}
      <article class="bk-card" class:is-active={confirmRestore === b.path}>
        <div class="bk-card-head">
          <span class="bk-card-icon">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 4h18v4H3zM5 8v11h14V8M10 12h4"/></svg>
          </span>
          <div class="bk-card-meta">
            <strong title={b.name}>{b.name}</strong>
            <span>{formatSize(b.size_bytes)}{b.modified_at ? ` · ${formatRelativeTime(b.modified_at)}` : ''}</span>
          </div>
        </div>
        <div class="bk-card-actions">{@render backupActions(b)}</div>
      </article>
    {/each}
    </div>
  {/if}
  </aside>
  </div>
</div>

<style>
  /* Backups rhythm: section gutter and band gaps between stacked rows,
     row gap inside each row, hover on row buttons, dimmed disabled state. */
  .panel-body {
    gap: var(--panel-gutter);
  }
  .panel-body > .panel-section-label {
    margin-top: 0;
  }
  .panel-body :global(.version-list) {
    gap: var(--panel-band);
  }
  .version-row {
    gap: var(--row-pad-x);
    font-variant-numeric: tabular-nums;
  }
  .version-row :global(button:not(.btn-primary):hover:not(:disabled)) {
    background: var(--bg-item-hover);
  }
  .version-row :global(button:disabled) {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .bk-toolbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .bk-for {
    font-size: 13px;
    color: var(--text-dim);
    white-space: nowrap;
  }
  .bk-for strong {
    font-weight: 600;
    color: var(--text);
  }
  .bk-toolbar > .lib-search {
    flex: 1;
    min-width: 160px;
  }
  .panel-section-label {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text-dim);
  }
  .bk-layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 360px;
    gap: 16px;
    align-items: start;
  }
  .bk-main {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .bk-aside {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .bk-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .bk-card {
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    padding: 12px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .bk-card.is-active {
    background: color-mix(in srgb, var(--accent) 8%, transparent);
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  }
  .bk-card-head {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .bk-card-icon {
    width: 36px;
    height: 36px;
    border-radius: 12px;
    flex: none;
    background: var(--bg-item);
    color: var(--text-muted);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .bk-card-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .bk-card-meta strong {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bk-card-meta span {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .bk-card-actions {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .bk-card-actions :global(button) {
    height: 34px;
    padding: 0 14px;
    border: 0;
    border-radius: 10px;
    background: var(--line);
    color: var(--text-muted);
    font: 600 12px var(--font-body);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    cursor: pointer;
    box-shadow: none;
    flex: 1;
  }
  .bk-card-actions :global(button:hover:not(:disabled)) {
    background: var(--bg-item-hover);
  }
  .bk-card-actions :global(button[aria-label]:last-child:not(:first-child)) {
    flex: none;
    width: 34px;
    padding: 0;
    color: var(--danger-text);
  }
  .bk-card-actions :global(button.btn-primary) {
    background: var(--accent);
    color: var(--on-accent);
  }
  .bk-card-actions :global(button:disabled) {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .bk-card-actions :global(svg.spin) {
    animation: bk-spin 1s linear infinite;
  }
  .cv-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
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
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  }
  .cv-cover {
    height: 72px;
    flex: none;
    background: var(--bg-raised);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .cv-cover img {
    width: 32px;
    height: 32px;
  }
  .cv-body {
    padding: 10px 16px 12px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }
  .cv-title {
    font-size: 15px;
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cv-sub {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .cv-actions {
    margin-top: auto;
    padding-top: 10px;
    display: flex;
    gap: 8px;
  }
  .cv-actions :global(button) {
    flex: 1;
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
  .cv-actions :global(button.btn-primary) {
    background: var(--accent);
    color: var(--on-accent);
  }
  .cv-actions :global(button:disabled) {
    opacity: 0.5;
    cursor: default;
  }
  .cv-actions :global(svg.spin) {
    animation: bk-spin 1s linear infinite;
  }
  @keyframes bk-spin {
    to {
      transform: rotate(360deg);
    }
  }
  .version-row {
    min-height: 56px;
    padding: 11px 14px;
    box-sizing: border-box;
  }
  .version-row :global(.version-name) {
    font-size: 14px;
    font-weight: 500;
    color: var(--text);
  }
  .version-row :global(.version-sub) {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  @media (max-width: 760px) {
    .bk-layout {
      grid-template-columns: minmax(0, 1fr);
    }
    .cv-grid {
      grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    }
  }
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 32px 16px;
    color: var(--text-dim);
  }
</style>
