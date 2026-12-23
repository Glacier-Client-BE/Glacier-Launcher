<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * Phase 5: import instances from an external launcher (MultiMC/Prism,
   * CurseForge app, ATLauncher, Modrinth App) into Glacier.
   *
   * Flow: detected-launcher list -> per-launcher instance list with
   * size/loader/mod-count badges and checkboxes -> a preview step (mod list
   * for the selected candidates) -> import with per-item progress (reusing
   * `InlineProgress`, same as the rest of the app).
   *
   * WEBVIEW2 CONSTRAINT: the "point me at a custom root" affordance below
   * uses the host's native picker (`@tauri-apps/plugin-dialog` `open`), the
   * same pattern as `ProfileView.svelte`'s instance-zip import - never an
   * HTML `<input type=file>` or a drop target.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { open } from '@tauri-apps/plugin-dialog'
  import PanelHeader from './components/PanelHeader.svelte'
  import InlineProgress from './components/InlineProgress.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import type { JavaInstance } from './settings'
  import { once, isBusy } from './ui/once'

  let {
    onBack,
    onToast,
    onImported,
  }: {
    onBack?: () => void
    onToast?: (message: string, kind?: string) => void
    onImported?: () => void
  } = $props()

  function toast(message: string, kind = 'info') {
    onToast?.(message, kind)
  }

  type SourceLauncher = 'multi_mc_or_prism' | 'curse_forge_app' | 'a_t_launcher' | 'modrinth_app'

  const LAUNCHER_LABELS: Record<SourceLauncher, string> = {
    multi_mc_or_prism: 'Prism Launcher',
    curse_forge_app: 'CurseForge app',
    a_t_launcher: 'ATLauncher',
    modrinth_app: 'Modrinth App',
  }

  type DetectedLauncher = { launcher: SourceLauncher; root_path: string }

  type ImportCandidate = {
    source_launcher: SourceLauncher
    name: string
    mc_version: string
    loader: string | null
    loader_version: string | null
    instance_path: string
    mod_count: number
    world_count: number
    size_bytes: number
    icon_path: string | null
  }

  type ImportOutcome = {
    name: string
    instance: JavaInstance | null
    error: string | null
  }

  type Step = 'detect' | 'list' | 'preview' | 'importing' | 'done'

  let step = $state<Step>('detect')
  let loading = $state(false)
  let detected = $state<DetectedLauncher[]>([])
  let activeLauncher = $state<DetectedLauncher | null>(null)
  let candidates = $state<ImportCandidate[]>([])
  let selected = $state<Set<number>>(new Set())
  let previewMods = $state<Record<number, string[]>>({})
  let outcomes = $state<ImportOutcome[]>([])

  function formatSize(bytes: number): string {
    if (bytes <= 0) return '0 MB'
    const mb = bytes / 1_048_576
    return mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${mb.toFixed(0)} MB`
  }

  async function runDetection() {
    loading = true
    try {
      detected = await invoke<DetectedLauncher[]>('detect_external_launchers')
      if (detected.length === 0) {
        toast('No other launchers were found under %APPDATA%. Use the folder button beside a launcher to choose its folder.', 'info')
      }
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      loading = false
    }
  }

  runDetection()

  /** WEBVIEW2 CONSTRAINT: native directory picker only. */
  async function pickCustomRoot(launcher: SourceLauncher) {
    // One native picker at a time: a double-click must not stack two dialogs.
    await once('import-pick', async () => {
      let dir: string | string[] | null = null
      try {
        dir = await open({ directory: true, title: `Select ${LAUNCHER_LABELS[launcher]} folder` })
      } catch (e) {
        toast(String(e), 'error')
        return
      }
      if (typeof dir !== 'string') return
      await openLauncher({ launcher, root_path: dir })
    })
  }

  function openLauncher(entry: DetectedLauncher) {
    return once('import-scan', async () => {
      activeLauncher = entry
      loading = true
      try {
        candidates = await invoke<ImportCandidate[]>('scan_launcher_instances', {
          launcher: entry.launcher,
          rootPath: entry.root_path,
        })
        selected = new Set(candidates.map((_, i) => i))
        step = 'list'
        if (candidates.length === 0) {
          toast('No instances found at that location.', 'info')
        }
      } catch (e) {
        toast(String(e), 'error')
      } finally {
        loading = false
      }
    })
  }

  function toggle(i: number) {
    const next = new Set(selected)
    if (next.has(i)) next.delete(i)
    else next.add(i)
    selected = next
  }

  function goToPreview() {
    return once('import-preview', async () => {
      loading = true
      try {
        const mods: Record<number, string[]> = {}
        for (const i of selected) {
          mods[i] = await invoke<string[]>('preview_import', { candidate: candidates[i] })
        }
        previewMods = mods
        step = 'preview'
      } catch (e) {
        toast(String(e), 'error')
      } finally {
        loading = false
      }
    })
  }

  function runImport() {
    return once('import-run', async () => {
      if (step !== 'preview' || selected.size === 0) return
      step = 'importing'
      outcomes = []
      const chosen = candidates.filter((_, i) => selected.has(i))
      try {
        outcomes = await invoke<ImportOutcome[]>('import_instances', { candidates: chosen })
      } catch (e) {
        toast(String(e), 'error')
        step = 'preview'
        return
      }
      step = 'done'
      const okCount = outcomes.filter((o) => o.instance).length
      if (okCount > 0) {
        toast(`Imported ${okCount} of ${outcomes.length} instance(s).`, okCount === outcomes.length ? 'success' : 'info')
        onImported?.()
      } else {
        toast('No instances were imported.', 'error')
      }
    })
  }

  function backToList() {
    step = 'list'
  }

  function startOver() {
    step = 'detect'
    activeLauncher = null
    candidates = []
    selected = new Set()
    outcomes = []
  }
</script>

{#snippet headerCount()}
  {#if detected.length > 0}<span class="imp-found">{detected.length} {detected.length === 1 ? 'launcher' : 'launchers'} found</span>{/if}
{/snippet}
<PanelHeader title={t('panel.importFromAnotherLauncher')} {onBack} extraActions={headerCount} />

<div class="panel-body">
  {#if step === 'detect' || step === 'list'}
  <div class="imp-layout">
    <section class="imp-side" aria-label="Launchers">
      <span class="imp-head">Launchers</span>
      {#if step === 'detect' && loading}
        <ListSkeleton rows={4} />
      {:else}
      {#each (['multi_mc_or_prism', 'curse_forge_app', 'a_t_launcher', 'modrinth_app'] as SourceLauncher[]) as kind (kind)}
        {@const found = detected.find((d) => d.launcher === kind)}
        <div class="instance-row" class:is-on={step === 'list' && activeLauncher?.launcher === kind}>
          <span class="row-grow" title={found ? found.root_path : undefined}>
            <span class="imp-launcher-name">{LAUNCHER_LABELS[kind]}</span>
            {#if found}<small class="path-ell">{found.root_path}</small>{:else}<small>Not found</small>{/if}
          </span>
          {#if found}
            <button class="btn-sm" disabled={isBusy('import-scan')} onclick={() => openLauncher(found)}>{t('x.scan')}</button>
          {/if}
          <button class="btn-sm btn-icon" onclick={() => pickCustomRoot(kind)} aria-label="Choose folder" title="Choose folder">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
          </button>
        </div>
      {/each}
      {/if}
    </section>
    <section class="imp-main" aria-label="Instances found">
      {#if step === 'detect'}
        <div class="empty-state"><span>Pick a launcher to list its instances.</span></div>
      {:else}
      <div class="imp-main-head">
        <span class="imp-head">{activeLauncher ? LAUNCHER_LABELS[activeLauncher.launcher] : ''}</span>
        {#if !loading}<span class="imp-count">{candidates.length} {candidates.length === 1 ? 'instance' : 'instances'}</span>{/if}
        <span class="row-grow"></span>
        {#if candidates.length > 0}<span class="imp-count">{selected.size} selected</span>{/if}
      </div>
    {#if loading}
      <ListSkeleton rows={3} />
    {:else if candidates.length === 0}
      <div class="empty-state">
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
        <span>{t('x.noInstancesFound')}</span>
        <button class="btn-sm" onclick={startOver}>Choose another launcher</button>
      </div>
    {:else}
      {#each candidates as c, i (c.instance_path)}
        <label class="instance-row">
          <input type="checkbox" checked={selected.has(i)} onchange={() => toggle(i)} />
          <span class="imp-chip" aria-hidden="true"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l9 5-9 5-9-5zM3 13l9 5 9-5"/></svg></span>
          <span class="row-grow" title={c.name}>
            <span class="row-name">{c.name}</span>
            <small>
              MC {c.mc_version || '?'}
              {#if c.loader}&middot; {c.loader}{c.loader_version ? ` ${c.loader_version}` : ''}{/if}
              &middot; {c.mod_count} mods &middot; {c.world_count} worlds
            </small>
          </span>
          <span class="imp-size">{formatSize(c.size_bytes)}</span>
        </label>
      {/each}
      <div class="import-foot">
        <span class="import-foot-hint">Nothing is copied until you import.</span>
        <span class="row-grow"></span>
        <button class="btn-sm btn-primary import-cta" disabled={selected.size === 0 || isBusy('import-preview')} onclick={goToPreview}>
          Preview {selected.size} instance(s)
        </button>
      </div>
    {/if}
      {/if}
    </section>
  </div>
  {:else if step === 'preview'}
    <div class="instance-row">
      <button class="btn-sm" onclick={backToList}><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M19 12H5M11 6l-6 6 6 6"/></svg> Back</button>
      <span class="row-grow"></span>
      <button class="btn-sm btn-primary" disabled={isBusy('import-run') || selected.size === 0} onclick={runImport}>Import {selected.size} instance(s)</button>
    </div>
    {#each candidates as c, i (c.instance_path)}
      {#if selected.has(i)}
        <div class="instance-row row-stack">
          <strong>{c.name}</strong>
          <small>{(previewMods[i] ?? []).length} mod file(s){#if (previewMods[i] ?? []).length > 0}: {(previewMods[i] ?? []).slice(0, 8).join(', ')}{(previewMods[i] ?? []).length > 8 ? '…' : ''}{/if}</small>
        </div>
      {/if}
    {/each}
  {:else if step === 'importing'}
    <p class="wizard-hint">Importing…</p>
    <InlineProgress progress={0.5} showSpinner={true} />
  {:else if step === 'done'}
    <p class="wizard-hint">{t('x.importFinished')}</p>
    {#each outcomes as o, oi (oi)}
      <div class="instance-row">
        <span class="row-grow">{o.name}</span>
        {#if o.instance}
          <span class="badge-ok"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg> Imported</span>
        {:else}
          <span class="badge-err" data-tooltip={o.error}><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg> Failed</span>
        {/if}
      </div>
    {/each}
    <div class="instance-row">
      <span class="row-grow"></span>
      <button class="btn-sm btn-primary" onclick={startOver}>{t('x.importMore')}</button>
    </div>
  {/if}
</div>

<style>
  /* Outcome markers after an import ran: were unstyled plain text before. */
  .badge-ok,
  .badge-err {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 8px;
    border-radius: 999px;
    font-size: 12px;
    line-height: 1.3;
    letter-spacing: 0.01em;
    font-variant-numeric: tabular-nums;
  }
  .badge-ok {
    color: var(--ok-text);
    background: var(--green-bg);
  }
  .badge-err {
    color: var(--danger-text);
    background: var(--red-bg);
  }

  /* Import rhythm: band gaps between stacked rows, row padding inside each
     row, hover on clickable (label) rows and buttons, dimmed disabled. */
  .panel-body {
    gap: var(--panel-band);
  }
  .instance-row {
    gap: var(--panel-band);
    padding: 0 12px;
    margin-top: 0;
    min-height: 64px;
    box-sizing: border-box;
    align-items: center;
    border-radius: 12px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  .instance-row strong {
    font-weight: 600;
  }
  .instance-row small {
    color: var(--text-dim);
  }
  .row-name {
    font-size: 14px;
    font-weight: 500;
    color: var(--text);
  }
  .instance-row:hover {
    background: var(--bg-item-hover);
  }
  .instance-row.row-stack {
    flex-direction: column;
    align-items: flex-start;
  }
  .row-grow {
    flex: 1;
    min-width: 0;
  }
  label.instance-row {
    cursor: pointer;
  }
  .instance-row button:not(.btn-primary):hover:not(:disabled) {
    background: var(--bg-item-hover);
  }
  .instance-row button:disabled,
  .instance-row input:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .instance-row button,
  .empty-state button {
    min-height: 32px;
    border-radius: 8px;
    cursor: pointer;
    transition: none;
  }
  .instance-row button:focus-visible,
  .empty-state button:focus-visible,
  label.instance-row:focus-within {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .instance-row small {
    overflow-wrap: anywhere;
    line-height: 1.4;
    text-wrap: pretty;
    font-variant-numeric: tabular-nums;
  }
  .path-ell,
  .row-name {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .import-foot {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: auto;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .import-foot-hint {
    font-size: 12px;
    color: var(--text-dim);
  }
  .import-foot .import-cta {
    height: 40px;
    padding: 0 18px;
    border-radius: 10px;
    font: 600 14px var(--font-body);
    background: var(--accent);
    color: var(--on-accent);
    border: 0;
  }
  .instance-row .btn-icon {
    width: 32px;
    padding: 0;
    flex: none;
    background: transparent;
    color: var(--text-dim);
  }
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 32px 16px;
    color: var(--text-dim);
  }
  .imp-layout {
    flex: 1;
    display: grid;
    grid-template-columns: 296px minmax(0, 1fr);
    gap: 20px;
    align-items: stretch;
  }
  .imp-main {
    height: 100%;
  }
  .imp-main .instance-row small {
    color: #8f9fe0;
  }
  .imp-main .row-name {
    font-size: 15px;
  }
  .imp-launcher-name {
    display: block;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .imp-main .instance-row {
    min-height: 64px;
  }
  .imp-chip {
    width: 32px;
    height: 32px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: 9px;
    background: var(--bg-raised);
    color: var(--text-muted);
  }
  .imp-size {
    flex: none;
    font-size: 13px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .imp-side .path-ell {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .imp-side,
  .imp-main {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
  }
  .imp-main {
    gap: 4px;
  }
  .imp-head {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-muted);
    padding: 0 4px 4px;
  }
  .imp-main-head {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 36px;
    padding: 0 4px;
    margin-bottom: 8px;
  }
  .imp-main-head .imp-head {
    padding: 0;
  }
  .imp-found {
    font-size: 12px;
    color: var(--text-dim);
    padding: 0 8px;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .imp-count {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .instance-row.is-on {
    background: var(--bg-raised);
    border-color: var(--accent);
  }
  @media (max-width: 900px) {
    .imp-layout {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
