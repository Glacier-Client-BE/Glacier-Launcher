<script lang="ts">
  /**
   * Servers hosted with Horizon's `horizon-server`: create, start, stop, restart, state, players,
   * the address to copy, the console, the web panel, and Tailscale ("Friends over the internet").
   * Everything goes through the backend commands, which run `horizon-server` itself.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { onMount, untrack } from 'svelte'

  type PlayerInfo = { name: string; uuid: string; ping: number | null }
  type Server = {
    id: string
    name: string
    dir: string
    running: boolean
    phase: string
    uptimeSeconds: number | null
    crashes: number
    lastCrash: string | null
    tps: number | null
    mspt: number | null
    players: PlayerInfo[]
    maxPlayers: number | null
    ramBytes: number | null
    cpuPercent: number | null
    paused: boolean
    updateAvailable: string | null
    port: number | null
    gameMode: string | null
    difficulty: string | null
    onlineMode: boolean | null
    friendsOnly: boolean | null
    address: string | null
  }
  type ListResult = {
    installed: boolean
    installMessage: string | null
    programPath: string | null
    lanAddress: string | null
    servers: Server[]
  }
  type Tailscale = {
    installed: boolean
    state: 'missing' | 'off' | 'signedOut' | 'running'
    message: string
    authUrl: string | null
    host: string | null
    dnsName: string | null
    ipv4: string | null
    ips: string[]
    tailnet: string | null
    magicDns: boolean
    address: string | null
  }
  type Settings = {
    motd: string | null
    port: number | null
    maxPlayers: number | null
    gameMode: string | null
    difficulty: string | null
    whitelist: boolean | null
    onlineMode: boolean | null
    panelBind: string | null
  }
  type Backup = { name: string; bytes: number }
  type HorizonWorld = { name: string; path: string; size: number; modified_at: string }
  type Tab = 'overview' | 'players' | 'settings' | 'backups'

  const GAME_MODES = ['survival', 'creative', 'adventure', 'spectator']
  const DIFFICULTIES = ['peaceful', 'easy', 'normal', 'hard']
  const TABS: { id: Tab; label: string }[] = [
    { id: 'overview', label: 'Overview' },
    { id: 'players', label: 'Players' },
    { id: 'settings', label: 'Settings' },
    { id: 'backups', label: 'Backups' },
  ]

  let list = $state<ListResult>({
    installed: false,
    installMessage: null,
    programPath: null,
    lanAddress: null,
    servers: [],
  })
  let selectedId = $state<string | null>(null)
  let tab = $state<Tab>('overview')
  let tailscale = $state<Tailscale | null>(null)
  let error = $state('')
  let notice = $state('')
  /** What is running right now (`start`, `stop`, `console`, ...), or '' when idle. */
  let busy = $state('')
  let creating = $state(false)

  let form = $state({
    name: '',
    world: 'new' as 'new' | 'copy',
    seed: '',
    copyFrom: '',
    gameMode: 'survival',
    difficulty: 'normal',
    maxPlayers: 10,
    friendsOnly: true,
    players: '',
    eula: false,
  })
  let worlds = $state<HorizonWorld[]>([])

  let consoleInput = $state('')
  let consoleLines = $state<string[]>([])
  let settings = $state<Settings | null>(null)
  let settingsDraft = $state({ motd: '', gameMode: 'survival', difficulty: 'normal', maxPlayers: 10 })
  let backups = $state<Backup[]>([])
  // Which server the settings, backups and console shown belong to.
  let settingsFor = $state('')
  let backupsFor = $state('')
  let consoleFor = $state('')
  // Request numbers, so a late answer never replaces a newer one.
  let listAsked = 0
  let listShown = 0
  let settingsAsked = 0
  let backupsAsked = 0
  let tailscaleAsked = 0

  const selected = $derived(list.servers.find((s) => s.id === selectedId) ?? null)
  // Primitives: `selected` is a new object after every 4 s poll, these only change with the value.
  const shownId = $derived(selected?.id ?? '')
  const shownPort = $derived(selected?.port ?? 25565)

  function formatBytes(bytes: number | null): string {
    if (bytes === null || bytes === undefined) return '-'
    if (bytes >= 1073741824) return `${(bytes / 1073741824).toFixed(1)} GB`
    if (bytes >= 1048576) return `${(bytes / 1048576).toFixed(1)} MB`
    return `${Math.max(1, Math.round(bytes / 1024))} KB`
  }

  function formatUptime(seconds: number | null): string {
    if (seconds === null) return '-'
    const h = Math.floor(seconds / 3600)
    const m = Math.floor((seconds % 3600) / 60)
    if (h > 0) return `${h} h ${m} min`
    if (m > 0) return `${m} min`
    return `${seconds} s`
  }

  function stateLabel(s: Server): string {
    if (!s.running) return 'Stopped'
    switch (s.phase) {
      case 'starting':
        return 'Starting'
      case 'stopping':
        return 'Stopping'
      case 'restarting':
        return 'Restarting'
      default:
        return s.paused ? 'Running (paused, nobody online)' : 'Running'
    }
  }

  function errorText(e: unknown): string {
    return typeof e === 'string' ? e : e instanceof Error ? e.message : String(e)
  }

  async function refresh() {
    const asked = ++listAsked
    try {
      const result = await invoke<ListResult>('horizon_servers_list', { args: {} })
      if (asked < listShown) return
      listShown = asked
      list = result
      if (!selectedId || !list.servers.some((s) => s.id === selectedId)) {
        selectedId = list.servers[0]?.id ?? null
      }
    } catch (e) {
      if (asked >= listShown) error = errorText(e)
    }
  }

  async function refreshTailscale() {
    const asked = ++tailscaleAsked
    try {
      const result = await invoke<Tailscale>('horizon_tailscale_status', {
        args: { port: shownPort },
      })
      if (asked === tailscaleAsked) tailscale = result
    } catch (e) {
      if (asked === tailscaleAsked) error = errorText(e)
    }
  }

  async function loadWorlds() {
    try {
      worlds = await invoke<HorizonWorld[]>('horizon_worlds')
    } catch {
      worlds = []
    }
  }

  /** A server action: start, stop, restart, panel, backup or setSettings. */
  async function act(action: string, extra: Record<string, unknown> = {}, id = shownId): Promise<Record<string, unknown> | null> {
    if (!id) return null
    busy = action
    try {
      const result = await invoke<Record<string, unknown>>('horizon_server_action', {
        args: { id, action, ...extra },
      })
      error = ''
      return result
    } catch (e) {
      error = errorText(e)
      return null
    } finally {
      busy = ''
      await refresh()
    }
  }

  async function lifecycle(action: 'start' | 'stop' | 'restart') {
    const r = await act(action)
    if (r) notice = action === 'start' ? 'Started.' : action === 'stop' ? 'Stopped.' : 'Restarted.'
  }

  async function openPanel() {
    const r = await act('panel')
    if (r?.url) await openLink(String(r.url))
  }

  async function openLink(url: string) {
    try {
      await invoke('open_url', { url })
    } catch (e) {
      error = errorText(e)
    }
  }

  async function copy(text: string | null, label: string) {
    if (!text) return
    try {
      await navigator.clipboard?.writeText(text)
      notice = `Copied ${label}.`
    } catch {
      error = 'Could not copy to the clipboard.'
    }
  }

  async function sendConsole(command: string) {
    const id = shownId
    if (!id) return
    busy = 'console'
    try {
      const r = await invoke<{ lines: string[] }>('horizon_server_console', {
        args: { id, command, lines: 200 },
      })
      error = ''
      if (id !== shownId) return
      consoleLines = r.lines
      consoleFor = id
    } catch (e) {
      error = errorText(e)
    } finally {
      busy = ''
    }
  }

  async function submitConsole() {
    const command = consoleInput.trim()
    if (!command) return
    consoleInput = ''
    await sendConsole(command)
  }

  async function kick(name: string) {
    await sendConsole(`kick ${name}`)
    await refresh()
  }

  /** Reads one server's settings or backups. Reading changes nothing, so no list refresh. */
  async function read(id: string, action: 'settings' | 'backups'): Promise<Record<string, unknown> | null> {
    try {
      return await invoke<Record<string, unknown>>('horizon_server_action', { args: { id, action } })
    } catch (e) {
      if (id === shownId) error = errorText(e)
      return null
    }
  }

  async function loadSettings(id: string) {
    const asked = ++settingsAsked
    // No editing the old form while it reloads: the answer would replace the edits.
    settingsFor = ''
    const r = await read(id, 'settings')
    if (!r?.settings || asked !== settingsAsked || id !== shownId) return
    const next = r.settings as Settings
    settings = next
    settingsFor = id
    settingsDraft = {
      motd: next.motd ?? '',
      gameMode: next.gameMode ?? 'survival',
      difficulty: next.difficulty ?? 'normal',
      maxPlayers: next.maxPlayers ?? 10,
    }
  }

  async function saveSettings() {
    const id = settingsFor
    if (!id || id !== shownId) return
    const running = selected?.running
    ++settingsAsked
    const r = await act(
      'setSettings',
      {
        changes: {
          motd: settingsDraft.motd.trim(),
          gameMode: settingsDraft.gameMode,
          difficulty: settingsDraft.difficulty,
          maxPlayers: Number(settingsDraft.maxPlayers),
        },
      },
      id,
    )
    if (r?.settings) {
      if (settingsFor === id) settings = r.settings as Settings
      notice = running ? 'Saved. Some settings apply at the next restart.' : 'Saved.'
    }
  }

  async function loadBackups(id: string) {
    const asked = ++backupsAsked
    const r = await read(id, 'backups')
    if (!r?.backups || asked !== backupsAsked || id !== shownId) return
    backups = r.backups as Backup[]
    backupsFor = id
  }

  async function backUpNow() {
    const id = shownId
    const r = await act('backup', {}, id)
    if (r?.message) notice = String(r.message)
    if (id === shownId) await loadBackups(id)
  }

  async function createServer() {
    busy = 'create'
    try {
      const r = await invoke<{ server: Server }>('horizon_server_create', {
        args: {
          name: form.name,
          world: form.world,
          seed: form.seed,
          copyFrom: form.copyFrom,
          gameMode: form.gameMode,
          difficulty: form.difficulty,
          maxPlayers: Number(form.maxPlayers),
          friendsOnly: form.friendsOnly,
          players: form.players.split(/[\s,]+/).filter((p) => p.length > 0),
          eula: form.eula,
        },
      })
      error = ''
      notice = `Created ${r.server.name}.`
      selectedId = r.server.id
      tab = 'overview'
      creating = false
      form = { ...form, name: '', seed: '', players: '', eula: false }
    } catch (e) {
      error = errorText(e)
    } finally {
      busy = ''
      await refresh()
    }
  }

  /** Why servers cannot run here, or '' when they can. */
  export function blockReason(): string {
    return list.installed ? '' : (list.installMessage ?? 'Servers need the horizon-server program of an installed Horizon build.')
  }

  /** The panel header's New server button. */
  export function startCreate() {
    // The banner and the button's tooltip already say why.
    if (!list.installed) return
    openCreate()
  }

  /** The panel header's Refresh button. */
  export function reload() {
    void refresh()
    void refreshTailscale()
  }

  function openCreate() {
    creating = true
    notice = ''
    void loadWorlds()
  }

  const createReady = $derived(
    form.name.trim().length > 0 &&
      form.eula &&
      (form.world === 'new' || form.copyFrom.length > 0),
  )

  // Settings and backups load when their tab is opened for a server.
  $effect(() => {
    const id = shownId
    const current = tab
    if (!id) return
    if (current === 'settings') untrack(() => void loadSettings(id))
    if (current === 'backups') untrack(() => void loadBackups(id))
  })

  // Tailscale gives the address with the selected server's port.
  $effect(() => {
    void shownPort
    untrack(() => void refreshTailscale())
  })

  onMount(() => {
    void refresh()
    const timer = setInterval(() => {
      if (!busy) void refresh()
    }, 4000)
    return () => clearInterval(timer)
  })
</script>

<div class="hs">
  {#if !list.installed}
    <div class="cache-notice">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M12 11v6M12 7v.01" /></svg>
      <span>{list.installMessage ?? 'Servers need the horizon-server program of an installed Horizon build.'}</span>
    </div>
  {/if}

  {#if error}
    <div class="cache-notice" role="alert">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v5M12 18v.01" /></svg><span>{error}</span>
      <button class="btn-sm" type="button" onclick={() => (error = '')}>Dismiss</button>
    </div>
  {:else if notice}
    <div class="cache-notice" role="status">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M8 12l3 3 5-6" /></svg><span>{notice}</span>
      <button class="btn-sm" type="button" onclick={() => (notice = '')}>Dismiss</button>
    </div>
  {/if}

  <div class="hs-layout" class:hs-solo={list.servers.length === 0}>
  <div class="hs-side">
  <span class="panel-section-label">Servers · {list.servers.length}</span>

  {#if list.servers.length > 0}
    <div class="hs-list">
      {#each list.servers as s (s.id)}
        <button
          class="hs-server"
          class:is-selected={s.id === selectedId}
          type="button"
          onclick={() => (selectedId = s.id)}
        >
          <span class="hs-dot" class:on={s.running} aria-hidden="true"></span>
          <span class="hs-grow">
            <span class="hs-name">{s.name}</span>
            <span class="hs-muted">{stateLabel(s)} · {s.players.length}{s.maxPlayers ? `/${s.maxPlayers}` : ''} online</span>
          </span>
        </button>
      {/each}
    </div>
  {/if}

  </div>
  <div class="hs-main">
  {#if creating}
    <div class="hs-card hs-form">
      <div class="hs-head">
        <strong>Create a server</strong>
        <button class="vcs-btn vcs-btn-ghost" type="button" onclick={() => (creating = false)}>Cancel</button>
      </div>

      <label class="hs-field">
        <span class="hs-label">Name</span>
        <input class="hs-input" type="text" maxlength="48" bind:value={form.name} placeholder="Friends SMP" />
      </label>

      <div class="hs-field">
        <span class="hs-label">World</span>
        <div class="hs-seg">
          <button class="seg-btn" class:active={form.world === 'new'} type="button" onclick={() => (form.world = 'new')}>New world</button>
          <button class="seg-btn" class:active={form.world === 'copy'} type="button" onclick={() => (form.world = 'copy')}>Copy a world</button>
        </div>
        {#if form.world === 'new'}
          <input class="hs-input" type="text" bind:value={form.seed} placeholder="Seed (empty for a random one)" />
        {:else if worlds.length === 0}
          <p class="hs-muted">No Horizon worlds found to copy. Play one first, or make a new world.</p>
        {:else}
          <select class="hs-input" bind:value={form.copyFrom}>
            <option value="">Choose a world</option>
            {#each worlds as w (w.path)}
              <option value={w.path}>{w.name} ({formatBytes(w.size)})</option>
            {/each}
          </select>
        {/if}
      </div>

      <div class="hs-grid">
        <label class="hs-field">
          <span class="hs-label">Game mode</span>
          <select class="hs-input" bind:value={form.gameMode}>
            {#each GAME_MODES as m (m)}<option value={m}>{m}</option>{/each}
          </select>
        </label>
        <label class="hs-field">
          <span class="hs-label">Difficulty</span>
          <select class="hs-input" bind:value={form.difficulty}>
            {#each DIFFICULTIES as d (d)}<option value={d}>{d}</option>{/each}
          </select>
        </label>
        <label class="hs-field">
          <span class="hs-label">Max players</span>
          <input class="hs-input" type="number" min="1" max="1000" bind:value={form.maxPlayers} />
        </label>
      </div>

      <div class="hs-field">
        <span class="hs-label">Who can join</span>
        <div class="hs-seg">
          <button class="seg-btn" class:active={form.friendsOnly} type="button" onclick={() => (form.friendsOnly = true)}>Friends only</button>
          <button class="seg-btn" class:active={!form.friendsOnly} type="button" onclick={() => (form.friendsOnly = false)}>Anyone with the address</button>
        </div>
        <span class="hs-muted">
          {form.friendsOnly
            ? 'Only the names below can join. The first one becomes an operator.'
            : 'Anyone who reaches the address can join. Only share it with people you trust.'}
        </span>
      </div>

      <label class="hs-field">
        <span class="hs-label">{form.friendsOnly ? 'Friends (Minecraft names)' : 'Operators (Minecraft names, optional)'}</span>
        <textarea class="hs-input" rows="2" bind:value={form.players} placeholder="Alex, Steve_99"></textarea>
      </label>

      <label class="hs-check">
        <input type="checkbox" bind:checked={form.eula} />
        <span>
          I agree to the <button class="hs-link" type="button" onclick={() => openLink('https://aka.ms/MinecraftEULA')}>Minecraft EULA</button>.
        </span>
      </label>

      <div class="hs-row">
        <button class="vcs-btn active" type="button" disabled={!createReady || busy === 'create'} onclick={createServer}>
          {busy === 'create' ? 'Creating...' : 'Create server'}
        </button>
      </div>
    </div>
  {/if}

  {#if list.servers.length === 0 && !creating}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="7" rx="2" /><rect x="3" y="13" width="18" height="7" rx="2" /><path d="M7 8h.01M7 17h.01" /></svg>
      <span>No Horizon servers yet</span>
      <small>Make one to host your friends. Its world can be new or a copy of one of yours.</small>
      <button
        type="button"
        class="btn-sm btn-primary hs-new"
        aria-disabled={!list.installed}
        data-tooltip={blockReason() || undefined}
        onclick={startCreate}
      >
        New server
      </button>
    </div>
  {/if}

  {#if selected}
    <div class="hs-card">
      <div class="hs-head">
        <div class="hs-grow">
          <span class="hs-name">{selected.name}</span>
          <span class="hs-muted">{stateLabel(selected)}</span>
        </div>
        <div class="hs-actions">
          {#if selected.running}
            <button class="vcs-btn vcs-btn-ghost" type="button" disabled={!!busy} onclick={() => lifecycle('restart')}>Restart</button>
            <button class="vcs-btn vcs-btn-ghost" type="button" disabled={!!busy} onclick={() => lifecycle('stop')}>Stop</button>
          {:else}
            <button class="vcs-btn active" type="button" disabled={!!busy || !list.installed} onclick={() => lifecycle('start')}>
              {busy === 'start' ? 'Starting...' : 'Start'}
            </button>
          {/if}
          <button class="vcs-btn vcs-btn-ghost" type="button" disabled={!!busy || !selected.running} onclick={openPanel}>Open web panel</button>
        </div>
      </div>

      <div class="hs-row">
        <div class="hs-grow">
          <span class="hs-label">Address to copy</span>
          <span class="hs-value hs-mono">{selected.address ?? 'Address unavailable (no LAN address found)'}</span>
        </div>
        <button
          class="vcs-btn vcs-btn-ghost"
          type="button"
          disabled={!selected.address}
          onclick={() => copy(selected?.address ?? null, 'the address')}
        >
          Copy
        </button>
      </div>

      <div class="hs-tabs" role="tablist">
        {#each TABS as t (t.id)}
          <button
            class="seg-btn"
            class:active={tab === t.id}
            type="button"
            role="tab"
            aria-selected={tab === t.id}
            onclick={() => (tab = t.id)}
          >
            {t.label}
          </button>
        {/each}
      </div>

      {#if tab === 'overview'}
        <div class="hs-stats">
          <div><span class="hs-label">Players</span><span class="hs-value">{selected.players.length}{selected.maxPlayers ? ` of ${selected.maxPlayers}` : ''}</span></div>
          <div><span class="hs-label">TPS</span><span class="hs-value">{selected.tps !== null ? selected.tps.toFixed(1) : '-'}</span></div>
          <div><span class="hs-label">MSPT</span><span class="hs-value">{selected.mspt !== null ? `${selected.mspt.toFixed(1)} ms` : '-'}</span></div>
          <div><span class="hs-label">RAM</span><span class="hs-value">{formatBytes(selected.ramBytes)}</span></div>
          <div><span class="hs-label">CPU</span><span class="hs-value">{selected.cpuPercent !== null ? `${selected.cpuPercent.toFixed(0)} %` : '-'}</span></div>
          <div><span class="hs-label">Up</span><span class="hs-value">{formatUptime(selected.uptimeSeconds)}</span></div>
          <div><span class="hs-label">Game mode</span><span class="hs-value">{selected.gameMode ?? '-'}</span></div>
          <div><span class="hs-label">Difficulty</span><span class="hs-value">{selected.difficulty ?? '-'}</span></div>
          <div><span class="hs-label">Joining</span><span class="hs-value">{selected.friendsOnly ? 'Friends only' : 'Anyone with the address'}</span></div>
          <div><span class="hs-label">Accounts</span><span class="hs-value">{selected.onlineMode === false ? 'Not checked (offline)' : 'Checked with Mojang'}</span></div>
        </div>
        {#if selected.crashes > 0}
          <p class="hs-muted">Crashed {selected.crashes} time{selected.crashes === 1 ? '' : 's'}{selected.lastCrash ? `, last: ${selected.lastCrash}` : ''}.</p>
        {/if}
        {#if selected.updateAvailable}
          <p class="hs-muted">A newer Horizon release is out ({selected.updateAvailable}). Update it from the Horizon page.</p>
        {/if}
      {:else if tab === 'players'}
        {#if selected.players.length === 0}
          <p class="hs-muted">Nobody is online.</p>
        {:else}
          <ul class="hs-players">
            {#each selected.players as p (p.uuid || p.name)}
              <li>
                <span class="hs-grow">{p.name}</span>
                {#if p.ping !== null}<span class="hs-muted">{p.ping} ms</span>{/if}
                <button class="vcs-btn vcs-btn-ghost" type="button" disabled={!!busy} onclick={() => kick(p.name)}>Kick</button>
              </li>
            {/each}
          </ul>
        {/if}
        <p class="hs-muted">Ops, bans and the whitelist are managed from the console below.</p>
      {:else if tab === 'settings'}
        {#if settings && settingsFor === selected.id}
          <div class="hs-grid">
            <label class="hs-field">
              <span class="hs-label">Name</span>
              <input class="hs-input" type="text" maxlength="48" bind:value={settingsDraft.motd} />
            </label>
            <label class="hs-field">
              <span class="hs-label">Game mode</span>
              <select class="hs-input" bind:value={settingsDraft.gameMode}>
                {#each GAME_MODES as m (m)}<option value={m}>{m}</option>{/each}
              </select>
            </label>
            <label class="hs-field">
              <span class="hs-label">Difficulty</span>
              <select class="hs-input" bind:value={settingsDraft.difficulty}>
                {#each DIFFICULTIES as d (d)}<option value={d}>{d}</option>{/each}
              </select>
            </label>
            <label class="hs-field">
              <span class="hs-label">Max players</span>
              <input class="hs-input" type="number" min="1" max="1000" bind:value={settingsDraft.maxPlayers} />
            </label>
          </div>
          <p class="hs-muted">Game port {settings.port ?? '-'}. Web panel on this computer at {settings.panelBind ?? '-'}.</p>
          <div class="hs-row">
            <button class="vcs-btn active" type="button" disabled={!!busy} onclick={saveSettings}>Save settings</button>
          </div>
        {:else}
          <p class="hs-muted">Reading the settings...</p>
        {/if}
      {:else if tab === 'backups'}
        <div class="hs-row">
          <span class="hs-grow hs-muted">Automatic backups follow server.toml. Back up now makes one right away.</span>
          <button class="vcs-btn active" type="button" disabled={!!busy} onclick={backUpNow}>Back up now</button>
        </div>
        {#if backupsFor !== selected.id}
          <p class="hs-muted">Reading the backups...</p>
        {:else if backups.length === 0}
          <p class="hs-muted">No backups yet.</p>
        {:else}
          <ul class="hs-players">
            {#each backups as b (b.name)}
              <li>
                <span class="hs-grow hs-mono">{b.name}</span>
                <span class="hs-muted">{formatBytes(b.bytes)}</span>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}

      <span class="panel-section-label">Console</span>
      <form
        class="hs-console-input"
        onsubmit={(e) => {
          e.preventDefault()
          void submitConsole()
        }}
      >
        <input
          class="hs-input hs-mono"
          type="text"
          placeholder="Command, for example say Hello (no slash needed)"
          aria-label="Console command"
          bind:value={consoleInput}
          disabled={!!busy}
        />
        <button class="vcs-btn active" type="submit" disabled={!!busy || !consoleInput.trim()}>Send</button>
        <button class="vcs-btn vcs-btn-ghost" type="button" disabled={!!busy} onclick={() => sendConsole('')}>Show log</button>
      </form>
      <pre class="hs-console" aria-live="polite">{consoleFor === selected.id && consoleLines.length ? consoleLines.join('\n') : 'Type a command, or show the log. Commands need the server to be running.'}</pre>
    </div>
  {/if}
  <div class="hs-net">
    <span class="panel-section-label">Friends over the internet</span>
    {#if !tailscale}
      <div class="setting-row">
        <div class="setting-meta">
          <span class="setting-label">Tailscale</span>
          <span class="setting-hint">Checking Tailscale…</span>
        </div>
      </div>
    {:else if tailscale.state === 'missing'}
      <div class="setting-row">
        <div class="setting-meta">
          <span class="setting-label">Tailscale</span>
          <span class="setting-hint">{tailscale.message}</span>
        </div>
        <button class="btn-sm" type="button" onclick={() => openLink('https://tailscale.com/download')}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m-5-5l5 5 5-5M4 20h16" /></svg> Get Tailscale
        </button>
      </div>
    {:else if tailscale.state === 'signedOut'}
      <div class="setting-row">
        <div class="setting-meta">
          <span class="setting-label">Tailscale</span>
          <span class="setting-hint">{tailscale.message}</span>
        </div>
        {#if tailscale.authUrl}
          <button class="btn-sm" type="button" onclick={() => openLink(tailscale?.authUrl ?? '')}>Sign in</button>
        {/if}
      </div>
    {:else if tailscale.state === 'off'}
      <div class="setting-row">
        <div class="setting-meta">
          <span class="setting-label">Tailscale</span>
          <span class="setting-hint">{tailscale.message}</span>
        </div>
      </div>
    {:else}
      <div class="setting-row">
        <div class="setting-meta">
          <span class="setting-label">This computer</span>
          <span class="setting-hint">{tailscale.dnsName ?? tailscale.host ?? 'Connected'}{tailscale.tailnet ? ` · tailnet ${tailscale.tailnet}` : ''}</span>
        </div>
      </div>
      <div class="setting-row">
        <div class="setting-meta">
          <span class="setting-label">Address for friends{selected ? ` (port ${selected.port ?? 25565})` : ''}</span>
          <span class="setting-hint hs-mono">{tailscale.address ?? tailscale.ipv4 ?? '-'} · friends join the same tailnet, then this address</span>
        </div>
        <button
          class="btn-sm"
          type="button"
          disabled={!tailscale.address}
          onclick={() => copy(tailscale?.address ?? null, 'the Tailscale address')}
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2" /><path d="M5 15V5a2 2 0 0 1 2-2h10" /></svg> Copy
        </button>
      </div>
    {/if}
  </div>

  </div>
  </div>
</div>

<style>
  .hs {
    display: flex;
    flex-direction: column;
    gap: 12px;
    color: var(--text);
  }

  .hs-layout {
    display: grid;
    grid-template-columns: 248px minmax(0, 1fr);
    gap: 20px;
    align-items: start;
  }
  .hs-layout.hs-solo {
    grid-template-columns: minmax(0, 1fr);
  }
  .hs-side,
  .hs-main {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .hs-side {
    gap: 8px;
  }
  .hs-side .panel-section-label {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-dim);
  }
  @media (max-width: 900px) {
    .hs-layout {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .hs-card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: var(--card-pad-y, 12px) var(--card-pad-x, 14px);
    border-radius: var(--r-md, 12px);
    background: var(--bg-item);
    min-width: 0;
  }

  .hs-form {
    gap: 12px;
  }

  .hs-head,
  .hs-row,
  .hs-actions,
  .hs-tabs,
  .hs-seg,
  .hs-console-input {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .hs-head {
    justify-content: space-between;
  }

  .hs-grow {
    flex: 1 1 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .hs-label {
    font-size: 11px;
    color: var(--text-dim);
  }

  .hs-value {
    font-size: 13px;
    color: var(--text);
    overflow-wrap: anywhere;
  }

  .hs-name {
    font-size: 14px;
    font-weight: 600;
  }

  .hs-muted {
    font-size: 12px;
    color: var(--text-dim);
    margin: 0;
  }

  .hs-mono {
    font-family: ui-monospace, 'Cascadia Mono', Consolas, monospace;
  }

  .hs-notice {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    padding: 10px 12px;
    border-radius: var(--r-sm, 8px);
    background: var(--accent-bg);
    font-size: 13px;
  }

  .hs-warn {
    background: rgba(250, 166, 26, 0.12);
  }

  .hs-error {
    background: rgba(240, 71, 71, 0.14);
  }

  .hs-dismiss {
    margin-left: auto;
  }

  .hs-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .hs-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: 10px;
  }

  .hs-input {
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
    height: 32px;
    padding: 0 10px;
    border: none;
    border-radius: var(--r-sm, 8px);
    background: var(--bg-item-hover, var(--line));
    color: var(--text);
    font-family: inherit;
    font-size: 13px;
  }

  textarea.hs-input {
    height: auto;
    padding: 8px 10px;
    resize: vertical;
  }

  .hs-check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }

  .hs-link {
    background: none;
    border: none;
    padding: 0;
    color: var(--accent);
    font: inherit;
    cursor: pointer;
    text-decoration: underline;
  }

  .hs-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .hs-server {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border: none;
    border-radius: var(--r-md, 12px);
    background: var(--bg-item);
    color: var(--text);
    font-family: inherit;
    text-align: left;
    cursor: pointer;
  }

  .hs-server.is-selected {
    background: var(--accent-bg);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .hs-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--text-dim);
    flex-shrink: 0;
  }

  .hs-dot.on {
    background: var(--green);
  }

  .hs-stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: 12px;
  }

  .hs-stats > div {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .hs-tabs {
    gap: 6px;
  }

  .hs-players {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .hs-players li {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
  }

  .hs-console {
    margin: 0;
    max-height: 260px;
    overflow: auto;
    padding: 10px;
    border-radius: var(--r-sm, 8px);
    background: rgba(0, 0, 0, 0.25);
    font-family: ui-monospace, 'Cascadia Mono', Consolas, monospace;
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--text-dim);
  }

  /* Board: flat neutral cards, one accent action per block, no glow. */
  .hs .panel-section-label {
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text-dim);
  }
  .hs .hs-card,
  .hs .hs-server {
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  .hs .hs-card {
    padding: 16px;
    border-radius: 16px;
    gap: 12px;
  }
  .hs .hs-server {
    height: 56px;
    box-sizing: border-box;
    padding: 0 16px;
    border-radius: 16px;
  }
  .hs .hs-server.is-selected {
    border-color: var(--accent);
    background: var(--bg-panel);
    box-shadow: none;
  }
  .hs .hs-name {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .hs .hs-muted,
  .hs .hs-label {
    color: var(--text-dim);
  }
  .hs .hs-value {
    font-variant-numeric: tabular-nums;
  }
  .hs .hs-input {
    height: 40px;
    border-radius: 10px;
    background: var(--bg-inset);
    border: 1px solid var(--line-strong);
  }
  .hs .hs-console {
    background: var(--bg-inset);
    border-radius: 10px;
    color: var(--text-muted);
  }
  .hs .hs-notice {
    background: var(--bg-raised);
    color: var(--text-muted);
  }
  .hs .hs-stats > div {
    padding: 12px;
    border-radius: 10px;
    background: var(--bg-inset);
    gap: 4px;
  }
  .hs .hs-stats {
    padding: 0;
    border-radius: 0;
    background: none;
  }
  .hs .hs-players li {
    height: 48px;
    padding: 0 12px;
    border-radius: 10px;
    background: var(--bg-inset);
  }
  .hs .vcs-btn:not(.vcs-btn-ghost):not(.active) {
    background: var(--bg-raised);
    color: var(--text);
    font-weight: 500;
  }
  .hs .vcs-btn.active {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .hs .hs-tabs .seg-btn.active {
    background: var(--bg-raised);
    color: var(--text);
  }

  @media (max-width: 600px) {
    .hs-row,
    .hs-head {
      align-items: stretch;
    }
  }
  .hs .hs-server {
    height: 64px;
    box-sizing: border-box;
    padding: 0 16px;
    border-radius: 16px;
    border: 1px solid var(--line);
  }
  .hs .hs-server.is-selected {
    background: var(--bg-raised);
    border-color: var(--accent);
    box-shadow: none;
  }
  .hs .hs-main > .hs-card {
    padding: 20px;
    gap: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  .hs .hs-stats {
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 8px;
  }
  @media (max-width: 900px) {
    .hs .hs-stats {
      grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    }
  }
  .hs .hs-card .hs-head .hs-name { font-size: 17px; }
  .hs .hs-tabs { gap: 4px; padding: 4px; border-radius: 12px; background: var(--bg-inset); width: max-content; max-width: 100%; }
  .hs .btn-sm.hs-new[aria-disabled='true'],
  .hs .btn-sm.hs-new[aria-disabled='true']:hover {
    background: var(--bg-inset);
    border: 1px solid var(--line);
    color: var(--text-dim);
    cursor: not-allowed;
  }
  .hs-net {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 16px;
  }
  .hs .hs-net .panel-section-label {
    padding: 0;
    margin: 0;
  }
  .hs .hs-net .setting-row.setting-row {
    min-height: 64px;
    margin: 0;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
</style>
