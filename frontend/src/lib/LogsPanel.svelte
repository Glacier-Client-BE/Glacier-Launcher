<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { invoke } from '@tauri-apps/api/core'
  import PanelHeader from './components/PanelHeader.svelte'
  import Spinner from './components/Spinner.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'

  // Ported from Components/LogsPanel.razor + Services/LogService.cs.
  // `instanceId` (Phase 4, optional) enables the "Live" tail toggle below —
  // without it (e.g. the flat Versions-tab log view) the panel is
  // file-browsing only, same as before.
  let {
    instanceDir,
    instanceId,
    edition = 'java',
    geminiApiKey = '',
    onBack,
    embedded = false,
  }: {
    instanceDir: string
    instanceId?: string
    /** Bedrock keeps its logs outside the instance folder (content log,
     *  client logs), so the panel asks the backend where they are. */
    edition?: 'java' | 'bedrock' | 'horizon'
    geminiApiKey?: string
    onBack?: () => void
    embedded?: boolean
  } = $props()

  import type { JavaInstance } from './settings'
  import { onMount } from 'svelte'
  let instances = $state<JavaInstance[]>([])
  let dirOverride = $state('')
  /** Horizon's game folder; the backend knows it, not the caller. */
  let horizonDir = $state('')
  const dir = $derived(dirOverride || (edition === 'horizon' ? horizonDir : instanceDir))
  const showPicker = $derived(!embedded && edition === 'java' && instances.length > 1)
  onMount(() => {
    if (!embedded && edition === 'java') {
      invoke<JavaInstance[]>('list_java_instances').then((r) => (instances = r)).catch(() => {})
    }
  })
  function pickInstance(e: Event) {
    dirOverride = (e.currentTarget as HTMLSelectElement).value
    openFile = null
    openText = ''
    void load()
  }

  type LogFile = { name: string; path: string; size: number; modified_at: string; is_crash: boolean }

  let files = $state<LogFile[]>([])
  let loading = $state(true)
  let error = $state('')

  let openFile = $state<LogFile | null>(null)
  let openText = $state('')
  let openLoading = $state(false)
  let shareUrl = $state('')
  let sharing = $state(false)
  let aiExplanation = $state('')
  let aiExplaining = $state(false)
  let aiError = $state('')

  // QOL: "Export logs for support" - one zip with launcher version, redacted
  // settings, and the newest logs, instead of a bug report needing three
  // separate things gathered by hand.
  let exportingSupport = $state(false)
  let exportedSupportPath = $state('')
  async function exportSupportBundle() {
    if (exportingSupport) return
    exportingSupport = true
    exportedSupportPath = ''
    try {
      const path = await invoke<string>('export_support_bundle', { instanceDir: dir, maxLogs: 5 })
      exportedSupportPath = path
      await invoke('open_folder', { path: path.replace(/[\\/][^\\/]*$/, '') })
    } catch (e) {
      error = String(e)
    } finally {
      exportingSupport = false
    }
  }

  /** Maps a log line to a token-coloured level class (color + word, no icon). */
  function lineLevel(line: string): string {
    if (/\b(FATAL|ERROR)\b|Exception|Caused by:/.test(line)) return 'lvl-error'
    if (/\bWARN(ING)?\b/.test(line)) return 'lvl-warn'
    if (/\b(DEBUG|TRACE)\b/.test(line)) return 'lvl-debug'
    return ''
  }

  const openLines = $derived(openText ? openText.split('\n') : [])

  function fmtSize(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
  }

  async function load() {
    loading = true
    error = ''
    try {
      if (edition === 'horizon' && !horizonDir) {
        const mods = await invoke<string>('horizon_content_folder', { kind: 'mod' })
        horizonDir = mods.replace(/[\\/][^\\/]+[\\/]?$/, '')
      }
      const extraDirs = edition === 'bedrock' ? await invoke<string[]>('bedrock_log_dirs').catch(() => []) : []
      files = await invoke<LogFile[]>('list_logs', { instanceDir: dir, extraDirs })
      // The list is newest first. Open that one, unless the user already picked a log while loading.
      if (!openFile && files.length > 0) void openLog(files[0])
    } catch (e) {
      error = String(e)
    } finally {
      loading = false
    }
  }

  async function openLog(f: LogFile) {
    openFile = f
    openText = ''
    shareUrl = ''
    aiExplanation = ''
    aiError = ''
    openLoading = true
    try {
      openText = await invoke<string>('read_log', { path: f.path })
      // `list_logs` only flags a crash by directory (crash-reports/); a
      // regular .log can still contain an uncaught exception, so re-check
      // the actual content once it's loaded and upgrade the row's icon.
      if (!f.is_crash && (await invoke<boolean>('log_looks_like_crash', { text: openText }))) {
        f.is_crash = true
        files = files
      }
    } catch (e) {
      openText = `Could not read log: ${e}`
    } finally {
      openLoading = false
    }
  }

  async function share() {
    if (!openText || sharing) return
    sharing = true
    shareUrl = ''
    try {
      shareUrl = await invoke<string>('share_log', { content: openText })
    } catch (e) {
      error = String(e)
    } finally {
      sharing = false
    }
  }

  async function explainWithAi() {
    if (!openText || aiExplaining) return
    aiExplaining = true
    aiError = ''
    aiExplanation = ''
    try {
      aiExplanation = await invoke<string>('explain_crash_log', {
        apiKey: geminiApiKey,
        logText: openText,
      })
    } catch (e) {
      aiError = String(e)
    } finally {
      aiExplaining = false
    }
  }

  load()

  /** The console window keeps the whole current session buffered (both
   *  editions), so "live" output opens there instead of a second, weaker
   *  tail inside this panel. */
  async function openConsole() {
    try {
      await invoke('open_game_console')
    } catch (e) {
      error = String(e)
    }
  }

  function fmtWhen(secs: string): string {
    const t0 = Number(secs) * 1000
    if (!t0) return ''
    const mins = Math.round((Date.now() - t0) / 60000)
    if (mins < 1) return 'just now'
    if (mins < 60) return `${mins}m ago`
    if (mins < 60 * 24) return `${Math.round(mins / 60)}h ago`
    if (mins < 60 * 24 * 14) return `${Math.round(mins / 1440)}d ago`
    return new Date(t0).toLocaleDateString()
  }
</script>

{#snippet consoleIcon()}
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 17l6-6-6-6M12 19h8"/></svg>
{/snippet}

{#snippet refreshIcon()}
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-2.64-6.36L21 8M21 3v5h-5"/></svg>
{/snippet}

{#snippet exportIcon()}
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 3h8l4 4v14H6zM14 3v4h4M10 11h2M10 15h2M10 19h2"/></svg>
{/snippet}

{#if !embedded}

<PanelHeader title={t('panel.logs')} {onBack}>
    {#snippet extraActions()}
      {#if showPicker}
        <select class="logs-inst-select" aria-label="Instance" value={dir} onchange={pickInstance}>
          {#each instances as inst (inst.id)}<option value={inst.directory}>{inst.name}</option>{/each}
        </select>
      {/if}
      <button type="button" class="logs-icon-btn" onclick={openConsole} data-tooltip="Open the live game console" aria-label="Open the live game console">
        {@render consoleIcon()}
      </button>
      <button type="button" class="logs-icon-btn {loading ? 'spinning' : ''}" onclick={load} data-tooltip={t('tt.refresh')} aria-label={t('tt.refresh')}>
        {@render refreshIcon()}
      </button>
      <button
        type="button"
        class="logs-icon-btn {exportingSupport ? 'spinning' : ''}"
        onclick={exportSupportBundle}
        disabled={exportingSupport}
        data-tooltip={t('tt.exportLogsSupport')}
        aria-label={t('tt.exportLogsSupport')}
      >
        {@render exportIcon()}
      </button>
    {/snippet}
  </PanelHeader>
{:else}
  <div class="panel-body-inline-actions">
    <button type="button" class="logs-icon-btn" onclick={openConsole} data-tooltip="Open the live game console" aria-label="Open the live game console">
      {@render consoleIcon()}
    </button>
    <button type="button" class="logs-icon-btn {loading ? 'spinning' : ''}" onclick={load} data-tooltip={t('tt.refresh')} aria-label={t('tt.refresh')}>
      {@render refreshIcon()}
    </button>
    <button
      type="button"
      class="logs-icon-btn {exportingSupport ? 'spinning' : ''}"
      onclick={exportSupportBundle}
      disabled={exportingSupport}
      data-tooltip={t('tt.exportLogsSupport')}
      aria-label={t('tt.exportLogsSupport')}
    >
      {@render exportIcon()}
    </button>
  </div>
{/if}

<div class="panel-body logs-body" class:standalone={!embedded}>
  {#if loading}
    <ListSkeleton rows={4} />
  {:else if error}
    <div class="logs-load-error">
      <span class="error-text">{error}</span>
      <button type="button" class="btn-sm" onclick={load}>{t('common.retry')}</button>
    </div>
  {:else if files.length === 0}
    <div class="logs-empty">
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 3h8l4 4v14H6zM9 12h6M9 16h6"/></svg>
      <span>{t('empty.noLogsFound')}</span>
      <small>
        {edition === 'bedrock'
          ? 'Bedrock only writes a log when Settings > Creator > "Enable Content Log File" is turned on in the game.'
          : t('empty.playSessionOrTriggerCrashGenerate')}
      </small>
    </div>
  {:else}
    <div class="logs-split">
      <div class="logs-side">
        <span class="logs-count">{files.length} {files.length === 1 ? 'file' : 'files'}</span>
        <div class="logs-file-list">
          {#each files as f (f.path)}
            <button type="button" class="logs-file {openFile?.path === f.path ? 'active' : ''}" aria-pressed={openFile?.path === f.path} onclick={() => openLog(f)}>
              <span class="logs-file-icon {f.is_crash ? 'crash' : ''}">
                {#if f.is_crash}
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="10" r="7"/><path d="M9 17v4M15 17v4M9 10h.01M15 10h.01"/></svg>
                {:else}
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 3h8l4 4v14H6zM9 12h6M9 16h6"/></svg>
                {/if}
              </span>
              <span class="logs-file-main">
                <span class="logs-file-name" title={f.name}>{f.name}</span>
                <span class="logs-file-meta">{fmtWhen(f.modified_at)} · {fmtSize(f.size)}</span>
              </span>
              {#if f.is_crash}<span class="logs-crash-tag"><span class="logs-crash-dot"></span>Crash</span>{/if}
            </button>
          {/each}
        </div>
      </div>

      <section class="logs-viewer" aria-label={openFile ? openFile.name : 'Log viewer'}>
        {#if !openFile}
          <div class="logs-viewer-empty">Pick a log to view it.</div>
        {:else}
          <div class="logs-toolbar">
            <span class="logs-open-icon {openFile.is_crash ? 'crash' : ''}" aria-hidden="true">
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M6 3h8l4 4v14H6zM9 12h6M9 16h6"/></svg>
            </span>
            <span class="logs-open-name" title={openFile.name}>{openFile.name}</span>
            {#if openFile.is_crash}
              <button
                type="button"
                class="logs-btn logs-btn-primary"
                disabled={aiExplaining || openLoading || !geminiApiKey.trim()}
                onclick={explainWithAi}
                data-tooltip={geminiApiKey.trim()
                  ? undefined
                  : 'Add your own Gemini API key in Settings → System → AI to use this'}
              >
                {#if aiExplaining}
                  <Spinner size={12} />
                {/if}
                Explain with AI
              </button>
            {/if}
            <button type="button" class="logs-btn" disabled={sharing || openLoading} onclick={share}>
              {#if sharing}
                <Spinner size={12} />
              {/if}
              Share
            </button>
          </div>
          {#if shareUrl}
            <div class="logs-share-url">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/></svg>
              <a href={shareUrl} target="_blank" rel="noreferrer" title={shareUrl}>{shareUrl}</a>
            </div>
          {/if}
          {#if aiError}
            <span class="error-text logs-inline-error">
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v4M12 17h.01"/></svg>
              {aiError}
            </span>
          {/if}
          {#if aiExplanation}
            <div class="logs-ai-notice">
              <span class="logs-ai-dot" aria-hidden="true"></span>
              <span>{aiExplanation}</span>
            </div>
          {/if}
          {#if openLoading}
            <ListSkeleton rows={2} />
          {:else}
            <div class="logs-view">{#each openLines as ln, i (i)}<span class="log-line {lineLevel(ln)}">{ln}</span>{'\n'}{/each}</div>
          {/if}
        {/if}
      </section>
    </div>
  {/if}
</div>

<style>
  .logs-body {
    display: flex;
    flex-direction: column;
    padding: 16px 24px;
  }
  .logs-inst-select {
    height: 36px;
    padding: 0 12px;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: var(--bg-panel);
    color: var(--text);
    font: inherit;
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
    max-width: 220px;
  }
  .logs-icon-btn {
    width: 36px;
    height: 36px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: var(--bg-panel);
    color: var(--text-muted);
    cursor: pointer;
  }
  .logs-icon-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .logs-icon-btn:focus-visible,
  .logs-file:focus-visible,
  .logs-btn:focus-visible,
  .logs-share-url a:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .logs-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 32px 16px;
    color: var(--text-dim);
    text-align: center;
  }
  .logs-empty small {
    font-size: 12px;
  }
  .logs-load-error {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .logs-split {
    display: grid;
    grid-template-columns: 340px minmax(0, 1fr);
    gap: 16px;
    align-items: stretch;
    min-height: 0;
  }
  @media (max-width: 860px) {
    .logs-split {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .logs-side {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .logs-count {
    font-size: 12px;
    color: var(--text-dim);
    padding: 0 4px;
    font-variant-numeric: tabular-nums;
  }
  .logs-file-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .logs-file {
    height: 56px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 12px;
    border-radius: 12px;
    border: 0;
    background: transparent;
    color: var(--text);
    font-family: inherit;
    text-align: left;
    cursor: pointer;
    min-width: 0;
  }
  .logs-file:hover {
    background: var(--bg-item-hover);
  }
  .logs-file.active {
    background: var(--bg-raised);
  }
  .logs-file-icon {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    flex: none;
    background: var(--bg-raised);
    color: var(--text-muted);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .logs-file-icon.crash {
    color: var(--danger-text);
  }
  .logs-file-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .logs-file-name,
  .logs-open-name {
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .logs-file-meta {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .logs-crash-tag {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--danger-text);
    flex: none;
  }
  .logs-crash-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--red);
  }

  .logs-viewer {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  /* Standalone panel only: log body sits on a darker well with mono 12px
     lines, matching the Logs mockup. Embedded tabs keep their current look. */
  .logs-body.standalone {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  /* Side by side at every window size; the list and the log scroll on their own. */
  .logs-body.standalone .logs-split {
    flex: 1;
    min-height: 0;
    grid-template-columns: clamp(220px, 34%, 340px) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
  }
  .logs-body.standalone .logs-side { overflow-y: auto; }
  .logs-body.standalone .logs-viewer {
    height: 100%;
    min-height: 0;
  }
  .logs-body.standalone .logs-file-icon.crash {
    color: var(--text-muted);
  }
  .logs-body.standalone .logs-view {
    flex: 1;
    max-height: none;
    min-height: 0;
    overflow: auto;
    color: var(--text-muted);
    font-weight: 400;
    background: var(--bg-inset);
    border-radius: 12px;
    padding: 12px 16px;
    font-size: 12px;
    line-height: 1.6;
  }
  .logs-viewer-empty {
    padding: 32px 0;
    text-align: center;
    color: var(--text-dim);
    font-size: 13px;
  }
  .logs-toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .logs-toolbar .logs-open-name {
    flex: 1;
  }
  .logs-open-icon {
    width: 18px;
    height: 18px;
    flex: none;
    display: inline-flex;
    color: var(--text-muted);
  }
  .logs-open-icon.crash {
    color: var(--danger-text);
  }
  .logs-btn {
    height: 36px;
    padding: 0 14px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border-radius: 10px;
    background: transparent;
    border: 1px solid var(--line-strong);
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    flex: none;
  }
  .logs-btn:hover {
    background: var(--bg-item-hover);
  }
  .logs-btn-primary {
    background: var(--accent);
    border-color: transparent;
    color: var(--on-accent);
  }
  .logs-btn-primary:hover:not(:disabled) {
    background: var(--accent);
    filter: none;
    opacity: 0.9;
  }
  .logs-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .logs-share-url {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-size: 12px;
    color: var(--text-dim);
  }
  .logs-share-url a {
    display: block;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-muted);
  }
  .logs-inline-error {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }
  .logs-ai-notice {
    display: flex;
    gap: 12px;
    padding: 12px 16px;
    border-radius: 12px;
    background: var(--bg-raised);
    color: var(--text);
    font-size: 13px;
    line-height: 1.5;
    white-space: pre-wrap;
    text-wrap: pretty;
  }

  .logs-ai-dot {
    width: 6px;
    height: 6px;
    flex: none;
    margin-top: 7px;
    border-radius: 999px;
    background: var(--red);
  }

  .logs-view {
    font-family: ui-monospace, Consolas, 'Cascadia Mono', monospace;
    font-size: 12px;
    line-height: 1.6;
    font-variant-numeric: tabular-nums;
    scrollbar-gutter: stable;
    color: var(--text);
    background: var(--bg-inset);
    border-radius: 12px;
    padding: 12px 16px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: 60vh;
    overflow: auto;
  }
  .lvl-error { color: var(--danger-text); }
  .lvl-warn { color: var(--warn-text); }
  .lvl-debug { color: var(--text-dim); }
</style>
