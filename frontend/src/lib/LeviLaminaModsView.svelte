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
  import { onDestroy, onMount } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import InlineProgress from './components/InlineProgress.svelte'
  import ViewModeToggle from './components/ViewModeToggle.svelte'
  import { loadViewMode, saveViewMode, type ViewMode } from './viewMode'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import { swr, peek } from './ui/swr'
  import { once } from './ui/once'
  import { deferDelete } from './ui/undo'
  import Cover from './components/Cover.svelte'

  let { onBack, onToast }: { onBack?: () => void; onToast?: (m: string, kind?: string) => void } =
    $props()

  type LeviLaminaMod = {
    repo_owner: string
    repo_name: string
    name: string
    description: string
    avatar_url: string
    latest_version: string
    stars: number
  }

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
  const LEV_KEY = 'levilamina-mods'
  function filterLev(all: LeviLaminaMod[]): LeviLaminaMod[] {
    const q = levModsQuery.trim().toLowerCase()
    return q
      ? all.filter(
          (m) => m.name.toLowerCase().includes(q) || m.description.toLowerCase().includes(q),
        )
      : all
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
        },
      })
      levModsResults = filterLev(all)
      for (const m of levModsResults) {
        levStatus[key(m)] = await invoke<LevModStatus>('levilamina_mod_status', {
          repoOwner: m.repo_owner,
          repoName: m.repo_name,
        }).catch((): LevModStatus => 'missing')
      }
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
          latestVersion: m.latest_version,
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

  // Port of `OpenLeviLaminaMods`: search once on open.
  levModsSearchAsync()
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
  .lev-count { margin: 10px 0 0 24px; font-size: 12px; color: var(--text-dim); }
  .lev-install { height: 28px; padding: 0 12px; gap: 6px; background: var(--bg-inset); border: 1px solid color-mix(in srgb, var(--text) 10%, transparent); color: var(--text); box-shadow: none; }
  .lev-body .cv-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .cv-card { overflow: hidden; }
  .lev-list:not(.grid-view) { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .lev-list:not(.grid-view) { align-content: start; }
  .lev-card {
    margin: 0;
  }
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
</style>

{#snippet headerActions()}
  <button
    type="button"
    class="panel-icon-btn {levModsSearching ? 'spinning' : ''}"
    disabled={levModsSearching}
    onclick={levModsSearchAsync}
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
{#if levModsResults.length > 0 && !levModsSearching}
  <div class="lev-count">{levModsResults.length} mods from the LeviLamina catalog</div>
{/if}

<div class="panel-body lev-body">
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
          <div class="cv-sub" title={`v${m.latest_version}`}>
            <span class="lev-dim">v{m.latest_version}</span>
            <span class="lev-dim"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z"/></svg> {m.stars}</span>
          </div>
          {#if m.description}
            <p class="cv-desc">{m.description}</p>
          {/if}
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
              <span class="lev-dim">v{m.latest_version}</span>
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
