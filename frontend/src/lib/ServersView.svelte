<script lang="ts">
  import PanelHeader from './components/PanelHeader.svelte'
  import { t } from './i18nStore.svelte'
  /**
   * Literal port of the `servers` panel — Home.razor:3715-3828, with behaviour
   * from Pages/Home.Panels.cs:17-207 and Services/ServerPingService.cs.
   *
   * Transcribed element-for-element: same DOM order, class names, tooltips and
   * strings. The saved list is persisted through `servers.json`
   * (src-tauri/src/commands/servers.rs) rather than
   * `LauncherSettings.SavedServers`, but every field maps 1:1.
   *
   * "Launch & connect" is wired to `launch_bedrock_server`
   * (src-tauri/src/commands/launch.rs), the port of `LaunchServerAsync`'s
   * `minecraft://?addExternalServer=` deep link: it launches Bedrock (with
   * whatever client DLL Settings → Selected client resolves to, same as the
   * home Launch button) and then fires the deep link to join `host:port`.
   */
  // TODO(feature 31 — friends list / online-friends-per-server): skipped.
  // crates/gl-auth has no friends-list scope/endpoint on its Xbox Live token
  // (only auth/profile/skin scopes); implementing this would require
  // requesting a new Xbox Live relationship-service scope and consent flow,
  // which is out of scope for this pass.
  import { invoke } from '@tauri-apps/api/core'
  import SubTabs from './components/SubTabs.svelte'
  import { formatSize, formatRelativeTime } from './format'
  import type { LauncherSettings } from './settings'
  import { swr, peek, invalidate, invalidatePrefix } from './ui/swr'
  import { once, isBusy } from './ui/once'
  import { deferDelete } from './ui/undo'

  const SAVED_KEY = 'servers:saved'
  const PING_PREFIX = 'servers:ping:'

  let {
    edition = 'bedrock',
    onJoinJava,
    onBack,
    onNavigate,
    onToast,
  }: {
    edition?: 'bedrock' | 'java'
    /** Starts the active Java instance and joins host:port. */
    onJoinJava?: (address: string) => unknown
    onBack?: () => void
    onNavigate?: (view: string) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  const isJava = $derived(edition === 'java')
  const defaultPort = $derived(isJava ? 25565 : 19132)
  let launchingKey = $state<string | null>(null)

  /** Mirrors App.svelte's `handleLaunch` client-DLL resolution. */
  async function resolveDllPath(): Promise<string | null> {
    const settings = await invoke<LauncherSettings>('get_settings')
    if (settings.SelectedClient === 'Latite Client') {
      return await invoke<string | null>('latite_client_path')
    } else if (settings.SelectedClient === 'Flarial Client') {
      return await invoke<string>('flarial_client_path')
    } else if (settings.SelectedClient === 'OderSo Client') {
      return await invoke<string>('oderso_client_path')
    } else if (settings.SelectedClient === 'LeviLamina Client' || settings.SelectedClient === 'LeviLamina') {
      return await invoke<string>('levilamina_client_path')
    } else if (settings.SelectedClient === 'Custom DLL') {
      return settings.CustomDllPath || null
    }
    return null
  }

  async function launchAndConnect(s: SavedServer) {
    await once('server-launch', () => launchAndConnectInner(s))
  }
  async function launchAndConnectInner(s: SavedServer) {
    const key = serverKey(s)
    if (launchingKey) return
    launchingKey = key
    try {
      if (isJava) {
        await onJoinJava?.(serverKey(s))
        return
      }
      const dllPath = await resolveDllPath()
      await invoke('launch_bedrock_server', {
        dllPath,
        serverName: s.name,
        host: s.address,
        port: s.port,
      })
      onToast?.(t('toast.launchingIntoName', { name: s.name }), 'success')
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      launchingKey = null
    }
  }

  /** Port of the `SavedServer` model. */
  type SavedServer = {
    id: string
    name: string
    address: string
    port: number
    icon: string
    icon_color: string
    favorite: boolean
    tags: string[]
    edition?: 'bedrock' | 'java'
  }

  /** LAN "open to world" broadcast, discovered via UDP multicast scan. */
  type LanGame = {
    motd: string
    port: number
    host: string
  }

  /** Port of `ServerStatus` (Services/ServerPingService.cs:11). */
  type ServerStatus = {
    online: boolean
    players_online: number
    players_max: number
    motd: string
    version: string
    latency_ms: number
  }

  // ── Port of Home.Panels.cs:17-22 (modal state). ─────────────────────────
  let serverModalOpen = $state(false)
  let editingServer = $state<SavedServer | null>(null)
  let serverInputName = $state('')
  let serverInputAddress = $state('')
  let serverInputPort = $state(19132)
  let serverInputTags = $state('')
  let serverInputError = $state('')

  let savedServers = $state<SavedServer[]>([])
  let serversLoading = $state(true)
  let serversError = $state('')
  let refreshing = $state(false)

  // ── LAN world browser (feature 34) ──────────────────────────────────────
  let lanScanning = $state(false)
  let lanGames = $state<LanGame[]>([])
  let lanError = $state('')

  async function scanLanGames() {
    lanScanning = true
    lanError = ''
    try {
      lanGames = await invoke<LanGame[]>('scan_lan_games', { scanMs: 5000 })
      void pingAllServers()
    } catch (e) {
      lanGames = []
      lanError = String(e)
    } finally {
      lanScanning = false
    }
  }

  /** Port of `_serverSuggestions` (Home.Panels.cs:24-32) — verbatim, except
   *  icons now point at the real server-brand images shipped in
   *  /images/servers/ instead of generic Font Awesome glyphs. */
  const bedrockSuggestions: SavedServer[] = [
    { id: '', name: 'Hive', address: 'geo.hivebedrock.network', port: 19132, icon: '/images/servers/hive.png', icon_color: '#f5a623', favorite: false, tags: [] },
    { id: '', name: 'CubeCraft', address: 'play.cubecraft.net', port: 19132, icon: '/images/servers/cubecraft.png', icon_color: '#4a90e2', favorite: false, tags: [] },
    { id: '', name: 'Mineplex', address: 'mco.mineplex.com', port: 19132, icon: '/images/servers/mineplex.png', icon_color: '#e94e4e', favorite: false, tags: [] },
    { id: '', name: 'Lifeboat', address: 'play.lbsg.net', port: 19132, icon: '/images/servers/lifeboat.png', icon_color: '#00bcd4', favorite: false, tags: [] },
    { id: '', name: 'Galaxite', address: 'play.galaxite.net', port: 19132, icon: '/images/servers/galaxite.png', icon_color: '#9b51e0', favorite: false, tags: [] },
    { id: '', name: 'NetherGames', address: 'play.nethergames.org', port: 19132, icon: '/images/servers/nethergames.png', icon_color: '#2ecc71', favorite: false, tags: [] },
    { id: '', name: 'Zeqa', address: 'zeqa.net', port: 19132, icon: '/images/servers/zeqa.png', icon_color: '#c94ee0', favorite: false, tags: [] },
    { id: '', name: 'Mineville', address: 'play.mineville.club', port: 19132, icon: '/images/servers/mineville.png', icon_color: '#3ddc97', favorite: false, tags: [] },
    { id: '', name: 'Ectary', address: 'play.ectary.net', port: 19132, icon: '/images/servers/ectary.png', icon_color: '#6c7ae0', favorite: false, tags: [] },
  ]

  const javaSuggestions: SavedServer[] = [
    { id: '', name: 'Hypixel', address: 'mc.hypixel.net', port: 25565, icon: '', icon_color: '#f5a623', favorite: false, tags: [] },
    { id: '', name: 'CubeCraft', address: 'play.cubecraft.net', port: 25565, icon: '/images/servers/cubecraft.png', icon_color: '#4a90e2', favorite: false, tags: [] },
    { id: '', name: 'Wynncraft', address: 'play.wynncraft.com', port: 25565, icon: '', icon_color: '#2ecc71', favorite: false, tags: [] },
    { id: '', name: 'MCC Island', address: 'play.mccisland.net', port: 25565, icon: '', icon_color: '#e94e4e', favorite: false, tags: [] },
  ]
  const _serverSuggestions = $derived(isJava ? javaSuggestions : bedrockSuggestions)

  // Live status keyed by "address:port". A present-but-null value means a ping
  // is in flight; an absent key means we haven't started one yet.
  // (Comment and semantics carried over from Home.Panels.cs:33-35.)
  let _serverStatus = $state<Map<string, ServerStatus | null>>(new Map())

  /** Port of `ServerKey` (Home.Panels.cs:45). */
  function serverKey(s: SavedServer) {
    return `${s.address}:${s.port}`
  }

  /** Ping speed for colour: up to 100 ms fine, up to 200 ms slow, else bad. */
  function pingClass(ms: number): string {
    return ms <= 100 ? 'ping-good' : ms <= 200 ? 'ping-slow' : 'ping-bad'
  }

  /** "1,204/5,000", or "15,522 online" when a server reports a max below its player count. */
  function playersLabel(online: number, max: number): string {
    return max > 0 && online <= max ? `${n0(online)}/${n0(max)}` : `${n0(online)} online`
  }

  function n0(value: number) {
    return (value ?? 0).toLocaleString('en-US')
  }

  /** Port of `OpenServers` (Home.Panels.cs:36-44) — load, then ping. */
  async function openServers() {
    serversError = ''
    // First paint from cache (no skeleton flash); a live revalidation follows.
    const cached = peek<SavedServer[]>(SAVED_KEY)
    if (cached) {
      savedServers = visibleServers(cached)
      serversLoading = false
    } else {
      serversLoading = true
    }
    try {
      const list = await swr<SavedServer[]>(SAVED_KEY, () => invoke<SavedServer[]>('list_saved_servers'), {
        ttlMs: 10_000,
        onUpdate: (fresh) => {
          savedServers = visibleServers(fresh)
        },
      })
      savedServers = visibleServers(list)
    } catch (e) {
      if (!cached) savedServers = []
      serversError = String(e)
    } finally {
      serversLoading = false
    }
    await pingAllServers()
  }

  /** Servers whose delete is still inside the Undo window stay hidden even if a reload races in. */
  const pendingDeleteIds = new Set<string>()
  function visibleServers(list: SavedServer[] | null | undefined): SavedServer[] {
    return (Array.isArray(list) ? list : []).filter((s) => s.edition === edition && !pendingDeleteIds.has(s.id))
  }

  /** Manual on-demand re-ping of every listed server (feature 33). */
  async function refreshServerStatuses() {
    if (refreshing) return
    refreshing = true
    try {
      invalidatePrefix(PING_PREFIX)
      await pingAllServers()
    } finally {
      refreshing = false
    }
  }

  /** Port of `PingAllServersAsync` (Home.Panels.cs:71-96). */
  async function pingAllServers() {
    const targets: SavedServer[] = []
    const seen = new Set<string>()
    for (const s of [...savedServers, ..._serverSuggestions, ...lanGames.map(lanServer)]) {
      const key = serverKey(s)
      if (seen.has(key)) continue
      seen.add(key)
      targets.push(s)
    }

    const pending = new Map(_serverStatus)
    for (const s of targets) {
      // Recently pinged servers show their last status instead of "Pinging…".
      const known = peek<ServerStatus>(PING_PREFIX + serverKey(s))
      if (known) pending.set(serverKey(s), known)
      else if (!pending.has(serverKey(s))) pending.set(serverKey(s), null) // mark "pinging"
    }
    _serverStatus = pending

    await Promise.all(
      targets.map(async (s) => {
        const key = serverKey(s)
        try {
          const status = await swr<ServerStatus>(
            PING_PREFIX + key,
            () => invoke<ServerStatus>(isJava ? 'ping_java_server' : 'ping_server', { host: s.address, port: s.port }),
            {
              ttlMs: 20_000,
              onUpdate: (fresh) => {
                const next = new Map(_serverStatus)
                next.set(key, fresh)
                _serverStatus = next
              },
            },
          )
          const next = new Map(_serverStatus)
          next.set(key, status)
          _serverStatus = next
        } catch {
          /* every failure path resolves to Offline server-side */
        }
      }),
    )
  }

  /** Port of `OpenAddServerModal` (Home.Panels.cs:98-107). */
  function openAddServerModal() {
    editingServer = null
    serverInputName = ''
    serverInputAddress = ''
    serverInputPort = defaultPort
    serverInputTags = ''
    serverInputError = ''
    serverModalOpen = true
  }

  /** Port of `OpenEditServerModal` (Home.Panels.cs:109-118). */
  function openEditServerModal(s: SavedServer) {
    editingServer = s
    serverInputName = s.name
    serverInputAddress = s.address
    serverInputPort = s.port
    serverInputTags = (s.tags ?? []).join(', ')
    serverInputError = ''
    serverModalOpen = true
  }

  /** Star toggle — flips `favorite` and persists via `update_saved_server`. */
  async function toggleFavorite(s: SavedServer) {
    await once('server-fav:' + s.id, async () => {
      const prev = s.favorite
      const next = !prev
      // Optimistic flip; rolled back if the write fails.
      const setFav = (v: boolean) => {
        savedServers = savedServers.map((x) => (x.id === s.id ? { ...x, favorite: v } : x))
      }
      setFav(next)
      try {
        await invoke('update_saved_server', { server: { ...s, favorite: next } })
        invalidate(SAVED_KEY)
      } catch (e) {
        setFav(prev)
        onToast?.(String(e), 'error')
      }
    })
  }

  function parseTags(input: string): string[] {
    return input
      .split(',')
      .map((t) => t.trim())
      .filter((t) => t.length > 0)
  }

  /** Port of `CloseServerModal` (Home.Panels.cs:120-125). */
  function closeServerModal() {
    serverModalOpen = false
    editingServer = null
  }

  /** Port of `SaveServerModal` (Home.Panels.cs:127-160). */
  async function saveServerModal() {
    await once('server-save', saveServerModalInner)
  }
  async function saveServerModalInner() {
    if (!serverInputAddress || !serverInputAddress.trim()) {
      serverInputError = 'Address is required'
      return
    }
    const port = Number(serverInputPort)
    if (!Number.isFinite(port) || port <= 0 || port > 65535) {
      serverInputError = 'Port must be between 1 and 65535'
      return
    }

    const name = !serverInputName || !serverInputName.trim() ? serverInputAddress : serverInputName.trim()
    const wasAdding = editingServer == null

    try {
      const tags = parseTags(serverInputTags)
      if (editingServer == null) {
        await invoke('add_saved_server', {
          name,
          address: serverInputAddress.trim(),
          port,
          icon: '',
          iconColor: '',
          favorite: false,
          tags,
          edition,
        })
      } else {
        await invoke('update_saved_server', {
          server: { ...editingServer, name, address: serverInputAddress.trim(), port, tags },
        })
      }
    } catch (e) {
      serverInputError = String(e)
      return
    }

    closeServerModal()
    invalidate(SAVED_KEY)
    await openServers()
    onToast?.(wasAdding ? 'Server saved' : 'Server updated', 'success')
  }

  /** "More" menu per saved-server card — Edit/Copy are secondary to
   *  Launch/Favorite/Delete, same overflow-avoidance pattern used on the
   *  Instances cards. */
  let openServerMenuId = $state('')
  function toggleServerMenu(id: string) {
    openServerMenuId = openServerMenuId === id ? '' : id
  }
  function closeServerMenu() {
    openServerMenuId = ''
  }

  /** Port of `DeleteServer` (Home.Panels.cs:162-167). */
  function deleteServer(s: SavedServer) {
    if (pendingDeleteIds.has(s.id)) return
    const idx = savedServers.findIndex((x) => x.id === s.id)
    pendingDeleteIds.add(s.id)
    deferDelete({
      label: `Removed "${s.name}"`,
      hide: () => {
        savedServers = savedServers.filter((x) => x.id !== s.id)
      },
      restore: () => {
        pendingDeleteIds.delete(s.id)
        if (!savedServers.some((x) => x.id === s.id)) {
          const next = [...savedServers]
          next.splice(Math.min(Math.max(idx, 0), next.length), 0, s)
          savedServers = next
        }
      },
      commit: async () => {
        try {
          await invoke('remove_saved_server', { id: s.id })
          invalidate(SAVED_KEY)
        } finally {
          pendingDeleteIds.delete(s.id)
        }
      },
      onError: () => {
        invalidate(SAVED_KEY)
        void openServers()
      },
    })
  }

  /** Port of `SaveSuggestedServer` (Home.Panels.cs:169-188). */
  async function saveSuggestedServer(s: SavedServer) {
    await once('server-suggest:' + serverKey(s), () => saveSuggestedServerInner(s))
  }
  async function saveSuggestedServerInner(s: SavedServer) {
    if (
      savedServers.some(
        (x) => x.address.toLowerCase() === s.address.toLowerCase() && x.port === s.port,
      )
    ) {
      onToast?.(s.name + ' is already saved', 'info')
      return
    }
    try {
      await invoke('add_saved_server', {
        name: s.name,
        address: s.address,
        port: s.port,
        icon: s.icon,
        iconColor: s.icon_color,
        favorite: false,
        tags: [],
        edition,
      })
    } catch (e) {
      onToast?.(String(e), 'error')
      return
    }
    onToast?.(s.name + ' saved', 'success')
    invalidate(SAVED_KEY)
    await openServers()
  }

  /** Port of `IsSuggestionUnsaved` (Home.Panels.cs:190-192). */
  function isSuggestionUnsaved(s: SavedServer) {
    return !savedServers.some(
      (x) => x.address.toLowerCase() === s.address.toLowerCase() && x.port === s.port,
    )
  }

  /** True when `s.icon` is a real brand image rather than a Font Awesome class. */
  function isServerIconImage(s: SavedServer) {
    return !!s.icon && s.icon.startsWith('/images/')
  }

  /** Port of `CopyServerAddress` (Home.Panels.cs:203-207). */
  async function copyServerAddress(s: SavedServer) {
    const text = `${s.address}:${s.port}`
    try {
      await navigator.clipboard?.writeText(text)
    } catch {
      /* ignore */
    }
    onToast?.(t('toast.copiedText', { text }), 'info')
  }

  const unsavedSuggestions = $derived(_serverSuggestions.filter(isSuggestionUnsaved))

  /** Favorites float to the top of the saved list. */
  const sortedSavedServers = $derived(
    [...savedServers].sort((a, b) => Number(b.favorite) - Number(a.favorite)),
  )

  // QOL: drag-to-reorder. Persists the new order to disk via
  // `reorder_saved_servers`; the favorite-sort above is stable, so this
  // reorders within whichever favorite/non-favorite bucket a server is in.
  let dragServerId = $state<string | null>(null)
  function handleServerDragStart(id: string) {
    dragServerId = id
  }
  function handleServerDragOver(e: DragEvent) {
    e.preventDefault()
  }
  async function handleServerDrop(targetId: string) {
    if (!dragServerId || dragServerId === targetId) return
    const next = [...savedServers]
    const from = next.findIndex((s) => s.id === dragServerId)
    const to = next.findIndex((s) => s.id === targetId)
    if (from < 0 || to < 0) return
    const [moved] = next.splice(from, 1)
    next.splice(to, 0, moved)
    savedServers = next
    dragServerId = null
    try {
      await invoke('reorder_saved_servers', { orderedIds: next.map((s) => s.id) })
      invalidate(SAVED_KEY)
    } catch (e) {
      onToast?.(String(e), 'error')
      invalidate(SAVED_KEY)
      void openServers()
    }
  }

  type BedrockBackup = { name: string; file_path: string; size_bytes: number; created_at: string }
  let backups = $state<BedrockBackup[]>([])
  let backingUp = $state(false)
  const lastBackup = $derived(
    backups.length ? backups.reduce((m, b) => (b.created_at > m.created_at ? b : m)) : null,
  )
  async function loadBackups() {
    try {
      backups = await invoke<BedrockBackup[]>('list_bedrock_backups')
    } catch {
      backups = []
    }
  }
  async function backUpNow() {
    if (backingUp) return
    backingUp = true
    try {
      await invoke<string>('create_bedrock_backup', { instanceDir: '', label: null })
      onToast?.('Backup created', 'success')
      await loadBackups()
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      backingUp = false
    }
  }

  /** One row of any of the three lists. Selecting only fills the details column. */
  type Row = { kind: 'saved' | 'popular' | 'lan'; key: string; s: SavedServer }
  const savedRows = $derived(sortedSavedServers.map((s): Row => ({ kind: 'saved', key: 'saved:' + s.id, s })))
  const popularRows = $derived(unsavedSuggestions.map((s): Row => ({ kind: 'popular', key: 'popular:' + serverKey(s), s })))
  const lanRows = $derived(lanGames.map((g): Row => ({ kind: 'lan', key: 'lan:' + g.host + ':' + g.port, s: lanServer(g) })))
  let selectedKey = $state('')
  const selectedRow = $derived(
    [...savedRows, ...popularRows, ...lanRows].find((r) => r.key === selectedKey) ??
      // A popular server that was just saved has moved to My servers: follow it.
      savedRows.find((r) => 'popular:' + serverKey(r.s) === selectedKey) ??
      savedRows[0] ?? popularRows[0] ?? lanRows[0] ?? null,
  )

  function lanServer(g: LanGame): SavedServer {
    return { id: '', name: g.motd || 'LAN world', address: g.host, port: g.port, icon: '', icon_color: '', favorite: false, tags: [] }
  }

  /** Signal bars: 4 up to 50 ms, 3 up to 100, 2 up to 200, else 1. */
  function pingBars(ms: number): number {
    return ms <= 50 ? 4 : ms <= 100 ? 3 : ms <= 200 ? 2 : 1
  }

  // svelte-ignore state_referenced_locally
  if (!isJava) void loadBackups()
  openServers()
</script>

{#snippet headerActions()}
  <button
    type="button"
    class="panel-icon-btn"
    onclick={refreshServerStatuses}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip={t('tt.refreshServerStatus')}
    aria-label={t('tt.refreshServerStatus')}
    disabled={refreshing}
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class:spinning={refreshing}><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg>
  </button>
  <button
    type="button"
    class="btn-sm btn-primary"
    onclick={openAddServerModal}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip={t('tt.addNewServer')}
  >
    {@render plusIcon()}<span>Add server</span>
  </button>
{/snippet}

{#snippet plusIcon()}
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>
{/snippet}

{#snippet tile(s: SavedServer)}
  <span class="sv-tile" class:is-logo={isServerIconImage(s)} style="--tint:{s.icon_color || 'var(--accent)'}" aria-hidden="true">
    {#if isServerIconImage(s)}<img src={s.icon} alt="" loading="lazy" decoding="async" />{:else}{s.name.slice(0, 2)}{/if}
  </span>
{/snippet}

{#snippet serverRow(r: Row)}
  {@const s = r.s}
  {@const key = serverKey(s)}
  {@const st = _serverStatus.get(key)}
  {@const pinging = _serverStatus.has(key) && st == null}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <article
    class="sv-row"
    class:is-selected={selectedRow?.key === r.key}
    class:is-open={openServerMenuId !== '' && openServerMenuId === s.id}
    class:dragging={r.kind === 'saved' && dragServerId === s.id}
    draggable={r.kind === 'saved'}
    ondragstart={() => r.kind === 'saved' && handleServerDragStart(s.id)}
    ondragover={(e) => r.kind === 'saved' && handleServerDragOver(e)}
    ondrop={() => r.kind === 'saved' && handleServerDrop(s.id)}
    ondragend={() => (dragServerId = null)}
  >
    <button type="button" class="sv-pick" data-tooltip="{s.name} · {s.address}:{s.port}" aria-pressed={selectedRow?.key === r.key} onclick={() => (selectedKey = r.key)} onmousedown={(e) => e.stopPropagation()}>
      {@render tile(s)}
      <span class="sv-text">
        <span class="sv-name">{#if s.favorite}<span class="fav-on" role="img" aria-label="Favorite">&#9733;</span> {/if}{s.name}</span>
        <span class="sv-addr">{s.address}:{s.port}</span>
      </span>
    </button>
    <span class="sv-players">
      {#if st?.online}{playersLabel(st.players_online, st.players_max)}{:else if st}Offline{:else if pinging}Pinging…{/if}
    </span>
    {@render signal(st)}
    <button type="button" class="sv-icon-btn" data-tooltip={t('tt.copyAddress')} aria-label={t('tt.copyAddress')} onclick={() => copyServerAddress(s)} onmousedown={(e) => e.stopPropagation()}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 9h11v11H9zM5 15V4h11"/></svg>
    </button>
    {#if r.kind === 'saved'}
      <div class="sv-menu" onmousedown={(e) => e.stopPropagation()} role="presentation">
        <button type="button" class="sv-icon-btn" data-tooltip="Edit and more" aria-label="Edit and more" aria-expanded={openServerMenuId === s.id} onclick={() => toggleServerMenu(s.id)}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="12" cy="5" r="1.6"/><circle cx="12" cy="12" r="1.6"/><circle cx="12" cy="19" r="1.6"/></svg>
        </button>
        {#if openServerMenuId === s.id}
          <div class="tw-dropdown-menu">
            <button type="button" class="tw-dropdown-item" onclick={() => { closeServerMenu(); openEditServerModal(s) }}><span>Edit</span></button>
            <button type="button" class="tw-dropdown-item" onclick={() => { closeServerMenu(); copyServerAddress(s) }}><span>Copy address</span></button>
            <button type="button" class="tw-dropdown-item" onclick={() => { closeServerMenu(); toggleFavorite(s) }}><span>{s.favorite ? 'Unfavorite' : 'Favorite'}</span></button>
            <button type="button" class="tw-dropdown-item" onclick={() => { closeServerMenu(); deleteServer(s) }}><span>{t('tt.delete')}</span></button>
          </div>
        {/if}
      </div>
    {:else if r.kind === 'popular'}
      <button type="button" class="sv-icon-btn" data-tooltip="Save to My servers" aria-label="Save to My servers" disabled={isBusy('server-suggest:' + key)} onclick={() => saveSuggestedServer(s)} onmousedown={(e) => e.stopPropagation()}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 3h12v18l-6-4-6 4z"/></svg>
      </button>
    {/if}
    <button type="button" class="sv-btn sv-join" class:is-primary={selectedRow?.key === r.key} disabled={launchingKey !== null} onclick={() => launchAndConnect(s)} onmousedown={(e) => e.stopPropagation()}>
      {#if launchingKey === key}<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" class="spinning" aria-label="Joining"><path d="M12 3a9 9 0 1 0 9 9"/></svg>{:else}Join{/if}
    </button>
  </article>
{/snippet}

<!-- Ping: the number and the number of filled bars carry the meaning; colour only repeats it. -->
{#snippet signal(st: ServerStatus | null | undefined)}
  {@const bars = st?.online ? pingBars(st.latency_ms) : 0}
  <span class="sv-ping {st?.online ? pingClass(st.latency_ms) : ''}">
    <span class="sv-ms">{st?.online ? `${st.latency_ms} ms` : ''}</span>
    <svg width="18" height="14" viewBox="0 0 18 14" aria-hidden="true">
      {#each [0, 1, 2, 3] as i (i)}
        <rect class:on={i < bars} x={i * 5} y={9 - i * 3} width="3" height={5 + i * 3} rx="1" />
      {/each}
    </svg>
  </span>
{/snippet}

<PanelHeader title={t('nav.servers')} onBack={onBack} extraActions={headerActions} />

{#if !isJava}
  <SubTabs strip="worlds-servers" active="servers" onNavigate={(k) => onNavigate?.(k)} />
{/if}

<div class="panel-body sv-body">
  <div class="sv-col">
    <section class="sv-card">
      <div class="sv-head"><h2>My servers</h2><small>{savedServers.length}</small></div>
      {#if serversLoading && savedServers.length === 0}
        {#each Array(2) as _, i (i)}
          <div class="sv-row is-skeleton"><div class="sv-text"><div class="skeleton-block skeleton-line"></div><div class="skeleton-block skeleton-line skeleton-line-sm"></div></div></div>
        {/each}
      {:else if serversError && savedServers.length === 0}
        <div class="sv-empty">
          <span>Could not load saved servers</span>
          <small>{serversError}</small>
          <button type="button" class="sv-btn" onclick={openServers} onmousedown={(e) => e.stopPropagation()}>{t('common.retry')}</button>
        </div>
      {:else if savedServers.length === 0}
        <div class="sv-empty">
          <span>{t('empty.noSavedServersYet')}</span>
          <small>{isJava ? 'Add a server to join it in one click.' : t('empty.addMinecraftBedrockServerQuickLaunch')}</small>
          <button type="button" class="sv-btn is-primary" onclick={openAddServerModal} onmousedown={(e) => e.stopPropagation()}>{@render plusIcon()} Add server</button>
        </div>
      {:else}
        {#each savedRows as r (r.key)}{@render serverRow(r)}{/each}
      {/if}
    </section>

    {#if popularRows.length > 0}
      <section class="sv-card">
        <div class="sv-head"><h2>{t('x.popular')}</h2><small>{isJava ? 'Java' : 'Bedrock'} servers</small></div>
        {#each popularRows as r (r.key)}{@render serverRow(r)}{/each}
      </section>
    {/if}

    {#if isJava}
      <!-- Only Java announces "Open to LAN" worlds this way. -->
      <section class="sv-card">
        <div class="sv-head">
          <h2>On this network</h2>
          <button type="button" class="sv-btn sv-scan" onclick={scanLanGames} onmousedown={(e) => e.stopPropagation()} disabled={lanScanning} data-tooltip={t('tt.scanLocalNetworkOpenLanWorlds')}>
            {#if lanScanning}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true" class="spinning"><path d="M12 3a9 9 0 1 0 9 9"/></svg>{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M21 21l-5-5"/></svg>{/if}
            {lanScanning ? 'Scanning…' : 'Scan'}
          </button>
        </div>
        {#if lanError}
          <p class="sv-note error-text">{lanError}</p>
        {:else if !lanScanning && lanRows.length === 0}
          <p class="sv-note">No open worlds found. Open a world to LAN, then scan.</p>
        {/if}
        {#each lanRows as r (r.key)}{@render serverRow(r)}{/each}
      </section>
    {/if}
  </div>

  <aside class="sv-aside">
    {#if selectedRow}
      {@const s = selectedRow.s}
      {@const st = _serverStatus.get(serverKey(s))}
      <section class="sv-card sv-detail" aria-label="Selected server">
        <div class="sv-detail-top" data-tooltip="{s.name} · {s.address}:{s.port}">
          {@render tile(s)}
          <span class="sv-text">
            <span class="sv-name">{s.name}</span>
            <span class="sv-addr">{s.address}</span>
          </span>
        </div>
        <dl>
          <div><dt>Players</dt><dd>{st?.online ? playersLabel(st.players_online, st.players_max) : st ? 'Offline' : '-'}</dd></div>
          <div><dt>Ping</dt><dd>{st?.online ? `${st.latency_ms} ms` : '-'}</dd></div>
          <div><dt>{t('label.port')}</dt><dd>{s.port}</dd></div>
          {#if s.tags?.length}<div><dt>Tags</dt><dd>{s.tags.join(', ')}</dd></div>{/if}
        </dl>
        <button type="button" class="sv-btn is-primary" disabled={launchingKey !== null} onclick={() => launchAndConnect(s)} onmousedown={(e) => e.stopPropagation()}>
          <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 5l12 7-12 7z"/></svg>
          <span class="sv-join-name">{launchingKey === serverKey(s) ? 'Joining…' : `Join ${s.name}`}</span>
        </button>
        {#if selectedRow.kind === 'saved'}
          <div class="sv-pair">
            <button type="button" class="sv-btn" onclick={() => openEditServerModal(s)} onmousedown={(e) => e.stopPropagation()}>Edit</button>
            <button type="button" class="sv-btn" onclick={() => deleteServer(s)} onmousedown={(e) => e.stopPropagation()}>{t('tt.remove')}</button>
          </div>
        {:else if selectedRow.kind === 'popular'}
          <button type="button" class="sv-btn" disabled={isBusy('server-suggest:' + serverKey(s))} onclick={() => saveSuggestedServer(s)} onmousedown={(e) => e.stopPropagation()}>Save to My servers</button>
        {/if}
      </section>
    {/if}
    {#if !isJava}
      <section class="sv-card sv-detail">
        <div class="sv-head"><h2>Backups</h2>{#if backups.length}<small>{backups.length} saved</small>{/if}</div>
        <div class="sv-bk">
          {#if lastBackup}
            <span class="sv-bk-when">Last backup {formatRelativeTime(lastBackup.created_at)}</span>
            <span class="sv-addr">{lastBackup.name} · {formatSize(lastBackup.size_bytes)}</span>
          {:else}
            <span class="sv-addr">No backups yet</span>
          {/if}
        </div>
        <button type="button" class="sv-btn" disabled={backingUp} onclick={backUpNow} onmousedown={(e) => e.stopPropagation()}>{backingUp ? 'Backing up…' : 'Back up now'}</button>
        <button type="button" class="sv-btn" onclick={() => onNavigate?.('bedrockbackups')} onmousedown={(e) => e.stopPropagation()}>Manage backups</button>
      </section>
    {/if}
  </aside>
</div>

<!-- ── ADD/EDIT SERVER MODAL ── (Home.razor:4433-4477) -->
<svelte:window onkeydown={(e) => { if (e.key !== 'Escape') return; closeServerMenu(); if (serverModalOpen) closeServerModal() }} />

{#if serverModalOpen}
  <div
    class="modal-overlay"
    role="presentation"
    onclick={closeServerModal}
  >
    <div
      class="modal-box"
      role="presentation"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => { if (e.key === 'Enter' && e.target instanceof HTMLInputElement) { e.preventDefault(); void saveServerModal() } }}
    >
      <div class="modal-header">
        <span class="modal-title">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="color:var(--accent);margin-right:8px;"><path d="M4 4h16v6H4zM4 14h16v6H4zM8 7h.01M8 17h.01"/></svg>
          {editingServer == null ? 'Add server' : 'Edit server'}
        </span>
        <button class="modal-close-btn" onclick={closeServerModal} aria-label={t('tt.close')}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
        </button>
      </div>
      <div class="modal-body">
        <label class="modal-input-label" for="server-input-name">{t('label.displayName')}</label>
        <input
          id="server-input-name"
          class="modal-input"
          placeholder={t('ph.myServer')}
          bind:value={serverInputName}
          onkeydown={(e) => e.stopPropagation()}
        />

        <label class="modal-input-label" style="margin-top:8px;" for="server-input-address">Address (IP or hostname)</label>
        <input
          id="server-input-address"
          class="modal-input"
          placeholder="play.example.com"
          bind:value={serverInputAddress}
          onkeydown={(e) => e.stopPropagation()}
        />

        <label class="modal-input-label" style="margin-top:8px;" for="server-input-port">{t('label.port')}</label>
        <input
          id="server-input-port"
          class="modal-input"
          type="number"
          placeholder={String(defaultPort)}
          bind:value={serverInputPort}
          onkeydown={(e) => e.stopPropagation()}
        />

        <label class="modal-input-label" style="margin-top:8px;" for="server-input-tags">Tags (comma-separated)</label>
        <input
          id="server-input-tags"
          class="modal-input"
          placeholder="pvp, survival, friends"
          bind:value={serverInputTags}
          onkeydown={(e) => e.stopPropagation()}
        />

        {#if serverInputError}
          <span class="error-text" style="display:block;margin-top:8px;">{serverInputError}</span>
        {/if}

        <div class="modal-btn-row" style="margin-top:16px;">
          <button type="button" class="btn-sm" onclick={closeServerModal}>{t('common.cancel')}</button>
          <button type="button" class="btn-sm btn-primary" onclick={saveServerModal} disabled={isBusy('server-save')}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 3h11l3 3v13H5zM8 3v5h7V3M8 21v-6h8v6"/></svg> {t('common.save')}
          </button>
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  .sv-body { display: grid; grid-template-columns: minmax(0, 1fr) 300px; gap: 16px; align-items: start; align-content: start; padding: 16px 24px; }
  .sv-col { min-width: 0; display: flex; flex-direction: column; gap: 16px; container-type: inline-size; }
  .sv-aside { min-width: 0; display: flex; flex-direction: column; gap: 16px; }
  @media (max-width: 1000px) {
    .sv-body { grid-template-columns: minmax(0, 1fr); }
  }
  .sv-card { display: flex; flex-direction: column; gap: 4px; padding: 16px; border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); min-width: 0; }
  .sv-head { display: flex; align-items: center; gap: 8px; }
  .sv-head h2 { margin: 0; font-size: 14px; font-weight: 600; color: var(--text); }
  .sv-head small { font-size: 12px; color: var(--text-dim); }
  .sv-note { margin: 4px 0 0; font-size: 13px; color: var(--text-muted); }
  .sv-note.error-text { color: var(--danger-text); }

  .sv-row { display: flex; align-items: center; gap: 12px; min-width: 0; min-height: 64px; padding: 8px 12px; box-sizing: border-box; border-radius: 12px; border: 1px solid transparent; }
  .sv-row:hover { background: var(--bg-item); }
  .sv-row.is-selected { background: var(--bg-raised); border-color: var(--accent); }
  .sv-row.is-open { position: relative; z-index: 20; }
  .sv-row.dragging { opacity: 0.55; }
  .sv-row.is-skeleton { pointer-events: none; }
  .sv-pick { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; padding: 0; border: 0; background: transparent; font-family: inherit; text-align: left; cursor: pointer; border-radius: 10px; }
  .sv-pick:focus-visible, .sv-btn:focus-visible, .sv-icon-btn:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .sv-tile { width: 40px; height: 40px; flex: none; display: grid; place-items: center; overflow: hidden; border-radius: 10px; background: color-mix(in srgb, var(--tint) 35%, var(--bg-raised)); color: var(--text); font-size: 13px; font-weight: 600; }
  .sv-tile.is-logo { background: var(--bg-item-hover); }
  .sv-tile img { width: 100%; height: 100%; padding: 4px; box-sizing: border-box; object-fit: contain; }
  .sv-text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .sv-name, .sv-addr { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sv-name { font-size: 14px; font-weight: 600; color: var(--text); }
  .sv-addr { font-size: 12px; color: var(--text-dim); }
  .fav-on { color: var(--warn-text); }
  .sv-players { flex: none; font-size: 13px; color: var(--text-muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .sv-ping { flex: none; width: 84px; display: flex; align-items: center; justify-content: flex-end; gap: 6px; font-size: 12px; font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .sv-ms { color: var(--text-muted); }
  .sv-ping rect { fill: var(--line-strong); }
  .sv-ping rect.on { fill: currentColor; }
  .sv-ping.ping-good { color: var(--ok-text); }
  .sv-ping.ping-slow { color: var(--warn-text); }
  .sv-ping.ping-bad { color: var(--danger-text); }
  @container (max-width: 560px) {
    .sv-players { display: none; }
  }
  @container (max-width: 420px) {
    .sv-ping { display: none; }
  }

  .sv-icon-btn { width: 32px; height: 32px; flex: none; display: grid; place-items: center; padding: 0; border-radius: 10px; border: 1px solid transparent; background: transparent; color: var(--text-muted); cursor: pointer; }
  .sv-icon-btn:hover:not(:disabled) { background: var(--bg-item-hover); border-color: var(--line-strong); color: var(--text); }
  .sv-menu { position: relative; flex: none; }
  .sv-btn { height: 36px; flex: none; display: inline-flex; align-items: center; justify-content: center; gap: 8px; padding: 0 16px; min-width: 0; border-radius: 10px; background: var(--bg-item); border: 1px solid var(--line-strong); color: var(--text); font-family: inherit; font-size: 13px; font-weight: 600; white-space: nowrap; cursor: pointer; }
  .sv-btn:hover:not(:disabled) { background: var(--bg-item-hover); }
  .sv-btn.is-primary { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }
  .sv-btn.is-primary:hover:not(:disabled) { background: var(--accent-hover); }
  .sv-btn:disabled, .sv-icon-btn:disabled { cursor: default; color: var(--text-dim); background: var(--bg-inset); border-color: var(--line); }
  .sv-join { width: 64px; padding: 0; }
  .sv-scan { margin-left: auto; }
  .sv-empty { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 16px; text-align: center; }
  .sv-empty span { font-size: 14px; font-weight: 600; color: var(--text); }
  .sv-empty small { max-width: 52ch; font-size: 12px; color: var(--text-muted); text-wrap: balance; }
  .sv-empty .sv-btn { margin-top: 4px; }

  .sv-detail { gap: 12px; }
  .sv-detail-top { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .sv-detail dl { margin: 0; display: flex; flex-direction: column; gap: 8px; font-size: 13px; }
  .sv-detail dl div { display: flex; justify-content: space-between; gap: 12px; }
  .sv-detail dt { color: var(--text-dim); }
  .sv-detail dd { margin: 0; min-width: 0; overflow-wrap: anywhere; color: var(--text); font-variant-numeric: tabular-nums; text-align: right; }
  .sv-join-name { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .sv-pair { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .sv-bk { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .sv-bk-when { font-size: 14px; font-weight: 600; color: var(--text); }
</style>
