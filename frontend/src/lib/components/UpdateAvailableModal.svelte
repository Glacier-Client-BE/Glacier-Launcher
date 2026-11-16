<script lang="ts">
  /**
   * The launcher-update flow used to be buried in Settings — the only visible
   * signal was a small top-bar pill that, when clicked, opened the *News*
   * panel (its changelog tab) rather than anything that could actually start
   * an update. Finding "Check for updates" / "Download and install" meant
   * knowing to go into Settings yourself. This surfaces the same
   * check/download/install flow (still backed by `check_launcher_update` /
   * `download_launcher_update` / `install_launcher_update`) as a modal
   * reachable directly from the pill, with the release's changelog inline.
   */
  import { invoke } from '@tauri-apps/api/core'
  import Modal from './Modal.svelte'
  import ChangelogPreview from './ChangelogPreview.svelte'
  import { t } from '../i18nStore.svelte'

  type UpdateInfo = { tag: string; download_url: string; changelog: string; asset_size: number }

  let {
    open,
    update,
    currentVersion,
    onClose,
    onToast,
  }: {
    open: boolean
    update: UpdateInfo | null
    currentVersion: string
    onClose: () => void
    onToast?: (message: string, kind?: 'info' | 'success' | 'error') => void
  } = $props()

  let downloading = $state(false)
  let installing = $state(false)
  let progressPct = $state(0)
  let error = $state('')

  function formatBytes(bytes: number): string {
    if (!bytes || bytes <= 0) return ''
    const units = ['B', 'KB', 'MB', 'GB']
    let v = bytes
    let i = 0
    while (v >= 1024 && i < units.length - 1) {
      v /= 1024
      i++
    }
    return `${Math.round(v * 10) / 10} ${units[i]}`
  }

  async function downloadAndInstall() {
    if (!update || downloading || installing) return
    error = ''
    downloading = true
    progressPct = 0
    try {
      const installerPath = await invoke<string>('download_launcher_update', {
        downloadUrl: update.download_url,
        tag: update.tag,
      })
      downloading = false
      installing = true
      // Success exits the app (installer takes over); failure keeps the
      // downloaded installer around via gl-update's pending marker, so the
      // very next launch retries automatically before showing any UI.
      await invoke('install_launcher_update', { installerPath })
    } catch (e) {
      error = String(e)
      onToast?.(t('toast.updateFailed', { error: String(e) }), 'error')
    } finally {
      downloading = false
      installing = false
    }
  }
</script>

<Modal
  {open}
  title={update ? 'Update available' : "You're up to date"}
  icon={update ? 'fa-solid fa-arrow-up' : 'fa-solid fa-circle-check'}
  iconColor={update ? undefined : 'var(--green)'}
  class="dlg dlg-update"
  closeOnBackdrop={!downloading && !installing}
  onClose={() => { if (!downloading && !installing) onClose() }}
>
  {#if !update}
    <p class="setting-hint">Glacier Launcher v{currentVersion} is the latest version.</p>
    <div class="modal-footer-actions" style="margin-top:16px;">
      <button class="onboarding-continue-btn" onclick={onClose}>{t('common.close')}</button>
    </div>
  {:else}
    <div class="update-modal-version-row">
      <span class="update-modal-current">v{currentVersion}</span>
      <i class="fa-solid fa-arrow-right" style="color:var(--text-dim);"></i>
      <span class="update-modal-new">{update.tag}</span>
      {#if update.asset_size}
        <span class="update-modal-size">{formatBytes(update.asset_size)}</span>
      {/if}
    </div>

    <span class="update-modal-label">What changes</span>
    <div class="update-modal-changelog">
      <ChangelogPreview from={`v${currentVersion}`} to={update.tag} limit={6} {onToast} />
    </div>

    {#if error}
      <p class="warning-text" style="margin-top:10px;">{error}</p>
    {/if}

    <div class="modal-footer-actions update-modal-actions">
      <button class="modal-btn modal-btn-cancel" onclick={onClose} disabled={downloading || installing}>
        Remind me later
      </button>
      <button class="onboarding-continue-btn update-modal-install" onclick={downloadAndInstall} disabled={downloading || installing}>
        {#if installing}
          <span class="spinner"></span> Launching installer…
        {:else if downloading}
          <span class="spinner"></span> Downloading…
        {:else}
          <i class="fa-solid fa-download"></i> Download &amp; install
        {/if}
      </button>
    </div>
  {/if}
</Modal>

<style>
  .update-modal-label {
    display: block;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-dim);
    margin: 0 0 8px;
  }
  .update-modal-version-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 16px;
    border-radius: 10px;
    background: var(--bg-raised);
    margin-bottom: 16px;
  }

  .update-modal-current {
    color: var(--text-dim);
    font-weight: 500;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  .update-modal-new {
    color: var(--text);
    font-weight: 600;
    font-size: 14px;
    font-variant-numeric: tabular-nums;
  }

  .update-modal-size {
    margin-left: auto;
    color: var(--text-dim);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  /* The changelog link is one long word: let it break anywhere instead of
     pushing past the dialog's edge. */
  .update-modal-changelog {
    overflow-wrap: anywhere;
    word-break: normal;
  }

  /* Two equal-width buttons that never wrap their labels or overflow the dialog. */
  .update-modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 8px !important;
  }
  .update-modal-actions > button {
    height: 36px;
    padding: 0 16px;
    white-space: nowrap;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    border-radius: 10px;
    border: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .update-modal-actions .modal-btn-cancel {
    background: transparent;
    color: var(--text-muted);
  }
  .update-modal-actions .update-modal-install {
    background: var(--accent);
    color: var(--on-accent);
  }

  /* .update-modal-changelog and .modal-footer-actions are shared globals in
     app.css - App.svelte's What's New modal reuses both. */
</style>
