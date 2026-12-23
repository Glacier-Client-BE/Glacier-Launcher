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
  import { convertFileSrc } from '@tauri-apps/api/core'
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
    if (settings.SelectedClient === 'Flarial Client') {
      return await invoke<string>('flarial_client_path')
    } else if (settings.SelectedClient === 'OderSo Client') {
      return await invoke<string>('oderso_client_path')
    } else if (settings.SelectedClient === 'LeviLamina Client') {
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
  let _confirmDeleteServerId = $state('')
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

  /** `:N0` group separators, as in `RenderServerStatus`. */
  /** Ping speed for colour: under 120 ms fine, under 300 ms slow, else bad. */
  function pingClass(ms: number): string {
    return ms < 120 ? 'ping-good' : ms < 300 ? 'ping-slow' : 'ping-bad'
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
    for (const s of [...savedServers, ..._serverSuggestions]) {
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

  /** Inline two-step confirm, matching BedrockBackupsView/InstancesView. */
  function confirmDeleteServer(id: string) {
    _confirmDeleteServerId = id
  }
  function cancelDeleteServer() {
    _confirmDeleteServerId = ''
  }

  /** Port of `DeleteServer` (Home.Panels.cs:162-167). */
  function deleteServer(s: SavedServer) {
    _confirmDeleteServerId = ''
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

  /** Port of `GetServerIconClass` (Home.Panels.cs:194-195). */
  function getServerIconClass(s: SavedServer) {
    return !s.icon || !s.icon.trim() ? 'fa-solid fa-server' : s.icon
  }

  /** Port of `GetServerIconStyle` (Home.Panels.cs:197-201). Image icons render on
   *  a neutral surface rather than tinted behind a glyph. */
  function getServerIconStyle(s: SavedServer) {
    if (isServerIconImage(s)) return 'background:var(--bg-item-hover);'
    const color = !s.icon_color || !s.icon_color.trim() ? 'var(--accent)' : s.icon_color
    return `background:${color};`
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

  type BedrockWorld = { name: string; folder_path: string; size_bytes: number; modified_at: string; icon_path: string | null }
  type BedrockBackup = { name: string; file_path: string; size_bytes: number; created_at: string }
  let worlds = $state<BedrockWorld[]>([])
  let worldsLoading = $state(true)
  let worldsError = $state('')
  let backups = $state<BedrockBackup[]>([])
  let backingUp = $state(false)
  const lastBackup = $derived(
    backups.length ? backups.reduce((m, b) => (b.created_at > m.created_at ? b : m)) : null,
  )
  async function loadWorlds() {
    try {
      const list = await invoke<BedrockWorld[]>('list_bedrock_worlds', { instanceDir: '' })
      worlds = [...list].sort((a, b) => (b.modified_at > a.modified_at ? 1 : -1))
    } catch (e) {
      worlds = []
      worldsError = String(e)
    } finally {
      worldsLoading = false
    }
  }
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
  // svelte-ignore state_referenced_locally
  if (!isJava) {
    void loadWorlds()
    void loadBackups()
  }
  openServers()
</script>

{#snippet headerActions()}
    <button
      class="panel-icon-btn versions-sort-btn"
      onclick={refreshServerStatuses}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.refreshServerStatus')}
      disabled={refreshing}
    >
      {#if refreshing}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class="spinning"><path d="M12 3a9 9 0 1 0 9 9"/></svg>{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/></svg>{/if}
      <span>{t('common.refresh')}</span>
    </button>
    <button
      class="btn-sm btn-primary"
      onclick={openAddServerModal}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.addNewServer')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>
      <span>{t('x.add')}</span>
    </button>
{/snippet}
<PanelHeader title={t('nav.servers')} onBack={onBack} extraActions={headerActions} />

{#if !isJava}
  <SubTabs strip="worlds-servers" active="servers" onNavigate={(k) => onNavigate?.(k)} />
{/if}

<div class="panel-body ws-body">
<div class="ws-main">
  {#if !isJava}
  <div class="ws-head"><span class="ws-title">Worlds</span><small>Bedrock worlds, most recent first</small></div>
  {#if worldsLoading && worlds.length === 0}
    <div class="ws-grid">
      {#each Array(4) as _, i (i)}<div class="ws-card is-skeleton"><div class="skeleton-block skeleton-line"></div><div class="skeleton-block skeleton-line skeleton-line-sm"></div></div>{/each}
    </div>
  {:else if worlds.length === 0}
    <div class="ws-empty">{worldsError ? worldsError : 'No Bedrock worlds found yet.'}</div>
  {:else}
    <div class="ws-grid">
      {#each worlds.slice(0, 12) as w (w.folder_path)}
        <div class="ws-card">
          <div class="ws-card-top">
            {#if w.icon_path}<img class="ws-thumb" src={convertFileSrc(w.icon_path)} alt="" loading="lazy" decoding="async" />{:else}<span class="ws-check" aria-hidden="true"></span>{/if}
            <div class="ws-card-name" title={w.name}>{w.name}</div>
          </div>
          <div class="ws-card-meta">Bedrock · {formatSize(w.size_bytes)} · Played {formatRelativeTime(w.modified_at)}</div>
          <div class="ws-card-actions">
            <button type="button" class="ws-play" onclick={() => onNavigate?.('bedrockworlds')} onmousedown={(e) => e.stopPropagation()}>
              <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 5l12 7-12 7z"/></svg> Open
            </button>
            <button type="button" class="ws-more" aria-label="Backups" data-tooltip="Backups" onclick={() => onNavigate?.('bedrockbackups')} onmousedown={(e) => e.stopPropagation()}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M5 12h.01M12 12h.01M19 12h.01"/></svg>
            </button>
          </div>
        </div>
      {/each}
    </div>
  {/if}

  {/if}

  {#if unsavedSuggestions.length > 0}
    <span class="panel-section-label">{t('x.popular')}</span>
    <div class="sv-rows">
    {#each unsavedSuggestions as s (s.address + ':' + s.port)}
      {@const hasStatus = _serverStatus.has(serverKey(s))}
      {@const st = _serverStatus.get(serverKey(s))}
      {@const tint = s.icon_color || 'var(--accent)'}
      <article class="sv-row" style="--cv-tint:{tint}">
        <div class="sv-icon" style={getServerIconStyle(s)} aria-hidden="true">
          {#if isServerIconImage(s)}
            <img src={s.icon} alt="" loading="lazy" decoding="async" class="sv-icon-img" />
          {:else}
            <i class={getServerIconClass(s)}></i>
          {/if}
        </div>
        <div class="sv-main">
          <div class="sv-name" title={s.name}>{s.name}</div>
          <div class="sv-row-meta" title="{s.address}:{s.port}">
            <span class="sv-addr">{s.address}:{s.port}</span>
          </div>
        </div>
        {#if hasStatus}
          {#if st == null}
            <span class="server-ping checking">Pinging…</span>
          {:else}
            <span class="server-ping {st.online ? `online ${pingClass(st.latency_ms)}` : 'offline'}">
              <span class="ping-dot"></span>{st.online
                ? `${playersLabel(st.players_online, st.players_max)} · ${st.latency_ms} ms`
                : 'Offline'}
            </span>
          {/if}
        {/if}
        <div class="sv-actions">
            <button
              type="button"
              class="lib-more"
              data-tooltip={t('tt.copyAddress')}
              aria-label={t('tt.copyAddress')}
              onclick={() => copyServerAddress(s)}
              onmousedown={(e) => e.stopPropagation()}
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 9h11v11H9zM5 15V4h11"/></svg>
            </button>
            <button
              type="button"
              class="lib-more"
              data-tooltip="Save"
              aria-label="Save"
              onclick={() => saveSuggestedServer(s)}
              disabled={isBusy('server-suggest:' + serverKey(s))}
              onmousedown={(e) => e.stopPropagation()}
            >
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 3h12v18l-6-4-6 4z"/></svg>
            </button>
            <button
              type="button"
              class="lib-more"
              data-tooltip="Launch & connect"
              aria-label="Launch & connect"
              disabled={launchingKey !== null}
              onclick={() => launchAndConnect(s)}
              onmousedown={(e) => e.stopPropagation()}
            >
              {#if launchingKey === serverKey(s)}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class="spinning"><path d="M12 3a9 9 0 1 0 9 9"/></svg>{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 5l12 7-12 7z"/></svg>{/if}
            </button>
        </div>
      </article>
    {/each}
    </div>
  {/if}

  {#if isJava}
  <!-- Only Java announces "Open to LAN" worlds this way. -->
  <div class="panel-section-label-row sv-lan-head">
    <span class="panel-section-label">{t('x.lanGames')}</span>
    <button
      type="button"
      class="btn-sm"
      onclick={scanLanGames}
      onmousedown={(e) => e.stopPropagation()}
      disabled={lanScanning}
      data-tooltip={t('tt.scanLocalNetworkOpenLanWorlds')}
    >
      {#if lanScanning}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class="spinning"><path d="M12 3a9 9 0 1 0 9 9"/></svg>{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M21 21l-5-5"/></svg>{/if}
      {lanScanning ? 'Scanning…' : 'Scan'}
    </button>
  </div>
  {#if lanError}
    <span class="error-text" style="display:block;margin:4px 0;">{lanError}</span>
  {:else if !lanScanning && lanGames.length === 0}
    <small style="color:var(--text-muted);display:block;margin:4px 0 8px;">
      No LAN worlds found yet. Open a world to LAN on this network, then Scan.
    </small>
  {/if}
  <div class="sv-rows">
  {#each lanGames as g (g.host + ':' + g.port)}
    <div class="sv-row">
      <div class="sv-icon" style="background:var(--bg-item-hover);" aria-hidden="true">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 11l9-7 9 7v9H3z"/><path d="M9 20v-5h6v5"/></svg>
      </div>
      <div class="sv-main">
        <div class="sv-name" title={g.motd || 'LAN World'}>{g.motd || 'LAN World'}</div>
        <div class="sv-row-meta" title="{g.host}:{g.port}"><span class="sv-addr">{g.host}:{g.port}</span></div>
      </div>
      <div class="sv-actions">
        <button type="button" class="ws-join" disabled={launchingKey !== null} onclick={() => launchAndConnect({ id: '', name: g.motd || 'LAN world', address: g.host, port: g.port, icon: '', icon_color: '', favorite: false, tags: [] })} onmousedown={(e) => e.stopPropagation()}>Join</button>
        <button
          type="button"
          class="lib-more"
          data-tooltip={t('tt.copyAddress')}
          aria-label={t('tt.copyAddress')}
          onclick={() => copyServerAddress({ id: '', name: g.motd, address: g.host, port: g.port, icon: '', icon_color: '', favorite: false, tags: [] })}
          onmousedown={(e) => e.stopPropagation()}
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 9h11v11H9zM5 15V4h11"/></svg>
        </button>
      </div>
    </div>
  {/each}
  </div>
  {/if}
</div>
<aside class="ws-aside">
  <div class="ws-side-card">
    <div class="ws-side-head"><span class="ws-side-title">Servers</span><small>{savedServers.length} saved</small></div>
    {#if serversLoading && savedServers.length === 0}
      {#each Array(3) as _, i (i)}<div class="ws-srv is-skeleton"><div class="ws-srv-ico"></div><div class="sv-main"><div class="skeleton-block skeleton-line"></div></div></div>{/each}
    {:else if serversError && savedServers.length === 0}
      <small class="ws-side-note">Could not load saved servers: {serversError}</small>
      <button type="button" class="ws-add" onclick={openServers} onmousedown={(e) => e.stopPropagation()}>{t('common.retry')}</button>
    {:else if savedServers.length === 0}
      <small class="ws-side-note">{t('empty.noSavedServersYet')}.{isJava ? '' : ' ' + t('empty.addMinecraftBedrockServerQuickLaunch')}</small>
    {/if}
    {#each sortedSavedServers as s (s.id)}
      {@const st = _serverStatus.get(serverKey(s))}
      {@const hasStatus = _serverStatus.has(serverKey(s))}
      <article class="ws-srv {dragServerId === s.id ? 'dragging' : ''} {openServerMenuId === s.id ? 'sv-row-open' : ''}" draggable="true"
        ondragstart={() => handleServerDragStart(s.id)} ondragover={handleServerDragOver} ondrop={() => handleServerDrop(s.id)} ondragend={() => (dragServerId = null)}>
        <div class="ws-srv-ico" style={getServerIconStyle(s)} aria-hidden="true">
          {#if isServerIconImage(s)}<img src={s.icon} alt="" loading="lazy" decoding="async" class="sv-icon-img" />{:else}{s.name.slice(0, 2)}{/if}
        </div>
        <div class="sv-main">
          <div class="ws-srv-name" title="{s.address}:{s.port}">{#if s.favorite}<span class="fav-on">&#9733;</span> {/if}{s.name}</div>
          <div class="ws-srv-sub">{#if hasStatus && st != null && st.online}{playersLabel(st.players_online, st.players_max)}{:else if hasStatus && st == null}Pinging…{:else}{s.address}{/if}</div>
        </div>
        {#if hasStatus && st != null}
          <span class="ws-ping server-ping {st.online ? `online ${pingClass(st.latency_ms)}` : 'offline'}">{st.online ? `${st.latency_ms} ms` : 'Offline'}</span>
        {/if}
        <button type="button" class="ws-join" disabled={launchingKey !== null} onclick={() => launchAndConnect(s)} onmousedown={(e) => e.stopPropagation()}>
          {#if launchingKey === serverKey(s)}<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" class="spinning" aria-hidden="true"><path d="M12 3a9 9 0 1 0 9 9"/></svg>{:else}Join{/if}
        </button>
        <div style="position:relative;" onmousedown={(e) => e.stopPropagation()}>
          <button type="button" class="ws-srv-more" data-tooltip="More" aria-label="More" onclick={() => toggleServerMenu(s.id)}>
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M12 5h.01M12 12h.01M12 19h.01"/></svg>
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
      </article>
    {/each}
    <button type="button" class="ws-add" onclick={openAddServerModal} onmousedown={(e) => e.stopPropagation()} data-tooltip={t('tt.addNewServer')}>+ Add server</button>
  </div>
  {#if !isJava}
  <div class="ws-side-card">
    <div class="ws-side-head"><span class="ws-side-title">Backups</span>{#if backups.length}<small>{backups.length} saved</small>{/if}</div>
    <div class="ws-bk-label">Last backup</div>
    {#if lastBackup}
      <div class="ws-bk-when">{formatRelativeTime(lastBackup.created_at)}</div>
      <div class="ws-bk-sub">{lastBackup.name} · {formatSize(lastBackup.size_bytes)}</div>
    {:else}
      <div class="ws-bk-sub">No backups yet</div>
    {/if}
    <button type="button" class="ws-add" disabled={backingUp} onclick={backUpNow} onmousedown={(e) => e.stopPropagation()}>{backingUp ? 'Backing up…' : 'Back up now'}</button>
    <button type="button" class="ws-add" onclick={() => onNavigate?.('bedrockbackups')} onmousedown={(e) => e.stopPropagation()}>Manage backups</button>
  </div>
  {/if}
</aside>
</div>

<!-- ── ADD/EDIT SERVER MODAL ── (Home.razor:4433-4477) -->
<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && serverModalOpen) closeServerModal() }} />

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
  /* Board rows: 16px-radius cards on var(--bg-panel), 64px tall, 14px/600 name over
     12px meta, a 10px status dot and 36px trailing actions. */
  .sv-rows {
    display: flex;
    flex-direction: column;
    gap: 0;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    overflow: visible;
  }
  .sv-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 56px;
    padding: 10px 16px;
    box-sizing: border-box;
    border-radius: 0;
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--line-strong);
    transition: background-color var(--t), border-color var(--t), opacity var(--t);
  }
  .sv-row:hover { background: var(--bg-item); }
  .sv-row:first-child { border-radius: 16px 16px 0 0; }
  .sv-row:last-child { border-bottom: 0; border-radius: 0 0 16px 16px; }
  .sv-row:only-child { border-radius: 16px; }
  .sv-row.is-skeleton {
    pointer-events: none;
  }
  /* Reordering feedback: the dragged row fades, its menu stays above the rest. */
  .sv-row.dragging {
    opacity: 0.55;
  }
  .sv-row.sv-row-open {
    position: relative;
    z-index: 20;
  }
  .sv-icon {
    width: 36px;
    height: 36px;
    flex: none;
    display: grid;
    place-items: center;
    overflow: hidden;
    border-radius: 10px;
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 600;
  }
  .sv-icon i {
    font-size: 15px;
  }
  .sv-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .sv-name {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sv-row-meta {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }
  .sv-addr {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sv-row-meta .server-tags {
    margin-top: 0;
    flex: none;
    flex-wrap: nowrap;
    overflow: hidden;
  }
  .server-ping {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: none;
    margin-top: 0;
    min-width: 5ch;
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
    transition: color var(--dur-base, 180ms) ease-out, opacity var(--dur-base, 180ms) ease-out;
  }
  .sv-row .server-ping .ping-dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: currentColor;
    box-shadow: none;
    flex: none;
  }
  .sv-row .server-ping.checking {
    color: var(--text-dim);
    opacity: 1;
  }
  .sv-row .server-ping.online {
    color: var(--green);
  }
  .sv-row .server-ping.online.ping-slow {
    color: var(--orange);
  }
  .sv-row .server-ping.online.ping-bad,
  .sv-row .server-ping.offline {
    color: var(--red);
  }
  @media (prefers-reduced-motion: reduce) {
    .server-ping { transition: none; }
  }
  .sv-actions {
    position: relative;
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .sv-actions .lib-more {
    width: 36px;
    height: 36px;
    margin-left: 0;
    border-radius: 10px;
    background: transparent;
    border: 1px solid transparent;
    color: var(--text-muted);
  }
  .sv-actions .lib-more:hover:not(:disabled) {
    background: var(--bg-raised);
    border-color: var(--line-strong);
    color: var(--text);
  }
  .sv-actions .lib-more.is-danger {
    border-color: rgba(240, 71, 71, 0.32);
    color: #ff8a8a;
  }
  .sv-actions .lib-more[aria-pressed='true'] {
    background: var(--bg-raised);
  }
  .fav-on {
    color: var(--orange);
  }
  .sv-lan-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 32px;
    margin-top: 12px;
  }
  .sv-empty-action { margin-top: 8px; }
  .sv-icon-img {
    width: 100%;
    height: 100%;
    padding: 4px;
    box-sizing: border-box;
    object-fit: contain;
  }
  /* Shared empty-state: 22px glyph at 45% opacity. */
  .empty-state > svg {
    width: 22px;
    height: 22px;
    opacity: 0.45;
  }
  .ws-body { display: grid; grid-template-columns: minmax(0, 1fr) 318px; gap: 20px; align-items: start; padding: 16px 24px; }
  .ws-main { min-width: 0; display: flex; flex-direction: column; gap: 12px; }
  .ws-head { display: flex; align-items: baseline; gap: 8px; }
  .ws-title { font-size: 14px; font-weight: 600; color: var(--text); }
  .ws-head small { font-size: 12px; color: var(--text-dim); }
  .ws-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .ws-card { border-radius: 14px; background: var(--bg-panel); border: 1px solid var(--line); padding: 14px 12px; display: flex; flex-direction: column; gap: 6px; min-width: 0; }
  .ws-card-top { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .ws-check { width: 16px; height: 16px; border-radius: 4px; border: 1.5px solid var(--text-dim); flex: none; }
  .ws-thumb { width: 24px; height: 24px; border-radius: 6px; object-fit: cover; flex: none; }
  .ws-card-name { font-size: 14px; font-weight: 600; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ws-card-meta { font-size: 12px; color: var(--text-dim); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ws-card-actions { display: flex; gap: 8px; margin-top: 6px; }
  .ws-play, .ws-more, .ws-add, .ws-join, .ws-srv-more { font-weight: 600; font-size: 12px; font-family: inherit; cursor: pointer; color: var(--text); background: var(--bg-item); border: 1px solid var(--line-strong); border-radius: 10px; }
  .ws-play { flex: 1; height: 32px; display: flex; align-items: center; justify-content: center; gap: 6px; }
  .ws-more { width: 32px; height: 32px; display: grid; place-items: center; color: var(--text-muted); }
  .ws-play:hover, .ws-more:hover, .ws-add:hover:not(:disabled), .ws-join:hover:not(:disabled), .ws-srv-more:hover { background: var(--bg-raised); }
  .ws-card.is-skeleton { min-height: 84px; }
  .ws-empty { padding: 16px; font-size: 13px; color: var(--text-dim); border-radius: 14px; background: var(--bg-panel); border: 1px solid var(--line); }
  .ws-aside { display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .ws-side-card { border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); padding: 16px; display: flex; flex-direction: column; gap: 12px; }
  .ws-side-head { display: flex; align-items: baseline; gap: 8px; }
  .ws-side-title { font-size: 14px; font-weight: 600; color: var(--text); }
  .ws-side-head small, .ws-side-note, .ws-bk-label, .ws-bk-sub { font-size: 12px; color: var(--text-dim); }
  .ws-bk-when { font-size: 14px; font-weight: 600; color: var(--text); }
  .ws-srv { display: flex; align-items: center; gap: 10px; min-width: 0; }
  .ws-srv.dragging { opacity: .55; }
  .ws-srv-ico { width: 40px; height: 40px; flex: none; border-radius: 10px; display: grid; place-items: center; overflow: hidden; font-size: 12px; font-weight: 600; color: var(--text-muted); }
  .ws-srv-name { font-size: 13px; font-weight: 600; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ws-srv-sub { font-size: 12px; color: var(--text-dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ws-ping { font-size: 12px; }
  .ws-join { height: 28px; padding: 0 12px; }
  .ws-srv-more { width: 24px; height: 28px; display: grid; place-items: center; background: transparent; border-color: transparent; color: var(--text-dim); }
  .ws-add { height: 40px; border-style: dashed; color: var(--text-muted); }
  .ws-add:disabled, .ws-join:disabled { opacity: .5; cursor: default; }
  .ws-srv-ico .sv-icon-img { padding: 4px; }
</style>
