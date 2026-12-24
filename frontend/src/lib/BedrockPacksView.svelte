<script lang="ts">
  import PanelHeader from './components/PanelHeader.svelte'
  import { t } from './i18nStore.svelte'
/**
 * `bedrockpacks` panel — literal port of Home.razor:3929-4021 plus its
 * code-behind Pages/Home.Packs.cs (whole file).
 *
 * Transcription notes (deviations are called out, nothing is invented):
 *  - The original markup renders NO pack-kind switcher. `SwitchBedrockPacksKind`
 *    (Home.Packs.cs:25) exists in the code-behind but has no call site anywhere
 *    in the WPF app (`grep -rn "SwitchBedrockPacksKind"` → only its definition;
 *    `OpenBedrockPacks()` is always invoked via the zero-arg overload, which
 *    hard-codes "resource"). So the kind is state + an exported switch
 *    function, exactly as in the original, and no UI element was added.
 *  - The original's kind strings are already `resource` / `behavior` / `skin` /
 *    `resource-dev` / `behavior-dev` / `skin-dev` (Services/BedrockPackService.cs
 *    DirFor), which is exactly what the Tauri backend accepts — no mapping needed.
 */
import { invoke, convertFileSrc } from '@tauri-apps/api/core'
import { untrack } from 'svelte'
import SubTabs from './components/SubTabs.svelte'
import Cover from './components/Cover.svelte'
import Modal from './components/Modal.svelte'
import type { BedrockInstance } from './settings'
import { swr, peek, invalidate } from './ui/swr'
import { deferDelete } from './ui/undo'
import { once, isBusy } from './ui/once'
import { SvelteSet } from 'svelte/reactivity'

/** Port of Models/BedrockPack.cs (Rust: gl-bedrock model.rs:52). */
type BedrockPack = {
  name: string
  folder_path: string
  kind: string
  size_bytes: number
  modified_at: string
  icon_path: string | null
}

export type BedrockPacksKind =
  | 'resource'
  | 'behavior'
  | 'skin'
  | 'resource-dev'
  | 'behavior-dev'
  | 'skin-dev'

let {
  instance = null,
  initialKind = 'resource',
  onNavigate,
  onBack,
  onToast,
}: {
  instance?: BedrockInstance | null
  /** Port of `OpenBedrockPacks(string kind)` — the entry kind. Default "resource". */
  initialKind?: BedrockPacksKind
  onNavigate: (view: string) => void
  onBack: () => void
  onToast?: (message: string, kind: 'success' | 'error') => void
} = $props()

// Home.Packs.cs:10-13
let bedrockPacks = $state<BedrockPack[]>([])
let isLoadingBedrockPacks = $state(false)
// svelte-ignore state_referenced_locally -- mirrors OpenBedrockPacks(kind) seeding the field once
let bedrockPacksKind = $state<BedrockPacksKind>(initialKind)
let confirmDeletePackPath = $state('')
let packsError = $state('')
/** Rows rendered so far; grows by 100 per "Show more" click. */
let packsLimit = $state(100)

/** Port of `SwitchBedrockPacksKind` (Home.Packs.cs:25). Exported: the original
 *  has no in-panel call site, so the only way to reach it is from outside. */
export async function switchBedrockPacksKind(kind: BedrockPacksKind) {
  if (bedrockPacksKind === kind) return
  bedrockPacksKind = kind
  selected.clear()
  await refreshBedrockPacks(false)
}

/** Port of `RefreshBedrockPacksAsync` (Home.Packs.cs:33). */
export async function refreshBedrockPacks(force: unknown = true) {
  // Buttons pass a MouseEvent (truthy) = force; cached first paint passes false.
  const fresh = force !== false
  const kind = bedrockPacksKind
  const key = packsKey(kind)
  if (fresh) invalidate(key)
  const cachedFirst = !fresh && peek<BedrockPack[]>(key) !== undefined
  if (!cachedFirst) isLoadingBedrockPacks = true
  packsError = ''
  packsLimit = 100
  selected.clear()
  try {
    const list = await swr<BedrockPack[]>(
      key,
      // An empty instanceDir means "the live game install"; the backend
      // resolves the real per-account com.mojang path itself.
      () => invoke<BedrockPack[]>('list_bedrock_packs', { instanceDir: instance?.directory ?? '', kind }),
      { ttlMs: 30_000, onUpdate: (f) => { if (key === packsKey(bedrockPacksKind)) applyPacks(f) } },
    )
    if (kind === bedrockPacksKind) applyPacks(list)
  } catch (e) {
    if (kind === bedrockPacksKind) {
      bedrockPacks = []
      packsError = String(e)
    }
    onToast?.(String(e), 'error')
  }
  if (kind === bedrockPacksKind) isLoadingBedrockPacks = false
}

/** Paths hidden by a pending (undoable) delete; never resurrected by a background refresh. */
const pendingDeletes = new Set<string>()
const packsKey = (kind: string) => `bedrock-packs:${instance?.directory ?? ''}:${kind}`
function applyPacks(list: BedrockPack[]) {
  bedrockPacks = list.filter((p) => !pendingDeletes.has(p.folder_path))
}

$effect(() => {
  void instance
  untrack(() => refreshBedrockPacks(false))
})

/**
 * Port of `OpenBedrockPacksFolder` (Home.Packs.cs:43), which opens
 * `BedrockPackService.DirFor(kind)`. There is no backend command that returns
 * that directory: `list_bedrock_packs` resolves it internally and only
 * `open_folder(path)` exists, so the path can only be derived from a listed
 * pack's parent. When the list is empty the control is rendered disabled with
 * an explanatory tooltip rather than silently doing nothing.
 */
const packsFolderPath = $derived.by(() => {
  const first = bedrockPacks[0]?.folder_path
  if (!first) return ''
  const cut = Math.max(first.lastIndexOf('\\'), first.lastIndexOf('/'))
  return cut > 0 ? first.slice(0, cut) : ''
})

async function openBedrockPacksFolder() {
  if (!packsFolderPath) return
  try {
    await invoke('open_folder', { path: packsFolderPath })
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

/** Port of `OpenBedrockPackFolder` (Home.Packs.cs:49). */
async function openBedrockPackFolder(pack: BedrockPack) {
  try {
    // A .mcpack file has no folder of its own.
    const packed = /\.(mcpack|zip)$/i.test(pack.folder_path)
    await invoke('open_folder', { path: packed ? packsFolderPath : pack.folder_path })
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

// Home.Packs.cs:55-56
function confirmDeletePack(folderPath: string) {
  confirmDeletePackPath = folderPath
}
function cancelDeletePack() {
  confirmDeletePackPath = ''
}

/** Port of `DeleteBedrockPack` (Home.Packs.cs:58). */
function deleteBedrockPack(pack: BedrockPack) {
  const path = pack.folder_path
  const kind = bedrockPacksKind
  confirmDeletePackPath = ''
  if (pendingDeletes.has(path)) return
  const index = Math.max(0, bedrockPacks.findIndex((p) => p.folder_path === path))
  deferDelete({
    label: t('toast.deletedName', { name: pack.name }),
    hide: () => {
      pendingDeletes.add(path)
      bedrockPacks = bedrockPacks.filter((p) => p.folder_path !== path)
    },
    restore: () => {
      pendingDeletes.delete(path)
      if (kind === bedrockPacksKind && !bedrockPacks.some((p) => p.folder_path === path)) {
        const next = [...bedrockPacks]
        next.splice(Math.min(index, next.length), 0, pack)
        bedrockPacks = next
      }
    },
    commit: async () => {
      try {
        await invoke('delete_bedrock_pack', { packPath: path })
      } finally {
        invalidate(packsKey(kind))
      }
      pendingDeletes.delete(path)
    },
    onError: () => {
      pendingDeletes.delete(path)
      if (kind === bedrockPacksKind) void refreshBedrockPacks(true)
    },
  })
}

/** Select mode: folder paths of the ticked packs. */
let selecting = $state(false)
const selected = new SvelteSet<string>()
const selectedPacks = $derived(bedrockPacks.filter((p) => selected.has(p.folder_path)))

function toggleSelected(path: string) {
  if (!selected.delete(path)) selected.add(path)
}
function stopSelecting() {
  selecting = false
  selected.clear()
}
const packCount = (n: number) => `${n} ${n === 1 ? 'pack' : 'packs'}`

let copyOpen = $state(false)
let copyTargets = $state<BedrockInstance[]>([])

async function loadCopyTargets() {
  const [all, activeId] = await Promise.all([
    invoke<BedrockInstance[]>('list_bedrock_instances'),
    invoke<string | null>('active_bedrock_instance_id'),
  ])
  copyTargets = all.filter((i) => i.id !== activeId)
}

async function openCopyPacks() {
  try {
    await loadCopyTargets()
    copyOpen = true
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

async function copyPacksTo(target: BedrockInstance) {
  const packPaths = selectedPacks.map((p) => p.folder_path)
  if (packPaths.length === 0) return
  await once('copy-packs', async () => {
    try {
      const report = await invoke<{ copied: string[]; skipped: string[] }>('copy_bedrock_packs', {
        packPaths,
        targetInstanceId: target.id,
      })
      copyOpen = false
      stopSelecting()
      const skipped = report.skipped.length
        ? ` Skipped ${packCount(report.skipped.length)} it already had.`
        : ''
      onToast?.(`Copied ${packCount(report.copied.length)} to ${target.name}.${skipped}`, 'success')
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  })
}

let confirmDeleteMany = $state(false)

function deleteSelected() {
  confirmDeleteMany = false
  const kind = bedrockPacksKind
  const packs = selectedPacks.filter((p) => !pendingDeletes.has(p.folder_path))
  if (packs.length === 0) return
  const packPaths = packs.map((p) => p.folder_path)
  const forget = () => packPaths.forEach((p) => pendingDeletes.delete(p))
  deferDelete({
    label: t('toast.deletedName', { name: packCount(packs.length) }),
    hide: () => {
      packPaths.forEach((p) => pendingDeletes.add(p))
      bedrockPacks = bedrockPacks.filter((p) => !packPaths.includes(p.folder_path))
      stopSelecting()
    },
    restore: () => {
      forget()
      if (kind === bedrockPacksKind) void refreshBedrockPacks(true)
    },
    commit: async () => {
      try {
        const failures = await invoke<string[]>('delete_bedrock_packs', { packPaths })
        if (failures.length) throw failures.join('; ')
      } finally {
        invalidate(packsKey(kind))
      }
      forget()
    },
  })
}

/** Port of `FormatSize` (Home.razor.cs:692). */
function formatSize(bytes: number): string {
  if (bytes <= 0) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB']
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit++
  }
  // C# "0.##" — up to two decimals, trailing zeros trimmed.
  return `${parseFloat(value.toFixed(2))} ${units[unit]}`
}

/** Port of `FormatRelativeTime` (Home.razor.cs:677). */
function formatRelativeTime(isoTimestamp: string): string {
  const dt = Date.parse(isoTimestamp)
  if (Number.isNaN(dt)) return ''
  const diffMs = Date.now() - dt
  const minutes = diffMs / 60000
  const hours = diffMs / 3600000
  const days = diffMs / 86400000
  if (minutes < 2) return 'just now'
  if (hours < 1) return `${Math.trunc(minutes)}m ago`
  if (days < 1) return `${Math.trunc(hours)}h ago`
  if (days < 7) return `${Math.trunc(days)}d ago`
  return new Date(dt).toLocaleDateString('en-US', { month: 'short', day: 'numeric' })
}

/** Port of `FileToMojangUrl` — a local file path rendered as an <img> src. */
function fileToUrl(path: string | null): string {
  return path ? convertFileSrc(path) : ''
}

/** Stable cover colour: hashes the pack name onto one of 8 hues. */
function packTint(name: string): string {
  let hash = 0
  for (let i = 0; i < name.length; i++) hash = (hash * 31 + name.charCodeAt(i)) >>> 0
  return `hsl(${(hash % 8) * 45} 55% 55%)`
}
</script>

<style>
  .list-more { display: flex; justify-content: center; padding: 12px 0; }
  /* Flat surfaces, no shadows, weights capped at 600. */
  .cv-card {
    background: var(--bg-panel);
    border: 1px solid var(--line);
    border-radius: 16px;
    box-shadow: none;
    overflow: hidden;
  }
  .pk-body { padding: 20px 24px; gap: 16px; }
  .pk-head { display: flex; align-items: center; gap: 12px; }
  .pk-count { font-size: 14px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .pk-hint { margin-left: auto; font-size: 12px; color: var(--text-dim); }
  .pk-head { flex-wrap: wrap; }
  .pk-bar { margin-left: auto; display: flex; flex-wrap: wrap; justify-content: flex-end; align-items: center; gap: 8px; }
  .pk-danger { color: var(--danger-text); }
  .pk-pick { display: flex; align-items: center; gap: 8px; min-height: 36px; font-size: 13px; font-weight: 600; cursor: pointer; }
  .pk-body .cv-card.is-picked { border-color: var(--accent); }
  .pk-text { margin: 0 0 12px; font-size: 13px; color: var(--text-muted); }
  .pk-targets { display: flex; flex-direction: column; gap: 8px; max-height: 260px; overflow-y: auto; }
  .pk-target { width: 100%; min-height: 36px; padding: 0 12px; border-radius: 10px; border: 1px solid var(--line-strong); background: var(--bg-item); color: var(--text); font-family: inherit; font-size: 13px; font-weight: 600; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; cursor: pointer; flex: none; }
  .pk-target:hover:not(:disabled) { background: var(--bg-item-hover); }
  .pk-confirm { display: flex; justify-content: flex-end; gap: 8px; }
  .pk-body :global(.cv-grid) { grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }
  @media (max-width: 900px) { .pk-body :global(.cv-grid) { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .cv-title { font-weight: 600; }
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
  .more-menu-item.is-danger { color: var(--danger-text); }

  .cv-sub { color: var(--text-dim); font-variant-numeric: tabular-nums; }
</style>

<!-- `.panel-overlay` and `.panel-handle` are supplied once by App.svelte
   around whichever panel is active, so this panel must not emit its own
   or the two nest and render a panel inside a panel. -->
{#snippet headerActions()}
    <button type="button" class="btn-sm" onclick={() => onNavigate('pack-tools')} onmousedown={(e) => e.stopPropagation()}>Pack tools</button>
    <button
      class="panel-icon-btn"
      disabled={!packsFolderPath}
      onclick={openBedrockPacksFolder}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={packsFolderPath
        ? 'Open folder'
        : 'Open folder — unavailable: the packs folder path is resolved by the game install and is only known once packs are listed'}
      aria-label={t('tt.openFolder')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7h6l2 2h10v9H3z"/></svg>
    </button>
    <button
      class="panel-icon-btn {isLoadingBedrockPacks ? 'spinning' : ''}"
      disabled={isLoadingBedrockPacks}
      onclick={refreshBedrockPacks}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.refresh')}
      aria-label={t('tt.refresh')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.4-5.7L20 8.6M20 4v4.6h-4.6"/></svg>
    </button>
{/snippet}
<PanelHeader title={t('nav.packs')} onBack={onBack} extraActions={headerActions} />

<SubTabs strip="packs-addons" active="packs" edition="bedrock" {onNavigate} />

<Modal open={copyOpen} title="Copy to instance" onClose={() => (copyOpen = false)}>
  {#if copyTargets.length === 0}
    <p class="pk-text">There is no other instance to copy to. Make one, then pick it here.</p>
    <button type="button" class="pk-target" disabled={isBusy('new-copy-target')} onclick={createCopyTarget}>Create instance</button>
  {:else}
    <p class="pk-text">{packCount(selectedPacks.length)} will be copied. Packs the instance already has are skipped.</p>
    <div class="pk-targets">
      {#each copyTargets as target (target.id)}
        <button type="button" class="pk-target" disabled={isBusy('copy-packs')} onclick={() => copyPacksTo(target)}>{target.name}</button>
      {/each}
    </div>
  {/if}
</Modal>

<Modal open={confirmDeleteMany} title="Delete packs" onClose={() => (confirmDeleteMany = false)}>
  <p class="pk-text">Delete {packCount(selectedPacks.length)}? They go to the Recycle Bin.</p>
  <div class="pk-confirm">
    <button type="button" class="btn-sm" onclick={() => (confirmDeleteMany = false)}>Cancel</button>
    <button type="button" class="btn-sm pk-danger" onclick={deleteSelected}>Delete</button>
  </div>
</Modal>

<!--
  `bedrockPacksKind` and `switchBedrockPacksKind` existed as dead code before
  this: no caller anywhere in the app ever set `initialKind` or called the
  exported switcher, so the panel could only ever show resource packs. A
  first pass added a 3-button strip for Resource/Behavior/Skin, but the
  "-dev" counterparts of all three (`BedrockPacksKind` already had all 6)
  stayed just as unreachable as before. With 6 kinds a strip stops being the
  right shape — same master-detail rail as Settings/Java Mods/Tweaks, so
  every kind is one click away instead of needing a second control to see
  the dev variants at all.
-->
<div class="settings-layout">
  <nav class="settings-nav-rail" aria-label={t('tt.packKind')}>
    <button
      type="button"
      class="settings-nav-btn {bedrockPacksKind === 'resource' ? 'active' : ''}"
      onclick={() => switchBedrockPacksKind('resource')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 0 0 0 18c1.5 0 2-1 2-2s-1-2 0-3 3 0 4-1a7 7 0 0 0-6-12z"/><circle cx="8" cy="10" r="1"/><circle cx="12" cy="7" r="1"/><circle cx="16" cy="10" r="1"/></svg> Resource
    </button>
    <button
      type="button"
      class="settings-nav-btn {bedrockPacksKind === 'behavior' ? 'active' : ''}"
      onclick={() => switchBedrockPacksKind('behavior')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M5 19l2-2M17 7l2-2"/></svg> Behavior
    </button>
    <button
      type="button"
      class="settings-nav-btn {bedrockPacksKind === 'skin' ? 'active' : ''}"
      onclick={() => switchBedrockPacksKind('skin')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 3l-5 3 2 4 3-1v12h8V9l3 1 2-4-5-3-2 2h-2z"/></svg> Skin
    </button>
    <button
      type="button"
      class="settings-nav-btn {bedrockPacksKind === 'resource-dev' ? 'active' : ''}"
      onclick={() => switchBedrockPacksKind('resource-dev')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 3l3 3-9 9-3-3zM8 14a3 3 0 1 0-3 3c1 0 2 1 2 3"/></svg> Resource (Dev)
    </button>
    <button
      type="button"
      class="settings-nav-btn {bedrockPacksKind === 'behavior-dev' ? 'active' : ''}"
      onclick={() => switchBedrockPacksKind('behavior-dev')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 6l-6 6 6 6M16 6l6 6-6 6"/></svg> Behavior (Dev)
    </button>
    <button
      type="button"
      class="settings-nav-btn {bedrockPacksKind === 'skin-dev' ? 'active' : ''}"
      onclick={() => switchBedrockPacksKind('skin-dev')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="10" cy="8" r="4"/><path d="M4 21a6 6 0 0 1 9-5.2M17 14l4 4-4 1z"/></svg> Skin (Dev)
    </button>
  </nav>

  <div class="settings-content">
    <div class="panel-body pk-body">
      {#if !isLoadingBedrockPacks && !packsError}
        <div class="pk-head">
          <span class="pk-count">{bedrockPacks.length} {bedrockPacksKind} pack{bedrockPacks.length === 1 ? '' : 's'}</span>
          {#if selecting}
            <div class="pk-bar">
              <span class="pk-hint">{selectedPacks.length} selected</span>
              <button type="button" class="btn-sm" onclick={() => bedrockPacks.forEach((p) => selected.add(p.folder_path))}>Select all</button>
              {#if selectedPacks.length > 0}
                <button type="button" class="btn-sm" onclick={openCopyPacks}>Copy to instance...</button>
                <button type="button" class="btn-sm pk-danger" onclick={() => (confirmDeleteMany = true)}>Delete</button>
              {/if}
              <button type="button" class="btn-sm" onclick={stopSelecting}>Done</button>
            </div>
          {:else}
            <span class="pk-hint">Drag a .mcpack onto the launcher to import</span>
            {#if bedrockPacks.length > 0}
              <button type="button" class="btn-sm" onclick={() => (selecting = true)}>Select</button>
            {/if}
          {/if}
        </div>
      {/if}
      {#if isLoadingBedrockPacks}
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
      {:else if packsError}
        <div class="empty-state">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10.3 4.2L2.6 17.5A2 2 0 0 0 4.3 20.5h15.4a2 2 0 0 0 1.7-3L13.7 4.2a2 2 0 0 0-3.4 0z"/><path d="M12 10v4M12 17h.01"/></svg>
          <span>Could not load {bedrockPacksKind} packs</span>
          <small>{packsError}</small>
          <button type="button" class="btn-sm" onclick={refreshBedrockPacks} onmousedown={(e) => e.stopPropagation()}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.4-5.7L20 8.6M20 4v4.6h-4.6"/></svg> Try again
          </button>
        </div>
      {:else if bedrockPacks.length === 0}
        <div class="empty-state">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7l9-4 9 4-9 4zM3 12l9 4 9-4M3 17l9 4 9-4"/></svg>
          <span>No {bedrockPacksKind} packs yet</span>
          <small
            >Import a .mcpack by dragging it onto the launcher, or install one from
            CurseForge/Modrinth in Addons.</small
          >
        </div>
      {:else}
        <div class="cv-grid">
        {#each bedrockPacks.slice(0, packsLimit) as pack (pack.folder_path)}
          {@const packIconUrl = fileToUrl(pack.icon_path)}
          {@const tint = packTint(pack.name)}
          {@const sub = `${formatSize(pack.size_bytes)} · ${formatRelativeTime(pack.modified_at)}`}
          <article class="cv-card" class:is-picked={selected.has(pack.folder_path)} style="--cv-tint:{tint}">
            <Cover {tint} mark={packIconUrl} height={96} />
            <div class="cv-icon" aria-hidden="true">
              {#if packIconUrl}
                <img src={packIconUrl} alt="" loading="lazy" decoding="async" />
              {:else}
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7l9-4 9 4-9 4zM3 12l9 4 9-4M3 17l9 4 9-4"/></svg>
              {/if}
            </div>
            <div class="cv-body">
              <div class="cv-title" title={pack.name}>{pack.name}</div>
              <div class="cv-sub" title={sub}>{sub}</div>
              <div class="cv-actions">
              {#if selecting}
                <label class="pk-pick">
                  <input type="checkbox" checked={selected.has(pack.folder_path)} onchange={() => toggleSelected(pack.folder_path)} />
                  Select
                </label>
              {:else}
              <button
                type="button"
                class="lib-more"
                data-tooltip="Open folder"
                aria-label="Open folder"
                onclick={() => openBedrockPackFolder(pack)}
                onmousedown={(e) => e.stopPropagation()}
              >
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7h6l2 2h10v9H3z"/></svg>
              </button>
              {#if confirmDeletePackPath === pack.folder_path}
                <details class="more-menu" open>
                  <summary class="lib-more" aria-label="More actions" data-tooltip="More actions"><svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.75"/><circle cx="12" cy="12" r="1.75"/><circle cx="19" cy="12" r="1.75"/></svg></summary>
                  <div class="more-menu-list">
                    <button type="button" class="more-menu-item is-danger" onclick={() => deleteBedrockPack(pack)} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg> Confirm delete</button>
                    <button type="button" class="more-menu-item" onclick={cancelDeletePack} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg> Cancel</button>
                  </div>
                </details>
              {:else}
                <details class="more-menu">
                  <summary class="lib-more" aria-label="More actions" data-tooltip="More actions"><svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.75"/><circle cx="12" cy="12" r="1.75"/><circle cx="19" cy="12" r="1.75"/></svg></summary>
                  <div class="more-menu-list">
                    <button type="button" class="more-menu-item is-danger" onclick={() => confirmDeletePack(pack.folder_path)} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/></svg> Delete</button>
                  </div>
                </details>
              {/if}
              {/if}
              </div>
            </div>
          </article>
        {/each}
        </div>
        {#if bedrockPacks.length > packsLimit}
          <div class="list-more">
            <button type="button" class="btn-sm" onclick={() => (packsLimit += 100)}>
              Show more ({bedrockPacks.length - packsLimit} left)
            </button>
          </div>
        {/if}
      {/if}
    </div>
  </div>
</div>
