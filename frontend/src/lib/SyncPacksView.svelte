<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * Phase 7 UI: sync packs (`gl-sync`) — named sets of targets (directory
   * links, merged files, plain-copy files, mod-id lists) kept consistent
   * across Java instances. Backed by the Tauri commands in
   * `src-tauri/src/commands/sync_packs.rs`, which operate on the single
   * shared `AppState.sync_engine` (so pack state persists across calls
   * within one app session — see `src-tauri/src/state.rs`).
   *
   * Safety rule mirrored from the engine itself: `apply_sync_pack` is never
   * offered without first showing a `preview_sync` report. There is no
   * "just apply" shortcut in this UI.
   */
  import { invoke } from '@tauri-apps/api/core'
  import PanelHeader from './components/PanelHeader.svelte'
  import Modal from './components/Modal.svelte'
  import type { JavaInstance } from './settings'
  import { once, isBusy } from './ui/once'
  import { deferDelete } from './ui/undo'

  let {
    onBack,
    onToast,
  }: {
    onBack?: () => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  // ------------------------------------------------------------- model types
  // Mirrors `gl_sync::model` / `gl_sync::report` (Rust, serde `tag = "kind"`
  // for `SyncTarget`).

  type MergeFormat = 'OptionsTxt'

  type SyncTarget =
    | { kind: 'DirLink'; relative_path: string }
    | { kind: 'FileMerge'; relative_path: string; format: MergeFormat }
    | { kind: 'FileCopy'; relative_path: string }
    | { kind: 'Mods'; mod_ids: string[] }

  type AdoptStrategy = 'KeepExisting' | 'TakePackVersion' | 'Merge'
  type DetachMode = 'Materialize' | 'Discard'

  type VersionOverride = {
    instance_id: string
    target_label: string
    adopt_strategy: AdoptStrategy
  }

  type SyncPack = {
    id: string
    name: string
    targets: SyncTarget[]
    overrides: VersionOverride[]
    created_at: string
    updated_at: string
  }

  type ReportAction =
    | 'LinkCreated'
    | 'CopiedInsteadOfLinked'
    | 'Merged'
    | 'Copied'
    | 'ModInstalled'
    | 'NoOp'
    | 'ConflictNeedsResolution'
    | 'DetachedMaterialized'
    | 'DetachedDiscarded'
    | 'Failed'

  type ReportEntry = {
    instance_id: string
    target_label: string
    action: ReportAction
    detail: string
  }

  type SyncReport = {
    pack_id: string
    dry_run: boolean
    entries: ReportEntry[]
  }

  // ------------------------------------------------------------------ state

  let packs = $state<SyncPack[]>([])
  let instances = $state<JavaInstance[]>([])
  let isLoading = $state(true)
  let loadError = $state('')
  let busy = $state(false)

  // Create-pack modal.
  let showCreateModal = $state(false)
  let newPackId = $state('')
  let newPackName = $state('')
  let newTargetKind = $state<SyncTarget['kind']>('DirLink')
  let newTargetPath = $state('')
  let newTargetModIds = $state('')
  let draftTargets = $state<SyncTarget[]>([])

  // Apply/preview modal, scoped to one pack.
  let activePack = $state<SyncPack | null>(null)
  let selectedInstanceIds = $state<Set<string>>(new Set())
  let report = $state<SyncReport | null>(null)
  let previewing = $state(false)
  let applying = $state(false)

  /** Flat neutral cover tile (no hue-per-name colour washes). */
  function coverTint(_name: string): string {
    return 'var(--bg-raised)'
  }

  function instanceName(id: string): string {
    return instances.find((i) => i.id === id)?.name ?? id
  }

  function targetLabel(t: SyncTarget): string {
    switch (t.kind) {
      case 'DirLink':
        return `Directory link · ${t.relative_path}`
      case 'FileMerge':
        return `Merged file · ${t.relative_path} (${t.format})`
      case 'FileCopy':
        return `Copied file · ${t.relative_path}`
      case 'Mods':
        return `Mods · ${t.mod_ids.join(', ') || '(none)'}`
    }
  }

  function actionLabel(a: ReportAction): string {
    switch (a) {
      case 'LinkCreated': return 'Junction created'
      case 'CopiedInsteadOfLinked': return 'Copied (different volume)'
      case 'Merged': return 'Merged'
      case 'Copied': return 'Copied'
      case 'ModInstalled': return 'Mod installed'
      case 'NoOp': return 'No change'
      case 'ConflictNeedsResolution': return 'Needs a decision'
      case 'DetachedMaterialized': return 'Detached (kept content)'
      case 'DetachedDiscarded': return 'Detached (discarded)'
      case 'Failed': return 'Failed'
    }
  }

  /** Mirrors `SyncTarget::label()` (Rust, `gl_sync::model`) so a report
   * entry's `target_label` string can be matched back to the target
   * definition it came from (to know e.g. whether `Merge` is a valid
   * resolution for it). */
  function syncTargetLabel(t: SyncTarget): string {
    switch (t.kind) {
      case 'DirLink': return `dir-link:${t.relative_path}`
      case 'FileMerge': return `file-merge:${t.relative_path}`
      case 'FileCopy': return `file-copy:${t.relative_path}`
      case 'Mods': return 'mods'
    }
  }

  function conflictTargetKind(targetLabel: string): SyncTarget['kind'] | null {
    return activePack?.targets.find((t) => syncTargetLabel(t) === targetLabel)?.kind ?? null
  }

  function actionClass(a: ReportAction): string {
    if (a === 'Failed' || a === 'ConflictNeedsResolution') return 'sync-report-bad'
    if (a === 'NoOp') return 'sync-report-neutral'
    return 'sync-report-good'
  }

  // -------------------------------------------------------------- loading

  async function reload() {
    try {
      const [p, i] = await Promise.all([
        invoke<SyncPack[]>('list_sync_packs'),
        invoke<JavaInstance[]>('list_java_instances'),
      ])
      packs = p.filter((x) => !pendingDeletes.has(x.id))
      instances = i
      loadError = ''
    } catch (e) {
      loadError = String(e)
      onToast?.(String(e), 'error')
    } finally {
      isLoading = false
    }
  }

  reload()

  // ------------------------------------------------------------ create pack

  function openCreateModal() {
    newPackId = ''
    newPackName = ''
    newTargetKind = 'DirLink'
    newTargetPath = ''
    newTargetModIds = ''
    draftTargets = []
    showCreateModal = true
  }

  function addDraftTarget() {
    if (newTargetKind === 'Mods') {
      const ids = newTargetModIds.split(',').map((s) => s.trim()).filter(Boolean)
      if (ids.length === 0) return
      draftTargets = [...draftTargets, { kind: 'Mods', mod_ids: ids }]
      newTargetModIds = ''
      return
    }
    const path = newTargetPath.trim()
    if (!path) return
    if (newTargetKind === 'DirLink') {
      draftTargets = [...draftTargets, { kind: 'DirLink', relative_path: path }]
    } else if (newTargetKind === 'FileCopy') {
      draftTargets = [...draftTargets, { kind: 'FileCopy', relative_path: path }]
    } else if (newTargetKind === 'FileMerge') {
      draftTargets = [...draftTargets, { kind: 'FileMerge', relative_path: path, format: 'OptionsTxt' }]
    }
    newTargetPath = ''
  }

  function removeDraftTarget(index: number) {
    draftTargets = draftTargets.filter((_, i) => i !== index)
  }

  async function createPack() {
    await once('sync-create', createPackInner)
  }
  async function createPackInner() {
    const id = newPackId.trim()
    const name = newPackName.trim()
    if (!id || !name || draftTargets.length === 0) {
      onToast?.(t('toast.packIdNameAtLeastOne'), 'error')
      return
    }
    busy = true
    try {
      await invoke('create_sync_pack', { id, name, targets: draftTargets })
      showCreateModal = false
      await reload()
      onToast?.(t('toast.createdSyncPack', { name }), 'success')
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      busy = false
    }
  }

  /** Packs inside their Undo window; kept hidden even if a reload races in. */
  const pendingDeletes = new Set<string>()

  function deletePack(pack: SyncPack) {
    if (pendingDeletes.has(pack.id)) return
    if (!window.confirm(`Delete sync pack "${pack.name}"? This cannot be undone.`)) return
    const idx = packs.findIndex((x) => x.id === pack.id)
    pendingDeletes.add(pack.id)
    deferDelete({
      label: t('toast.deletedQuotedName', { name: pack.name }),
      hide: () => {
        packs = packs.filter((x) => x.id !== pack.id)
        // A pack being deleted can't be the target of an open apply dialog.
        if (activePack?.id === pack.id) closeApplyModal()
      },
      restore: () => {
        pendingDeletes.delete(pack.id)
        if (!packs.some((x) => x.id === pack.id)) {
          const next = [...packs]
          next.splice(Math.min(Math.max(idx, 0), next.length), 0, pack)
          packs = next
        }
      },
      commit: async () => {
        try {
          await invoke('delete_sync_pack', { packId: pack.id })
        } finally {
          pendingDeletes.delete(pack.id)
        }
        await reload()
      },
      onError: () => {
        void reload()
      },
    })
  }

  // ------------------------------------------------------------ apply flow

  function openApplyModal(pack: SyncPack) {
    activePack = pack
    // Pre-select instances already tracking this pack.
    selectedInstanceIds = new Set(instances.filter((i) => i.sync_pack_ids?.includes(pack.id)).map((i) => i.id))
    report = null
  }

  function closeApplyModal() {
    activePack = null
    report = null
    selectedInstanceIds = new Set()
  }

  function toggleInstance(id: string) {
    const next = new Set(selectedInstanceIds)
    if (next.has(id)) next.delete(id)
    else next.add(id)
    selectedInstanceIds = next
    // Selecting different instances invalidates any prior preview — force a
    // fresh one before Apply is offered again.
    report = null
  }

  async function runPreview() {
    await once('sync-preview', runPreviewInner)
  }
  async function runPreviewInner() {
    if (!activePack || selectedInstanceIds.size === 0) return
    previewing = true
    try {
      report = await invoke<SyncReport>('preview_sync', {
        packId: activePack.id,
        instanceIds: [...selectedInstanceIds],
      })
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      previewing = false
    }
  }

  /** Only true once a preview has been run for exactly this selection and
   * came back clean — the gate that unlocks the Apply button. */
  const canApply = $derived(
    report !== null &&
      report.dry_run &&
      !report.entries.some((e) => e.action === 'ConflictNeedsResolution' || e.action === 'Failed'),
  )

  /** Per-outcome counts for the preview summary, mirroring
   * `gl_sync::report::SyncReport::summary`. */
  const reportCounts = $derived.by(() => {
    const c = { change: 0, unchanged: 0, conflicts: 0, failed: 0 }
    for (const e of report?.entries ?? []) {
      if (e.action === 'ConflictNeedsResolution') c.conflicts++
      else if (e.action === 'Failed') c.failed++
      else if (e.action === 'NoOp') c.unchanged++
      else c.change++
    }
    return c
  })

  async function runApply() {
    await once('sync-apply', runApplyInner)
  }
  async function runApplyInner() {
    if (!activePack || !canApply) return
    applying = true
    try {
      report = await invoke<SyncReport>('apply_sync_pack', {
        packId: activePack.id,
        instanceIds: [...selectedInstanceIds],
      })
      await reload()
      if (report.entries.some((e) => e.action === 'Failed')) {
        onToast?.(t('toast.appliedWithSomeFailuresSeeReport'), 'error')
      } else {
        onToast?.(t('toast.appliedQuotedName', { name: activePack.name }), 'success')
      }
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      applying = false
    }
  }

  /** `${instance_id}::${target_label}` of the conflict entry currently being
   * resolved, so only that entry's buttons show a busy state. */
  let resolvingKey = $state<string | null>(null)

  async function resolveConflict(instanceId: string, targetLabel: string, strategy: AdoptStrategy) {
    await once('sync-resolve:' + instanceId + '::' + targetLabel, () => resolveConflictInner(instanceId, targetLabel, strategy))
  }
  async function resolveConflictInner(instanceId: string, targetLabel: string, strategy: AdoptStrategy) {
    if (!activePack) return
    const key = `${instanceId}::${targetLabel}`
    resolvingKey = key
    try {
      report = await invoke<SyncReport>('resolve_sync_conflict', {
        packId: activePack.id,
        instanceId,
        targetLabel,
        adoptStrategy: strategy,
      })
      await reload()
      if (report.entries.some((e) => e.action === 'Failed')) {
        onToast?.(t('toast.resolvedButApplyingItHitFailure'), 'error')
      } else {
        onToast?.(t('toast.conflictResolved'), 'success')
      }
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      resolvingKey = null
    }
  }

  async function runDetach(instanceId: string, mode: DetachMode) {
    await once('sync-detach:' + instanceId, () => runDetachInner(instanceId, mode))
  }
  async function runDetachInner(instanceId: string, mode: DetachMode) {
    if (!activePack) return
    busy = true
    try {
      report = await invoke<SyncReport>('detach_sync_pack', {
        packId: activePack.id,
        instanceId,
        mode,
      })
      await reload()
      onToast?.(t('toast.detachedFromPack', { instance: instanceName(instanceId), pack: activePack.name }), 'info')
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      busy = false
    }
  }
</script>

<PanelHeader title={t('panel.syncPacks')} {onBack}>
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
    <button
      type="button"
      class="panel-icon-btn"
      onclick={openCreateModal}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.newSyncPack')}
      aria-label={t('tt.newSyncPack')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>
    </button>
  {/snippet}
</PanelHeader>

<div class="sp-layout">
<div class="panel-body sp-body">
  <p class="instance-hint sp-intro">
    A sync pack keeps a directory, a merged file, or a mod list identical across the Java instances it's applied to.
    Nothing is ever touched without a preview first.
  </p>

  {#if isLoading}
    <div class="cv-grid">
      {#each Array(6) as _, i (i)}
        <div class="cv-card is-skeleton"><div class="cv"></div><div class="cv-body"><div class="skeleton-block skeleton-line"></div><div class="skeleton-block skeleton-line skeleton-line-sm"></div></div></div>
      {/each}
    </div>
  {:else if loadError && packs.length === 0}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4l9 16H3zM12 10v4M12 17h.01"/></svg>
      <span>Couldn't load sync packs</span>
      <small>{loadError}</small>
      <button type="button" class="btn-sm" onclick={reload}>{t('common.retry')}</button>
    </div>
  {:else if packs.length === 0}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 6h10M4 12h16M4 18h10"/><path d="M17 3l3 3-3 3M17 15l3 3-3 3"/></svg>
      <span>{t('empty.noSyncPacksYetCreateOne')}</span>
      <small>Create a pack, then apply it to the instances that should share it</small>
    </div>
  {:else}
    <div class="cv-grid">
    {#each packs as pack (pack.id)}
      {@const trackingCount = instances.filter((i) => i.sync_pack_ids?.includes(pack.id)).length}
      {@const tint = coverTint(pack.name)}
      <article class="cv-card" style="--cv-tint:{tint}">
        <div class="sp-strip">
          <img src="/images/mc-java-logo.png" alt="" width="32" height="32" />
          <span>{trackingCount} instance{trackingCount === 1 ? '' : 's'}</span>
        </div>
        <div class="cv-icon sp-hide"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 6h10M4 12h16M4 18h10"/><path d="M17 3l3 3-3 3M17 15l3 3-3 3"/></svg></div>
        <div class="cv-body">
          <div class="cv-title sync-pack-name" title={pack.name}>{pack.name}</div>
          <div class="cv-sub">{pack.targets.length} target{pack.targets.length === 1 ? '' : 's'}</div>
          <div class="sync-targets">
            {#each pack.targets as target, i (i)}
              <div class="sync-target" title={targetLabel(target)}>{targetLabel(target)}</div>
            {/each}
          </div>
          <div class="cv-actions">
            <button class="btn-sm" onclick={() => openApplyModal(pack)} disabled={busy}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg> Apply to instances
            </button>
            <details class="sp-more">
              <summary class="lib-more" aria-label="More actions" title="More actions"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="5" cy="12" r="1.5"/><circle cx="12" cy="12" r="1.5"/><circle cx="19" cy="12" r="1.5"/></svg></summary>
              <div class="bw-menu" role="menu">
                <button type="button" role="menuitem" class="is-danger" onclick={() => deletePack(pack)} disabled={busy}>{t('common.delete')}</button>
              </div>
            </details>
          </div>
        </div>
      </article>
    {/each}
    </div>
  {/if}
</div>
<aside class="sp-aside" aria-label="Preview">
  {#if activePack}
    <div class="sp-aside-head"><div><strong>Apply "{activePack.name}"</strong><span>Preview first, then apply to the selected instances</span></div><button type="button" class="sp-aside-x" aria-label="Close" onclick={closeApplyModal}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg></button></div>
    <span class="panel-section-label">{t('nav.instances')}</span>
    <div class="instance-hint">
      {#each instances as inst (inst.id)}
        <label class="instance-row" style="cursor:pointer;">
          <input
            type="checkbox"
            checked={selectedInstanceIds.has(inst.id)}
            onchange={() => toggleInstance(inst.id)}
          />
          <span>{inst.name}</span>
          <div style="flex:1"></div>
          {#if inst.sync_pack_ids?.includes(activePack.id)}
            <span class="instance-hint">tracking</span>
            <button
              class="instance-icon-btn"
              data-tooltip={t('tt.detachKeepCurrentContent')}
              aria-label={t('tt.detachKeepContent')}
              disabled={isBusy('sync-detach:' + inst.id)}
              onclick={() => runDetach(inst.id, 'Materialize')}
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 15l6-6M10 6l1-1a4 4 0 0 1 6 6l-1 1M14 18l-1 1a4 4 0 0 1-6-6l1-1"/></svg>
            </button>
          {/if}
        </label>
      {/each}
    </div>

    <div class="profile-actions" style="margin-top:12px;">
      <button class="btn-sm" onclick={runPreview} disabled={previewing || isBusy('sync-preview') || selectedInstanceIds.size === 0}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M21 21l-5-5"/></svg> {previewing ? 'Previewing…' : 'Preview'}
      </button>
      <button
        class="btn-sm btn-primary"
        onclick={runApply}
        disabled={!canApply || applying || isBusy('sync-apply')}
        data-tooltip={report ? '' : 'Run a preview first'}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg> {applying ? 'Applying…' : 'Apply'}
      </button>
    </div>

    {#if report}
      {#if report.dry_run}
        <div class="sync-summary" role="status">
          <span>{reportCounts.change} will change</span>
          <span>{reportCounts.unchanged} already in place</span>
          <span class={reportCounts.conflicts ? 'sync-report-bad' : ''}>{reportCounts.conflicts} conflicting</span>
          {#if reportCounts.failed}<span class="sync-report-bad">{reportCounts.failed} failed</span>{/if}
        </div>
        {#if reportCounts.conflicts > 0}
          <div class="sync-conflict-banner">
            Apply is blocked until every conflict has a decision. Choose how to resolve each one below.
          </div>
        {/if}
      {/if}
      <span class="panel-section-label">
        {report.dry_run ? 'Preview' : 'Result'} ({report.entries.length} {report.entries.length === 1 ? 'entry' : 'entries'})
      </span>
      {#if report.entries.length === 0}
        <div class="empty-state"><span>{t('empty.nothingDoAlreadySync')}</span></div>
      {:else}
        <div class="instance-hint">
          {#each report.entries as e, i (i)}
            <div class="instance-row {actionClass(e.action)}">
              <span>{instanceName(e.instance_id)} · {e.target_label}</span>
              <div style="flex:1"></div>
              <span>{actionLabel(e.action)}</span>
            </div>
            <div class="instance-hint" style="padding-left:8px;">{e.detail}</div>
            {#if e.action === 'ConflictNeedsResolution'}
              {@const key = `${e.instance_id}::${e.target_label}`}
              {@const busyHere = resolvingKey === key || isBusy('sync-resolve:' + key)}
              <div class="profile-actions" style="padding-left:8px; margin-bottom:8px;">
                <button
                  class="btn-sm"
                  disabled={busyHere}
                  onclick={() => resolveConflict(e.instance_id, e.target_label, 'KeepExisting')}
                  data-tooltip={t('tt.thisInstanceSCurrentContentBecomes')}
                >
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 13h18v6H3zM4 13l2-7h12l2 7M6 17h.01"/></svg> Keep this instance's version
                </button>
                <button
                  class="btn-sm"
                  disabled={busyHere}
                  onclick={() => resolveConflict(e.instance_id, e.target_label, 'TakePackVersion')}
                  data-tooltip={t('tt.discardThisInstanceSCurrentContent')}
                >
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 6h10M4 12h16M4 18h10"/><path d="M17 3l3 3-3 3M17 15l3 3-3 3"/></svg> Take pack version
                </button>
                {#if conflictTargetKind(e.target_label) === 'FileMerge'}
                  <button
                    class="btn-sm"
                    disabled={busyHere}
                    onclick={() => resolveConflict(e.instance_id, e.target_label, 'Merge')}
                    data-tooltip={t('tt.combineBothPackManagedKeysWin')}
                  >
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="6" cy="5" r="2"/><circle cx="6" cy="19" r="2"/><circle cx="18" cy="8" r="2"/><path d="M6 7v10M18 10c0 4-6 3-12 7"/></svg> Merge
                  </button>
                {/if}
              </div>
            {/if}
          {/each}
        </div>
      {/if}
    {/if}
  {:else}
    <div class="sp-aside-head"><div><strong>Preview</strong><span>Pick "Apply to instances" on a pack to preview what would change</span></div></div>
  {/if}
</aside>
</div>


<!-- Create pack -->
<Modal open={showCreateModal} title="New Sync Pack" icon="fa-solid fa-plus" onClose={() => (showCreateModal = false)}>
  <div class="sp-dlg">
    <div class="sp-dlg-pair">
      <label class="sp-field" for="sync-pack-id">
        <span>{t('label.packId')}</span>
        <input id="sync-pack-id" class="setting-input" placeholder="shared-resourcepacks" spellcheck="false" bind:value={newPackId} />
      </label>
      <label class="sp-field" for="sync-pack-name">
        <span>{t('label.name')}</span>
        <input id="sync-pack-name" class="setting-input" placeholder={t('ph.sharedResourcepacks')} bind:value={newPackName} />
      </label>
    </div>

    <div class="sp-field">
      <span>{t('label.targets')}</span>
      <div class="sp-dlg-add">
        <select class="setting-select" bind:value={newTargetKind} aria-label={t('tt.targetKind')}>
          <option value="DirLink">Directory link (e.g. resourcepacks)</option>
          <option value="FileMerge">Merged file (options.txt)</option>
          <option value="FileCopy">Copied file (e.g. icon.png)</option>
          <option value="Mods">{t('x.modIdList')}</option>
        </select>
        {#if newTargetKind === 'Mods'}
          <input
            class="setting-input"
            placeholder="sodium, lithium, iris"
            aria-label="Target mod IDs"
            bind:value={newTargetModIds}
            onkeydown={(e) => { if (e.key === 'Enter') addDraftTarget() }}
          />
        {:else}
          <input
            class="setting-input"
            placeholder={newTargetKind === 'FileMerge' ? 'options.txt' : 'resourcepacks'}
            aria-label="Target path"
            bind:value={newTargetPath}
            onkeydown={(e) => { if (e.key === 'Enter') addDraftTarget() }}
          />
        {/if}
        <button type="button" class="sp-dlg-plus" onclick={addDraftTarget} aria-label={t('tt.addTarget')}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg></button>
      </div>
      <span class="sp-dlg-hint">Directory link shares a folder such as resourcepacks. Merged file combines options.txt lines.</span>
      {#if draftTargets.length > 0}
        <div class="sp-dlg-list">
          {#each draftTargets as target, i (i)}
            <div class="sp-dlg-item">
              <span class="sp-dlg-label">{targetLabel(target)}</span>
              <button type="button" class="sp-dlg-x" onclick={() => removeDraftTarget(i)} aria-label={t('tt.removeTarget')}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg></button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>

  <div class="profile-actions sp-dlg-foot">
    <button class="btn-sm skin-btn-ghost" onclick={() => (showCreateModal = false)}>{t('common.cancel')}</button>
    <button class="btn-sm btn-primary" onclick={createPack} disabled={busy || isBusy('sync-create')}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg> Create pack
    </button>
  </div>
</Modal>

<style>
  .sync-summary { display: flex; flex-wrap: wrap; gap: 6px 14px; margin: 10px 0 6px; font-size: 12px; }
  .sync-conflict-banner {
    margin: 6px 0; padding: 8px 10px; border-radius: 6px; font-size: 12px;
    color: var(--danger-text); border: 1px solid var(--red); background: transparent;
  }
  .sync-report-bad { color: var(--danger-text); }
  .sync-report-good { color: var(--ok-text); }
  .sync-report-neutral { opacity: 0.75; }
  .instance-hint {
    line-height: 1.5;
    text-wrap: pretty;
    max-width: 65ch;
    font-variant-numeric: tabular-nums;
  }
  .instance-row[style*="cursor:pointer"]:focus-within {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .instance-row[style*="cursor:pointer"] {
    min-height: 32px;
  }
  .sync-pack-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sync-targets {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    font-size: 11px;
    line-height: 1.4;
    font-variant-numeric: tabular-nums;
    color: var(--text-dim);
  }
  .sync-target {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cv-icon i {
    font-size: 18px;
    color: var(--text-dim);
  }
  .cv-card {
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    box-shadow: none;
  }
  .cv-body { padding: 16px; gap: 12px; }
  .cv-title { font-size: 15px; font-weight: 600; color: var(--text); }
  .cv-sub { font-size: 12px; color: var(--text-dim); font-variant-numeric: tabular-nums; }
  .sync-targets {
    gap: 8px;
    padding: 12px;
    border-radius: 10px;
    background: var(--bg-inset);
    font-size: 12px;
    color: var(--text-muted);
  }
  .cv-actions .btn-sm {
    height: 36px;
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text);
    border: 0;
    font-weight: 600;
    box-shadow: none;
  }
  .cv-actions .btn-danger { background: transparent; color: var(--text-dim); }
  .btn-primary {
    background: var(--accent);
    color: var(--on-accent);
    border: 0;
    font-weight: 600;
    box-shadow: none;
  }
  .panel-section-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-dim);
    letter-spacing: 0;
    text-transform: none;
  }
  .setting-row label { font-size: 12px; font-weight: 500; color: var(--text-dim); }
  .setting-input, .setting-select {
    height: 40px;
    padding: 0 12px;
    border-radius: 10px;
    background: var(--bg-inset);
    border: 1px solid var(--line-strong);
    color: var(--text);
    font-size: 13px;
    font-weight: 500;
  }
  .instance-row { border-radius: 10px; min-height: 40px; }
  .sp-more { position: relative; display: inline-flex; }
  .sp-more > summary { list-style: none; cursor: pointer; }
  .sp-more > summary::-webkit-details-marker { display: none; }
  .sp-more .bw-menu { position: absolute; right: 0; top: calc(100% + 4px); z-index: 5; min-width: 160px;
    display: flex; flex-direction: column; gap: 2px; padding: 4px; border-radius: 10px;
    background: var(--bg-panel); border: 1px solid var(--line-strong); }
  .sp-more .bw-menu button { height: 32px; padding: 0 12px; border: 0; border-radius: 8px; background: transparent;
    color: var(--text-muted); font: 500 13px 'Plus Jakarta Sans'; text-align: left; cursor: pointer; }
  .sp-more .bw-menu button:hover { background: var(--bg-raised); color: var(--text); }
  .sp-more .bw-menu .is-danger { color: var(--danger-text); }
  .sp-more[open] > summary { background: var(--bg-item); }
  .sp-body { padding: 20px 24px; gap: 16px; }
  .sp-intro { margin: 0; color: var(--text-dim); font-size: 13px; line-height: 1.5; max-width: 62ch; }
  .sp-body .cv-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .cv-card { overflow: hidden; }
  .sp-hide { display: none; }
  .sp-strip { height: 64px; flex: none; display: flex; align-items: center; justify-content: space-between; padding: 0 16px; background: var(--bg-raised); border-bottom: 1px solid var(--line-strong); font-size: 12px; color: var(--text-dim); }
  .sp-dlg { display: flex; flex-direction: column; gap: 16px; }
  .sp-dlg-pair { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr); gap: 12px; }
  .sp-field { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
  .sp-field > span { font-size: 12px; font-weight: 500; color: var(--text-dim); }
  .sp-dlg-add { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) 40px; gap: 8px; }
  .sp-dlg-plus { height: 40px; border-radius: 10px; border: 1px solid var(--line-strong); background: var(--bg-raised); color: var(--text-muted); display: flex; align-items: center; justify-content: center; cursor: pointer; }
  .sp-dlg .setting-input, .sp-dlg .setting-select { width: 100%; min-width: 0; font-family: inherit; outline: none; }
  .sp-dlg .setting-input:focus, .sp-dlg .setting-select:focus { border-color: var(--accent); }
  .sp-dlg-hint { font-size: 12px; color: var(--text-dim); }
  .sp-dlg-list { display: flex; flex-direction: column; gap: 4px; padding: 4px; border-radius: 16px; background: var(--bg-inset); border: 1px solid var(--line); }
  .sp-dlg-item { display: flex; align-items: center; gap: 12px; height: 40px; padding: 0 12px; border-radius: 12px; font-weight: 500; }
  .sp-dlg-label { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sp-dlg-x { width: 32px; height: 32px; border-radius: 10px; border: 0; background: transparent; color: var(--text-dim); display: flex; align-items: center; justify-content: center; cursor: pointer; }
  .sp-dlg-x:hover { color: var(--text); }
  .sp-dlg-foot { display: flex; justify-content: flex-end; gap: 8px; margin-top: 16px; padding-top: 4px; }
  .sp-dlg-foot .btn-sm { height: 36px; padding: 0 16px; border-radius: 10px; font-weight: 600; font-size: 13px; }
  .sp-dlg-foot .skin-btn-ghost { background: transparent; border: 0; color: var(--text-muted); }
  .sp-layout { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) 340px; }
  .sp-layout > .sp-body { min-width: 0; }
  .sp-aside { margin: 20px 24px 20px 0; padding: 16px; border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); display: flex; flex-direction: column; gap: 16px; overflow-y: auto; min-width: 0; }
  .sp-aside-head { display: flex; align-items: flex-start; gap: 8px; }
  .sp-aside-head > div { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .sp-aside-head strong { font-size: 14px; font-weight: 600; }
  .sp-aside-head span { font-size: 12px; color: var(--text-dim); }
  .sp-aside-x { width: 32px; height: 32px; border-radius: 10px; border: 0; background: transparent; color: var(--text-dim); display: flex; align-items: center; justify-content: center; cursor: pointer; }
  .sp-aside .instance-hint { display: flex; flex-direction: column; gap: 8px; max-width: none; }
  .sp-aside .instance-row { display: flex; align-items: center; gap: 12px; height: 40px; padding: 0 12px; border-radius: 10px; background: var(--bg-inset); }
  .sp-aside .profile-actions { display: flex; gap: 8px; }
  .sp-aside .profile-actions .btn-sm { flex: 1; justify-content: center; height: 36px; border-radius: 10px; background: transparent; border: 1px solid var(--line-strong); color: var(--text); font-weight: 500; font-size: 13px; }
  .sp-aside .profile-actions .btn-sm:disabled { color: var(--text-dim); border-color: var(--line); }
  .sp-aside .profile-actions .btn-primary { background: var(--accent); color: var(--on-accent); border: 0; font-weight: 600; }
</style>
