<script lang="ts">
  import PanelHeader from './components/PanelHeader.svelte'
  import Thumb from './components/Thumb.svelte'
  import { t } from './i18nStore.svelte'
/**
 * Literal port of the `bedrockworlds` panel — Home.razor:3829-3928, with
 * behaviour from Pages/Home.Worlds.cs (69 lines).
 *
 * Transcribed element-for-element: same DOM order, class names, tooltips and
 * strings. The delete confirmation is INLINE in the row
 * (`_confirmDeleteWorldPath`), never a modal.
 */
import { invoke, convertFileSrc } from '@tauri-apps/api/core'
import { untrack } from 'svelte'
import SubTabs from './components/SubTabs.svelte'
import Modal from './components/Modal.svelte'
import type { BedrockInstance } from './settings'
import { formatSize, formatRelativeTime, parentDir } from './format'
import { swr, peek, invalidate } from './ui/swr'
import { once, isBusy } from './ui/once'
import { deferDelete } from './ui/undo'

let {
  instance,
  onBack,
  onNavigate,
  onEditLevelDat,
  onToast,
}: {
  instance: BedrockInstance | null
  onBack: () => void
  /** Both tab strips route through the parent — this view never routes itself. */
  onNavigate: (view: string, strip?: string) => void
  onEditLevelDat: (worldDir: string) => void
  onToast?: (message: string, kind: 'info' | 'success' | 'error') => void
} = $props()

/** Serde emits snake_case (crates/gl-bedrock/src/model.rs:18-24). */
type BedrockWorld = {
  name: string
  folder_path: string
  size_bytes: number
  modified_at: string
  icon_path: string | null
}

// Port of Home.Worlds.cs:10-12.
let bedrockWorlds = $state<BedrockWorld[]>([])
let isLoadingBedrockWorlds = $state(false)
let _confirmDeleteWorldPath = $state('')
let worldsError = $state('')
/** Rows rendered so far; grows by 100 per "Show more" click. */
let worldsLimit = $state(100)
/** Path of the world whose "More actions" menu is open. */
let menuPath = $state('')

// QOL: warn before deleting a world with no backup newer than its last
// save. Backups snapshot the whole com.mojang folder rather than one world
// at a time, so "backed up" here means "there's a backup at all newer than
// this world's last modification" - not a precise per-world guarantee, but
// enough to catch the actual danger case: deleting unsaved-anywhere-else
// progress.
let newestBackupAt = $state<string>('')
async function loadNewestBackupTime() {
  try {
    const backups = await invoke<{ created_at: string }[]>('list_bedrock_backups')
    newestBackupAt = backups.reduce((max, b) => (b.created_at > max ? b.created_at : max), '')
  } catch {
    // Best-effort — no warning shown if this fails, rather than blocking deletes.
  }
}
function lacksRecentBackup(world: BedrockWorld): boolean {
  return !newestBackupAt || newestBackupAt < world.modified_at
}

/**
 * Feature 22 — seed display. `read_level_dat_summary` already exists (backs
 * the level.dat editor's NBT parsing) and reads `RandomSeed` directly, so
 * this reuses it rather than adding a second NBT reader. Keyed by
 * folder_path and fetched best-effort per row: a world with an unreadable
 * or missing level.dat simply shows no seed instead of failing the list.
 */
let worldSeeds = $state<Record<string, string>>({})

async function loadWorldSeed(world: BedrockWorld) {
  try {
    const summary = await invoke<{ random_seed: number; has_random_seed: boolean }>(
      'read_level_dat_summary',
      { worldDir: world.folder_path },
    )
    if (summary.has_random_seed) {
      worldSeeds[world.folder_path] = String(summary.random_seed)
    }
  } catch {
    // Best-effort — no seed shown for this row.
  }
}

/**
 * Port of `FileToMojangUrl` (Home.QuickActions.cs:286). The WPF build served
 * world icons over a custom `glacier-mojang.local` scheme; the Tauri
 * equivalent is `convertFileSrc`.
 */
function worldIconUrl(path: string | null): string {
  if (!path) return ''
  try {
    return convertFileSrc(path)
  } catch {
    return ''
  }
}

/**
 * QOL "world thumbnail generation for worlds missing one": there's no real
 * minimap/screenshot to render without loading the world's chunk data (a
 * genuinely separate subsystem), but a plain repeated globe icon for every
 * world with no `icon.png` makes the grid impossible to tell apart at a
 * glance. This deterministically derives a color and initial from the
 * world's name instead — same idea as a chat app's fallback avatar.
 */
const FALLBACK_PALETTE = ['#7289da', '#43b581', '#faa61a', '#f04747', '#eb459e', '#00d8ff', '#a855f7', '#84cc16']
function worldFallbackColor(name: string): string {
  let hash = 0
  for (let i = 0; i < name.length; i++) hash = (hash * 31 + name.charCodeAt(i)) >>> 0
  return FALLBACK_PALETTE[hash % FALLBACK_PALETTE.length]
}
function worldInitial(name: string): string {
  return (name.trim()[0] ?? '?').toUpperCase()
}

/**
 * `BedrockWorldService.WorldsDir` was a static in the WPF build; no Tauri
 * command exposes it, so it is recovered from a listed world's folder. With
 * no worlds listed the header's "Open folder" button is rendered disabled
 * rather than made to silently do nothing.
 */
const worldsDir = $derived(
  bedrockWorlds.length > 0 ? parentDir(bedrockWorlds[0].folder_path) : '',
)

/** Port of `RefreshBedrockWorldsAsync` (Home.Worlds.cs:21). */
/** Paths hidden by a pending (undoable) delete; never resurrected by a background refresh. */
const pendingDeletes = new Set<string>()
const worldsKey = () => `bedrock-worlds:${instance?.directory ?? ''}`

function applyWorlds(list: BedrockWorld[]) {
  bedrockWorlds = list
    .filter((w) => !pendingDeletes.has(w.folder_path))
    .sort((a, b) => (a.modified_at < b.modified_at ? 1 : a.modified_at > b.modified_at ? -1 : 0))
  worldSeeds = {}
  for (const world of bedrockWorlds) {
    loadWorldSeed(world)
  }
}

async function refreshBedrockWorlds(force: unknown = true) {
  // The refresh button / error retry pass a MouseEvent (truthy) = force; the
  // instance effect passes false to allow a cached first paint.
  const fresh = force !== false
  const key = worldsKey()
  if (fresh) invalidate(key)
  const cachedFirst = !fresh && peek<BedrockWorld[]>(key) !== undefined
  if (!cachedFirst) isLoadingBedrockWorlds = true
  worldsError = ''
  worldsLimit = 100
  try {
    // An empty instanceDir means "the live install": the backend resolves the
    // real per-account com.mojang path itself.
    const list = await swr<BedrockWorld[]>(
      key,
      () => invoke<BedrockWorld[]>('list_bedrock_worlds', { instanceDir: instance?.directory ?? '' }),
      { ttlMs: 30_000, onUpdate: (f) => { if (key === worldsKey()) applyWorlds(f) } },
    )
    applyWorlds(list)
  } catch (e) {
    bedrockWorlds = []
    worldsError = String(e)
    onToast?.(String(e), 'error')
  } finally {
    isLoadingBedrockWorlds = false
  }
}

/** Port of `OpenBedrockWorldsFolder` (Home.Worlds.cs:63). */
async function openBedrockWorldsFolder() {
  try {
    const dir = worldsDir || (await invoke<string>('bedrock_worlds_dir'))
    await invoke('open_folder', { path: dir })
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

/** Port of `OpenBedrockWorldFolder` (Home.Worlds.cs:30). */
async function openBedrockWorldFolder(world: BedrockWorld) {
  try {
    await invoke('open_folder', { path: world.folder_path })
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

// Port of Home.Worlds.cs:36-37.
function confirmDeleteWorld(folderPath: string) {
  _confirmDeleteWorldPath = folderPath
}
function cancelDeleteWorld() {
  _confirmDeleteWorldPath = ''
}

/** Port of `DeleteBedrockWorld` (Home.Worlds.cs:39). */
function deleteBedrockWorld(world: BedrockWorld) {
  const path = world.folder_path
  _confirmDeleteWorldPath = ''
  if (pendingDeletes.has(path)) return
  const index = Math.max(0, bedrockWorlds.findIndex((w) => w.folder_path === path))
  const restore = () => {
    pendingDeletes.delete(path)
    if (!bedrockWorlds.some((w) => w.folder_path === path)) {
      const next = [...bedrockWorlds]
      next.splice(Math.min(index, next.length), 0, world)
      bedrockWorlds = next
    }
  }
  deferDelete({
    label: t('toast.deletedName', { name: world.name }),
    hide: () => {
      pendingDeletes.add(path)
      bedrockWorlds = bedrockWorlds.filter((w) => w.folder_path !== path)
    },
    restore,
    commit: async () => {
      try {
        await invoke('delete_bedrock_world', { worldPath: path })
      } finally {
        invalidate(worldsKey())
      }
      pendingDeletes.delete(path)
    },
    onError: () => {
      pendingDeletes.delete(path)
      void refreshBedrockWorlds(true)
    },
  })
}

/** The world being copied while the instance picker is open. */
let copyWorld = $state<BedrockWorld | null>(null)
let copyTargets = $state<BedrockInstance[]>([])

async function loadCopyTargets() {
  const [all, activeId] = await Promise.all([
    invoke<BedrockInstance[]>('list_bedrock_instances'),
    invoke<string | null>('active_bedrock_instance_id'),
  ])
  copyTargets = all.filter((i) => i.id !== activeId)
}

async function openCopyWorld(world: BedrockWorld) {
  try {
    await loadCopyTargets()
    copyWorld = world
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

async function createCopyTarget() {
  await once('new-copy-target', async () => {
    try {
      await invoke('create_bedrock_instance', { name: 'New Instance', versionTag: '' })
      await loadCopyTargets()
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  })
}

async function copyWorldTo(target: BedrockInstance) {
  const world = copyWorld
  if (!world) return
  await once('copy-world', async () => {
    try {
      onToast?.(`Copying ${world.name} to ${target.name}…`, 'info')
      const copy = await invoke<{ name: string; path: string }>('copy_bedrock_world', {
        worldPath: world.folder_path,
        targetInstanceId: target.id,
      })
      copyWorld = null
      onToast?.(`Copied to ${target.name} as ${copy.name}.`, 'success')
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  })
}

/** Keeps a second copy in the backups folder, rewriting only changed files. */
async function mirrorWorld(world: BedrockWorld) {
  await once('mirror-world:' + world.folder_path, async () => {
    try {
      onToast?.(`Updating the backup copy of ${world.name}…`, 'info')
      const report = await invoke<{ copied: number; removed: number }>('mirror_bedrock_world', {
        worldPath: world.folder_path,
      })
      const dir = await invoke<string>('bedrock_backups_dir')
      const changed = report.copied + report.removed
      onToast?.(
        changed === 0
          ? `The backup copy of ${world.name} is already up to date.`
          : `Backup copy updated: ${changed} ${changed === 1 ? 'file' : 'files'} changed. It is in ${dir}\\mirrors`,
        'success',
      )
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  })
}

/** Port of `ExportBedrockWorld` (Home.Worlds.cs:51). */
async function exportBedrockWorld(world: BedrockWorld) {
  await once('export-world:' + world.folder_path, () => doExportBedrockWorld(world))
}
async function doExportBedrockWorld(world: BedrockWorld) {
  try {
    onToast?.(t('toast.exportingName', { name: world.name }), 'info')
    // `export_bedrock_world` owns the destination, matching the C# service
    // (always `%USERPROFILE%\Glacier Launcher\exported-worlds`).
    const path = await invoke<string>('export_bedrock_world', {
      worldPath: world.folder_path,
    })
    onToast?.(t('toast.exportedNameTo', { name: world.name, path }), 'success')
    onToast?.(t('toast.worldExported'), 'success')
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

$effect(() => {
  void instance
  untrack(() => refreshBedrockWorlds(false))
})

loadNewestBackupTime()

const totalBytes = $derived(bedrockWorlds.reduce((n, w) => n + (w.size_bytes || 0), 0))
const unbackedCount = $derived(bedrockWorlds.filter((w) => lacksRecentBackup(w)).length)

function onKey(e: KeyboardEvent) {
  if (e.key === 'F5' && !isLoadingBedrockWorlds) {
    e.preventDefault()
    void refreshBedrockWorlds(true)
  }
}

// Feature 23 — one-time dismissible marketplace-content reminder, shared
// with BedrockBackupsView via the same two settings-backed commands.
let marketplaceReminderDismissed = $state(true)

async function loadMarketplaceReminderDismissed() {
  try {
    marketplaceReminderDismissed = await invoke<boolean>('bedrock_marketplace_reminder_dismissed')
  } catch {
    marketplaceReminderDismissed = true
  }
}

async function dismissMarketplaceReminder() {
  marketplaceReminderDismissed = true
  try {
    await invoke('dismiss_bedrock_marketplace_reminder')
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

loadMarketplaceReminderDismissed()
</script>

<svelte:window onkeydown={onKey} />

<Modal open={copyWorld !== null} title="Copy to instance" onClose={() => (copyWorld = null)}>
  {#if copyTargets.length === 0}
    <p class="bw-pick-text">There is no other instance to copy to. Make one, then pick it here.</p>
    <button type="button" class="bw-pick" disabled={isBusy('new-copy-target')} onclick={createCopyTarget}>Create instance</button>
  {:else}
    <p class="bw-pick-text">{copyWorld?.name} stays here. A copy goes to the instance you pick.</p>
    <div class="bw-picks">
      {#each copyTargets as target (target.id)}
        <button type="button" class="bw-pick" disabled={isBusy('copy-world')} onclick={() => copyWorldTo(target)}>{target.name}</button>
      {/each}
    </div>
  {/if}
</Modal>

<style>
  .bw-notice {
    margin: 0;
    padding: 12px 16px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--accent) 12%, var(--bg-panel));
    color: var(--text-muted);
    font-size: 12px;
    display: flex;
    align-items: center;
    gap: 12px;
    border: 0;
  }
  .bw-body { padding: 16px 24px; gap: 16px; display: grid; grid-template-columns: minmax(0, 1fr) 290px; align-items: start; }
  .bw-col { display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .bw-sort { font-size: 12px; color: var(--text-dim); }
  .bw-aside { display: flex; flex-direction: column; gap: 12px; }
  .bw-card { border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); padding: 16px; display: flex; flex-direction: column; gap: 12px; }
  .bw-card h2 { margin: 0; font-size: 14px; font-weight: 600; color: var(--text); }
  .bw-card dl { margin: 0; display: flex; flex-direction: column; gap: 8px; font-size: 13px; color: var(--text); }
  .bw-card dl div { display: flex; justify-content: space-between; }
  .bw-card dt { color: var(--text-dim); }
  .bw-card dd { margin: 0; }
  .bw-card .bw-flag { margin: 0; display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--warn-text); }
  .bw-card .bw-flag i { width: 7px; height: 7px; border-radius: 999px; background: var(--orange); flex: none; }
  .bw-link { height: 36px; padding: 0 12px; display: flex; align-items: center; gap: 8px; border-radius: 10px; background: var(--bg-item); border: 1px solid var(--line-strong); color: var(--text-muted); font: 600 12px inherit; font-family: inherit; cursor: pointer; }
  .bw-link:hover { background: var(--bg-item-hover); color: var(--text); }
  .bw-key { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--text-dim); }
  .bw-key kbd { margin-left: auto; padding: 1px 6px; border: 1px solid color-mix(in srgb, var(--text) 12%, transparent); border-radius: 4px; font: 400 11px inherit; font-family: inherit; color: var(--text-muted); }
  .bw-grow { flex: 1; }

  /* Board rows: 16px-ring cards on var(--bg-panel), 64px tall, one 14px/600 name
     line over 12px meta, trailing 36px actions. */
  .bw-rows {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .bw-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 64px;
    padding: 10px 16px;
    box-sizing: border-box;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    transition: background-color var(--t), border-color var(--t);
  }
  .bw-row:hover {
    background: var(--bg-raised);
    border-color: var(--line-strong);
  }
  .bw-row.is-skeleton {
    pointer-events: none;
  }
  .bw-icon {
    width: 36px;
    height: 36px;
    flex: none;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: 10px;
    background: var(--bg-raised);
  }
  /* The image lives in Thumb, so this must reach past the component border. */
  .bw-icon :global(img),
  .bw-icon :global(.thumb-placeholder) {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .bw-initial {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-muted);
    background: color-mix(in srgb, var(--row-tint, var(--accent)) 22%, var(--bg-raised));
  }
  .bw-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .bw-name {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bw-meta {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bw-warn {
    margin: 4px 0 0;
    display: flex;
    align-items: flex-start;
    gap: 6px;
    font-size: 11px;
    line-height: 1.4;
  }
  .bw-warn svg {
    flex: none;
    margin-top: 1px;
  }
  .bw-actions {
    position: relative;
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .bw-actions .lib-more {
    width: 36px;
    height: 36px;
    margin-left: 0;
    border-radius: 10px;
    background: transparent;
    border: 1px solid transparent;
    color: var(--text-muted);
  }
  .bw-actions .lib-more:hover:not(:disabled) {
    background: var(--bg-raised);
    border-color: var(--line-strong);
    color: var(--text);
  }
  .bw-actions .lib-more.is-danger {
    border-color: rgba(240, 71, 71, 0.32);
    color: var(--danger-text);
  }
  .bw-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    z-index: 50;
    min-width: 180px;
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    border-radius: 12px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35);
  }
  .bw-menu button {
    height: 32px;
    padding: 0 10px;
    display: flex;
    align-items: center;
    gap: 8px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    font-family: inherit;
    font-size: 13px;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
  }
  .bw-menu button:hover {
    background: var(--bg-raised);
    color: var(--text);
  }
  .bw-pick-text { margin: 0 0 12px; font-size: 13px; color: var(--text-muted); overflow-wrap: anywhere; }
  .bw-picks { display: flex; flex-direction: column; gap: 8px; max-height: 260px; overflow-y: auto; }
  .bw-pick { width: 100%; min-height: 36px; padding: 0 12px; border-radius: 10px; border: 1px solid var(--line-strong); background: var(--bg-item); color: var(--text); font-family: inherit; font-size: 13px; font-weight: 600; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; cursor: pointer; flex: none; }
  .bw-pick:hover:not(:disabled) { background: var(--bg-item-hover); }
  .bw-more { display: flex; justify-content: center; padding: 12px 0; }
  /* Shared empty-state: 22px glyph at 45% opacity. */
  .empty-state > svg {
    width: 22px;
    height: 22px;
    opacity: 0.45;
  }
</style>

<!-- `.panel-overlay` and `.panel-handle` are supplied once by App.svelte
   around whichever panel is active, so this panel must not emit its own
   or the two nest and render a panel inside a panel. -->
{#snippet headerActions()}
    <button
      class="panel-icon-btn"
      disabled={!worldsDir}
      onclick={openBedrockWorldsFolder}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={worldsDir
        ? 'Open folder'
        : 'Open folder — unavailable until worlds are listed'}
      aria-label={t('tt.openFolder')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
    </button>
    <button
      class="panel-icon-btn {isLoadingBedrockWorlds ? 'spinning' : ''}"
      disabled={isLoadingBedrockWorlds}
      onclick={refreshBedrockWorlds}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.refresh')}
      aria-label={t('tt.refresh')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg>
    </button>
{/snippet}
<PanelHeader title={t('label.worlds')} onBack={onBack} extraActions={headerActions} />

<SubTabs strip="worlds-servers" active="worlds" {onNavigate} />

<div class="panel-body bw-body">
 <div class="bw-col">
  {#if bedrockWorlds.length > 1}<span class="bw-sort">Sorted by last played</span>{/if}
  {#if !marketplaceReminderDismissed}
    <div class="notice-bar is-info bw-notice">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/></svg>
      <span class="bw-grow"
        >Heads up: marketplace-purchased content (maps, skin packs, texture packs bought in-game)
        isn't included when you export or back up a world locally — only your own saves and
        installed add-ons are.</span
      >
      <button
        type="button"
        class="lib-more"
        data-tooltip="Dismiss"
        aria-label="Dismiss"
        onclick={dismissMarketplaceReminder}
        onmousedown={(e) => e.stopPropagation()}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
      </button>
    </div>
  {/if}
  {#if isLoadingBedrockWorlds}
    <div class="bw-rows">
      {#each Array(6) as _, i (i)}
        <div class="bw-row is-skeleton">
          <div class="bw-icon"></div>
          <div class="bw-main">
            <div class="skeleton-block skeleton-line"></div>
            <div class="skeleton-block skeleton-line skeleton-line-sm"></div>
          </div>
        </div>
      {/each}
    </div>
  {:else if worldsError}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4l9 16H3zM12 10v4M12 17h.01"/></svg>
      <span>Could not load worlds</span>
      <small>{worldsError}</small>
      <button type="button" class="btn-sm" onclick={refreshBedrockWorlds} onmousedown={(e) => e.stopPropagation()}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg> Try again
      </button>
    </div>
  {:else if bedrockWorlds.length === 0}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>
      <span>{t('empty.noWorldsYet')}</span>
      <small>{t('empty.worldsYouCreateMinecraftOrImport')}</small>
    </div>
  {:else}
    <div class="bw-rows">
    {#each bedrockWorlds.slice(0, worldsLimit) as world (world.folder_path)}
      {@const iconUrl = worldIconUrl(world.icon_path)}
      {@const tint = worldFallbackColor(world.name)}
      {@const seed = worldSeeds[world.folder_path]}
      {@const sub = `${formatSize(world.size_bytes)} · ${formatRelativeTime(world.modified_at)}${seed ? ` · Seed: ${seed}` : ''}`}
      <article class="bw-row" style="--row-tint:{tint}">
        {#if iconUrl}
          <div class="bw-icon" aria-hidden="true"><Thumb path={world.icon_path ?? ''} alt="" edge={128} /></div>
        {:else}
          <div class="bw-icon bw-initial" aria-hidden="true">
            {worldInitial(world.name)}
          </div>
        {/if}
        <div class="bw-main">
          <div class="bw-name" title={world.name}>{world.name}</div>
          <div class="bw-meta" title={sub}>{sub}</div>
          {#if _confirmDeleteWorldPath === world.folder_path && lacksRecentBackup(world)}
            <p class="bw-warn warning-text">
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4l9 16H3zM12 10v4M12 17h.01"/></svg> No backup newer than this world's last save — deleting it may lose unsaved progress.
            </p>
          {/if}
        </div>
        <div class="bw-actions">
        {#if _confirmDeleteWorldPath === world.folder_path}
          <button
            type="button"
            class="lib-more is-danger"
            data-tooltip={lacksRecentBackup(world) ? 'Confirm delete (no recent backup!)' : 'Confirm delete'}
            aria-label={lacksRecentBackup(world) ? 'Confirm delete (no recent backup!)' : 'Confirm delete'}
            onclick={() => deleteBedrockWorld(world)}
            onmousedown={(e) => e.stopPropagation()}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg>
          </button>
          <button
            type="button"
            class="lib-more"
            data-tooltip="Cancel"
            aria-label="Cancel"
            onclick={cancelDeleteWorld}
            onmousedown={(e) => e.stopPropagation()}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
          </button>
        {:else}
          <button
            type="button"
            class="lib-more"
            data-tooltip="More actions"
            aria-label="More actions"
            aria-expanded={menuPath === world.folder_path}
            onclick={() => (menuPath = menuPath === world.folder_path ? '' : world.folder_path)}
            onmousedown={(e) => e.stopPropagation()}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.75"/><circle cx="12" cy="12" r="1.75"/><circle cx="19" cy="12" r="1.75"/></svg>
          </button>
          {#if menuPath === world.folder_path}
            <div class="bw-menu" role="menu">
              <button type="button" role="menuitem" onclick={() => { menuPath = ''; openBedrockWorldFolder(world) }}>Open folder</button>
              {#if seed}
                <button type="button" role="menuitem" onclick={() => { menuPath = ''; navigator.clipboard.writeText(String(seed)).then(() => onToast?.('Seed copied', 'success')) }}>Copy seed</button>
              {/if}
              <button type="button" role="menuitem" disabled={isBusy('export-world:' + world.folder_path)} onclick={() => { menuPath = ''; exportBedrockWorld(world) }}>Export as .mcworld</button>
              <button type="button" role="menuitem" onclick={() => { menuPath = ''; openCopyWorld(world) }}>Copy to instance...</button>
              <button type="button" role="menuitem" disabled={isBusy('mirror-world:' + world.folder_path)} onclick={() => { menuPath = ''; mirrorWorld(world) }}>Update backup copy</button>
              <button type="button" role="menuitem" onclick={() => { menuPath = ''; onEditLevelDat(world.folder_path) }}>Edit level.dat</button>
              <button type="button" role="menuitem" onclick={() => { menuPath = ''; confirmDeleteWorld(world.folder_path) }}>Delete</button>
            </div>
          {/if}
        {/if}
        </div>
      </article>
    {/each}
    </div>
    {#if bedrockWorlds.length > worldsLimit}
      <div class="bw-more">
        <button type="button" class="btn-sm" onclick={() => (worldsLimit += 100)}>
          Show more ({bedrockWorlds.length - worldsLimit} left)
        </button>
      </div>
    {/if}
  {/if}
 </div>
 <aside class="bw-aside">
  <section class="bw-card">
    <h2>Summary</h2>
    <dl>
      <div><dt>Worlds</dt><dd>{bedrockWorlds.length}</dd></div>
      <div><dt>Total size</dt><dd>{formatSize(totalBytes)}</dd></div>
      <div><dt>Newest backup</dt><dd>{newestBackupAt ? formatRelativeTime(newestBackupAt) : 'None'}</dd></div>
    </dl>
    {#if unbackedCount > 0}
      <p class="bw-flag"><i></i>{unbackedCount} {unbackedCount === 1 ? 'world has' : 'worlds have'} no backup newer than {unbackedCount === 1 ? 'its' : 'their'} last save</p>
    {/if}
  </section>
  <section class="bw-card">
    <h2>Shortcuts</h2>
    <button type="button" class="bw-link" onclick={() => onNavigate('backups', 'utilities')} onmousedown={(e) => e.stopPropagation()}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7h18v4H3zM5 11v9h14v-9"/></svg>Backups
    </button>
    <div class="bw-key">Refresh<kbd>F5</kbd></div>
  </section>
 </aside>
</div>
