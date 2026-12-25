<script lang="ts">
  import { dialogFocus } from './ui/dialogFocus'
  import { t } from './i18nStore.svelte'
  /**
   * "New instance" dialog. Three short steps — Game (Minecraft version +
   * mod loader), Details (name, group, colour, memory, performance preset)
   * and Review — each with a working default, so Enter-Enter-Enter makes a
   * playable instance.
   *
   * Nothing is downloaded while you click through: the instance is created
   * instantly, the loader (if any) is installed as part of Create with live
   * progress, and the game files themselves are fetched the first time you
   * press Play (the launch pipeline installs whatever is missing).
   */
  import { invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { onDestroy, onMount, untrack } from 'svelte'
  import type { JavaInstance, JavaVersion, InstanceSettings, JvmPreset } from './settings'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import Spinner from './components/Spinner.svelte'
  import { INSTANCE_ACCENTS, LOADERS, instanceInitials, loaderMeta, type LoaderId } from './javaInstances'

  let {
    defaultMaxRamMb = 4096,
    onDone,
    onCancel,
    onToast,
  }: {
    /** The launcher-wide memory default, used as the slider's start value. */
    defaultMaxRamMb?: number
    /** Called with the newly created instance once the wizard finishes. */
    onDone?: (instance: JavaInstance) => void
    onCancel?: () => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  function toast(message: string, kind = 'info') {
    onToast?.(message, kind)
  }

  type StepId = 'game' | 'details' | 'review'
  const STEPS: { id: StepId; label: string }[] = [
    { id: 'game', label: 'Game' },
    { id: 'details', label: 'Details' },
    { id: 'review', label: 'Review' },
  ]
  let stepIndex = $state(0)
  const step = $derived(STEPS[stepIndex].id)

  // -- step 1: game ---------------------------------------------------------
  let versions = $state<JavaVersion[]>([])
  let versionsLoading = $state(true)
  let versionsError = $state('')
  let versionFilter = $state<'release' | 'snapshot' | 'all'>('release')
  let versionQuery = $state('')
  let selectedVersionId = $state('')
  /** How many filtered versions are rendered; grows by 100 per "Show more". */
  let versionLimit = $state(100)

  $effect(() => {
    void `${versionFilter}|${versionQuery}`
    untrack(() => {
      versionLimit = 100
    })
  })

  const filteredVersions = $derived.by(() => {
    const needle = versionQuery.trim().toLowerCase()
    return versions.filter(
      (v) =>
        (versionFilter === 'all' || v.type === versionFilter) && (!needle || v.id.toLowerCase().includes(needle)),
    )
  })

  async function loadVersions() {
    versionsLoading = true
    versionsError = ''
    try {
      versions = await invoke<JavaVersion[]>('list_java_versions')
      if (!selectedVersionId) {
        selectedVersionId = versions.find((v) => v.type === 'release')?.id ?? versions[0]?.id ?? ''
      }
    } catch (e) {
      versionsError = String(e)
    } finally {
      versionsLoading = false
    }
  }

  let selectedLoader = $state<LoaderId>('vanilla')
  /** Loader builds for the selected game version: `null` = still checking,
   *  `[]` = that loader has no build for it. */
  let loaderVersions = $state<Record<string, string[] | null>>({})

  $effect(() => {
    const mc = selectedVersionId
    untrack(() => {
      loaderVersions = {}
      if (!mc) return
      for (const l of LOADERS) {
        if (l.id === 'vanilla') continue
        invoke<string[]>('list_loader_versions', { loader: l.id, mcVersion: mc })
          .catch(() => [] as string[])
          .then((list) => {
            if (selectedVersionId !== mc) return
            loaderVersions = { ...loaderVersions, [l.id]: list }
            // The loader picked for the previous version may not exist here.
            if (selectedLoader === l.id && list.length === 0) selectedLoader = 'vanilla'
          })
      }
    })
  })

  // -- step 2: details ------------------------------------------------------
  let customName = $state<string | null>(null)
  const defaultName = $derived(
    selectedVersionId
      ? `${selectedLoader === 'vanilla' ? 'Minecraft' : loaderMeta(selectedLoader).label} ${selectedVersionId}`
      : 'New Instance',
  )
  const instanceName = $derived(customName ?? defaultName)
  let instanceGroup = $state('')
  let accentColor = $state(INSTANCE_ACCENTS[0])

  let customMemory = $state(false)
  let maxRamMb = $state(untrack(() => Math.min(16384, Math.max(1024, defaultMaxRamMb))))
  const fmtGb = (mb: number) => `${(mb / 1024).toFixed(mb % 1024 === 0 ? 0 : 1)} GB`

  let jvmPresets = $state<JvmPreset[]>([])
  let preset = $state('vanilla')

  let unlisten: UnlistenFn | undefined
  let disposed = false
  onMount(() => {
    void loadVersions()
    invoke<JvmPreset[]>('list_jvm_presets')
      .then((p) => {
        jvmPresets = p
        if (!p.some((x) => x.id === preset)) preset = p[0]?.id ?? ''
      })
      .catch(() => {})
    listen<{ instance_id: string; message: string }>('loader-install-progress', (e) => {
      if (creating) createStatus = e.payload.message
    }).then((fn) => {
      if (disposed) fn()
      else unlisten = fn
    })
  })
  onDestroy(() => {
    disposed = true
    unlisten?.()
  })

  function canAdvance(): boolean {
    if (step === 'game') return !!selectedVersionId
    if (step === 'details') return instanceName.trim().length > 0
    return true
  }
  function next() {
    if (canAdvance() && stepIndex < STEPS.length - 1) stepIndex += 1
  }
  function back() {
    if (stepIndex > 0) stepIndex -= 1
    else onCancel?.()
  }

  let creating = $state(false)
  let createStatus = $state('')

  async function create() {
    if (creating) return
    creating = true
    createStatus = 'Creating instance…'
    try {
      let instance = await invoke<JavaInstance>('create_java_instance_from_template', {
        name: instanceName.trim(),
        versionId: selectedVersionId,
        template: preset || null,
      })

      if (customMemory) {
        const settings: InstanceSettings = { memory: [Math.min(1024, maxRamMb), maxRamMb] }
        await invoke('set_instance_settings', { id: instance.id, settings })
      }
      if (instanceGroup.trim()) {
        await invoke('set_instance_group', { id: instance.id, group: instanceGroup.trim() })
      }
      await invoke('set_java_instance_accent_color', { id: instance.id, color: accentColor })

      if (selectedLoader !== 'vanilla') {
        const label = loaderMeta(selectedLoader).label
        try {
          // Forge/NeoForge run their installer against the vanilla client,
          // so that has to exist first; Fabric/Quilt only write a profile.
          if (selectedLoader === 'forge' || selectedLoader === 'neoforge') {
            const version = versions.find((v) => v.id === selectedVersionId)
            if (version && !version.is_installed) {
              createStatus = `Downloading Minecraft ${selectedVersionId}…`
              await invoke('install_java_version', { version })
            }
          }
          createStatus = `Installing ${label}…`
          await invoke('install_loader', { instanceId: instance.id, loader: selectedLoader, version: null })
        } catch (e) {
          // The instance itself is fine — say so, rather than failing the
          // whole wizard and leaving a half-explained instance behind.
          toast(`Created the instance, but ${label} didn't install: ${e}. Retry from the instance's Settings.`, 'warning')
        }
      }

      const all = await invoke<JavaInstance[]>('list_java_instances').catch(() => [] as JavaInstance[])
      instance = all.find((i) => i.id === instance.id) ?? instance
      onDone?.(instance)
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      creating = false
      createStatus = ''
    }
  }
</script>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && !creating) onCancel?.() }} />

<div class="wizard-overlay" role="presentation" onclick={(e) => { if (e.target === e.currentTarget && !creating) onCancel?.() }}>
  <div
    class="wizard-card"
    role="dialog"
    aria-modal="true"
    aria-label={t('x.newInstance')}
    tabindex="-1"
    use:dialogFocus
    onkeydown={(e) => {
      // Enter in a text field advances (or creates on the last step).
      if (e.key !== 'Enter' || creating) return
      if (!(e.target instanceof HTMLInputElement) || e.target.type === 'range') return
      e.preventDefault()
      if (step === 'review') void create()
      else next()
    }}
  >
    <div class="wizard-head">
      <span class="wizard-head-icon" aria-hidden="true"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l9 5-9 5-9-5zM3 13l9 5 9-5"/></svg></span>
      <div class="wizard-title">
        <h2>{t('x.newInstance')}</h2>
        <span class="wizard-eyebrow">Step {stepIndex + 1} of {STEPS.length} · {STEPS[stepIndex].label}</span>
      </div>
      <button class="panel-icon-btn" onclick={onCancel} disabled={creating} aria-label={t('tt.closeWizard')}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
      </button>
    </div>

    <div class="wizard-progress" aria-hidden="true">
      {#each STEPS as s, i (s.id)}
        <span class="wizard-progress-step" class:current={i === stepIndex} class:done={i <= stepIndex}>
          <span class="wizard-progress-seg" class:done={i <= stepIndex}></span>
          <span class="wizard-progress-label">{#if i < stepIndex}<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="margin-right:6px;vertical-align:-1px"><path d="M5 12l5 5 9-10"/></svg>{/if}{s.label}</span>
        </span>
      {/each}
    </div>

    <div class="wizard-body">
      {#if step === 'game'}
        <div class="wizard-block">
          <span class="wizard-label">Minecraft version</span>
          <div class="wizard-version-tools">
            <label class="lib-search">
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>
              <input bind:value={versionQuery} placeholder="Search versions" aria-label="Search versions" onkeydown={(e) => { if (e.key !== 'Enter' && e.key !== 'Escape') e.stopPropagation() }} />
            </label>
            <div class="wizard-seg" role="group" aria-label="Version type">
              {#each [['release', 'Releases'], ['snapshot', 'Snapshots'], ['all', 'All']] as [id, label] (id)}
                <button type="button" class:active={versionFilter === id} aria-pressed={versionFilter === id} onclick={() => (versionFilter = id as typeof versionFilter)}>{label}</button>
              {/each}
            </div>
          </div>
          {#if versionsLoading}
            <ListSkeleton rows={3} />
          {:else if versionsError && versions.length === 0}
            <div class="inst-note is-warn">
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3L2 20h20L12 3z"/><path d="M12 10v4M12 17v.5"/></svg>
              <span>Couldn't load the version list. {versionsError}</span>
              <button type="button" class="btn-sm" onclick={loadVersions}>{t('common.retry')}</button>
            </div>
          {:else if filteredVersions.length === 0}
            <div class="empty-state">
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>
              <span>{t('empty.noResultsFound')}</span>
              <small>Try a different search or version type.</small>
            </div>
          {:else}
            <div class="wizard-version-grid">
              {#each filteredVersions.slice(0, versionLimit) as v (v.id)}
                <button
                  type="button"
                  class="wizard-version"
                  class:active={selectedVersionId === v.id}
                  aria-pressed={selectedVersionId === v.id}
                  onclick={() => (selectedVersionId = v.id)}
                >
                  <span class="wizard-version-id">{v.id}</span>
                  {#if v.is_installed}
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" role="img" aria-label="Installed" data-tooltip="Already installed"><path d="M5 12l5 5 9-10"/></svg>
                  {/if}
                </button>
              {/each}
            </div>
            {#if filteredVersions.length > versionLimit}
              <button type="button" class="btn-sm" onclick={() => (versionLimit += 100)}>
                Show more ({filteredVersions.length - versionLimit} left)
              </button>
            {/if}
          {/if}
        </div>

        <div class="wizard-block">
          <span class="wizard-label">Mod loader</span>
          <div class="loader-tiles">
            {#each LOADERS as l (l.id)}
              {@const list = l.id === 'vanilla' ? ['-'] : loaderVersions[l.id]}
              {@const unsupported = Array.isArray(list) && list.length === 0}
              <button
                type="button"
                class="loader-tile loader-{l.id}"
                class:active={selectedLoader === l.id}
                aria-pressed={selectedLoader === l.id}
                disabled={!selectedVersionId || unsupported || list == null}
                data-tooltip={unsupported ? `No ${l.label} build for Minecraft ${selectedVersionId}` : l.blurb}
                onclick={() => (selectedLoader = l.id)}
              >
                <span class="loader-tile-icon"><img src={l.img} alt="" /></span>
                <span class="loader-tile-name">{l.label}</span>
                <span class="loader-tile-sub">
                  {#if l.id === 'vanilla'}No mods{:else if list == null}Checking…{:else if unsupported}Not available{:else}Available{/if}
                </span>
              </button>
            {/each}
          </div>
        </div>
      {:else if step === 'details'}
        <div class="wizard-identity" style="--inst: {accentColor}">
          <span class="lib-icon" aria-hidden="true">{instanceInitials(instanceName || '?')}</span>
          <label class="lib-field">
            <span>{t('label.name')}</span>
            <input class="setting-input" value={instanceName} maxlength="64" oninput={(e) => (customName = e.currentTarget.value)} />
          </label>
        </div>
        <div class="inst-field-grid">
          <label class="lib-field">
            <span>Group <em>optional</em></span>
            <input class="setting-input" bind:value={instanceGroup} maxlength="48" placeholder={t('ph.ungrouped')} />
          </label>
          <div class="lib-field">
            <span>Colour</span>
            <div class="inst-swatches">
              {#each INSTANCE_ACCENTS as c (c)}
                <button
                  type="button"
                  class="inst-swatch"
                  class:active={accentColor === c}
                  style="--c:{c}"
                  aria-label={`Colour ${c}`}
                  aria-pressed={accentColor === c}
                  onclick={() => (accentColor = c)}
                ></button>
              {/each}
            </div>
          </div>
        </div>

        <div class="wizard-block">
          <div class="inst-row">
            <span class="inst-row-text">
              <span class="inst-row-label">Custom memory</span>
              <span class="inst-row-hint">
                {customMemory ? 'This instance gets its own limit.' : `Uses the launcher default (${fmtGb(defaultMaxRamMb)}).`}
              </span>
            </span>
            <div
              class="toggle"
              class:on={customMemory}
              role="switch"
              aria-checked={customMemory}
              aria-label="Custom memory"
              tabindex="0"
              onclick={() => (customMemory = !customMemory)}
              onkeydown={(e) => { if (e.key === ' ') { e.preventDefault(); customMemory = !customMemory } }}
            ></div>
          </div>
          {#if customMemory}
            <div class="inst-range-row">
              <input
                type="range"
                class="inst-range"
                min="1024"
                max="16384"
                step="256"
                bind:value={maxRamMb}
                aria-label="Maximum memory"
                style="--fill:{((maxRamMb - 1024) / (16384 - 1024)) * 100}%"
              />
              <span class="inst-range-value">{fmtGb(maxRamMb)}</span>
            </div>
          {/if}
          {#if jvmPresets.length > 0}
            <label class="inst-row">
              <span class="inst-row-text">
                <span class="inst-row-label">Performance preset</span>
                <span class="inst-row-hint">{jvmPresets.find((p) => p.id === preset)?.description ?? ''}</span>
              </span>
              <select class="setting-select" bind:value={preset}>
                {#each jvmPresets as p (p.id)}
                  <option value={p.id}>{p.label}</option>
                {/each}
              </select>
            </label>
          {/if}
        </div>
      {:else}
        <div class="wizard-summary" style="--inst: {accentColor}">
          <span class="lib-icon" aria-hidden="true">{instanceInitials(instanceName)}</span>
          <span class="wizard-summary-text">
            <span class="wizard-summary-name" title={instanceName}>{instanceName}</span>
            <span class="lib-meta">
              <span class="lib-loader loader-{selectedLoader}">{loaderMeta(selectedLoader).label}</span>
              <span>{selectedVersionId}</span>
            </span>
          </span>
        </div>
        <div class="wizard-review">
          <div><strong>{t('label.group')}</strong><span>{instanceGroup.trim() || t('ph.ungrouped')}</span></div>
          <div><strong>Memory</strong><span>{customMemory ? fmtGb(maxRamMb) : `Launcher default (${fmtGb(defaultMaxRamMb)})`}</span></div>
          <div><strong>Performance preset</strong><span>{jvmPresets.find((p) => p.id === preset)?.label ?? 'None'}</span></div>
          <div>
            <strong>Game files</strong>
            <span>{versions.find((v) => v.id === selectedVersionId)?.is_installed ? 'Already installed' : 'Download on first Play'}</span>
          </div>
        </div>
      {/if}
    </div>

    <div class="wizard-footer">
      {#if creating}
        <span class="wizard-status"><Spinner size={12} /> {createStatus}</span>
      {:else}
        <button class="btn-sm" onclick={back}>{stepIndex === 0 ? t('common.cancel') : 'Back'}</button>
      {/if}
      <span class="wizard-footer-spacer"></span>
      {#if step === 'review'}
        <button class="btn-sm btn-primary" onclick={create} disabled={creating} aria-busy={creating}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg> Create instance
        </button>
      {:else}
        <button class="btn-sm btn-primary" onclick={next} disabled={!canAdvance()}>
          Next <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6"/></svg>
        </button>
      {/if}
    </div>
  </div>
</div>

<style>
  /* Unslop pass: neutral identity tiles, flat step labels, no colored glow. */
  .wizard-identity .lib-icon,
  .wizard-summary .lib-icon {
    background: var(--bg-raised);
    color: var(--text);
    box-shadow: none;
    font-weight: 600;
  }
  .wizard-eyebrow {
    font-variant-numeric: tabular-nums;
    text-transform: none;
    letter-spacing: 0;
    color: var(--text-dim);
  }
  .wizard-footer .btn-primary {
    background: var(--accent);
    color: var(--on-accent);
    border: 0;
    font-weight: 600;
    box-shadow: none;
  }
  .wizard-summary-text {
    min-width: 0;
  }
  .wizard-summary-name {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .wizard-head-icon { width: 40px; height: 40px; flex: none; border-radius: 12px; background: var(--bg-raised); color: var(--text-muted); display: flex; align-items: center; justify-content: center; }
  .wizard-head { align-items: center; gap: 12px; }
  .wizard-head .wizard-title { flex: 1; min-width: 0; }
  :global(.wizard-card.wizard-card) { width: min(600px, 92vw); border-radius: 20px; background: var(--bg-panel); border: 1px solid var(--line-strong); padding: 24px; }
  :global(.wizard-card.wizard-card) { gap: 20px; }
  .wizard-head { padding: 0; }
  .wizard-footer { padding: 0; gap: 8px; border-top: 0; }
  .wizard-progress { padding: 0; }
  .wizard-body { padding: 0; gap: 16px; }
  .wizard-progress-seg { width: 100%; flex: none; }
  .wizard-progress { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
  .wizard-progress-step { display: flex; flex-direction: column; gap: 8px; }
  .wizard-progress-seg { height: 4px; border-radius: 4px; background: var(--border-strong); display: block; }
  .wizard-progress-seg.done { background: var(--accent); }
  .wizard-progress-label { font-size: 12px; color: var(--text-dim); }
  .wizard-progress-step.done .wizard-progress-label { color: var(--text-muted); }
  .wizard-progress-step.current .wizard-progress-label { color: var(--text); font-weight: 600; }
  .wizard-body :global(.setting-input) { height: 40px; border-radius: 10px; background: var(--bg-inset); border: 1px solid var(--line-strong); }
  .wizard-body :global(.inst-row) { background: var(--bg-inset); border: 1px solid var(--line); border-radius: 12px; }
  .wizard-body :global(.setting-select) { background-color: var(--bg-raised); border: 1px solid var(--line-strong); border-radius: 10px; }
  .wizard-identity .lib-icon { width: 56px; height: 56px; border-radius: 16px; }
  .wizard-footer .btn-sm:not(.btn-primary) { background: transparent; border: 0; color: var(--text-muted); }
  .wizard-footer .btn-sm { height: 40px; border-radius: 10px; padding: 0 18px; }
</style>
