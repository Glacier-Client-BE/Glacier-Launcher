<script lang="ts">
  import Thumb from './components/Thumb.svelte'
  import { t } from './i18nStore.svelte'
/**
 * Literal port of the `bedrockscreenshots` panel — Home.razor:4375-4477, with
 * behaviour from Pages/Home.BedrockScreenshots.cs (37 lines).
 *
 * Transcribed element-for-element: same DOM order, class names, tooltips and
 * strings. The original has no error state and no per-row delete — the grid is
 * tiles only.
 *
 * TODO(feature 29, unified screenshot/clip hotkey passthrough): skipped.
 * There is no existing folder-watch here to extend — this panel lists the
 * screenshots directory on demand (see `list_bedrock_screenshots` below),
 * it does not watch it. Building real passthrough (a Win32 hotkey hook plus
 * an fs watcher over a client-specific output folder, wired through a new
 * Tauri event) is a new subsystem, not a small addition, so it's left for a
 * dedicated pass rather than bolted on here.
 *
 * The screenshot source is always the *live* install: the C# side read the
 * static `BedrockScreenshotService.ComMojangScreenshotsDir`, and the Tauri
 * command ignores its `instanceDir` argument for the same reason. Nothing here
 * is per-instance.
 */
import { invoke, convertFileSrc } from '@tauri-apps/api/core'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { UTILITIES } from './components/SubTabs.svelte'
import PanelHeader from './components/PanelHeader.svelte'
import ListSkeleton from './components/ListSkeleton.svelte'
import { formatSize, formatRelativeTime, parentDir } from './format'
import { swr, peek, invalidate } from './ui/swr'
import { once, isBusy } from './ui/once'
import { deferDelete } from './ui/undo'

let {
  onBack,
  onNavigate,
  onToast,
}: {
  onBack: () => void
  /** Routes through the parent's Utilities-strip resolution — this view
   *  never navigates itself. */
  onNavigate: (view: string, strip?: string) => void
  onToast?: (message: string, kind: 'info' | 'success' | 'error') => void
} = $props()

/** Serde emits snake_case (crates/gl-bedrock/src/model.rs:70+). */
type ScreenshotFile = {
  name: string
  path: string
  kind: string
  size_bytes: number
  modified_at: string
}

// Port of Home.BedrockScreenshots.cs:10-11.
let bedrockScreenshots = $state<ScreenshotFile[]>([])
let isLoadingBedrockScreenshots = $state(false)

// QOL: per-screenshot favorite (persisted in settings, see
// gl-settings::LauncherSettings::bedrock_favorite_screenshots) and delete.
let favoritePaths = $state<Set<string>>(new Set())
let confirmDeletePath = $state('')

/** Favorited tiles first, otherwise the backend's already-sorted order. */
const sortedScreenshots = $derived(
  [...bedrockScreenshots].sort((a, b) => {
    const fa = favoritePaths.has(a.path) ? 1 : 0
    const fb = favoritePaths.has(b.path) ? 1 : 0
    return fb - fa
  }),
)

async function loadFavorites() {
  try {
    favoritePaths = new Set(await invoke<string[]>('list_favorite_screenshots'))
  } catch {
    // Best-effort — tiles just render unfavorited.
  }
}

async function toggleFavorite(shot: ScreenshotFile) {
  const wasFavorited = favoritePaths.has(shot.path)
  // Optimistic update — a starred state that lags a round trip behind a
  // click feels broken on a grid of tiles you're rapidly clicking through.
  const next = new Set(favoritePaths)
  if (wasFavorited) next.delete(shot.path)
  else next.add(shot.path)
  favoritePaths = next
  try {
    const nowFavorited = await invoke<boolean>('toggle_favorite_screenshot', { path: shot.path })
    if (nowFavorited !== !wasFavorited) await loadFavorites()
  } catch (e) {
    await loadFavorites()
    onToast?.(String(e), 'error')
  }
}

function confirmDelete(path: string) {
  confirmDeletePath = path
}
function cancelDelete() {
  confirmDeletePath = ''
}

// QOL: bulk select — export selected to a folder, or delete them all at
// once, instead of one-at-a-time only.
let selectMode = $state(false)
let selectedPaths = $state<Set<string>>(new Set())
/** Two-step guard for the bulk delete: first click arms, second confirms. */
let confirmBulkDelete = $state(false)

/** Rows rendered so far; grows by 100 per "Show more" click. */
let screenshotsLimit = $state(100)
let screenshotsError = $state('')

function toggleSelectMode() {
  selectMode = !selectMode
  selectedPaths = new Set()
  confirmBulkDelete = false
}

function toggleSelected(path: string) {
  const next = new Set(selectedPaths)
  if (next.has(path)) next.delete(path)
  else next.add(path)
  selectedPaths = next
  confirmBulkDelete = false
}

async function deleteSelected() {
  await once('shots-bulk-delete', doDeleteSelected)
}
async function doDeleteSelected() {
  const paths = [...selectedPaths]
  let failed = 0
  for (const path of paths) {
    try {
      await invoke('delete_bedrock_screenshot', { path })
    } catch {
      failed++
    }
  }
  invalidate(SHOTS_KEY)
  bedrockScreenshots = bedrockScreenshots.filter((s) => !selectedPaths.has(s.path))
  selectedPaths = new Set()
  confirmBulkDelete = false
  selectMode = false
  onToast?.(
    failed > 0
      ? `Deleted ${paths.length - failed} screenshot(s), ${failed} failed.`
      : `Deleted ${paths.length} screenshot(s).`,
    failed > 0 ? 'error' : 'success',
  )
}

async function exportSelected() {
  await once('shots-bulk-export', doExportSelected)
}
async function doExportSelected() {
  const dir = await openDialog({ directory: true, title: 'Export screenshots to…' })
  if (typeof dir !== 'string') return
  const paths = [...selectedPaths]
  let failed = 0
  for (const path of paths) {
    const name = path.split(/[\\/]/).pop() ?? 'screenshot.jpg'
    try {
      await invoke('copy_file', { src: path, dest: `${dir}/${name}` })
    } catch {
      failed++
    }
  }
  onToast?.(
    failed > 0
      ? `Exported ${paths.length - failed} screenshot(s), ${failed} failed.`
      : `Exported ${paths.length} screenshot(s).`,
    failed > 0 ? 'error' : 'success',
  )
}

/** QOL: copy the image itself to the clipboard (not just its path), so it
 *  can be pasted directly into Discord/etc. without opening the file. */
async function copyScreenshotToClipboard(shot: ScreenshotFile) {
  try {
    const res = await fetch(screenshotUrl(shot.path))
    const blob = await res.blob()
    await navigator.clipboard.write([new ClipboardItem({ [blob.type]: blob })])
    onToast?.(t('toast.copiedClipboard'), 'success')
  } catch (e) {
    onToast?.(t('toast.copyFailed', { error: String(e) }), 'error')
  }
}

const SHOTS_KEY = 'bedrock-screenshots'
/** Paths hidden by a pending (undoable) delete; never resurrected by a background refresh. */
const pendingDeletes = new Set<string>()

function deleteScreenshot(shot: ScreenshotFile) {
  const path = shot.path
  confirmDeletePath = ''
  if (pendingDeletes.has(path)) return
  const index = Math.max(0, bedrockScreenshots.findIndex((s) => s.path === path))
  deferDelete({
    label: t('toast.screenshotDeleted'),
    hide: () => {
      pendingDeletes.add(path)
      bedrockScreenshots = bedrockScreenshots.filter((s) => s.path !== path)
      if (lightboxPath === path) lightboxPath = null
    },
    restore: () => {
      pendingDeletes.delete(path)
      if (!bedrockScreenshots.some((s) => s.path === path)) {
        const next = [...bedrockScreenshots]
        next.splice(Math.min(index, next.length), 0, shot)
        bedrockScreenshots = next
      }
    },
    commit: async () => {
      try {
        await invoke('delete_bedrock_screenshot', { path })
      } finally {
        invalidate(SHOTS_KEY)
      }
      pendingDeletes.delete(path)
      favoritePaths = new Set([...favoritePaths].filter((p) => p !== path))
    },
    onError: () => {
      pendingDeletes.delete(path)
      void refreshBedrockScreenshots(true)
    },
  })
}

/**
 * `BedrockScreenshotService.OpenFolder` had the screenshots directory to hand;
 * no Tauri command exposes it, so it is recovered from a listed screenshot's
 * path. With nothing listed the header's "Open folder" button is rendered
 * disabled rather than made to silently do nothing.
 */
const screenshotsDir = $derived(
  bedrockScreenshots.length > 0 ? parentDir(bedrockScreenshots[0].path) : '',
)

/**
 * Port of `FileToCapturesUrl` (Home.QuickActions.cs:269). The WPF build served
 * these over custom local schemes; the Tauri equivalent is `convertFileSrc`.
 */
function screenshotUrl(path: string): string {
  try {
    return convertFileSrc(path)
  } catch {
    return ''
  }
}

/** Port of `RefreshBedrockScreenshotsAsync` (Home.BedrockScreenshots.cs:23). */
function applyScreenshots(list: ScreenshotFile[]) {
  bedrockScreenshots = list.filter((s) => !pendingDeletes.has(s.path))
}

async function refreshBedrockScreenshots(force: unknown = true) {
  // Buttons pass a MouseEvent (truthy) = force; the initial load passes false for a cached first paint.
  const fresh = force !== false
  if (fresh) invalidate(SHOTS_KEY)
  if (fresh || peek<ScreenshotFile[]>(SHOTS_KEY) === undefined) isLoadingBedrockScreenshots = true
  screenshotsError = ''
  screenshotsLimit = 100
  try {
    // The backend always reads the live install and ignores this argument.
    applyScreenshots(
      await swr<ScreenshotFile[]>(
        SHOTS_KEY,
        () => invoke<ScreenshotFile[]>('list_bedrock_screenshots', { instanceDir: '' }),
        { ttlMs: 30_000, onUpdate: applyScreenshots },
      ),
    )
  } catch (e) {
    bedrockScreenshots = []
    screenshotsError = String(e)
    onToast?.(String(e), 'error')
  } finally {
    isLoadingBedrockScreenshots = false
  }
}

/** Port of `OpenScreenshot` (Home.BedrockScreenshots.cs) — now opens the
 *  in-app lightbox instead of shelling out to the OS's default viewer,
 *  which lost focus/context on the launcher and had no next/prev. */
function openScreenshot(shot: ScreenshotFile) {
  lightboxPath = shot.path
}

async function openInSystemViewer(shot: { path: string; name: string }) {
  try {
    await invoke('open_path', { path: shot.path })
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

// QOL: lightbox with arrow-key/click next-prev, instead of every screenshot
// click shelling out to the OS's default image viewer (losing focus on the
// launcher, no easy way to flip through the set).
let lightboxPath = $state<string | null>(null)
const lightboxIndex = $derived(sortedScreenshots.findIndex((s) => s.path === lightboxPath))
const lightboxShot = $derived(lightboxIndex >= 0 ? sortedScreenshots[lightboxIndex] : null)
function closeLightbox() {
  lightboxPath = null
}
function lightboxNext() {
  if (lightboxIndex < 0 || sortedScreenshots.length === 0) return
  lightboxPath = sortedScreenshots[(lightboxIndex + 1) % sortedScreenshots.length].path
}
function lightboxPrev() {
  if (lightboxIndex < 0 || sortedScreenshots.length === 0) return
  lightboxPath = sortedScreenshots[(lightboxIndex - 1 + sortedScreenshots.length) % sortedScreenshots.length].path
}
function lightboxKeydown(e: KeyboardEvent) {
  if (lightboxPath === null) return
  if (e.key === 'Escape') closeLightbox()
  else if (e.key === 'ArrowRight') lightboxNext()
  else if (e.key === 'ArrowLeft') lightboxPrev()
}

/** Port of `OpenBedrockScreenshotsFolder` (Home.BedrockScreenshots.cs:32). */
async function openBedrockScreenshotsFolder() {
  try {
    const dir = screenshotsDir || (await invoke<string>('bedrock_screenshots_dir'))
    await invoke('open_folder', { path: dir })
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

refreshBedrockScreenshots(false)
loadFavorites()
</script>

<style>
  /* Native windowing for the tile grid: off-screen tiles skip layout and paint. */
  .screenshot-tile {
    content-visibility: auto;
    contain-intrinsic-size: auto 180px;
  }
  .bs-bulk {
    gap: 12px;
    height: 44px;
    margin: 20px 24px 0;
    padding: 0 12px 0 16px;
    flex-wrap: wrap;
    border-radius: 12px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    box-shadow: none;
    align-items: center;
  }
  .bs-bulk .btn-sm { height: 32px; padding: 0 12px; border-radius: 10px; font-weight: 600; background: transparent; border: 1px solid var(--line-strong); color: var(--text-muted); }
  .bs-bulk .btn-sm.btn-danger { border: 0; color: var(--red); }
  .bs-bulk > .version-sub:first-child { font-size: 14px; font-weight: 600; color: var(--text); font-variant-numeric: tabular-nums; margin-right: auto; }
  .bs-body { padding: 20px 24px; gap: 16px; }
  .settings-layout > nav.settings-nav-rail { width: 258px; flex: 0 0 258px; }
  .bs-body :global(.screenshot-tile-overlay) { display: flex; flex-direction: column; align-items: flex-start; text-align: left; padding: 24px 12px 10px; background: linear-gradient(transparent, var(--bg)); }
  .bs-body :global(.screenshot-tile-overlay .bs-star) { position: absolute; top: 8px; right: 8px; color: var(--orange); }
  .bs-body :global(.screenshot-tile-name) { font-size: 12px; font-weight: 600; color: var(--text); max-width: 100%; }
  .bs-body :global(.screenshot-tile-meta) { font-size: 11px; color: var(--text-dim); font-variant-numeric: tabular-nums; }
  .bs-countrow { display: flex; align-items: center; gap: 12px; }
  .bs-count { font-size: 14px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .bs-order { margin-left: auto; font-size: 12px; color: var(--text-dim); }
  .bs-body :global(.screenshot-grid) { grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 12px; }
  .bs-body :global(.screenshot-tile) { border-radius: 12px; background: var(--bg-raised); border: 1px solid var(--line); box-shadow: none; aspect-ratio: 16 / 10; }
  .bs-body :global(.screenshot-tile.screenshot-tile-selected) { border-color: var(--accent); }
  .bs-danger { color: var(--red); }
  .bs-star { color: var(--yellow); }
  .bs-lightbox-actions {
    display: flex;
    gap: 6px;
  }
  .bs-more { display: flex; justify-content: center; padding: 12px 0; }
  .screenshot-tile-name {
    display: block;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  /* Flat tiles on the neutral surface, no shadows. */
  .cv { background: var(--bg-raised); }
  .more-menu { position: relative; }
  .more-menu > summary { list-style: none; cursor: pointer; }
  .more-menu > summary::-webkit-details-marker { display: none; }
  .more-menu-list {
    position: absolute; right: 0; top: calc(100% + 4px); z-index: 10; min-width: 168px;
    display: flex; flex-direction: column; gap: 4px; padding: 4px; border-radius: 10px;
    background: var(--bg-panel); border: 1px solid var(--line-strong);
  }
  .more-menu-item {
    height: 36px; display: flex; align-items: center; gap: 8px; padding: 0 12px;
    border: 0; border-radius: 8px; background: transparent; color: var(--text);
    font: 500 13px 'Plus Jakarta Sans'; text-align: left; cursor: pointer;
  }
  .more-menu-item:hover { background: var(--bg-item-hover); }
  .more-menu-item.is-danger { color: var(--red); }
</style>

<svelte:window onkeydown={lightboxKeydown} />

<!-- `.panel-overlay` and `.panel-handle` are supplied once by App.svelte
   around whichever panel is active, so this panel must not emit its own
   or the two nest and render a panel inside a panel. -->
{#snippet headerActions()}
  <button
    aria-label={t('tt.openFolder')}
    class="panel-icon-btn"
    onclick={openBedrockScreenshotsFolder}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip={t('tt.openFolder')}
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7h6l2 2h10v9H3z"/></svg>
  </button>
  <button
    aria-label={t('tt.refresh')}
    class="panel-icon-btn {isLoadingBedrockScreenshots ? 'spinning' : ''}"
    disabled={isLoadingBedrockScreenshots}
    onclick={refreshBedrockScreenshots}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip={t('tt.refresh')}
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.4-5.7L20 8.6M20 4v4.6h-4.6"/></svg>
  </button>
  {#if bedrockScreenshots.length > 0}
    <button
      aria-label={t('tt.select')}
      class="panel-icon-btn {selectMode ? 'active' : ''}"
      onclick={toggleSelectMode}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={selectMode ? 'Cancel selection' : 'Select multiple'}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2 12l5 5L18 6M12 17l1 1 9-10"/></svg>
    </button>
  {/if}
{/snippet}
<PanelHeader title={t('panel.screenshots')} subtitle="Screenshots from the live install" {onBack} extraActions={headerActions} />

{#if selectMode}
  <div class="version-row bs-bulk">
    <span class="version-sub">{selectedPaths.size} selected</span>
    <button class="btn-sm" onclick={exportSelected} disabled={selectedPaths.size === 0 || isBusy('shots-bulk-export')}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 3H6v18h12V7zM14 3v4h4M12 11v6m-3-3l3 3 3-3"/></svg> Export selected
    </button>
    {#if confirmBulkDelete}
      <button class="btn-sm btn-danger" onclick={deleteSelected} disabled={selectedPaths.size === 0 || isBusy('shots-bulk-delete')}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg> Confirm delete {selectedPaths.size}
      </button>
      <button class="btn-sm" onclick={() => (confirmBulkDelete = false)}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg> Cancel
      </button>
    {:else}
      <button class="btn-sm btn-danger" onclick={() => (confirmBulkDelete = true)} disabled={selectedPaths.size === 0}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/></svg> Delete selected
      </button>
    {/if}
  </div>
{/if}

<div class="settings-layout">
  <nav class="settings-nav-rail" aria-label={t('tt.utilitiesSections')}>
    {#each UTILITIES as nav (nav.key)}
      <button
        type="button"
        class="settings-nav-btn {nav.key === 'photos' ? 'active' : ''}"
        onclick={() => onNavigate(nav.key, 'utilities')}
        onmousedown={(e) => e.stopPropagation()}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{#if nav.key === 'backups'}<path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2"/>{:else if nav.key === 'photos'}<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="2"/><path d="M21 16l-5-5-9 9"/>{:else}<path d="M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5"/>{/if}</svg> {nav.label}
      </button>
    {/each}
  </nav>

  <div class="settings-content">
<div class="panel-body bs-body">
  {#if isLoadingBedrockScreenshots}
    <ListSkeleton rows={4} />
  {:else if screenshotsError}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10.3 4.2L2.6 17.5A2 2 0 0 0 4.3 20.5h15.4a2 2 0 0 0 1.7-3L13.7 4.2a2 2 0 0 0-3.4 0z"/><path d="M12 10v4M12 17h.01"/></svg>
      <span>Could not load screenshots</span>
      <small>{screenshotsError}</small>
      <button type="button" class="btn-sm" onclick={refreshBedrockScreenshots} onmousedown={(e) => e.stopPropagation()}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.4-5.7L20 8.6M20 4v4.6h-4.6"/></svg> Try again
      </button>
    </div>
  {:else if bedrockScreenshots.length === 0}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="2"/><path d="M21 16l-5-5-9 9"/></svg>
      <span>{t('empty.noScreenshotsYet')}</span>
      <small
        >In-game screenshots and Xbox Game Bar captures (Win+Alt+PrtScn) both show up here.</small
      >
    </div>
  {:else}
    <div class="bs-countrow">
      <span class="bs-count">{bedrockScreenshots.length} screenshot{bedrockScreenshots.length === 1 ? '' : 's'}</span>
      <span class="bs-order">Favorites first</span>
    </div>
    <div class="screenshot-grid">
      {#each sortedScreenshots.slice(0, screenshotsLimit) as shot (shot.path)}
        <!-- Was a single <button> for the whole tile (`OpenScreenshot` ->
             `OpenUrl`); now a div with the same role so the favorite/delete
             buttons below can nest inside it without an invalid
             button-inside-button. -->
        <div
          class="screenshot-tile {selectMode && selectedPaths.has(shot.path) ? 'screenshot-tile-selected' : ''}"
          role="button"
          tabindex="0"
          onclick={() => (selectMode ? toggleSelected(shot.path) : openScreenshot(shot))}
          onkeydown={(e) => { if (e.target === e.currentTarget && (e.key === 'Enter' || e.key === ' ')) (selectMode ? toggleSelected(shot.path) : openScreenshot(shot)) }}
          onmousedown={(e) => e.stopPropagation()}
          title={shot.name}
        >
          {#if selectMode}
            <div class="screenshot-tile-select-check">
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="4" width="16" height="16" rx="3"/>{#if selectedPaths.has(shot.path)}<path d="M8 12l3 3 5-6"/>{/if}</svg>
            </div>
          {/if}
          <Thumb path={shot.path} alt={shot.name} edge={320} />
          <div class="screenshot-tile-actions">
            <button
              type="button"
              class="panel-icon-btn {favoritePaths.has(shot.path) ? 'active' : ''}"
              data-tooltip={favoritePaths.has(shot.path) ? 'Unfavorite' : 'Favorite'}
              aria-label={favoritePaths.has(shot.path) ? 'Unfavorite' : 'Favorite'}
              onclick={(e) => { e.stopPropagation(); toggleFavorite(shot) }}
              onmousedown={(e) => e.stopPropagation()}
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="{favoritePaths.has(shot.path) ? 'currentColor' : 'none'}" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true"><path d="M12 3.5l2.6 5.3 5.8.8-4.2 4.1 1 5.8L12 16.8 6.8 19.5l1-5.8-4.2-4.1 5.8-.8z"/></svg>
            </button>
            <details class="more-menu">
              <summary class="panel-icon-btn" aria-label="More actions" data-tooltip="More actions" onclick={(e) => e.stopPropagation()} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.75"/><circle cx="12" cy="12" r="1.75"/><circle cx="19" cy="12" r="1.75"/></svg></summary>
              <div class="more-menu-list" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()} role="presentation">
                <button type="button" class="more-menu-item" onclick={(e) => { e.stopPropagation(); copyScreenshotToClipboard(shot) }} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V5a2 2 0 0 1 2-2h10"/></svg> Copy image</button>
                {#if confirmDeletePath === shot.path}
                  <button type="button" class="more-menu-item is-danger" onclick={(e) => { e.stopPropagation(); deleteScreenshot(shot) }} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg> Confirm delete</button>
                  <button type="button" class="more-menu-item" onclick={(e) => { e.stopPropagation(); cancelDelete() }} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg> Cancel</button>
                {:else}
                  <button type="button" class="more-menu-item is-danger" onclick={(e) => { e.stopPropagation(); confirmDelete(shot.path) }} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/></svg> Delete</button>
                {/if}
              </div>
            </details>
          </div>
          <div class="screenshot-tile-overlay">
            {#if favoritePaths.has(shot.path)}
              <svg width="16" height="16" viewBox="0 0 24 24" fill="{true ? 'currentColor' : 'none'}" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true" class="bs-star"><path d="M12 3.5l2.6 5.3 5.8.8-4.2 4.1 1 5.8L12 16.8 6.8 19.5l1-5.8-4.2-4.1 5.8-.8z"/></svg>
            {/if}
            <span class="screenshot-tile-name">{shot.name}</span>
            <span class="screenshot-tile-meta">{formatSize(shot.size_bytes)} · {formatRelativeTime(shot.modified_at)}</span>
          </div>
        </div>
      {/each}
    </div>
    {#if sortedScreenshots.length > screenshotsLimit}
      <div class="bs-more">
        <button type="button" class="btn-sm" onclick={() => (screenshotsLimit += 100)}>
          Show more ({sortedScreenshots.length - screenshotsLimit} left)
        </button>
      </div>
    {/if}
  {/if}
</div>
  </div>
</div>

{#if lightboxShot}
  <div class="lightbox-overlay" role="presentation" onclick={closeLightbox}>
    <button type="button" class="lightbox-nav lightbox-nav-prev" onclick={(e) => { e.stopPropagation(); lightboxPrev() }} aria-label={t('tt.previous')}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 18l-6-6 6-6"/></svg>
    </button>
    <div class="lightbox-body" role="presentation" onclick={(e) => e.stopPropagation()}>
      <img src={screenshotUrl(lightboxShot.path)} alt={lightboxShot.name} />
      <div class="lightbox-caption">
        <div>
          <span class="lightbox-caption-name">{lightboxShot.name}</span>
          <span class="lightbox-caption-meta">{formatSize(lightboxShot.size_bytes)} · {formatRelativeTime(lightboxShot.modified_at)} · {lightboxIndex + 1} / {sortedScreenshots.length}</span>
        </div>
        <div class="bs-lightbox-actions">
          <button type="button" class="panel-icon-btn" data-tooltip={t('tt.favorite')} aria-label={t('tt.favorite')} onclick={() => toggleFavorite(lightboxShot)}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="{favoritePaths.has(lightboxShot.path) ? 'currentColor' : 'none'}" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" aria-hidden="true"><path d="M12 3.5l2.6 5.3 5.8.8-4.2 4.1 1 5.8L12 16.8 6.8 19.5l1-5.8-4.2-4.1 5.8-.8z"/></svg>
          </button>
          <button type="button" class="panel-icon-btn" data-tooltip={t('tt.copyImage')} aria-label={t('tt.copyImage')} onclick={() => copyScreenshotToClipboard(lightboxShot)}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V5a2 2 0 0 1 2-2h10"/></svg>
          </button>
          <button type="button" class="panel-icon-btn" data-tooltip={t('tt.openSystemViewer')} aria-label={t('tt.openSystemViewer')} onclick={() => openInSystemViewer(lightboxShot)}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 4h6v6M20 4l-9 9M18 14v6H4V6h6"/></svg>
          </button>
          <button type="button" class="panel-icon-btn" data-tooltip={t('tt.close')} aria-label={t('tt.close')} onclick={closeLightbox}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg>
          </button>
        </div>
      </div>
    </div>
    <button type="button" class="lightbox-nav lightbox-nav-next" onclick={(e) => { e.stopPropagation(); lightboxNext() }} aria-label={t('tt.next')}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 18l6-6-6-6"/></svg>
    </button>
  </div>
{/if}

