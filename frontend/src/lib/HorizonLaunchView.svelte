<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { onMount, onDestroy } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import { createHorizonRunState } from './horizon/runState.svelte'
  import './horizon/horizon.css'

  /**
   * Horizon's Launch options panel, laid out like the Settings panel: grouped
   * rows that save on their own when a field loses focus, and Horizon's
   * console below them.
   */
  let {
    onBack,
    onNavigate,
    onToast = () => {},
  }: {
    onBack?: () => void
    onNavigate?: (view: string) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  const run = createHorizonRunState()
  onMount(() => {
    void run.start()
  })
  onDestroy(() => run.destroy())

  type LaunchOptionsValue = { pre_launch: string; wrapper: string; env: string }

  let launch = $state<LaunchOptionsValue>({ pre_launch: '', wrapper: '', env: '' })
  /** What was last saved, so a field that didn't change isn't written again. */
  let saved = $state<LaunchOptionsValue>({ pre_launch: '', wrapper: '', env: '' })
  let launchError = $state('')
  let saving = $state(false)

  async function loadLaunch() {
    try {
      launch = await invoke<LaunchOptionsValue>('horizon_get_launch_options')
      saved = { ...launch }
      launchError = ''
    } catch (e) {
      launchError = String(e)
    }
  }

  /** Saves when a field loses focus, like every other setting. */
  async function save() {
    if (saving) return
    if (launch.pre_launch === saved.pre_launch && launch.wrapper === saved.wrapper && launch.env === saved.env) return
    saving = true
    try {
      await invoke('horizon_set_launch_options', { options: { ...launch } })
      saved = { ...launch }
      launchError = ''
      onToast('Launch options saved', 'success')
    } catch (e) {
      launchError = String(e)
    } finally {
      saving = false
    }
  }

  let consoleLines = $state<string[]>([])
  let consoleError = $state('')

  async function loadConsole() {
    try {
      consoleLines = await invoke<string[]>('get_instance_log_buffer', { instanceId: 'horizon' })
      consoleError = ''
    } catch (e) {
      consoleError = String(e)
    }
  }

  // While Horizon runs, the console follows its output.
  $effect(() => {
    if (!run.running) return
    const timer = setInterval(loadConsole, 2000)
    return () => clearInterval(timer)
  })

  async function copyConsole() {
    try {
      await navigator.clipboard.writeText(consoleLines.join('\n'))
      onToast('Console copied', 'success')
    } catch (e) {
      onToast(String(e), 'error')
    }
  }

  void loadLaunch()
  void loadConsole()
</script>

{#snippet headerActions()}
  <button
    type="button"
    class="panel-icon-btn"
    disabled={consoleLines.length === 0}
    onclick={copyConsole}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip="Copy console"
    aria-label="Copy console"
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2" /><path d="M5 15V5a2 2 0 0 1 2-2h10" /></svg>
  </button>
  <button
    type="button"
    class="panel-icon-btn"
    onclick={loadConsole}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip={t('tt.refresh')}
    aria-label={t('tt.refresh')}
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" /></svg>
  </button>
{/snippet}

<PanelHeader subtitle="Horizon" title="Launch options" {onBack} extraActions={headerActions} />

<SubTabs strip="horizon-play" active="launch" onNavigate={(k) => onNavigate?.(k)} />

<div class="panel-body horizon-view">
  {#if run.loaded && !run.installed}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 17l6-6-6-6M12 19h8" /></svg>
      <span>Horizon isn't installed</span>
      <small>Install it from Versions to set its launch options.</small>
      <button type="button" class="btn-sm" onclick={() => onNavigate?.('versions')}>
        Open Versions
      </button>
    </div>
  {:else}
    <div class="settings-section">
      <span class="panel-section-label">{t('horizon.launchOptions')}</span>
      <div class="setting-row">
        <div class="setting-meta">
          <span class="setting-label">Pre-launch command</span>
          <span class="setting-hint">Runs first. Horizon starts only if it succeeds.</span>
        </div>
        <input
          class="setting-input horizon-wide"
          aria-label="Pre-launch command"
          bind:value={launch.pre_launch}
          placeholder="e.g. echo starting"
          disabled={run.running}
          onblur={save}
          onkeydown={(e) => e.stopPropagation()}
        />
      </div>
      <div class="setting-row">
        <div class="setting-meta">
          <span class="setting-label">Wrapper</span>
          <span class="setting-hint">Runs the game through another program, such as <code>nice -n 5</code>.</span>
        </div>
        <input
          class="setting-input horizon-wide"
          aria-label="Wrapper"
          bind:value={launch.wrapper}
          placeholder="e.g. nice -n 5"
          disabled={run.running}
          onblur={save}
          onkeydown={(e) => e.stopPropagation()}
        />
      </div>
      <div class="setting-row">
        <div class="setting-meta">
          <span class="setting-label">Environment variables</span>
          <span class="setting-hint">One NAME=value per line.</span>
        </div>
        <textarea
          class="setting-input horizon-wide"
          aria-label="Environment variables"
          rows="3"
          bind:value={launch.env}
          placeholder="MESA_DEBUG=1"
          disabled={run.running}
          onblur={save}
          onkeydown={(e) => e.stopPropagation()}
        ></textarea>
      </div>
      {#if launchError}
        <span class="setting-hint is-error"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v5M12 18v.01" /></svg> {launchError}</span>
      {:else}
        <span class="setting-hint">Changes save when you leave a field. Close Horizon to change its launch options.</span>
      {/if}
    </div>

    <div class="settings-section">
      <div class="console-head">
        <span class="panel-section-label">{t('horizon.console')}</span>
        {#if run.running}<span class="console-live">Live, Horizon is running</span>{/if}
      </div>
      {#if consoleError}
        <span class="setting-hint is-error"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v5M12 18v.01" /></svg> {consoleError}</span>
      {/if}
      <pre class="horizon-console">{consoleLines.length ? consoleLines.join('\n') : 'Nothing yet. Start Horizon to see its output.'}</pre>
    </div>
  {/if}
</div>

<style>
  .horizon-view {
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding: 20px 24px;
    background: var(--bg);
    color: var(--text);
  }
  .horizon-view .settings-section {
    display: flex;
    flex-direction: column;
    gap: 0;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .horizon-view .panel-section-label {
    padding: 16px 20px 8px;
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text-dim);
  }
  .horizon-view .setting-row {
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    gap: 20px;
    align-items: center;
    padding: 12px 20px;
    border-top: 1px solid var(--line);
  }
  .horizon-view .setting-meta {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .horizon-view .setting-label {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .horizon-view .setting-hint {
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-dim);
    padding: 0 20px 12px;
  }
  .horizon-view .setting-meta .setting-hint {
    padding: 0;
  }
  .horizon-view .setting-row .setting-input.horizon-wide {
    width: 100%;
  }
  .horizon-view .console-head {
    display: flex;
    align-items: center;
    gap: 12px;
    padding-right: 20px;
  }
  .horizon-view .console-head .panel-section-label {
    flex: 1;
  }
  .horizon-view .console-live {
    font-size: 12px;
    color: var(--text-dim);
  }
  .horizon-view .setting-hint.is-error {
    color: var(--danger-text);
  }
  .horizon-view .settings-section > .setting-hint:last-child {
    border-top: 1px solid var(--line);
    padding-top: 12px;
  }
  .horizon-view .setting-input {
    width: 100%;
    box-sizing: border-box;
    height: 40px;
    padding: 0 12px;
    border-radius: 10px;
    background: var(--bg-inset);
    border: 1px solid var(--line-strong);
    color: var(--text);
    font-family: 'JetBrains Mono', Consolas, monospace;
    font-size: 13px;
    outline: none;
  }
  .horizon-view textarea.setting-input {
    height: auto;
    padding: 8px 12px;
  }
  .horizon-view .setting-input:focus {
    border-color: var(--accent);
  }
  .horizon-view .horizon-console {
    margin: 0;
    padding: 12px 20px 16px;
    min-height: 220px;
    overflow: auto;
    background: var(--bg-inset);
    border-top: 1px solid var(--line);
    color: var(--text-muted);
    font-family: 'JetBrains Mono', Consolas, monospace;
    font-size: 12px;
    line-height: 1.6;
    white-space: pre;
    font-variant-numeric: tabular-nums;
  }
</style>
