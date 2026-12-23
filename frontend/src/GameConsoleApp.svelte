<script lang="ts">
  /**
   * The game console window.
   *
   * Lines are pulled from the backend's session buffer (`console_snapshot`,
   * "everything after sequence N") rather than pushed one event per line, so
   * a window that opens late (or is reopened mid-game) still shows the whole
   * session, and a noisy game costs one IPC round trip per ~80 ms instead of
   * one per line. Rows are a fixed height and only the visible slice is in
   * the DOM, so 20,000 buffered lines scroll as cheaply as 20.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { save } from '@tauri-apps/plugin-dialog'
  import { onDestroy, onMount, tick } from 'svelte'

  type Level = 'error' | 'warn' | 'info' | 'debug' | 'launcher'
  type Status = 'idle' | 'starting' | 'running' | 'exited' | 'failed'

  interface Entry {
    seq: number
    time: string
    text: string
    level: Level
    stream: string
  }

  interface Snapshot {
    session: number
    title: string
    edition: string
    status: Status
    message: string | null
    pid: number | null
    exit_code: number | null
    log_dir: string | null
    lines: { seq: number; ts: number; stream: string; line: string }[]
    more: boolean
    first_seq: number
  }

  const ROW = 20
  const OVERSCAN = 12
  /** In wrap mode rows have no fixed height, so only the newest slice renders. */
  const WRAP_LIMIT = 600

  // The buffer itself is deliberately not reactive: proxying tens of
  // thousands of rows is what made the old console stutter. `rev` is bumped
  // once per batch and is the only thing the derived views depend on.
  let buf: Entry[] = []
  let rev = $state(0)

  let session = 0
  let lastSeq = 0
  let title = $state('Game console')
  let edition = $state('')
  let status = $state<Status>('idle')
  let message = $state<string | null>(null)
  let pid = $state<number | null>(null)
  let exitCode = $state<number | null>(null)
  let logDir = $state<string | null>(null)

  function loadPref<T>(key: string, fallback: T): T {
    try {
      const raw = localStorage.getItem('glacier.console.' + key)
      return raw === null ? fallback : (JSON.parse(raw) as T)
    } catch {
      return fallback
    }
  }
  function savePref(key: string, value: unknown) {
    try {
      localStorage.setItem('glacier.console.' + key, JSON.stringify(value))
    } catch {
      /* storage unavailable: the choice just doesn't persist */
    }
  }

  let follow = $state(true)
  let wrap = $state(loadPref('wrap', false))
  let autoClose = $state(loadPref('autoClose', false))
  let levels = $state<Record<Exclude<Level, 'launcher'>, boolean>>(
    loadPref('levels', { error: true, warn: true, info: true, debug: false }),
  )
  let queryInput = $state('')
  let query = $state('')
  let clearedBefore = $state(0)
  let note = $state('')
  let sharing = $state(false)
  let confirmingStop = $state(false)
  let closeIn = $state<number | null>(null)

  let logEl = $state<HTMLDivElement>()
  let searchEl = $state<HTMLInputElement>()
  let scrollTop = $state(0)
  let viewH = $state(400)

  const LEVEL_META: { id: Exclude<Level, 'launcher'>; label: string }[] = [
    { id: 'error', label: 'Errors' },
    { id: 'warn', label: 'Warnings' },
    { id: 'info', label: 'Info' },
    { id: 'debug', label: 'Debug' },
  ]

  const JAVA_LEVEL = /\[(?:[^\]\/]*\/)?(FATAL|ERROR|WARN|WARNING|INFO|DEBUG|TRACE)\]/
  const BEDROCK_LEVEL = /\[(error|warning|inform|info|verbose|debug)\]/i
  const CONTINUATION = /^(\s+at |\s+\.\.\. \d+ more|Caused by: |\s{2,}\S)/
  const CRASH = /(#@!@# Game crashed|Exception in thread "main"|A fatal error has been detected|---- Minecraft Crash Report ----|java\.lang\.OutOfMemoryError)/

  let prevLevel: Level = 'info'
  let crashSeen = $state(false)

  function classify(stream: string, text: string): Level {
    if (stream === 'info') return 'launcher'
    if (stream === 'warn') return 'warn'
    if (stream === 'error') return 'error'
    const j = JAVA_LEVEL.exec(text)
    if (j) {
      const l = j[1]
      return l === 'FATAL' || l === 'ERROR' ? 'error' : l.startsWith('WARN') ? 'warn' : l === 'INFO' ? 'info' : 'debug'
    }
    const b = BEDROCK_LEVEL.exec(text)
    if (b) {
      const l = b[1].toLowerCase()
      return l === 'error' ? 'error' : l === 'warning' ? 'warn' : l === 'verbose' || l === 'debug' ? 'debug' : 'info'
    }
    // A stack-trace line belongs to whatever was logged just above it.
    if (CONTINUATION.test(text)) return prevLevel === 'launcher' ? 'info' : prevLevel
    if (/\bException\b|\bError:/.test(text)) return 'error'
    return 'info'
  }

  function fmtTime(ms: number): string {
    const d = new Date(ms)
    const p = (n: number) => String(n).padStart(2, '0')
    return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`
  }

  const counts = $state({ error: 0, warn: 0, info: 0, debug: 0 })

  function resetBuffer() {
    buf = []
    lastSeq = 0
    clearedBefore = 0
    prevLevel = 'info'
    crashSeen = false
    counts.error = counts.warn = counts.info = counts.debug = 0
  }

  let pulling = false
  let pullAgain = false

  async function pull() {
    if (pulling) {
      pullAgain = true
      return
    }
    pulling = true
    try {
      for (;;) {
        const snap = await invoke<Snapshot>('console_snapshot', { session, after: lastSeq })
        if (snap.session !== session) {
          session = snap.session
          resetBuffer()
          follow = true
          cancelAutoClose()
          confirmingStop = false
          note = ''
        }
        for (const l of snap.lines) {
          const level = classify(l.stream, l.line)
          prevLevel = level
          if (level !== 'launcher') counts[level]++
          if (!crashSeen && CRASH.test(l.line)) crashSeen = true
          buf.push({ seq: l.seq, time: fmtTime(l.ts), text: l.line, level, stream: l.stream })
          lastSeq = l.seq
        }
        // Mirror the backend's cap so memory stays bounded on long sessions.
        if (buf.length > 20000) buf.splice(0, buf.length - 20000)

        const wasRunning = status === 'starting' || status === 'running'
        title = snap.title || 'Game console'
        edition = snap.edition
        status = snap.status
        message = snap.message
        pid = snap.pid
        exitCode = snap.exit_code
        logDir = snap.log_dir
        if (snap.lines.length) rev++
        if (wasRunning && (status === 'exited' || status === 'failed') && autoClose) {
          startAutoClose(status === 'exited' && !exitCode && !crashSeen ? 4 : 0)
        }
        if (status === 'running') cancelAutoClose()
        if (!snap.more && !pullAgain) break
        pullAgain = false
      }
    } catch (e) {
      note = 'Could not read the console: ' + String(e)
    } finally {
      pulling = false
    }
  }

  // --- derived views ---------------------------------------------------------

  const visible = $derived.by(() => {
    void rev
    const q = query.toLowerCase()
    const from = clearedBefore
    const out: Entry[] = []
    for (const e of buf) {
      if (e.seq <= from) continue
      if (e.level !== 'launcher' && !levels[e.level]) continue
      if (q && !e.text.toLowerCase().includes(q)) continue
      out.push(e)
    }
    return out
  })

  const windowed = $derived.by(() => {
    if (wrap) {
      const start = Math.max(0, visible.length - WRAP_LIMIT)
      return { start, rows: visible.slice(start), pad: 0 }
    }
    const start = Math.max(0, Math.floor(scrollTop / ROW) - OVERSCAN)
    const end = Math.min(visible.length, Math.ceil((scrollTop + viewH) / ROW) + OVERSCAN)
    return { start, rows: visible.slice(start, end), pad: start * ROW }
  })

  const hiddenCount = $derived.by(() => {
    void rev
    let n = 0
    for (const e of buf) if (e.seq > clearedBefore) n++
    return n - visible.length
  })

  /** Splits a line around the search matches so they can be marked without @html. */
  function parts(text: string, q: string): { t: string; hit: boolean }[] {
    if (!q) return [{ t: text, hit: false }]
    const out: { t: string; hit: boolean }[] = []
    const lower = text.toLowerCase()
    const needle = q.toLowerCase()
    let i = 0
    for (;;) {
      const j = lower.indexOf(needle, i)
      if (j < 0) break
      if (j > i) out.push({ t: text.slice(i, j), hit: false })
      out.push({ t: text.slice(j, j + needle.length), hit: true })
      i = j + needle.length
    }
    if (i < text.length) out.push({ t: text.slice(i), hit: false })
    return out
  }

  // --- follow / scrolling ----------------------------------------------------

  // Only real input (wheel, pointer, keys) may pause following. Scroll events
  // caused by our own "stick to bottom" must never be mistaken for the user.
  let userInputUntil = 0
  function markUserInput() {
    userInputUntil = performance.now() + 400
  }

  let scrollRaf = 0
  function onScroll() {
    if (scrollRaf) return
    scrollRaf = requestAnimationFrame(() => {
      scrollRaf = 0
      if (!logEl) return
      scrollTop = logEl.scrollTop
      const atBottom = logEl.scrollHeight - logEl.scrollTop - logEl.clientHeight < ROW * 2
      if (atBottom) follow = true
      else if (performance.now() < userInputUntil) follow = false
    })
  }

  function toBottom() {
    if (logEl) logEl.scrollTop = logEl.scrollHeight
  }

  $effect(() => {
    void visible.length
    void wrap
    if (follow) void tick().then(toBottom)
  })

  function resumeFollow() {
    follow = true
    toBottom()
  }

  let resizeObs: ResizeObserver | undefined
  $effect(() => {
    if (!logEl) return
    resizeObs?.disconnect()
    resizeObs = new ResizeObserver(() => {
      if (!logEl) return
      viewH = logEl.clientHeight
      if (follow) toBottom()
    })
    resizeObs.observe(logEl)
  })

  // --- search ----------------------------------------------------------------

  let queryTimer: ReturnType<typeof setTimeout> | undefined
  function onQueryInput() {
    clearTimeout(queryTimer)
    queryTimer = setTimeout(() => (query = queryInput.trim()), 140)
  }
  function clearQuery() {
    queryInput = ''
    query = ''
    searchEl?.focus()
  }

  // --- actions ---------------------------------------------------------------

  function flash(text: string) {
    note = text
    setTimeout(() => {
      if (note === text) note = ''
    }, 4000)
  }

  function textOf(rows: Entry[]): string {
    return rows.map((l) => `[${l.time}] ${l.text}`).join('\n')
  }

  function toggleLevel(id: Exclude<Level, 'launcher'>) {
    levels[id] = !levels[id]
    savePref('levels', $state.snapshot(levels))
  }

  function toggleWrap() {
    wrap = !wrap
    savePref('wrap', wrap)
  }

  function toggleAutoClose() {
    autoClose = !autoClose
    savePref('autoClose', autoClose)
    if (!autoClose) cancelAutoClose()
  }

  function clearView() {
    clearedBefore = lastSeq
    counts.error = counts.warn = counts.info = counts.debug = 0
    follow = true
  }

  async function copyLog() {
    try {
      await navigator.clipboard.writeText(textOf(visible))
      flash(`Copied ${visible.length.toLocaleString()} lines`)
    } catch (e) {
      flash('Copy failed: ' + String(e))
    }
  }

  async function saveLog() {
    const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19)
    const path = await save({
      defaultPath: `minecraft-${edition || 'game'}-${stamp}.log`,
      filters: [{ name: 'Log files', extensions: ['log', 'txt'] }],
    })
    if (!path) return
    try {
      await invoke('save_console_log', { path, content: textOf(buf) })
      flash('Saved ' + path.split(/[\\/]/).pop())
    } catch (e) {
      flash('Save failed: ' + String(e))
    }
  }

  async function shareLog() {
    if (buf.length === 0) {
      flash('Nothing to upload yet')
      return
    }
    sharing = true
    try {
      const url = await invoke<string>('upload_console_log_to_mclogs', { content: textOf(buf) })
      await navigator.clipboard.writeText(url)
      flash('Uploaded. Link copied: ' + url)
    } catch (e) {
      flash('Upload failed: ' + String(e))
    } finally {
      sharing = false
    }
  }

  async function openLogDir() {
    if (!logDir) return
    try {
      await invoke('open_folder', { path: logDir })
    } catch (e) {
      flash(String(e))
    }
  }

  async function stopGame() {
    confirmingStop = false
    try {
      await invoke('console_stop_game')
      flash('Stopping the game…')
    } catch (e) {
      flash('Stop failed: ' + String(e))
    }
  }

  let closeTimer: ReturnType<typeof setInterval> | undefined
  function cancelAutoClose() {
    clearInterval(closeTimer)
    closeTimer = undefined
    closeIn = null
  }
  function startAutoClose(seconds: number) {
    cancelAutoClose()
    // A crash or failed launch is exactly when the log must stay readable.
    if (seconds <= 0) return
    closeIn = seconds
    closeTimer = setInterval(() => {
      if (closeIn === null) return
      closeIn -= 1
      if (closeIn <= 0) {
        cancelAutoClose()
        void getCurrentWindow().close()
      }
    }, 1000)
  }

  function onKey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
      e.preventDefault()
      searchEl?.focus()
      searchEl?.select()
    } else if (e.key === 'Escape') {
      if (confirmingStop) confirmingStop = false
      else if (queryInput) clearQuery()
    } else if (e.key === 'End' && document.activeElement !== searchEl) {
      resumeFollow()
    }
  }

  // --- lifecycle -------------------------------------------------------------

  let unlisten: (() => void) | undefined
  let safety: ReturnType<typeof setInterval> | undefined
  let disposed = false

  onMount(() => {
    void invoke<{ AccentColor?: string }>('get_settings')
      .then((s) => {
        if (s?.AccentColor && /^#[0-9a-f]{6}$/i.test(s.AccentColor)) {
          document.documentElement.style.setProperty('--accent', s.AccentColor)
        }
      })
      .catch(() => {})
    void getCurrentWindow()
      .listen('game-console://dirty', () => void pull())
      .then((fn) => {
        if (disposed) fn()
        else unlisten = fn
      })
    void pull()
    // Events are a nudge, not the source of truth: if one is ever missed the
    // window still catches up within a second while a game is live.
    safety = setInterval(() => {
      if (status === 'starting' || status === 'running') void pull()
    }, 1000)
  })

  onDestroy(() => {
    disposed = true
    unlisten?.()
    clearInterval(safety)
    cancelAutoClose()
    resizeObs?.disconnect()
  })

  const live = $derived(status === 'starting' || status === 'running')
  const statusLabel = $derived(
    status === 'starting'
      ? 'Starting…'
      : status === 'running'
        ? 'Running'
        : status === 'failed'
          ? 'Launch failed'
          : status === 'exited'
            ? exitCode
              ? `Exited with code ${exitCode}`
              : 'Exited'
            : 'No game running',
  )
  const crashed = $derived(status === 'failed' || (status === 'exited' && (!!exitCode || crashSeen)))
</script>

<svelte:window onkeydown={onKey} onmousedown={() => closeIn !== null && cancelAutoClose()} />

<div class="console">
  <header class="titlebar" data-tauri-drag-region ondblclick={() => void getCurrentWindow().toggleMaximize()}>
    <img class="logo" src="/images/icon.svg" alt="" data-tauri-drag-region />
    <span class="title" data-tauri-drag-region>{title}</span>
    <span class="sub" data-tauri-drag-region>
      {statusLabel}{#if pid !== null && live} · PID {pid}{/if}
    </span>
    <div class="spacer" data-tauri-drag-region></div>
    <button type="button" class="wc" onclick={() => void getCurrentWindow().minimize()} aria-label="Minimize" title="Minimize">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12h14" /></svg>
    </button>
    <button type="button" class="wc" onclick={() => void getCurrentWindow().toggleMaximize()} aria-label="Maximize" title="Maximize">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="5" y="5" width="14" height="14" rx="2" /></svg>
    </button>
    <button type="button" class="wc" onclick={() => void getCurrentWindow().close()} aria-label="Close window" title="Close window">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
    </button>
  </header>

  <div class="toolbar" role="toolbar" aria-label="Console tools">
    <label class="search">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
      <input
        bind:this={searchEl}
        bind:value={queryInput}
        oninput={onQueryInput}
        type="text"
        aria-label="Filter lines"
        placeholder="Filter lines"
        spellcheck="false"
        autocomplete="off"
      />
      {#if queryInput}
        <button type="button" class="search-clear" onclick={clearQuery} aria-label="Clear filter">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
        </button>
      {:else}
        <kbd>Ctrl F</kbd>
      {/if}
    </label>

    <div class="chips" role="group" aria-label="Log levels">
      {#each LEVEL_META as l (l.id)}
        <button type="button" class="chip chip-{l.id}" class:on={levels[l.id]} aria-pressed={levels[l.id]} onclick={() => toggleLevel(l.id)}>
          <span class="chip-dot"></span>{l.label}<span class="chip-n">{counts[l.id].toLocaleString()}</span>
        </button>
      {/each}
    </div>

    <div class="spacer"></div>

    <button type="button" class="tbtn" class:on={wrap} onclick={toggleWrap} title="Wrap long lines" aria-label="Wrap long lines" aria-pressed={wrap}>
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h18M3 12h14a3 3 0 0 1 0 6h-4M3 18h6" /><path d="M15 15l-3 3 3 3" /></svg>Wrap
    </button>
    {#if logDir}
      <button type="button" class="tbtn" onclick={openLogDir} title="Open the logs folder" aria-label="Open the logs folder">
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" /></svg>Folder
      </button>
    {/if}
    <button type="button" class="tbtn" onclick={shareLog} disabled={sharing} title="Upload to mclo.gs and copy the link" aria-label="Upload to mclo.gs and copy the link">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 16V4M7 9l5-5 5 5M5 20h14" /></svg>{sharing ? 'Uploading' : 'Upload'}
    </button>
    <button type="button" class="tbtn" onclick={copyLog} title="Copy the lines shown" aria-label="Copy the lines shown">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2" /><path d="M5 15V5a2 2 0 0 1 2-2h10" /></svg>Copy
    </button>
    <button type="button" class="tbtn" onclick={clearView} title="Clear the view" aria-label="Clear the view">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h18M8 6V4h8v2M6 6l1 14h10l1-14" /></svg>Clear
    </button>
    {#if live}
      {#if confirmingStop}
        <button type="button" class="tbtn danger solid" onclick={stopGame}>Stop game</button>
        <button type="button" class="tbtn" onclick={() => (confirmingStop = false)}>Cancel</button>
      {:else}
        <button type="button" class="tbtn danger" onclick={() => (confirmingStop = true)} title="Force-close the game">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="6" y="6" width="12" height="12" rx="2" /></svg>Stop
        </button>
      {/if}
    {/if}
    <button type="button" class="tbtn primary" onclick={saveLog} title="Save the full log to a file" aria-label="Save the full log to a file">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 3h11l3 3v13a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM7 3v5h8V3M7 21v-7h10v7" /></svg>Save as text
    </button>
  </div>

  {#if crashed}
    <div class="banner">
      <i class="fa-solid fa-triangle-exclamation"></i>
      <span>
        {status === 'failed' ? (message ?? 'The game could not be started.') : 'The game closed unexpectedly.'}
        The errors are highlighted below.
      </span>
      <button type="button" class="tbtn" onclick={shareLog} disabled={sharing}>Upload log</button>
    </div>
  {/if}

  <div
    class="log"
    class:wrap
    bind:this={logEl}
    onscroll={onScroll}
    onwheel={markUserInput}
    onpointerdown={markUserInput}
    onkeydown={markUserInput}
    role="log"
    aria-live="off"
    tabindex="0"
  >
    {#if visible.length === 0}
      <div class="empty">
        {#if hiddenCount > 0}
          <i class="fa-solid fa-filter"></i>
          <strong>No lines match</strong>
          <span>{hiddenCount.toLocaleString()} lines are hidden by the filter or the level chips.</span>
        {:else if live}
          <i class="fa-solid fa-terminal"></i>
          <strong>Waiting for output</strong>
          <span>Lines appear here as the game writes them.</span>
        {:else}
          <i class="fa-solid fa-terminal"></i>
          <strong>Nothing to show</strong>
          <span>Launch the game from Glacier Launcher and its output shows up here.</span>
        {/if}
      </div>
    {:else if wrap}
      {#if windowed.start > 0}
        <div class="trimmed">Showing the newest {WRAP_LIMIT} lines. Turn off wrapping to scroll all {visible.length.toLocaleString()}.</div>
      {/if}
      {#each windowed.rows as l (l.seq)}
        <div class="row lv-{l.level}">
          <span class="ts">{l.time}</span><span class="lvl">{l.level === 'launcher' ? 'app' : l.level}</span><span class="tx">{#each parts(l.text, query) as p}{#if p.hit}<mark>{p.t}</mark>{:else}{p.t}{/if}{/each}</span>
        </div>
      {/each}
    {:else}
      <div class="sizer" style="height:{visible.length * ROW}px">
        <div class="slice" style="transform:translateY({windowed.pad}px)">
          {#each windowed.rows as l (l.seq)}
            <div class="row lv-{l.level}">
              <span class="ts">{l.time}</span><span class="lvl">{l.level === 'launcher' ? 'app' : l.level}</span><span class="tx">{#each parts(l.text, query) as p}{#if p.hit}<mark>{p.t}</mark>{:else}{p.t}{/if}{/each}</span>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  </div>

  {#if !follow && visible.length > 0}
    <button type="button" class="jump" onclick={resumeFollow}>
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M6 13l6 6 6-6" /></svg>Jump to latest
    </button>
  {/if}

  <footer class="foot">
    <span class="foot-main">
      {#if closeIn !== null}
        Closing in {closeIn}s. Click anywhere to keep this window open.
      {:else if note}
        {note}
      {:else}
        {visible.length.toLocaleString()} {visible.length === 1 ? 'line' : 'lines'}{#if hiddenCount > 0} · {hiddenCount.toLocaleString()} hidden by level{/if}
      {/if}
    </span>
    <button type="button" class="follow" onclick={() => (follow ? (follow = false) : resumeFollow())} title={follow ? 'Following new output. Click to pause.' : 'Paused. Click to follow new output (End).'}>
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{#if follow}<path d="M12 5v14M6 13l6 6 6-6" />{:else}<path d="M8 5v14M16 5v14" />{/if}</svg>{follow ? 'Following new output' : 'Paused'}
    </button>
    <div class="spacer"></div>
    <label class="auto">
      <input type="checkbox" checked={autoClose} onchange={toggleAutoClose} />
      Close when the game exits
    </label>
  </footer>
</div>

<style>
  :global(:root) {
    --accent: var(--accent);
    --bg: var(--bg);
    --bg-panel: var(--bg-panel);
    --bg-inset: var(--bg-inset);
    --line: var(--line-strong);
    --text: var(--text);
    --text-dim: var(--text-dim);
    --red: var(--red);
    --green: var(--green);
    --orange: var(--orange);
    --font-body: 'Plus Jakarta Sans', 'Segoe UI', system-ui, sans-serif;
    --font-mono: ui-monospace, 'Cascadia Mono', Consolas, monospace;
  }

  :global(html),
  :global(body),
  :global(#root) {
    margin: 0;
    height: 100%;
    background: var(--bg);
    overflow: hidden;
  }

  .console {
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-panel);
    color: var(--text);
    font-family: var(--font-body);
    font-size: 13px;
  }

  .titlebar {
    height: 40px;
    flex: none;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 4px 0 16px;
    background: var(--bg-inset);
    border-bottom: 1px solid var(--line);
    user-select: none;
  }
  .logo {
    width: 18px;
    height: 18px;
    flex: none;
  }
  .title {
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .sub {
    font-size: 12px;
    color: var(--text-dim);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .spacer {
    flex: 1;
  }
  .wc {
    width: 40px;
    height: 32px;
    flex: none;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background-color 0.12s ease;
  }
  .wc:hover {
    background: var(--line-strong);
  }
  .wc:last-child:hover {
    background: var(--red);
    color: #fff;
  }

  .toolbar {
    height: 64px;
    flex: none;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 16px;
    background: var(--bg-panel);
    border-bottom: 1px solid var(--line);
    user-select: none;
    overflow: hidden;
  }

  .search {
    position: relative;
    width: 280px;
    height: 36px;
    flex: none;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 8px 0 12px;
    border-radius: 10px;
    background: var(--bg-inset);
    border: 1px solid var(--line);
    color: var(--text-dim);
  }
  .search:focus-within {
    border-color: var(--accent);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--text);
    font: 400 13px var(--font-body);
  }
  .search input::placeholder {
    color: var(--text-dim);
  }
  .search kbd {
    font: 500 11px var(--font-mono);
    color: var(--text-dim);
    border: 1px solid var(--line);
    border-radius: 4px;
    padding: 1px 5px;
  }
  .search-clear {
    display: flex;
    border: 0;
    background: none;
    color: var(--text-dim);
    cursor: pointer;
    padding: 2px;
  }
  .search-clear:hover {
    color: var(--text);
  }

  .chips {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-left: 8px;
  }
  .chip {
    --c: var(--text-dim);
    height: 32px;
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: transparent;
    color: var(--text-dim);
    font: 500 12px var(--font-body);
    cursor: pointer;
    transition: background-color 0.12s ease;
  }
  .chip.on {
    background: var(--bg-raised);
    border-color: var(--line);
    color: var(--text);
  }
  .chip:hover {
    background: var(--bg-item);
  }
  .chip.on:hover {
    background: var(--bg-raised);
  }
  .chip-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--c);
  }
  .chip-n {
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .chip-error {
    --c: var(--red);
  }
  .chip-warn {
    --c: var(--orange);
  }
  .chip-info {
    --c: var(--text-dim);
  }
  .chip-debug {
    --c: #5f667e;
  }

  .tbtn {
    height: 36px;
    flex: none;
    box-sizing: border-box;
    padding: 0 12px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: transparent;
    color: var(--text-muted);
    font: 500 12px var(--font-body);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
    cursor: pointer;
    transition: background-color 0.12s ease;
  }
  .tbtn:hover:not(:disabled) {
    background: var(--line);
  }
  .tbtn.on {
    background: var(--bg-raised);
    color: var(--text);
  }
  .tbtn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .tbtn.danger {
    color: #ff9c9c;
  }
  .tbtn.danger.solid {
    background: var(--red);
    border-color: var(--red);
    color: #fff;
  }
  .tbtn.primary {
    padding: 0 14px;
    border: 0;
    background: var(--accent);
    color: var(--bg);
    font-weight: 600;
  }
  .tbtn.primary:hover:not(:disabled) {
    background: color-mix(in srgb, var(--accent) 88%, #fff);
  }
  .tbtn:focus-visible,
  .chip:focus-visible,
  .jump:focus-visible,
  .wc:focus-visible,
  .follow:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  .banner {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 16px;
    background: color-mix(in srgb, var(--red) 14%, var(--bg));
    border-bottom: 1px solid color-mix(in srgb, var(--red) 35%, transparent);
    color: #ffc9c9;
    flex-shrink: 0;
  }
  .banner span {
    flex: 1;
    min-width: 0;
  }
  .banner .tbtn {
    height: 28px;
  }

  .log {
    flex: 1;
    min-height: 0;
    overflow: auto;
    box-sizing: border-box;
    background: var(--bg);
    font-family: var(--font-mono);
    font-size: 12px;
    line-height: 20px;
    font-variant-numeric: tabular-nums;
    outline: none;
    contain: strict;
  }

  .log::-webkit-scrollbar {
    width: 10px;
    height: 10px;
  }
  .log::-webkit-scrollbar-track,
  .log::-webkit-scrollbar-corner {
    background: transparent;
  }
  .log::-webkit-scrollbar-thumb {
    background: var(--bg-item-hover);
    border-radius: 5px;
    border: 2px solid var(--bg);
  }
  .log::-webkit-scrollbar-thumb:hover {
    background: var(--bg-item-hover);
  }

  .sizer {
    position: relative;
    min-width: max-content;
    padding: 8px 0;
    box-sizing: content-box;
  }
  .log.wrap {
    padding: 8px 0;
  }
  .slice {
    will-change: transform;
  }

  .row {
    display: grid;
    grid-template-columns: 64px 44px minmax(0, 1fr);
    gap: 12px;
    align-items: center;
    height: 20px;
    padding: 0 16px;
    white-space: nowrap;
    overflow: hidden;
    color: var(--text-muted);
  }
  .log.wrap .row {
    height: auto;
    min-height: 20px;
    align-items: start;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    overflow: visible;
  }
  .row:hover {
    background: var(--bg-item);
  }
  .ts {
    color: var(--text-dim);
    user-select: none;
  }
  .lvl {
    font-family: var(--font-body);
    font-size: 11px;
    font-weight: 600;
    color: var(--text-dim);
    user-select: none;
  }
  .tx {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: inherit;
  }
  .lv-error {
    background: rgba(240, 71, 71, 0.08);
  }
  .lv-error .lvl {
    color: var(--danger-text);
  }
  .lv-error .tx {
    color: #ffb4b4;
  }
  .lv-warn .lvl {
    color: var(--warn-text);
  }
  .lv-warn .tx {
    color: #ffd28a;
  }
  .lv-debug .tx {
    color: var(--text-dim);
  }
  .lv-launcher .lvl,
  .lv-launcher .tx {
    color: color-mix(in srgb, var(--accent) 70%, #fff);
  }
  mark {
    background: color-mix(in srgb, var(--orange) 45%, transparent);
    color: #fff;
    border-radius: 2px;
  }

  .empty {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    color: var(--text-dim);
    font-family: var(--font-body);
    text-align: center;
    padding: 0 24px;
  }
  .empty i {
    font-size: 22px;
    opacity: 0.5;
    margin-bottom: 4px;
  }
  .empty strong {
    color: var(--text);
    font-size: 13px;
  }

  .trimmed {
    padding: 6px 16px;
    color: var(--text-dim);
    font-family: var(--font-body);
    border-bottom: 1px dashed var(--line);
  }

  .jump {
    position: absolute;
    left: 50%;
    bottom: 48px;
    transform: translateX(-50%);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 14px;
    border: none;
    border-radius: 999px;
    background: var(--accent);
    color: var(--bg);
    font: 600 12px var(--font-body);
    cursor: pointer;
  }

  .foot {
    height: 36px;
    flex: none;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 0 16px;
    background: var(--bg-inset);
    border-top: 1px solid var(--line);
    color: var(--text-dim);
    font-size: 12px;
    user-select: none;
  }
  .foot-main {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .follow {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: none;
    white-space: nowrap;
    border: 0;
    padding: 0;
    background: none;
    color: var(--text-dim);
    font: inherit;
    cursor: pointer;
  }
  .follow:hover {
    color: var(--text);
  }

  .auto {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text-muted);
    white-space: nowrap;
    cursor: pointer;
    flex: none;
  }
  .auto input {
    width: 14px;
    height: 14px;
    margin: 0;
    accent-color: var(--accent);
  }

</style>
