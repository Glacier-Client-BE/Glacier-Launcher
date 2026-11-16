<script lang="ts">
  import PanelHeader from './components/PanelHeader.svelte'
  import { t } from './i18nStore.svelte'
/**
 * Literal port of the `bedrockbackups` panel — Home.razor:4186-4299, with
 * behaviour from Pages/Home.Backups.cs (90 lines).
 *
 * Transcribed element-for-element: same DOM order, class names, tooltips and
 * strings. Both the restore and the delete confirmation are INLINE in the row
 * (`_confirmRestoreBackupPath` / `_confirmDeleteBackupPath`), never a modal.
 *
 * NOTE: this is the *Bedrock* backups panel; Components/BackupsPanel.razor is
 * the unrelated Java one.
 */
import { invoke } from '@tauri-apps/api/core'
import { untrack } from 'svelte'
import { UTILITIES } from './components/SubTabs.svelte'
import type { BedrockInstance } from './settings'
import { formatSize, formatRelativeTime, parentDir } from './format'
import { swr, peek, invalidate } from './ui/swr'
import { once, isBusy } from './ui/once'
import { deferDelete } from './ui/undo'

let {
  instance,
  onBack,
  onNavigate,
  onToast,
}: {
  instance: BedrockInstance | null
  onBack: () => void
  /** Routes through the parent's Utilities-strip resolution — this view
   *  never navigates itself. */
  onNavigate: (view: string, strip?: string) => void
  onToast?: (message: string, kind: 'info' | 'success' | 'error') => void
} = $props()

/** Serde emits snake_case (crates/gl-bedrock/src/model.rs:62-67). */
type BedrockBackup = {
  name: string
  file_path: string
  size_bytes: number
  created_at: string
}

// Port of Home.Backups.cs:10-15.
let bedrockBackups = $state<BedrockBackup[]>([])
let isLoadingBackups = $state(false)
let isCreatingBackup = $state(false)
let _confirmDeleteBackupPath = $state('')
let _confirmRestoreBackupPath = $state('')
let backupLabelInput = $state('')

// Feature 20 — auto-backup-every-N-launches. `0` disables it.
let autoBackupInterval = $state(0)
let isSavingAutoBackupInterval = $state(false)

// Feature 23 — one-time dismissible marketplace-content reminder.
let marketplaceReminderDismissed = $state(true)

let backupsError = $state('')
/** Rows rendered so far; grows by 100 per "Show more" click. */
let backupsLimit = $state(100)

async function loadAutoBackupInterval() {
  try {
    autoBackupInterval = await invoke<number>('bedrock_auto_backup_interval')
  } catch {
    // Best-effort — leave the control at its default.
  }
}

async function saveAutoBackupInterval() {
  isSavingAutoBackupInterval = true
  try {
    await invoke('set_bedrock_auto_backup_interval', { everyNLaunches: autoBackupInterval })
    onToast?.(
      autoBackupInterval > 0
        ? `Auto-backup will run every ${autoBackupInterval} launch${autoBackupInterval === 1 ? '' : 'es'}.`
        : 'Auto-backup disabled.',
      'success',
    )
  } catch (e) {
    onToast?.(String(e), 'error')
  } finally {
    isSavingAutoBackupInterval = false
  }
}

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

/**
 * `BedrockBackupService.OpenBackupsFolder` had the backups directory to hand;
 * no Tauri command exposes it, so it is recovered from a listed backup's file
 * path. With no backups listed the header's "Open folder" button is rendered
 * disabled rather than made to silently do nothing.
 */
const backupsDir = $derived(
  bedrockBackups.length > 0 ? parentDir(bedrockBackups[0].file_path) : '',
)

/** Port of `RefreshBedrockBackupsAsync` (Home.Backups.cs:24). */
const BACKUPS_KEY = 'bedrock-backups'
/** Paths hidden by a pending (undoable) delete; never resurrected by a background refresh. */
const pendingDeletes = new Set<string>()
function applyBackups(list: BedrockBackup[]) {
  bedrockBackups = list.filter((b) => !pendingDeletes.has(b.file_path))
}

async function refreshBedrockBackups(force: unknown = true) {
  // Buttons pass a MouseEvent (truthy) = force; the initial load passes false for a cached first paint.
  const fresh = force !== false
  if (fresh) invalidate(BACKUPS_KEY)
  if (fresh || peek<BedrockBackup[]>(BACKUPS_KEY) === undefined) isLoadingBackups = true
  backupsError = ''
  backupsLimit = 100
  try {
    applyBackups(
      await swr<BedrockBackup[]>(BACKUPS_KEY, () => invoke<BedrockBackup[]>('list_bedrock_backups'), {
        ttlMs: 30_000,
        onUpdate: applyBackups,
      }),
    )
  } catch (e) {
    bedrockBackups = []
    backupsError = String(e)
    onToast?.(String(e), 'error')
  } finally {
    isLoadingBackups = false
  }
}

/** Port of `CreateBedrockBackup` (Home.Backups.cs:33). */
async function createBedrockBackup() {
  await once('bedrock-backup-create', doCreateBedrockBackup)
}
async function doCreateBedrockBackup() {
  isCreatingBackup = true
  try {
    const label = backupLabelInput
    backupLabelInput = ''
    // An empty instanceDir means "the live install": the backend resolves the
    // real per-account com.mojang path itself.
    const path = await invoke<string>('create_bedrock_backup', {
      instanceDir: instance?.directory ?? '',
      label: label ? label : null,
    })
    onToast?.(t('toast.savedName', { name: path.split(/[\\/]/).pop() ?? '' }), 'success')
    invalidate(BACKUPS_KEY)
    await refreshBedrockBackups()
  } catch (e) {
    onToast?.(String(e), 'error')
  } finally {
    isCreatingBackup = false
  }
}

// Port of Home.Backups.cs:50-51.
function confirmDeleteBackup(path: string) {
  _confirmDeleteBackupPath = path
}
function cancelDeleteBackup() {
  _confirmDeleteBackupPath = ''
}

/** Port of `DeleteBedrockBackup` (Home.Backups.cs:53). */
function deleteBedrockBackup(backup: BedrockBackup) {
  const path = backup.file_path
  _confirmDeleteBackupPath = ''
  if (pendingDeletes.has(path)) return
  const index = Math.max(0, bedrockBackups.findIndex((b) => b.file_path === path))
  deferDelete({
    label: t('toast.backupDeleted'),
    hide: () => {
      pendingDeletes.add(path)
      bedrockBackups = bedrockBackups.filter((b) => b.file_path !== path)
      compareSelection = compareSelection.filter((p) => p !== path)
    },
    restore: () => {
      pendingDeletes.delete(path)
      if (!bedrockBackups.some((b) => b.file_path === path)) {
        const next = [...bedrockBackups]
        next.splice(Math.min(index, next.length), 0, backup)
        bedrockBackups = next
      }
    },
    commit: async () => {
      try {
        await invoke('delete_bedrock_backup', { backupPath: path })
      } finally {
        invalidate(BACKUPS_KEY)
      }
      pendingDeletes.delete(path)
    },
    onError: () => {
      pendingDeletes.delete(path)
      void refreshBedrockBackups(true)
    },
  })
}

// Port of Home.Backups.cs:65-66.
function confirmRestoreBackup(path: string) {
  _confirmRestoreBackupPath = path
}
function cancelRestoreBackup() {
  _confirmRestoreBackupPath = ''
}

/** Port of `RestoreBedrockBackup` (Home.Backups.cs:68). Overwrites live data. */
async function restoreBedrockBackup(backup: BedrockBackup) {
  _confirmRestoreBackupPath = ''
  await once('restore-backup', () => doRestoreBedrockBackup(backup))
}
async function doRestoreBedrockBackup(backup: BedrockBackup) {
  onToast?.(t('toast.restoringBackup'), 'info')
  try {
    await invoke('restore_bedrock_backup', {
      backupPath: backup.file_path,
      instanceDir: instance?.directory ?? '',
    })
    onToast?.(t('toast.restoredBackup', { name: backup.name }), 'success')
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

/** QOL: restore into a brand-new instance instead of overwriting the live
 *  install — for peeking at an old snapshot or recovering from a bad
 *  restore without risking what's currently being played. */
async function restoreBackupToNewInstance(backup: BedrockBackup) {
  _confirmRestoreBackupPath = ''
  await once('restore-backup', () => doRestoreBackupToNewInstance(backup))
}
async function doRestoreBackupToNewInstance(backup: BedrockBackup) {
  onToast?.(t('toast.restoringNewInstance'), 'info')
  try {
    const created = await invoke<{ name: string }>('restore_bedrock_backup_to_new_instance', {
      backupPath: backup.file_path,
      name: `Restored - ${backup.name}`,
    })
    onToast?.(t('toast.restoredIntoNewInstance', { name: created.name }), 'success')
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

// QOL: backup diff — pick two backups, see what actually changed between
// them (files added/removed/changed-size) instead of comparing by eye.
let compareMode = $state(false)
let compareSelection = $state<string[]>([])
let compareResult = $state<{ added: string[]; removed: string[]; changed: string[]; unchanged_count: number } | null>(null)
let comparing = $state(false)

function toggleCompareMode() {
  compareMode = !compareMode
  compareSelection = []
  compareResult = null
}

function toggleCompareSelect(path: string) {
  if (compareSelection.includes(path)) {
    compareSelection = compareSelection.filter((p) => p !== path)
  } else if (compareSelection.length < 2) {
    compareSelection = [...compareSelection, path]
  }
  compareResult = null
}

async function runCompare() {
  if (compareSelection.length !== 2) return
  comparing = true
  try {
    compareResult = await invoke('diff_bedrock_backups', {
      pathA: compareSelection[0],
      pathB: compareSelection[1],
    })
  } catch (e) {
    onToast?.(String(e), 'error')
  } finally {
    comparing = false
  }
}

/** Stable cover colour: hashes the backup name onto one of 8 hues. */
function backupTint(name: string): string {
  let hash = 0
  for (let i = 0; i < name.length; i++) hash = (hash * 31 + name.charCodeAt(i)) >>> 0
  return `hsl(${(hash % 8) * 45} 55% 55%)`
}

/** Port of `OpenBedrockBackupsFolder` (Home.Backups.cs:85). */
async function openBedrockBackupsFolder() {
  try {
    const dir = backupsDir || (await invoke<string>('bedrock_backups_dir'))
    await invoke('open_folder', { path: dir })
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

$effect(() => {
  void instance
  untrack(() => refreshBedrockBackups(false))
})

loadAutoBackupInterval()
loadMarketplaceReminderDismissed()
</script>

<style>
  .bb-notice {
    margin: 0;
    padding: 12px 16px;
    border-radius: 12px;
    background: var(--bg-raised);
    color: var(--text-muted);
    font-size: 12px;
    display: flex;
    align-items: center;
    gap: 12px;
    border: 0;
  }
  .bb-body { padding: 20px 24px; gap: 16px; }
  .bb-body :global(.cv-grid) { grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }
  .bb-countrow { display: flex; align-items: center; gap: 12px; }
  .bb-count { font-size: 14px; font-weight: 600; font-variant-numeric: tabular-nums; }
  .bb-order { margin-left: auto; font-size: 12px; color: var(--text-dim); }
  .bb-toolbar :global(.modal-input) {
    height: 40px; padding: 0 12px; border-radius: 10px; background: var(--bg-inset);
    border: 1px solid var(--line-strong); color: var(--text); font: inherit; outline: none;
  }
  .bb-toolbar :global(.modal-input:focus) { border-color: var(--accent); }
  .bb-toolbar .btn-sm { height: 40px; padding: 0 16px; border-radius: 10px; background: var(--accent); color: var(--on-accent); font-weight: 600; font-size: 13px; }
  .bb-auto { padding: 12px 16px; border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); box-shadow: none; }
  .bb-grow { flex: 1; }
  .bb-toolbar {
    display: flex;
    gap: 8px;
    padding: 0;
  }
  .bb-wrap {
    gap: 8px;
    padding: 8px 0;
    flex-wrap: wrap;
  }
  .bb-mb { margin-bottom: 8px; }
  .bb-mt { margin-top: 6px; }
  .bb-icon-accent {
    background: var(--bg-raised);
    color: var(--text-dim);
  }
  /* Flat surfaces, no shadows, tabular numbers. */
  .cv-card {
    background: var(--bg-panel);
    border: 1px solid var(--line);
    border-radius: 16px;
    box-shadow: none;
    overflow: hidden;
  }
  .cv-title { font-weight: 600; }
  .cv-sub { color: var(--text-dim); font-variant-numeric: tabular-nums; }
  .more-menu { position: relative; }
  .more-menu > summary { list-style: none; cursor: pointer; }
  .more-menu > summary::-webkit-details-marker { display: none; }
  .more-menu-list {
    position: absolute; right: 0; top: calc(100% + 4px); z-index: 10; min-width: 200px;
    display: flex; flex-direction: column; gap: 4px; padding: 4px; border-radius: 10px;
    background: var(--bg-panel); border: 1px solid var(--line-strong);
  }
  .more-menu-item {
    height: 36px; display: flex; align-items: center; gap: 8px; padding: 0 12px;
    border: 0; border-radius: 8px; background: transparent; color: var(--text);
    font: 500 13px 'Plus Jakarta Sans'; text-align: left; cursor: pointer;
  }
  .more-menu-item:hover { background: var(--bg-item-hover); }
  .more-menu-item:disabled { opacity: 0.5; cursor: default; }
  .more-menu-item.is-danger { color: var(--red); }
  .bb-more { display: flex; justify-content: center; padding: 12px 0; }

  .bb-choices {
    display: flex;
    gap: 4px;
    padding: 4px;
    border-radius: 10px;
    background: var(--bg-inset);
    flex-shrink: 0;
  }
  .bb-choice {
    min-width: 40px;
    height: 28px;
    padding: 0 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    transition: background var(--t), color var(--t);
  }
  .bb-choice:hover:not(:disabled) {
    color: var(--text);
    background: var(--bg-item-hover);
  }
  .bb-choice.active {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    color: var(--text);
  }
  nav.settings-nav-rail { width: 258px; flex: none; }
  .bb-body .cv-card { display: flex; flex-direction: column; }
  .bb-cover { position: relative; height: 80px; flex: none; display: flex; align-items: center; justify-content: center; background: var(--bg-raised); color: var(--text-muted); }
  .bb-cover .cv-btn { position: absolute; top: 8px; right: 8px; }
  .bb-body .cv-body { flex: 1; display: flex; flex-direction: column; gap: 4px; padding: 12px 16px 16px; }
  .bb-body .cv-title, .bb-body .cv-sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bb-body .cv-sub { font-size: 12px; }
  .bb-body .cv-actions { margin-top: auto; padding-top: 12px; display: flex; justify-content: flex-end; gap: 8px; }
  .bb-body .cv-actions .btn-sm { height: 32px; padding: 0 12px; border-radius: 10px; font-size: 12px; font-weight: 600; background: var(--bg-inset); color: var(--text-muted); }
  .bb-body .cv-actions .btn-sm.is-danger { background: var(--red); color: #fff; }
  .bb-body .cv-actions .bb-x { width: 32px; padding: 0; justify-content: center; }
  .bb-body .cv-actions .lib-more { width: 32px; height: 32px; border-radius: 10px; background: var(--bg-inset); color: var(--text-muted); display: flex; align-items: center; justify-content: center; }
  .bb-body .cv-desc.warning-text { font-size: 12px; color: var(--orange); margin: 0; }
</style>

<!-- `.panel-overlay` and `.panel-handle` are supplied once by App.svelte
   around whichever panel is active, so this panel must not emit its own
   or the two nest and render a panel inside a panel. -->
{#snippet headerActions()}
    <button
      class="panel-icon-btn"
      onclick={openBedrockBackupsFolder}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.openFolder')}
      aria-label={t('tt.openFolder')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7h6l2 2h10v9H3z"/></svg>
    </button>
    <button
      class="panel-icon-btn {isLoadingBackups ? 'spinning' : ''}"
      disabled={isLoadingBackups}
      onclick={refreshBedrockBackups}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.refresh')}
      aria-label={t('tt.refresh')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.4-5.7L20 8.6M20 4v4.6h-4.6"/></svg>
    </button>
    <button
      class="panel-icon-btn {compareMode ? 'active' : ''}"
      onclick={toggleCompareMode}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={compareMode ? 'Cancel compare' : 'Compare two backups'}
      aria-label={t('tt.compareBackups')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 3H3v5M3 3l6 6M16 21h5v-5M21 21l-6-6"/></svg>
    </button>
{/snippet}
<PanelHeader title={t('label.backups')} subtitle="Bedrock worlds and packs" onBack={onBack} extraActions={headerActions} />

<div class="settings-layout">
  <nav class="settings-nav-rail" aria-label={t('tt.utilitiesSections')}>
    {#each UTILITIES as nav (nav.key)}
      <button
        type="button"
        class="settings-nav-btn {nav.key === 'backups' ? 'active' : ''}"
        onclick={() => onNavigate(nav.key, 'utilities')}
        onmousedown={(e) => e.stopPropagation()}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{#if nav.key === 'backups'}<path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2"/>{:else if nav.key === 'photos'}<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="2"/><path d="M21 16l-5-5-9 9"/>{:else}<path d="M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5"/>{/if}</svg> {nav.label}
      </button>
    {/each}
  </nav>

  <div class="settings-content">
<div class="panel-body bb-body">
  {#if !marketplaceReminderDismissed}
    <!-- Feature 23: one-time reminder, static UI/copy — no backend beyond a
         dismissed flag persisted in settings. -->
    <div class="notice-bar is-info bb-notice">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/></svg>
      <span class="bb-grow"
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
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg>
      </button>
    </div>
  {/if}

  <div class="bb-toolbar">
    <input
      class="modal-input bb-grow"
      placeholder={t('ph.optionalLabel')}
      aria-label={t('ph.optionalLabel')}
      bind:value={backupLabelInput}
      onkeydown={(e) => e.stopPropagation()}
    />
    <button
      class="btn-sm btn-primary"
      disabled={isCreatingBackup}
      onclick={createBedrockBackup}
      onmousedown={(e) => e.stopPropagation()}
    >
      {#if isCreatingBackup}
        <span class="spinner"></span>
      {:else}
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 8h3l2-3h6l2 3h3v11H4z"/><circle cx="12" cy="13" r="3.5"/></svg>
      {/if}
      Back up now
    </button>
  </div>

  <!-- Feature 20: auto-backup-every-N-launches, saved as soon as a choice is picked. -->
  <div class="setting-row bb-auto">
    <div class="setting-meta">
      <span class="setting-label">{t('x.autoBackupEvery')}</span>
      <span class="setting-hint">
        {autoBackupInterval > 0
          ? `A backup is made every ${autoBackupInterval === 1 ? 'launch' : `${autoBackupInterval} launches`}.`
          : 'Off. Pick how often Glacier backs up your worlds when you launch.'}
      </span>
    </div>
    <div class="bb-choices" role="radiogroup" aria-label={t('x.autoBackupEvery')}>
      {#each [0, 1, 3, 5, 10] as n (n)}
        <button
          type="button"
          role="radio"
          aria-checked={autoBackupInterval === n}
          class="bb-choice {autoBackupInterval === n ? 'active' : ''}"
          disabled={isSavingAutoBackupInterval}
          onclick={() => {
            autoBackupInterval = n
            void saveAutoBackupInterval()
          }}
          onmousedown={(e) => e.stopPropagation()}
        >
          {n === 0 ? 'Off' : n}
        </button>
      {/each}
    </div>
  </div>

  {#if !isLoadingBackups && !backupsError && bedrockBackups.length > 0}
    <div class="bb-countrow">
      <span class="bb-count">{bedrockBackups.length} backup{bedrockBackups.length === 1 ? '' : 's'}</span>
      <span class="bb-order">Newest first</span>
    </div>
  {/if}

  {#if isLoadingBackups}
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
  {:else if backupsError}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10.3 4.2L2.6 17.5A2 2 0 0 0 4.3 20.5h15.4a2 2 0 0 0 1.7-3L13.7 4.2a2 2 0 0 0-3.4 0z"/><path d="M12 10v4M12 17h.01"/></svg>
      <span>Could not load backups</span>
      <small>{backupsError}</small>
      <button type="button" class="btn-sm" onclick={refreshBedrockBackups} onmousedown={(e) => e.stopPropagation()}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.4-5.7L20 8.6M20 4v4.6h-4.6"/></svg> Try again
      </button>
    </div>
  {:else if bedrockBackups.length === 0}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2"/></svg>
      <span>{t('empty.noBackupsYet')}</span>
      <small>{t('empty.snapshotYourWorldsPacksBeforeRisky')}</small>
      <button type="button" class="btn-sm btn-primary" disabled={isCreatingBackup} onclick={createBedrockBackup} onmousedown={(e) => e.stopPropagation()}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 8h3l2-3h6l2 3h3v11H4z"/><circle cx="12" cy="13" r="3.5"/></svg> Back up now
      </button>
    </div>
  {:else}
    {#if compareMode}
      <div class="version-row bb-wrap">
        <span class="version-sub">Pick two backups to compare ({compareSelection.length}/2)</span>
        <button class="btn-sm" onclick={runCompare} disabled={compareSelection.length !== 2 || comparing}>
          {#if comparing}<span class="spinner"></span>{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 3H3v5M3 3l6 6M16 21h5v-5M21 21l-6-6"/></svg>{/if} Compare
        </button>
      </div>
      {#if compareResult}
        <div class="mod-warnings bb-mb">
          <div class="mod-warnings-head"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 3H3v5M3 3l6 6M16 21h5v-5M21 21l-6-6"/></svg> {compareResult.unchanged_count} unchanged, {compareResult.added.length} added, {compareResult.removed.length} removed, {compareResult.changed.length} changed</div>
          {#if compareResult.added.length > 0}
            <p class="version-sub bb-mt"><strong>Added:</strong> {compareResult.added.slice(0, 20).join(', ')}{compareResult.added.length > 20 ? '…' : ''}</p>
          {/if}
          {#if compareResult.removed.length > 0}
            <p class="version-sub"><strong>Removed:</strong> {compareResult.removed.slice(0, 20).join(', ')}{compareResult.removed.length > 20 ? '…' : ''}</p>
          {/if}
          {#if compareResult.changed.length > 0}
            <p class="version-sub"><strong>Changed:</strong> {compareResult.changed.slice(0, 20).join(', ')}{compareResult.changed.length > 20 ? '…' : ''}</p>
          {/if}
        </div>
      {/if}
    {/if}
    <div class="cv-grid">
    {#each bedrockBackups.slice(0, backupsLimit) as backup (backup.file_path)}
      {@const selected = compareMode && compareSelection.includes(backup.file_path)}
      {@const tint = backupTint(backup.name)}
      {@const sub = `${formatSize(backup.size_bytes)} · ${formatRelativeTime(backup.created_at)}`}
      <article class="cv-card" class:is-active={selected} style="--cv-tint:{tint}">
        <div class="bb-cover">
          {#if compareMode}
            <button
              type="button"
              class="cv-btn"
              onclick={() => toggleCompareSelect(backup.file_path)}
              onmousedown={(e) => e.stopPropagation()}
              aria-label={selected ? 'Deselect' : 'Select'}
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="4" width="16" height="16" rx="3"/>{#if selected}<path d="M8 12l3 3 5-6"/>{/if}</svg>
            </button>
          {/if}
          <svg class="bb-cover-icon" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7h18v4H3zM5 11v9h14v-9M10 15h4"/></svg>
        </div>
        <div class="cv-body">
          <div class="cv-title" title={backup.name}>{backup.name}</div>
          <div class="cv-sub" title={sub}>{sub}</div>
          {#if _confirmRestoreBackupPath === backup.file_path}
            <p class="cv-desc warning-text">This overwrites your current worlds &amp; packs.</p>
          {/if}
          <div class="cv-actions">
            {#if _confirmRestoreBackupPath === backup.file_path}
              <button type="button" class="btn-sm is-danger" disabled={isBusy('restore-backup')} onclick={() => restoreBedrockBackup(backup)} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg> Restore</button>
              <button type="button" class="btn-sm bb-x" aria-label="Cancel" title="Cancel" onclick={cancelRestoreBackup} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg></button>
            {:else}
              <details class="more-menu">
                <summary class="lib-more" aria-label="More actions" data-tooltip="More actions"><svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.75"/><circle cx="12" cy="12" r="1.75"/><circle cx="19" cy="12" r="1.75"/></svg></summary>
                <div class="more-menu-list">
                  <button type="button" class="more-menu-item" disabled={isBusy('restore-backup')} onclick={() => confirmRestoreBackup(backup.file_path)} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2"/></svg> Restore</button>
                  <button type="button" class="more-menu-item" disabled={isBusy('restore-backup')} onclick={() => restoreBackupToNewInstance(backup)} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5"/></svg> Restore to new instance</button>
                  {#if _confirmDeleteBackupPath === backup.file_path}
                    <button type="button" class="more-menu-item is-danger" onclick={() => deleteBedrockBackup(backup)} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6L9 17l-5-5"/></svg> Confirm delete</button>
                    <button type="button" class="more-menu-item" onclick={cancelDeleteBackup} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg> Cancel</button>
                  {:else}
                    <button type="button" class="more-menu-item is-danger" onclick={() => confirmDeleteBackup(backup.file_path)} onmousedown={(e) => e.stopPropagation()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/></svg> Delete</button>
                  {/if}
                </div>
              </details>
            {/if}
          </div>
        </div>
      </article>
    {/each}
    </div>
    {#if bedrockBackups.length > backupsLimit}
      <div class="bb-more">
        <button type="button" class="btn-sm" onclick={() => (backupsLimit += 100)}>
          Show more ({bedrockBackups.length - backupsLimit} left)
        </button>
      </div>
    {/if}
  {/if}
</div>
  </div>
</div>
