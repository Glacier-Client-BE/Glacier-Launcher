<script lang="ts">
  import { invoke, convertFileSrc } from '@tauri-apps/api/core'
  import { invokeCached } from './lib/invokeCache'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import type { LauncherSettings } from './lib/settings'
  import { accountSettingsPatch } from './lib/settings'
  import { SettingsSaver, diffSettings, pickSettings, type SettingsPatch } from './lib/settingsStore'
  import { setLanguage } from './lib/i18nStore.svelte'
  import PanelHeader from './lib/components/PanelHeader.svelte'
  // ThemeStudioView is no longer a standalone panel — it's embedded inside
  // SettingsView's Looks category — but SettingsView itself imports it.
  import Footer from './lib/Footer.svelte'
  import Modal from './lib/components/Modal.svelte'
  import NotificationsFlyout from './lib/components/NotificationsFlyout.svelte'
  import ChangelogPreview from './lib/components/ChangelogPreview.svelte'
  import HomeInstanceCard from './lib/components/HomeInstanceCard.svelte'
  import HomeSkin from './lib/components/HomeSkin.svelte'
  import LazyView from './lib/components/LazyView.svelte'
  // Panel views are code-split: each loads on first open (see LazyView).
  const views = {
    InstancesView: () => import('./lib/InstancesView.svelte'),
    JavaInstancesView: () => import('./lib/JavaInstancesView.svelte'),
    LevelDatEditorView: () => import('./lib/LevelDatEditorView.svelte'),
    BedrockWorldsView: () => import('./lib/BedrockWorldsView.svelte'),
    BedrockPacksView: () => import('./lib/BedrockPacksView.svelte'),
    BrowseAddonsView: () => import('./lib/BrowseAddonsView.svelte'),
    BedrockBackupsView: () => import('./lib/BedrockBackupsView.svelte'),
    BedrockScreenshotsView: () => import('./lib/BedrockScreenshotsView.svelte'),
    ClientsView: () => import('./lib/ClientsView.svelte'),
    SettingsView: () => import('./lib/SettingsView.svelte'),
    JavaModsView: () => import('./lib/JavaModsView.svelte'),
    ModpacksView: () => import('./lib/ModpacksView.svelte'),
    VersionsView: () => import('./lib/VersionsView.svelte'),
    TweaksView: () => import('./lib/TweaksView.svelte'),
    ServersView: () => import('./lib/ServersView.svelte'),
    LogsPanel: () => import('./lib/LogsPanel.svelte'),
    StatsPanel: () => import('./lib/StatsPanel.svelte'),
    LeviLaminaModsView: () => import('./lib/LeviLaminaModsView.svelte'),
    MCVersionsView: () => import('./lib/MCVersionsView.svelte'),
    ProfileView: () => import('./lib/ProfileView.svelte'),
    ImportLauncherView: () => import('./lib/ImportLauncherView.svelte'),
    JavaBackupsView: () => import('./lib/JavaBackupsView.svelte'),
    SkinLibraryView: () => import('./lib/SkinLibraryView.svelte'),
    JavaScreenshotsView: () => import('./lib/JavaScreenshotsView.svelte'),
    InstanceWizard: () => import('./lib/InstanceWizard.svelte'),
    InstanceDetailView: () => import('./lib/InstanceDetailView.svelte'),
    SystemCheckView: () => import('./lib/SystemCheckView.svelte'),
    SyncPacksView: () => import('./lib/SyncPacksView.svelte'),
    LauncherClientsView: () => import('./lib/LauncherClientsView.svelte'),
    PackToolsView: () => import('./lib/PackToolsView.svelte'),
    HorizonVersionsView: () => import('./lib/HorizonVersionsView.svelte'),
    HorizonInstancesView: () => import('./lib/HorizonInstancesView.svelte'),
    HorizonModsView: () => import('./lib/HorizonModsView.svelte'),
    HorizonWorldsView: () => import('./lib/HorizonWorldsView.svelte'),
    HorizonServersView: () => import('./lib/HorizonServersView.svelte'),
    HorizonLaunchView: () => import('./lib/HorizonLaunchView.svelte'),
    BedrockVanillaVersionsView: () => import('./lib/BedrockVanillaVersionsView.svelte'),
    UtilitiesView: () => import('./lib/UtilitiesView.svelte'),
    ClientLibraryView: () => import('./lib/ClientLibraryView.svelte'),
    DownloadsView: () => import('./lib/DownloadsView.svelte'),
    NewsView: () => import('./lib/NewsView.svelte'),
    CreditsView: () => import('./lib/CreditsView.svelte'),
    GamesGridView: () => import('./lib/GamesGridView.svelte'),
    GamePage: () => import('./lib/GamePage.svelte'),
    GamesVersionsView: () => import('./lib/GamesVersionsView.svelte'),
    GamesModsView: () => import('./lib/GamesModsView.svelte'),
    GamesPacksView: () => import('./lib/GamesPacksView.svelte'),
    GamesSavesView: () => import('./lib/GamesSavesView.svelte'),
  } as const
  import { registerPrewarm } from './lib/ui/prewarm'
  import { setToastHandler, type ToastOptions } from './lib/ui/toastBus'
  import { prewarm } from './lib/ui/prewarm'
  import { once, isBusy } from './lib/ui/once'
  import { deferDelete } from './lib/ui/undo'
  import { safeTriangle } from './lib/ui/safeTriangle'
  registerPrewarm(views)
  import { listen } from '@tauri-apps/api/event'
  import { isPermissionGranted, requestPermission, sendNotification } from '@tauri-apps/plugin-notification'
  import OnboardingModal from './lib/OnboardingModal.svelte'
  import CrashFixDialog, { type CrashReport } from './lib/CrashFixDialog.svelte'
  import RepairDialog from './lib/RepairDialog.svelte'
  import UpdateAvailableModal from './lib/components/UpdateAvailableModal.svelte'
  import OnboardingChecklist from './lib/OnboardingChecklist.svelte'
  import { horizonSelection } from './lib/horizon/selection.svelte'
  import Panorama from './lib/games/Panorama.svelte'
  import { gameState } from './lib/games/state.svelte'
  import { look, moodNow } from './lib/games/look.svelte'
  import { systemCheck } from './lib/systemCheck.svelte'
  import ClientUpdateBadge from './lib/ClientUpdateBadge.svelte'
  import { t, LANGUAGES } from './lib/i18n'
  import type { BedrockInstance, JavaInstance, SavedServer } from './lib/settings'
  import { describeInstance, instanceColor, instanceInitials, loaderMeta } from './lib/javaInstances'

  type View =
    | 'home'
    | 'clients'
    | 'instances'
    | 'java-instances'
    | 'bedrockworlds'
    | 'bedrockpacks'
    | 'bedrock-addons'
    | 'bedrockbackups'
    | 'bedrockscreenshots'
    | 'leveldat'
    | 'settings'
    | 'java-mods'
    | 'modpacks'
    | 'versions'
    | 'tweaks'
    | 'servers'
    | 'logs'
    | 'stats'
    | 'levilamina-mods'
    | 'mc-versions'
    | 'launchers'
    | 'pack-tools'
    | 'horizon'
    | 'horizon-instances'
    | 'horizon-mods'
    | 'horizon-worlds'
    | 'horizon-servers'
    | 'horizon-launch'
    | 'bedrock-versions'
    | 'profile'
    | 'java-screenshots'
    | 'java-backups'
    | 'skinlibrary'
    | 'utilities'
    | 'clientlibrary'
    | 'downloads'
    | 'news'
    | 'credits'
    | 'instance-wizard'
    | 'instance-detail'
    | 'system-check'
    | 'sync-packs'
    | 'import-launcher'
    | 'game'
    | 'games-versions'
    | 'games-mods'
    | 'games-packs'
    | 'games-saves'



  let settings = $state<LauncherSettings | null>(null)
  let currentView = $state<View>('home')
  /// Navigation history stack for real "back to parent" behavior + a
  /// breadcrumb trail. Each entry is the view being navigated AWAY from
  /// (with a human label) at the moment `openPanel` opens a new view on top
  /// of it. Cleared whenever the user returns to Home, since Home is always
  /// the root of every chain.
  type NavEntry = { view: View; label: string }
  let navHistory = $state<NavEntry[]>([])
  let contentInitialTab = $state('')
  /// World whose level.dat is open in the NBT editor - the original's
  /// `levelDatEditing` deep-link from a world row.
  let levelDatWorldDir = $state('')
  /// Sub-tab the Utilities panel should open on (the original's `_utilTab`).
  let utilInitialTab = $state('options')
  /// Category the Settings panel should open on — set before openPanel('settings')
  /// by deep links like the search palette's Theme Studio entry (now folded
  /// into the Looks category rather than its own panel).
  let settingsInitialCategory = $state<'all' | 'appearance' | 'horizon' | 'account' | 'system'>('all')
  let status = $state('loading…')
  let activeBedrockInstance = $state<BedrockInstance | null>(null)
  let bedrockInstances = $state<BedrockInstance[]>([])
  let activeJavaInstance = $state<JavaInstance | null>(null)
  let isLaunching = $state(false)
  // Set when a launch fails. Shows the system doctor so the user can repair missing requirements.
  let launchFailure = $state<string | null>(null)

  /**
   * Feature 27 — auto-fallback to vanilla after repeated injection failures.
   *
   * Purely a UI-level counter around the existing `launch_bedrock_instance`
   * call: it does not touch gl-injection or the launch command itself. After
   * 3 consecutive failed launches with the same non-Vanilla client, offer to
   * launch Vanilla instead rather than silently letting the user retry the
   * same broken injection forever. Any successful launch, or switching
   * clients, resets the count.
   */
  const injectionFailureCounts: Record<string, number> = {}
  let vanillaFallbackPrompt = $state<{ client: string } | null>(null)

  function recordLaunchOutcome(client: string, succeeded: boolean) {
    if (client === 'Vanilla' || succeeded) {
      delete injectionFailureCounts[client]
      if (succeeded) vanillaFallbackPrompt = null
      return
    }
    const count = (injectionFailureCounts[client] ?? 0) + 1
    injectionFailureCounts[client] = count
    if (count >= 3) {
      vanillaFallbackPrompt = { client }
    }
  }

  async function launchVanillaFallback() {
    const failedClient = vanillaFallbackPrompt?.client
    vanillaFallbackPrompt = null
    if (failedClient) delete injectionFailureCounts[failedClient]
    if (!settings) return
    await saveSettings({ ...settings, SelectedClient: 'Vanilla' })
    await handleLaunch()
  }

  function dismissVanillaFallbackPrompt() {
    vanillaFallbackPrompt = null
  }
  type Announcement = { id: string; title: string; message: string; kind: string; url: string }
  let announcement = $state<Announcement | null>(null)
  let dragDepth = 0
  let currentVersion = $state('')
  let launcherUpdateAvailable = $state(false)
  let isFullscreen = $state(false)
  /// Was auto-set per view (wide for dashboard-style panels, narrow for the
  /// rest) and reset on every navigation, so toggling it by hand never
  /// stuck — the very next panel switch silently overrode whatever the user
  /// picked. Now a single manually-controlled preference shared by every
  /// panel: expand or collapse once and it stays that way across all of
  /// them until toggled again.
  let panelExpanded = $state(true)

  const panelSide = $derived(settings?.PanelSide ?? 'right')

  function togglePanelExpand() {
    setPanelExpanded(!panelExpanded)
  }

  type NewsItem = { icon: string; title: string; subtitle: string; url: string }
  let newsItems = $state<NewsItem[]>([])

  const isHorizon = $derived(settings?.Edition === 'horizon')
  /// Glacier's own games: Home is a grid of them, each opens its own page.
  const isGames = $derived(settings?.Edition === 'glacier')
  const isBedrock = $derived(settings?.Edition !== 'java' && !isHorizon && !isGames)
  const isJava = $derived(settings?.Edition === 'java')
  const editionId = $derived(isGames ? 'glacier' : isHorizon ? 'horizon' : isBedrock ? 'bedrock' : 'java')

  /// Horizon's own edition: its instances and the one picked to start.
  let horizonInstances = $state<{ id: string; name: string; exists: boolean }[]>([])
  const horizonLaunchName = $derived(horizonInstances.find((i) => i.id === horizonSelection.id)?.name ?? '')

  async function loadHorizonInstances() {
    try {
      const res = await invoke<{ instances: { id: string; name: string; exists: boolean }[]; defaultId: string }>(
        'horizon_instances_list',
        { args: {} },
      )
      horizonInstances = res.instances.filter((i) => i.exists)
      if (!horizonInstances.some((i) => i.id === horizonSelection.id)) horizonSelection.id = res.defaultId
    } catch {
      horizonInstances = []
    }
  }

  /// The Horizon family has one panel per tab, like Java and Bedrock. The
  /// strip's keys (and the home buttons') map onto the panel views here.
  const HORIZON_PANELS: Record<string, View> = {
    versions: 'horizon',
    instances: 'horizon-instances',
    mods: 'horizon-mods',
    worlds: 'horizon-worlds',
    servers: 'horizon-servers',
    launch: 'horizon-launch',
  }

  function openHorizon(section = 'versions') {
    if (section === 'settings') {
      // Horizon's settings are a category of the launcher's Settings.
      settingsInitialCategory = 'horizon'
      openPanel('settings')
      return
    }
    openPanel(HORIZON_PANELS[section] ?? 'horizon')
  }

  /// Horizon's own accent and Home background (Horizon Settings > Look),
  /// applied while Horizon is the edition. The default accent leaves the
  /// launcher's own accent alone, so Horizon looks like the other editions
  /// until the player picks a colour.
  const HORIZON_DEFAULT_ACCENT = '#6b4bff'
  let horizonLook = $state<{ accent: string; background: string | null } | null>(null)

  async function loadHorizonLook() {
    try {
      horizonLook = await invoke<{ accent: string; background: string | null }>('horizon_settings_get')
    } catch {
      horizonLook = null
    }
  }

  $effect(() => {
    if (!isHorizon || !horizonLook) return
    const root = document.documentElement
    const keys = ['--accent', '--accent-hover', '--accent-bg']
    const before = keys.map((k) => root.style.getPropertyValue(k))
    const bg = document.querySelector<HTMLElement>('.window-bg')
    const bgBefore = bg?.style.backgroundImage ?? ''
    const { accent, background } = horizonLook
    const custom = !!accent && accent.toLowerCase() !== HORIZON_DEFAULT_ACCENT
    if (custom) {
      root.style.setProperty('--accent', accent)
      root.style.setProperty('--accent-hover', `color-mix(in srgb, ${accent} 80%, white)`)
      root.style.setProperty('--accent-bg', `color-mix(in srgb, ${accent} 18%, transparent)`)
    }
    if (background) window.setCustomBackground?.(background)
    return () => {
      if (custom) keys.forEach((k, i) => (before[i] ? root.style.setProperty(k, before[i]) : root.style.removeProperty(k)))
      if (background && bg) bg.style.backgroundImage = bgBefore
    }
  })

  const isGameView = (v: View) => v === 'game' || v.startsWith('games-')

  $effect(() => {
    if (isGames || isGameView(currentView)) void gameState.load()
  })

  /// A game's own accent, on its pages only.
  $effect(() => {
    const accent = gameState.game?.accent
    if (!accent || !isGameView(currentView)) return
    const root = document.documentElement
    const own: Record<string, string> = {
      '--accent': accent,
      '--accent-hover': `color-mix(in srgb, ${accent} 80%, white)`,
      '--accent-bg': `color-mix(in srgb, ${accent} 18%, transparent)`,
      '--on-accent': '#17120a',
    }
    const before = Object.keys(own).map((k) => [k, root.style.getPropertyValue(k)] as const)
    for (const [k, v] of Object.entries(own)) root.style.setProperty(k, v)
    return () => before.forEach(([k, v]) => (v ? root.style.setProperty(k, v) : root.style.removeProperty(k)))
  })

  function openGame(id: string) {
    gameState.choose(id)
    openPanel('game')
  }

  async function playGame(noMods = false) {
    if (isLaunching) return
    if (!gameState.status?.installed) return openPanel('games-versions')
    if (gameState.status.running) return showToast(`${gameState.game?.name} is already running.`, 'info')
    isLaunching = true
    try {
      await gameState.launch(noMods)
      void afterLaunch()
    } catch (e) {
      showToast(String(e), 'error')
    } finally {
      isLaunching = false
      void gameState.refresh()
    }
  }

  function isHorizonView(v: View): boolean {
    return v === 'horizon' || v.startsWith('horizon-')
  }

  // Client chip + live-running indicator (top-bar): mirrors CycleClient /
  // mcRunning from Home.Clients.cs / Home.razor. Bedrock is detected by
  // scanning for the UWP process (is_bedrock_game_running); Java is detected
  // by checking the PID of the most recently launched Java process
  // (is_java_game_running) since it isn't UWP-packaged.
  const CLIENT_ICONS: Record<string, string> = {
    'Custom DLL': 'fa-solid fa-file-code',
  }
  const CLIENT_IMAGES: Record<string, string> = {
    'Flarial Client': '/images/clients/flarial.svg',
    'OderSo Client': '/images/clients/oderso.png',
    'Latite Client': '/images/clients/latite.png',
    'LeviLamina Client': '/images/clients/levi-lamina.svg',
    Vanilla: '/images/mc-logo.png',
  }
  const CYCLE_CLIENTS = ['Vanilla', 'Flarial Client', 'Latite Client', 'OderSo Client', 'LeviLamina Client' ]

  let mcRunning = $state(false)

  /// Port of `clientsHasBadge` (Home.razor.cs:363): the Clients button shows
  /// a notification dot while either bundled client is missing from disk.
  /// Toasts - port of `ToastItem` + `ShowToast` (Home.razor.cs:231, 635).
  /// The original holds each toast for 2800ms, flips it to `.closing` for a
  /// 240ms exit animation, then drops it.
  type ToastAction = { label: string; icon?: string; run: () => void }
  type ToastItem = { id: number; message: string; kind: string; icon: string; closing: boolean; action?: ToastAction }
  let toasts = $state<ToastItem[]>([])
  let toastSeq = 0

  /** Same category heuristic as `notificationCategory`, applied to a toast's
   *  own text before it exists as an `AppNotification` yet — used to honor
   *  `MutedNotificationCategories` before ever recording the toast, and by
   *  `notificationCategory` itself once it's a real list entry. */
  function textCategory(text: string): 'downloads' | 'updates' | 'social' | 'all' {
    const hay = text.toLowerCase()
    if (hay.includes('download')) return 'downloads'
    if (hay.includes('update') || hay.includes('launcher-update') || hay.includes('version')) return 'updates'
    if (hay.includes('discord') || hay.includes('xbox') || hay.includes('friend') || hay.includes('social')) return 'social'
    return 'all'
  }

  function showToast(message: string, kind: string = 'info', actionOrOpts?: ToastAction | ToastOptions) {
    // Backwards compatible: the 3rd arg is either a bare action ({label, run}) or {action, duration}.
    const opts: ToastOptions | undefined = actionOrOpts && 'run' in actionOrOpts ? { action: actionOrOpts } : (actionOrOpts as ToastOptions | undefined)
    const action = opts?.action
    const icon =
      kind === 'success'
        ? 'fa-solid fa-circle-check'
        : kind === 'error'
          ? 'fa-solid fa-circle-xmark'
          : kind === 'warning'
            ? 'fa-solid fa-triangle-exclamation'
            : 'fa-solid fa-circle-info'
    const id = ++toastSeq
    toasts = [...toasts, { id, message, kind, icon, closing: false, action }]
    // A toast carrying a next-step button stays up longer so it can be clicked.
    setTimeout(() => {
      toasts = toasts.map((t) => (t.id === id ? { ...t, closing: true } : t))
      setTimeout(() => {
        toasts = toasts.filter((t) => t.id !== id)
      }, 240)
    }, opts?.duration ?? (action ? 6000 : 2800))

    // QOL "toast history": every toast is also recorded into the existing
    // notification bell/history, unless its inferred category is muted —
    // toasts previously vanished forever the moment their 2.8s popup ended,
    // with no way to see what you missed.
    // Undo toasts are transient chrome, not history (clearing would otherwise add an entry).
    const isUndo = action?.label === 'Undo'
    if (!isUndo && !settings?.MutedNotificationCategories?.includes(textCategory(message))) {
      const title = kind === 'error' ? 'Error' : kind === 'success' ? 'Success' : kind === 'warning' ? 'Warning' : 'Info'
      invoke('add_notification', { title, message, kind }).then(() => loadNotifications()).catch(() => {})
    }
  }

  setToastHandler(showToast)

  let clientsHasBadge = $state(false)

  async function refreshClientsBadge() {
    try {
      const [flarial, oderso] = await Promise.all([
        invoke<boolean>('flarial_client_installed'),
        invoke<boolean>('oderso_client_installed'),
      ])
      // Only nudge when no client is installed yet; having Flarial but not
      // OderSo is a normal setup, not something to flag forever.
      clientsHasBadge = !flarial && !oderso
    } catch {
      clientsHasBadge = false
    }
  }

  async function pollMcRunning() {
    if (isGames) {
      mcRunning = false
      return
    }
    const watchInject = isBedrock && !!settings?.AutoInject
    // A minimised launcher still watches for the game when Auto inject is on.
    if (document.hidden && !watchInject) return
    const wasRunning = mcRunning
    try {
      mcRunning = await invoke<boolean>(
        isBedrock ? 'is_bedrock_game_running' : 'is_java_game_running',
      )
    } catch {
      mcRunning = false
    }
    // Settings > Auto inject: Minecraft was started outside the launcher, so
    // inject the selected client into it once.
    if (watchInject && mcRunning && !wasRunning && !isLaunching) void autoInject()
  }

  async function autoInject() {
    if (!settings) return
    try {
      const dllPath = await resolveBedrockDll()
      if (!dllPath) return
      // Give the game a moment to load before injecting, as a normal launch does.
      await new Promise((r) => setTimeout(r, 4000))
      await invoke('inject_bedrock_client', { dllPath, verify: true })
      showToast(`Injected ${settings.SelectedClient}`, 'success')
      recordLaunchOutcome(settings.SelectedClient, true)
      void afterLaunch()
    } catch (e) {
      showToast(`Auto inject failed: ${String(e)}`, 'error')
      recordLaunchOutcome(settings.SelectedClient, false)
    }
  }

  /** The DLL the selected Bedrock client injects, or null for vanilla. */
  async function resolveBedrockDll(): Promise<string | null> {
    if (!settings) return null
    switch (settings.SelectedClient) {
      case 'Latite Client': {
        const path = await invoke<string | null>('latite_client_path')
        if (!path) {
          showToast('Latite is not downloaded yet, so Minecraft runs without a client.', 'info', {
            label: 'Get Latite', icon: 'fa-solid fa-download', run: () => openPanel('versions'),
          })
        }
        return path
      }
      case 'Flarial Client':
        return invoke<string>('flarial_client_path')
      case 'OderSo Client':
        return invoke<string>('oderso_client_path')
      case 'LeviLamina': // saved by earlier versions
      case 'LeviLamina Client':
        return invoke<string>('levilamina_client_path')
      case 'Custom DLL':
        return settings.CustomDllPath || null
      default:
        return null
    }
  }

  /** Settings > Close after launch: the launcher gets out of the way once the game is up. */
  async function afterLaunch() {
    if (!settings?.CloseAfterLaunch) return
    try {
      await getCurrentWindow().minimize()
    } catch (e) {
      console.error('Minimise after launch failed:', e)
    }
  }

  /** Settings > Java > Back up saves before launch: zips the active instance's worlds first. */
  async function backupBeforeJavaLaunch() {
    if (!settings?.JavaBackupSavesBeforeLaunch) return
    try {
      const zips = await invoke<string[]>('backup_active_java_world')
      if (zips.length > 0) showToast(`Backed up ${zips.length} world${zips.length === 1 ? '' : 's'}`, 'info')
    } catch (e) {
      showToast(`Backup before launch failed: ${String(e)}`, 'error')
    }
  }

  let clientMenuOpen = $state(false)

  // Java edition's client picker: Vanilla plus the clients Glacier installs
  // itself as a standalone mod (Essential, Dawn, NoRisk) always; Horizon and
  // Lunar only when they are actually on this PC. The pick is a per-machine
  // preference.
  const JAVA_CLIENT_IMAGES: Record<string, string> = {
    Vanilla: '/images/mc-java-logo.png',
    Horizon: '/images/clients/horizon.svg',
    Lunar: '/images/clients/lunar.png',
    Essential: '/images/clients/essential.svg',
    Dawn: '/images/clients/dawn.png',
    NoRisk: '/images/clients/norisk.svg',
  }
  const MOD_CLIENTS = ['Essential', 'Dawn', 'NoRisk']
  let lunarExe = $state<string | null>(null)
  let horizonInstalled = $state(false)
  /** The build Horizon plays, for the home's name tag and Launch line. */
  let horizonBuild = $state('')
  /** False until the first Horizon status answer, so the home doesn't claim "not installed" while it checks. */
  let horizonChecked = $state(false)
  let javaClient = $state(readJavaClient())
  // The Java chip picks the launcher the Java edition starts with. Horizon is
  // an edition of its own (its tab in the header), so it isn't listed here.
  const javaClients = $derived([
    'Vanilla',
    ...(lunarExe ? ['Lunar'] : []),
    ...MOD_CLIENTS,
  ])
  const activeJavaClient = $derived(javaClients.includes(javaClient) ? javaClient : 'Vanilla')

  function readJavaClient(): string {
    try {
      return localStorage.getItem('glacier.javaClient') ?? 'Vanilla'
    } catch {
      return 'Vanilla'
    }
  }

  function selectJavaClient(name: string) {
    clientMenuOpen = false
    javaClient = name
    try {
      localStorage.setItem('glacier.javaClient', name)
    } catch {}
  }

  async function refreshJavaClientOptions() {
    const [lb, hz] = await Promise.allSettled([
      invoke<{ lunar_exe_path: string | null; badlion_exe_path: string | null }>('detect_lunar_badlion'),
      invoke<{ installed: boolean; officialBuild: string | null; current: { name: string } | null }>('horizon_status'),
    ])
    lunarExe = lb.status === 'fulfilled' ? (lb.value.lunar_exe_path ?? lb.value.badlion_exe_path) : null
    horizonInstalled = hz.status === 'fulfilled' && hz.value.installed
    horizonBuild = hz.status === 'fulfilled' ? (hz.value.officialBuild ?? hz.value.current?.name ?? '') : ''
    horizonChecked = true
  }

  function toggleClientMenu() {
    clientMenuOpen = !clientMenuOpen
  }

  function selectClientFromMenu(name: string) {
    clientMenuOpen = false
    if (!settings || settings.SelectedClient === name) return
    saveSettings({ ...settings, SelectedClient: name })
  }

  // Notification bell: the original shows BOTH the download queue and the
  // persisted AppNotification feed, and badges the bell with
  // `Notify.UnreadCount + activeDownloadCount` (Home.razor:520-524).
  type DownloadEntry = { id: string; label: string; status: string; progress: number }
  type AppNotification = {
    Id: string
    Title: string
    Message: string
    Kind: string
    Icon: string
    TimeIso: string
    Read: boolean
    Url: string
  }
  let notifOpen = $state(false)
  let downloads = $state<DownloadEntry[]>([])
  let notifications = $state<AppNotification[]>([])
  let unreadCount = $state(0)
  /** Ids hidden optimistically while their delete waits out the Undo window. */
  const hiddenNotifIds = new Set<string>()

  // Feature 41: a small client-side category filter for the notification
  // list. There's no structured category field on AppNotification yet, so
  // categorization is inferred from the icon/title the same way the bell
  // panel already picks an icon per notification.
  type NotifCategory = 'all' | 'downloads' | 'updates' | 'social'
  function notificationCategory(n: AppNotification): NotifCategory {
    return textCategory(`${n.Icon} ${n.Title} ${n.Message}`)
  }

  async function loadDownloads() {
    try {
      downloads = await invoke<DownloadEntry[]>('list_downloads')
    } catch {
      downloads = []
    }
  }

  async function loadNotifications() {
    try {
      const fresh = await invoke<AppNotification[]>('list_notifications')
      // Entries awaiting an Undo window stay hidden even if a reload lands first.
      notifications = hiddenNotifIds.size ? fresh.filter((n) => !hiddenNotifIds.has(n.Id)) : fresh
      unreadCount = await invoke<number>('notification_unread_count')
    } catch {
      notifications = []
      unreadCount = 0
    }
  }

  function toggleNotifPanel() {
    if (notifOpen) {
      closeNotifPanel()
      return
    }
    notifOpen = true
    {
      loadDownloads()
      loadNotifications()
    }
  }

  /// Closing the flyout is what marks everything as seen: the unread dots
  /// stay visible for as long as the list is open, then the badge clears.
  function closeNotifPanel() {
    notifOpen = false
    if (unreadCount === 0) return
    invoke('mark_all_notifications_read')
      .then(() => loadNotifications())
      .catch(() => {})
  }

  /// Hide now, delete for real after the Undo window. Nothing is lost: the
  /// backend entry is only removed on commit, and Undo simply un-hides it.
  function deferNotificationDelete(ids: string[], label: string, commit: () => Promise<unknown>) {
    if (ids.length === 0) return
    const snapshot = notifications
    const unhide = () => {
      for (const i of ids) hiddenNotifIds.delete(i)
    }
    try {
      deferDelete({
        label,
        hide: () => {
          for (const i of ids) hiddenNotifIds.add(i)
          notifications = notifications.filter((n) => !hiddenNotifIds.has(n.Id))
        },
        restore: () => {
          unhide()
          notifications = snapshot
          loadNotifications()
        },
        commit: async () => {
          try {
            await commit()
          } finally {
            unhide()
            await loadNotifications()
          }
        },
      })
    } catch (e) {
      // deferDelete itself failed: fall back to leaving everything untouched.
      unhide()
      showToast(`Could not remove notification: ${e}`, 'error')
    }
  }

  function removeNotification(id: string) {
    deferNotificationDelete([id], 'Notification removed', () => invoke('remove_notification', { id }))
  }

  function clearNotifications() {
    const ids = notifications.map((n) => n.Id)
    deferNotificationDelete(ids, `Cleared ${ids.length} notification${ids.length === 1 ? '' : 's'}`, () => invoke('clear_notifications'))
  }

  const activeDownloadCount = $derived(downloads.filter((d) => d.status === 'Downloading').length)
  /// Port of the original's `bellBadgeCount` (Home.razor:523).
  const bellBadgeCount = $derived(unreadCount + activeDownloadCount)

  /** QOL: OS-level notification for long operations finishing while the
   *  window doesn't have focus - opt-in (`DesktopNotificationsEnabled`,
   *  default off) since it needs an OS permission prompt on first use and
   *  shouldn't surprise anyone who never asked for it. */
  async function sendDesktopNotification(title: string, body: string) {
    if (!settings?.DesktopNotificationsEnabled) return
    if (document.hasFocus()) return
    try {
      let granted = await isPermissionGranted()
      if (!granted) granted = (await requestPermission()) === 'granted'
      if (granted) sendNotification({ title, body })
    } catch {
      // Best-effort — never let a notification failure surface as an error.
    }
  }

  // Live download-queue subscription so a desktop notification can fire on
  // the "something was downloading, now nothing is" transition, without
  // polling — the bell panel otherwise only fetches downloads on demand
  // when opened.
  let prevActiveDownloads = 0
  listen<DownloadEntry[]>('downloads-changed', (e) => {
    downloads = e.payload
    const activeNow = e.payload.filter((d) => d.status === 'Downloading' || d.status === 'Queued').length
    if (prevActiveDownloads > 0 && activeNow === 0) {
      sendDesktopNotification('Downloads complete', 'All downloads have finished.')
    }
    prevActiveDownloads = activeNow
  })

  /// Port of `FormatRelativeTime` used by each notification row.
  function formatRelativeTime(iso: string): string {
    const then = Date.parse(iso)
    if (Number.isNaN(then)) return ''
    const mins = Math.floor((Date.now() - then) / 60000)
    if (mins < 1) return 'just now'
    if (mins < 60) return `${mins}m ago`
    const hours = Math.floor(mins / 60)
    if (hours < 24) return `${hours}h ago`
    return `${Math.floor(hours / 24)}d ago`
  }

  // Search - transcribed from the original's full-screen overlay
  // (Home.razor:141-215) and Home.Search.cs. The previous rewrite replaced
  // this with an invented inline-widening widget plus its own scoped CSS;
  // the real `.search-overlay`/`.search-modal`/`.search-result-*` classes
  // already exist in app.css and were going unused.
  //
  // Scope note: the original ships 42 quick actions. Entries whose target
  // does not exist in this rewrite yet (folder-open commands, settings
  // import, Utilities sub-tabs, Xbox/Discord modals) are omitted rather than
  // rendered as dead rows - see PARITY.md. Theme Studio, Skin Library and the
  // Bedrock/Java Backups panels now have their own entries below. The DOM,
  // grouping, highlighting and key handling are faithful.
  type SearchResult = {
    icon: string
    label: string
    category: string
    sub?: string
    shortcut?: string
    run: () => void
    /// Entries the original ships but this rewrite hasn't wired up yet.
    /// Shown greyed-out with a tooltip instead of being silently absent,
    /// so Ctrl+K doesn't feel like it's missing things at random.
    disabled?: boolean
    /// The editions the entry belongs to; every edition when absent.
    editions?: ('bedrock' | 'java' | 'horizon' | 'glacier')[]
    /// Unique key for installed-content rows (mods, worlds, ...) whose
    /// labels can repeat within a category. Falls back to `label`.
    key?: string
  }

  let searchOpen = $state(false)
  let searchQuery = $state('')
  let searchSelIdx = $state(0)
  let searchInputEl = $state<HTMLInputElement | null>(null)
  /// Redesign: the empty-query view used to dump all ~36 entries (every
  /// category at once) into a grid mislabeled "Quick Actions". Now the
  /// empty-query grid only shows the actual Quick Actions category, and a
  /// row of category pills lets you jump into any other category (or type
  /// to search across all of them, same as before).
  let searchCategoryFilter = $state<string | null>(null)

  function selectClient(name: string) {
    if (!settings) return
    saveSettings({ ...settings, SelectedClient: name })
  }

  const B: SearchResult['editions'] = ['bedrock']
  const J: SearchResult['editions'] = ['java']
  const H: SearchResult['editions'] = ['horizon']
  const G: SearchResult['editions'] = ['glacier']
  const BJ: SearchResult['editions'] = ['bedrock', 'java']
  const ALL_EDITIONS: SearchResult['editions'] = ['bedrock', 'java', 'horizon']

  /// What Launch starts, for the Launch Game entry's second line.
  const launchTargetLabel = $derived.by(() => {
    if (isGames) return gameState.game?.name ?? ''
    if (isHorizon) return launchSub || 'Horizon'
    if (isBedrock) return 'with ' + (settings?.SelectedClient ?? '')
    return activeJavaInstance?.name ?? 'Java Edition'
  })

  /// Opens the game folder of the current edition: the selected Java
  /// instance, Horizon's game folder, or Bedrock's com.mojang.
  async function openGameFolder() {
    closeSearch()
    try {
      let path = ''
      if (isGames) {
        path = gameState.status?.dataDir ?? ''
      } else if (isHorizon) {
        const mods = await invoke<string>('horizon_content_folder', { kind: 'mod' })
        path = mods.replace(/[\\/][^\\/]+[\\/]?$/, '')
      } else if (isBedrock) {
        path = activeBedrockInstance?.directory ?? ''
      } else {
        path = activeJavaInstance?.directory ?? ''
      }
      if (!path) throw new Error('No game folder yet. Launch the game once first.')
      await invoke('open_folder', { path })
    } catch (e) {
      showToast(String(e), 'error')
    }
  }

  function openSettingsAt(category: 'all' | 'appearance' | 'horizon' | 'account' | 'system') {
    closeSearch()
    settingsInitialCategory = category
    openPanel('settings')
  }

  const searchIndex = $derived<SearchResult[]>([
    { icon: 'fa-solid fa-play', label: 'Launch Game', category: 'Quick Actions', sub: launchTargetLabel, shortcut: 'Ctrl+L', run: () => { closeSearch(); handleLaunch() } },
    { icon: 'fa-solid fa-gear', label: 'Open Settings', category: 'Quick Actions', sub: 'Every launcher setting', shortcut: 'Ctrl+,', run: () => openSettingsAt('all') },
    { icon: 'fa-solid fa-folder-open', label: 'Open Game Folder', category: 'Quick Actions', sub: isGames ? 'Saves, texture packs and mods' : isHorizon ? "Horizon's saves, options and packs" : isBedrock ? 'com.mojang of the selected instance' : 'The selected instance folder', run: () => void openGameFolder() },
    { icon: 'fa-solid fa-download', label: 'Downloads', category: 'Quick Actions', sub: 'Active and recent downloads', run: () => { closeSearch(); openPanel('downloads') } },
    { icon: 'fa-solid fa-expand', label: 'Toggle Fullscreen', category: 'Quick Actions', sub: 'F11 fullscreen mode', shortcut: 'F11', run: () => { closeSearch(); toggleFullscreen() } },
    { icon: 'fa-solid fa-puzzle-piece', label: 'Manage Clients', category: 'Quick Actions', sub: 'Flarial, Latite, OderSo, Custom DLL', shortcut: 'Ctrl+2', editions: B, run: () => { closeSearch(); openPanel('clients') } },
    { icon: 'fa-solid fa-server', label: 'Servers', category: 'Quick Actions', sub: 'Quick-launch into saved servers', shortcut: 'Ctrl+5', editions: BJ, run: () => { closeSearch(); openPanel('servers') } },
    { icon: 'fa-solid fa-toolbox', label: 'Pack tools', category: 'Quick Actions', sub: 'Check, shrink, recolor and compare resource packs', editions: ALL_EDITIONS, run: () => { closeSearch(); openPanel('pack-tools') } },
    { icon: 'fa-solid fa-stethoscope', label: 'System check', category: 'Quick Actions', sub: 'What Minecraft needs on this PC, with repairs', editions: ALL_EDITIONS, run: () => { closeSearch(); openPanel('system-check') } },
    { icon: 'fa-solid fa-screwdriver-wrench', label: 'Utilities', category: 'Quick Actions', sub: 'Game options, shaders, client library, system info', editions: B, run: () => { closeSearch(); openPanel('utilities') } },

    { icon: 'fa-solid fa-clock-rotate-left', label: 'Client Versions', category: 'Bedrock', sub: 'Download and manage client versions', editions: B, run: () => { closeSearch(); openPanel('versions') } },
    { icon: 'fa-solid fa-box-archive', label: 'Bedrock Versions', category: 'Bedrock', sub: 'Install and switch vanilla Bedrock game versions', editions: B, run: () => { closeSearch(); openPanel('bedrock-versions') } },
    { icon: 'fa-solid fa-file-code', label: 'Client Library', category: 'Bedrock', sub: 'Your own DLL / EXE clients with auto-update', editions: B, run: () => { closeSearch(); openPanel('clientlibrary') } },
    { icon: 'fa-solid fa-boxes-stacked', label: 'Packs', category: 'Bedrock', sub: 'Resource, behavior and skin packs', editions: B, run: () => { closeSearch(); openPanel('bedrock-addons') } },
    { icon: 'fa-solid fa-globe', label: 'Worlds', category: 'Bedrock', sub: 'Manage Bedrock worlds', editions: B, run: () => { closeSearch(); openPanel('bedrockworlds') } },
    { icon: 'fa-solid fa-layer-group', label: 'LeviLamina Mods', category: 'Bedrock', sub: 'Manage LeviLamina mods', editions: B, run: () => { closeSearch(); openPanel('levilamina-mods') } },
    { icon: 'fa-solid fa-wand-magic-sparkles', label: 'Tweaks', category: 'Bedrock', sub: 'Vanilla and Bedrock Tweaks packs', editions: B, run: () => { closeSearch(); openPanel('tweaks') } },
    { icon: 'fa-solid fa-clock-rotate-left', label: 'Bedrock Backups', category: 'Bedrock', sub: 'Back up and restore Bedrock worlds', editions: B, run: () => { closeSearch(); openPanel('bedrockbackups') } },
    { icon: 'fa-solid fa-camera', label: 'Bedrock Photos', category: 'Bedrock', sub: 'Bedrock screenshots gallery', editions: B, run: () => { closeSearch(); openPanel('bedrockscreenshots') } },
    { icon: '/images/clients/flarial.svg', label: 'Select Flarial', category: 'Clients', sub: 'Switch active client to Flarial', editions: B, run: () => { closeSearch(); selectClient('Flarial Client') } },
    { icon: '/images/clients/latite.png', label: 'Select Latite', category: 'Clients', sub: 'Switch active client to Latite', editions: B, run: () => { closeSearch(); selectClient('Latite Client') } },
    { icon: '/images/clients/oderso.png', label: 'Select OderSo', category: 'Clients', sub: 'Switch active client to OderSo', editions: B, run: () => { closeSearch(); selectClient('OderSo Client') } },
    { icon: 'fa-solid fa-cube', label: 'Select Vanilla', category: 'Clients', sub: 'Launch Minecraft without a client', editions: B, run: () => { closeSearch(); selectClient('Vanilla') } },

    { icon: '/images/mc-java-logo.png', label: 'Java Versions', category: 'Java', sub: 'Install or launch Java Edition', editions: J, run: () => { closeSearch(); openPanel('mc-versions') } },
    { icon: 'fa-solid fa-layer-group', label: 'Instances', category: 'Java', sub: 'Your Java instances', editions: J, run: () => { closeSearch(); openPanel('java-instances') } },
    { icon: 'fa-solid fa-puzzle-piece', label: 'Mods', category: 'Java', sub: 'Manage installed mods', editions: J, run: () => { closeSearch(); openPanel('java-mods') } },
    { icon: 'fa-solid fa-cubes', label: 'Browse Modpacks', category: 'Java', sub: 'Install CurseForge / Modrinth modpacks into an instance', editions: J, run: () => { closeSearch(); openPanel('modpacks') } },
    { icon: 'fa-solid fa-magnifying-glass', label: 'Browse Mods', category: 'Java', sub: 'Search Modrinth and add mods to an instance', editions: J, run: () => { closeSearch(); openPanel('java-mods') } },
    { icon: 'fa-solid fa-arrows-rotate', label: 'Sync Packs', category: 'Java', sub: 'Keep mods and options the same across instances', editions: J, run: () => { closeSearch(); openPanel('sync-packs') } },
    { icon: 'fa-solid fa-right-to-bracket', label: 'Import from Another Launcher', category: 'Java', sub: 'Bring instances over', editions: J, run: () => { closeSearch(); openPanel('import-launcher') } },
    { icon: 'fa-solid fa-file-lines', label: 'Logs and Crashes', category: 'Navigation', sub: 'View logs, detect crashes, share to mclo.gs', editions: ALL_EDITIONS, run: () => { closeSearch(); openPanel('logs') } },
    { icon: 'fa-solid fa-clock-rotate-left', label: 'Java Backups', category: 'Java', sub: 'Back up and restore Java worlds', editions: J, run: () => { closeSearch(); openPanel('java-backups') } },
    { icon: 'fa-solid fa-images', label: 'Photos', category: 'Java', sub: 'Java screenshots gallery', editions: J, run: () => { closeSearch(); openPanel('java-screenshots') } },
    { icon: 'fa-solid fa-rocket', label: 'Launchers', category: 'Java', sub: 'Lunar, Badlion and other launchers', editions: J, run: () => { closeSearch(); openPanel('launchers') } },

    { icon: 'fa-solid fa-box-archive', label: 'Horizon Versions', category: 'Horizon', sub: 'Builds on this PC and published builds', editions: H, run: () => { closeSearch(); openPanel('horizon') } },
    { icon: 'fa-solid fa-layer-group', label: 'Horizon Instances', category: 'Horizon', sub: 'Separate worlds, options and packs', editions: H, run: () => { closeSearch(); openPanel('horizon-instances') } },
    { icon: 'fa-solid fa-terminal', label: 'Launch Options', category: 'Horizon', sub: 'Pre-launch command, wrapper, environment, console', editions: H, run: () => { closeSearch(); openPanel('horizon-launch') } },
    { icon: 'fa-solid fa-puzzle-piece', label: 'Horizon Mods', category: 'Horizon', sub: 'Installed packs and the registry, Modrinth, CurseForge', editions: H, run: () => { closeSearch(); openPanel('horizon-mods') } },
    { icon: 'fa-solid fa-globe', label: 'Horizon Worlds', category: 'Horizon', sub: 'Backups and data packs', editions: H, run: () => { closeSearch(); openPanel('horizon-worlds') } },
    { icon: 'fa-solid fa-server', label: 'Horizon Servers', category: 'Horizon', sub: 'Host a server for friends', editions: H, run: () => { closeSearch(); openPanel('horizon-servers') } },
    { icon: '/images/clients/horizon.svg', label: 'Horizon Settings', category: 'Horizon', sub: 'Accent, Home background, desktop shortcut', editions: H, run: () => openSettingsAt('horizon') },

    { icon: 'fa-solid fa-play', label: gameState.game?.name ?? 'Game', category: 'Glacier Games', sub: 'The page of the game', editions: G, key: 'game', run: () => { closeSearch(); openPanel('game') } },
    { icon: 'fa-solid fa-box-archive', label: 'Game Versions', category: 'Glacier Games', sub: 'Install, update, check files, go back', editions: G, run: () => { closeSearch(); openPanel('games-versions') } },
    { icon: 'fa-solid fa-image', label: 'Texture Packs', category: 'Glacier Games', sub: 'Change the look of the interface, or make a pack', editions: G, run: () => { closeSearch(); openPanel('games-packs') } },
    { icon: 'fa-solid fa-puzzle-piece', label: 'Game Mods', category: 'Glacier Games', sub: 'Texts, sounds and rules', editions: G, run: () => { closeSearch(); openPanel('games-mods') } },
    { icon: 'fa-solid fa-floppy-disk', label: 'Saves and Game Settings', category: 'Glacier Games', sub: 'Back up, restore, language, graphics', editions: G, run: () => { closeSearch(); openPanel('games-saves') } },

    { icon: 'fa-solid fa-chart-simple', label: 'Statistics', category: 'Navigation', sub: 'Playtime, sessions and launch history', run: () => { closeSearch(); openPanel('stats') } },
    { icon: 'fa-solid fa-cubes', label: 'Instances', category: 'Navigation', sub: 'Manage game instances', editions: ALL_EDITIONS, run: () => { closeSearch(); openPanel(isBedrock ? 'instances' : isHorizon ? 'horizon-instances' : 'java-instances') } },
    { icon: 'fa-solid fa-user', label: 'Profile', category: 'Account', sub: 'Your account and skin', run: () => { closeSearch(); openPanel('profile') } },
    { icon: 'fa-solid fa-shirt', label: 'Skin Library', category: 'Account', sub: 'Manage and apply your saved skins', run: () => { closeSearch(); openPanel('skinlibrary') } },
    { icon: 'fa-brands fa-xbox', label: 'Xbox Account', category: 'Account', sub: 'Sign in, switch or remove accounts', run: () => openSettingsAt('account') },
    { icon: 'fa-brands fa-discord', label: 'Discord Account', category: 'Account', sub: 'Rich presence and avatar', run: () => openSettingsAt('account') },
    { icon: 'fa-solid fa-palette', label: 'Theme Studio', category: 'Settings', sub: 'Customize the launcher appearance', run: () => openSettingsAt('appearance') },
    { icon: 'fa-solid fa-file-export', label: 'Export Settings', category: 'Settings', sub: 'Save settings as JSON', run: () => { closeSearch(); invoke('export_settings').then(() => showToast('Settings exported', 'success')).catch((e) => showToast(String(e), 'error')) } },
    { icon: 'fa-solid fa-file-import', label: 'Import Settings', category: 'Settings', sub: 'Restore settings from a JSON export', run: () => openSettingsAt('system') },
    { icon: 'fa-solid fa-newspaper', label: 'News and Updates', category: 'About', sub: 'Changelogs and announcements', run: () => { closeSearch(); openPanel('news') } },
    { icon: 'fa-solid fa-heart', label: 'Credits', category: 'About', sub: 'View launcher credits', run: () => { closeSearch(); openPanel('credits') } },
  ].filter((r) => !r.editions || r.editions.includes(editionId)))

  /// The category pill row's options, in first-seen order.
  const searchCategories = $derived.by(() => {
    const seen: string[] = []
    for (const r of allSearchItems) if (!seen.includes(r.category)) seen.push(r.category)
    return seen
  })

  const quickActions = $derived(searchIndex.filter((r) => r.category === 'Quick Actions'))

  // ------------------------------------------------ Ctrl+K installed content
  // Installed mods, worlds, packs, instances and servers, read through the
  // same list_* commands the views already call (no new backend commands).
  // Loaded lazily when the search overlay opens and cached for a short TTL
  // so typing stays instant on low-end hardware.
  type ContentWorld = { name: string; folder_path: string }
  type ContentPack = { name: string; folder_path: string; kind: string }
  type ContentMod = { file_name: string; mod_id: string; name: string; loader: string; disabled: boolean }

  const CONTENT_INDEX_TTL_MS = 5_000
  const CONTENT_ITEM_CAP = 200
  let contentItems = $state<SearchResult[]>([])
  let contentLoadedAt = 0
  /** Edition (and Java instance) the cached rows belong to. */
  let contentScope = ''
  let contentLoadGen = 0
  let contentLoading: Promise<void> | null = null

  async function tryInvoke<T>(cmd: string, args: Record<string, unknown> | undefined, fallback: T): Promise<T> {
    try {
      return await invoke<T>(cmd, args)
    } catch {
      return fallback
    }
  }

  /// Fetches the installed-content rows. Concurrent callers share one load;
  /// a fresh cache (within the TTL) is reused without any invoke at all.
  function loadContentIndex(): Promise<void> {
    const javaId = settings?.JavaActiveInstanceId ?? ''
    const scope = isJava ? `java:${javaId}` : editionId
    if (scope !== contentScope) {
      // Another edition's worlds and mods must never show, not even briefly.
      contentScope = scope
      contentItems = []
      contentLoadedAt = 0
      contentLoading = null
    }
    if (isHorizon || isGames) return Promise.resolve()
    if (contentLoading) return contentLoading
    if (Date.now() - contentLoadedAt < CONTENT_INDEX_TTL_MS) return Promise.resolve()
    const gen = ++contentLoadGen
    const bedrock = isBedrock
    contentLoading = (async () => {
      const [instances, worlds, packs, mods, servers] = await Promise.all([
        tryInvoke<(BedrockInstance | JavaInstance)[]>(bedrock ? 'list_bedrock_instances' : 'list_java_instances', undefined, []),
        bedrock
          ? tryInvoke<ContentWorld[]>('list_bedrock_worlds', { instanceDir: '' }, [])
          : Promise.resolve<ContentWorld[]>([]),
        bedrock
          ? Promise.all([
              tryInvoke<ContentPack[]>('list_bedrock_packs', { instanceDir: '', kind: 'resource' }, []),
              tryInvoke<ContentPack[]>('list_bedrock_packs', { instanceDir: '', kind: 'behavior' }, []),
            ]).then(([a, b]) => [...a, ...b])
          : Promise.resolve<ContentPack[]>([]),
        !bedrock && javaId
          ? tryInvoke<{ mods: ContentMod[] }>('list_java_mods', { instanceId: javaId }, { mods: [] }).then((r) => r.mods ?? [])
          : Promise.resolve<ContentMod[]>([]),
        tryInvoke<SavedServer[]>('list_saved_servers', undefined, []),
      ])

      const items: SearchResult[] = []
      for (const i of instances.slice(0, CONTENT_ITEM_CAP)) {
        items.push({
          icon: 'fa-solid fa-cubes',
          label: i.name,
          category: 'Instances',
          sub: bedrock ? (i as BedrockInstance).version_tag : (i as JavaInstance).version_id,
          key: `instance:${i.id}`,
          run: () => { closeSearch(); openPanel(bedrock ? 'instances' : 'java-instances') },
        })
      }
      for (const w of worlds.slice(0, CONTENT_ITEM_CAP)) {
        items.push({
          icon: 'fa-solid fa-globe',
          label: w.name,
          category: 'Worlds',
          sub: 'Bedrock world',
          key: `world:${w.folder_path}`,
          run: () => { closeSearch(); openPanel('bedrockworlds') },
        })
      }
      for (const p of packs.slice(0, CONTENT_ITEM_CAP)) {
        items.push({
          icon: 'fa-solid fa-boxes-stacked',
          label: p.name,
          category: 'Packs',
          sub: `${p.kind} pack`,
          key: `pack:${p.kind}:${p.folder_path}:${items.length}`,
          run: () => { closeSearch(); openPanel('bedrock-addons') },
        })
      }
      for (const m of mods.slice(0, CONTENT_ITEM_CAP)) {
        items.push({
          icon: 'fa-solid fa-puzzle-piece',
          label: m.name || m.mod_id,
          category: 'Mods',
          sub: [m.loader, m.disabled ? 'disabled' : ''].filter(Boolean).join(' · '),
          key: `mod:${m.file_name}`,
          run: () => { closeSearch(); openPanel('java-mods') },
        })
      }
      for (const s of servers.slice(0, CONTENT_ITEM_CAP)) {
        items.push({
          icon: 'fa-solid fa-server',
          label: s.Name,
          category: 'Servers',
          sub: `${s.Address}:${s.Port}`,
          key: `server:${s.Address}:${s.Port}`,
          run: () => { closeSearch(); openPanel('servers') },
        })
      }

      if (gen === contentLoadGen && scope === contentScope) {
        contentItems = items
        contentLoadedAt = Date.now()
      }
    })().finally(() => {
      if (gen === contentLoadGen) contentLoading = null
    })
    return contentLoading
  }

  /// Quick actions and panels first, then installed content, so category
  /// pills keep their first-seen order.
  const allSearchItems = $derived<SearchResult[]>([...searchIndex, ...contentItems])

  /// QOL: Home-screen quick-access row — pin/unpin any search-index entry
  /// (keyed by its label, which is a fixed string per entry) so its own
  /// panel button is one click away without opening search first.
  const pinnedPanels = $derived(
    (settings?.PinnedPanels ?? [])
      .map((label) => searchIndex.find((r) => r.label === label))
      .filter((r): r is SearchResult => !!r),
  )
  /// Palette entry label -> panel id, so hovering a card preloads that panel's chunk.
  const PALETTE_PANEL: Record<string, string> = {
    'Open Settings': 'settings', 'Manage Clients': 'clients', Servers: 'servers', 'Browse Versions': 'versions',
    'MC Versions': 'mc-versions', Utilities: 'UtilitiesView', 'Client Library': 'ClientLibraryView', Packs: 'bedrock-addons',
    Worlds: 'bedrockworlds', 'LeviLamina Mods': 'levilamina-mods', Tweaks: 'tweaks', 'Vanilla Bedrock Versions': 'bedrock-versions',
    'Bedrock Backups': 'bedrockbackups', 'Bedrock Photos': 'bedrockscreenshots', 'Java Versions': 'versions',
    'Browse Modpacks': 'modpacks', Mods: 'java-mods', 'Logs and Crashes': 'logs', 'Java Backups': 'java-backups',
    Statistics: 'stats', Instances: 'java-instances', Launchers: 'launchers', Profile: 'profile', 'Skin Library': 'skinlibrary',
    Photos: 'java-screenshots', Downloads: 'DownloadsView', 'Theme Studio': 'settings', 'News and Updates': 'NewsView', Credits: 'CreditsView',
  }
  function prewarmEntry(r: SearchResult) {
    try {
      const p = PALETTE_PANEL[r.label]
      if (p) prewarm(p)
    } catch {
      /* preloading is best effort */
    }
  }
  function isPinned(r: SearchResult): boolean {
    return settings?.PinnedPanels?.includes(r.label) ?? false
  }
  function togglePinned(r: SearchResult) {
    if (!settings) return
    const next = isPinned(r)
      ? settings.PinnedPanels.filter((l) => l !== r.label)
      : [...settings.PinnedPanels, r.label]
    void saveSettings({ ...settings, PinnedPanels: next })
  }

  /// True once there's a reason to show the grouped/filtered list instead of
  /// the empty-query Quick Actions grid: a typed query, or a category pill.
  const showingSearchList = $derived(searchQuery.trim().length > 0 || !!searchCategoryFilter)

  /// A query filters across label, sub and category; a category pill narrows
  /// to that category first. Either (or both) together.
  const searchMatches = $derived.by(() => {
    let list = searchCategoryFilter
      ? allSearchItems.filter((r) => r.category === searchCategoryFilter)
      : allSearchItems
    const q = searchQuery.trim().toLowerCase()
    if (q) {
      list = list.filter(
        (r) =>
          r.label.toLowerCase().includes(q) ||
          (r.sub ?? '').toLowerCase().includes(q) ||
          r.category.toLowerCase().includes(q),
      )
    }
    return list
  })

  /// Results grouped by category, preserving first-seen order - the
  /// original's `_searchGroups`.
  const searchGroups = $derived.by(() => {
    const groups: { category: string; results: SearchResult[] }[] = []
    for (const r of searchMatches) {
      let g = groups.find((x) => x.category === r.category)
      if (!g) {
        g = { category: r.category, results: [] }
        groups.push(g)
      }
      g.results.push(r)
    }
    return groups
  })

  /// Flattened in render order so arrow-key selection tracks what is shown.
  const searchFlat = $derived(
    showingSearchList ? searchGroups.flatMap((g) => g.results) : quickActions,
  )

  function selectSearchCategory(c: string | null) {
    searchCategoryFilter = searchCategoryFilter === c ? null : c
    searchSelIdx = 0
  }

  /// "More" (home screen) opens a browsable directory of every panel,
  /// grouped by category — distinct from the command palette (Ctrl+K),
  /// which is search-first and only shows something once you type or pick
  /// a pill. This is the opposite: everything visible at once, nothing to
  /// type, for people who don't already know what screens exist to search
  /// for. Reuses `searchIndex` — the same data, browsed instead of searched.
  /// Tabbed by category (one at a time), matching News' changelog tabs.
  let moreOpen = $state(false)
  let homeMoreOpen = $state(false)
  /** Slides the menu left when the narrow Home column would cut it off. */
  function keepInsideHome(node: HTMLElement) {
    const edge = node.closest('.home-main')?.getBoundingClientRect().right ?? innerWidth
    // offsetWidth ignores the scale of the opening animation.
    const start = node.parentElement?.getBoundingClientRect().left ?? 0
    const over = start + node.offsetWidth - edge + 8
    if (over > 0) node.style.left = `${-over}px`
  }

  /** Home > More: the screens the rail and the buttons beside it don't open directly. */
  const homeMoreItems = $derived<[View, string][]>([
    ...((isBedrock
      ? [['bedrock-versions', 'Versions'], ['bedrockworlds', 'Worlds'], ['servers', 'Servers'], ['bedrock-addons', 'Browse add-ons'], ['tweaks', 'Tweaks'], ['bedrockscreenshots', 'Photos'], ['pack-tools', 'Pack tools']]
      : isHorizon
        ? [['horizon-launch', 'Launch options'], ['horizon-servers', 'Servers']]
        : [['mc-versions', 'Versions'], ['servers', 'Servers'], ['tweaks', 'Tweaks'], ['java-screenshots', 'Photos'], ['pack-tools', 'Pack tools']]) as [View, string][]),
    ['system-check', 'System check'],
    ['profile', 'Profile'],
    ['stats', 'Play stats'],
    ...((isJava ? [] : [['logs', 'Logs']]) as [View, string][]),
  ])
  let moreCategory = $state('')

  const moreItems = $derived(searchIndex.filter((r) => r.category === moreCategory))

  /// The rail icon for each quick action category.
  const CATEGORY_ICONS: Record<string, string> = {
    'Quick Actions': 'fa-solid fa-bolt',
    Bedrock: 'fa-solid fa-cube',
    Java: 'fa-solid fa-mug-hot',
    Horizon: 'fa-solid fa-mountain-sun',
    'Glacier Games': 'fa-solid fa-gamepad',
    Clients: 'fa-solid fa-puzzle-piece',
    Navigation: 'fa-solid fa-compass',
    Account: 'fa-solid fa-user',
    Settings: 'fa-solid fa-gear',
    About: 'fa-solid fa-circle-info',
  }

  function openMore() {
    moreOpen = true
    moreCategory = searchCategories[0] ?? ''
  }

  function closeMore() {
    moreOpen = false
  }

  function openSearch() {
    searchOpen = true
    searchQuery = ''
    searchCategoryFilter = null
    searchSelIdx = 0
    queueMicrotask(() => searchInputEl?.focus())
    // Lazy: refresh installed content in the background; a cached index
    // (within TTL) is reused and the overlay never waits on it.
    void loadContentIndex()
  }

  function closeSearch() {
    searchOpen = false
    searchQuery = ''
    searchCategoryFilter = null
    searchSelIdx = 0
  }

  /// Port of `Highlight`: wraps the matched span in <mark>. The text is
  /// HTML-escaped first, so a query can never inject markup.
  function highlight(text: string, query: string): string {
    const escapeHtml = (v: string) =>
      v.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
    const safe = escapeHtml(text)
    const q = escapeHtml(query.trim())
    if (!q) return safe
    const idx = safe.toLowerCase().indexOf(q.toLowerCase())
    if (idx < 0) return safe
    return safe.slice(0, idx) + '<mark>' + safe.slice(idx, idx + q.length) + '</mark>' + safe.slice(idx + q.length)
  }

  function onSearchKeydown(e: KeyboardEvent) {
    e.stopPropagation()
    if (e.key === 'Escape') {
      closeSearch()
    } else if (e.key === 'ArrowDown') {
      e.preventDefault()
      if (searchFlat.length > 0) searchSelIdx = (searchSelIdx + 1) % searchFlat.length
    } else if (e.key === 'ArrowUp') {
      e.preventDefault()
      if (searchFlat.length > 0)
        searchSelIdx = (searchSelIdx - 1 + searchFlat.length) % searchFlat.length
    } else if (e.key === 'Enter') {
      e.preventDefault()
      searchFlat[searchSelIdx]?.run()
    }
  }

  function onDragStart() {
    window.startDrag?.()
  }

  function onWindowDragEnter(e: DragEvent) {
    e.preventDefault()
    dragDepth++
    window.setDropActive?.(true)
  }

  function onWindowDragLeave(e: DragEvent) {
    e.preventDefault()
    dragDepth = Math.max(0, dragDepth - 1)
    if (dragDepth === 0) window.setDropActive?.(false)
  }

  function onWindowDragOver(e: DragEvent) {
    e.preventDefault()
  }

  function onWindowDrop(e: DragEvent) {
    // Browser DragEvent.dataTransfer never carries real filesystem paths in
    // a WebView2-backed webview — the actual import runs off Tauri's native
    // onDragDropEvent below, which delivers real paths. This handler only
    // exists to prevent the browser's default "navigate to file" action.
    e.preventDefault()
    dragDepth = 0
    window.setDropActive?.(false)
  }

  const BEDROCK_CONTENT_EXTENSIONS = ['mcworld', 'mctemplate', 'mcpack', 'mcaddon']

  function extensionOf(path: string): string {
    const dot = path.lastIndexOf('.')
    return dot === -1 ? '' : path.slice(dot + 1).toLowerCase()
  }

  async function importDroppedFile(path: string) {
    const ext = extensionOf(path)
    if (BEDROCK_CONTENT_EXTENSIONS.includes(ext)) {
      if (!activeBedrockInstance) {
        status = 'No active Bedrock instance to import into.'
        return
      }
      showToast('Importing\u2026', 'info')
      try {
        const outcome = await invoke<{ kind: string; name?: string; paths?: string[] }>(
          'import_bedrock_content',
          { sourcePath: path, instanceDir: activeBedrockInstance.directory },
        )
        status = outcome.kind === 'world' ? `Imported world "${outcome.name}"` : `Imported ${outcome.paths?.length ?? 0} pack(s)`
        // The original raises BOTH a transient toast and a persisted
        // notification for a successful import (Home.razor.cs:434-436).
        const fileName = path.split(/[\\/]/).pop() ?? path
        await invoke('add_notification', {
          title: `${outcome.kind} imported`,
          message: `'${fileName}' was added to Minecraft.`,
          kind: 'success',
        }).catch(() => {})
        await loadNotifications()
        showToast(`${outcome.kind} imported.`, 'success')
      } catch (e) {
        status = `Import failed: ${e}`
        showToast(`Import failed: ${e}`, 'error')
      }
      return
    }
    if (ext === 'dll') {
      if (!settings) {
        status = 'Settings not loaded yet.'
        return
      }
      try {
        await saveSettings({ ...settings, SelectedClient: 'Custom DLL', CustomDllPath: path })
        status = `Set custom DLL client to "${path}"`
      } catch (e) {
        status = `Import failed: ${e}`
      }
      return
    }
    if (ext === 'jar') {
      // Feature 19: local mod jar drag-and-drop. There's no per-card
      // Instances grid for Java instances (unlike Bedrock's), so this drops
      // into the currently active Java instance's mods folder rather than a
      // specific card — the closest equivalent target in this UI.
      if (!activeJavaInstance) {
        status = 'No active Java instance to install the mod into.'
        showToast('No active Java instance to install the mod into.', 'error')
        return
      }
      try {
        const fileName = await invoke<string>('install_local_mod_jar', {
          instanceId: activeJavaInstance.id,
          sourcePath: path,
        })
        status = `Installed "${fileName}" into ${activeJavaInstance.name ?? 'the active instance'}.`
        showToast(`Installed "${fileName}".`, 'success')
      } catch (e) {
        status = `Import failed: ${e}`
        showToast(`Import failed: ${e}`, 'error')
      }
      return
    }
    if (ext === 'mrpack' || ext === 'zip') {
      showToast('Making an instance…', 'info')
      try {
        const inst = await invoke<JavaInstance>(ext === 'mrpack' ? 'import_mrpack_file' : 'import_java_instance_zip', { zipPath: path })
        await ensureEdition('java')
        showToast(`"${inst.name}" is ready to play.`, 'success', { label: 'Open', icon: 'fa-solid fa-arrow-right', run: () => void openJavaInstance(inst.id) })
      } catch (e) {
        showToast(`Import failed: ${e}`, 'error')
      }
      return
    }
    if (ext === 'png' && currentView === 'skinlibrary') {
      try {
        await invoke('add_skin_from_file', { sourcePath: path, slim: false })
        window.dispatchEvent(new Event('skin-library-changed'))
        showToast('Skin added.', 'success')
      } catch (e) {
        showToast(String(e), 'error')
      }
      return
    }
    showToast(`Glacier can't import .${ext || '?'} files.`, 'error')
  }

  getCurrentWindow().onDragDropEvent((event) => {
    // The Horizon panel routes its own drops to the section under the cursor.
    if (isHorizonView(currentView) || currentView.startsWith('games-')) return
    if (isGames) {
      // Only the screens of a game know what a file is for.
      if (event.payload.type === 'drop') showToast('Drop the file on Texture packs, Mods or Versions.', 'info')
      return
    }
    if (event.payload.type === 'enter' || event.payload.type === 'over') {
      window.setDropActive?.(true)
    } else if (event.payload.type === 'drop') {
      window.setDropActive?.(false)
      for (const path of event.payload.paths) importDroppedFile(path)
    } else {
      window.setDropActive?.(false)
    }
  })

  /** Makes a Bedrock instance the one the home plays and shows. */
  async function selectBedrockInstance(id: string) {
    const inst = bedrockInstances.find((i) => i.id === id)
    if (!settings || !inst) return
    activeBedrockInstance = inst
    await saveSettings({ ...settings, BedrockActiveInstanceId: id })
  }

  async function loadActiveBedrockInstance() {
    if (!settings || settings.Edition !== 'bedrock') {
      activeBedrockInstance = null
      bedrockInstances = []
      return
    }
    try {
      const instances = await invoke<BedrockInstance[]>('list_bedrock_instances')
      bedrockInstances = instances
      activeBedrockInstance =
        instances.find((i) => i.id === settings!.BedrockActiveInstanceId) ?? instances[0] ?? null
    } catch {
      activeBedrockInstance = null
    }
  }

  /** Every Java instance, loaded once per refresh and shared by the top-bar
   *  quick-switch, the home card and the active-instance lookup (these used
   *  to be two separate `list_java_instances` round-trips that could briefly
   *  disagree with each other). */
  let quickSwitchInstances = $state<JavaInstance[]>([])

  async function loadJavaInstances() {
    if (!settings || settings.Edition === 'bedrock' || settings.Edition === 'glacier') {
      quickSwitchInstances = []
      activeJavaInstance = null
      return
    }
    try {
      const instances = await invoke<JavaInstance[]>('list_java_instances')
      quickSwitchInstances = instances
      activeJavaInstance = instances.find((i) => i.id === settings!.JavaActiveInstanceId) ?? instances[0] ?? null
      // The selected instance was deleted (or never existed): persist the
      // fallback instead of leaving a dangling id in settings.json that
      // every reader has to second-guess.
      if (activeJavaInstance && settings && settings.JavaActiveInstanceId !== activeJavaInstance.id) {
        await saveSettings({ ...settings, JavaActiveInstanceId: activeJavaInstance.id })
      }
    } catch {
      quickSwitchInstances = []
      activeJavaInstance = null
    }
  }
  const loadActiveJavaInstance = loadJavaInstances

  /** Home "Mods" card: the active Java instance's mods (Java/Horizon only). */
  type HomeMod = { file_name: string; mod_id: string; name: string; loader: string; disabled: boolean }
  let homeMods = $state<HomeMod[]>([])
  $effect(() => {
    const id = activeJavaInstance?.id
    if (!id || isBedrock || isGames) { homeMods = []; return }
    let live = true
    invoke<{ mods: HomeMod[] }>('list_java_mods', { instanceId: id })
      .then((r) => { if (live) homeMods = r.mods ?? [] })
      .catch(() => { if (live) homeMods = [] })
    return () => { live = false }
  })

  /** Home "Worlds & servers": recents first, else the instances by last played. */
  function homeAgo(iso?: string | null): string {
    if (!iso) return ''
    const ms = Date.now() - new Date(iso).getTime()
    if (!(ms >= 0)) return ''
    const h = ms / 3600000
    if (h < 1) return 'Just now'
    if (h < 24) return `${Math.floor(h)}h ago`
    const d = Math.floor(h / 24)
    return d === 1 ? 'Yesterday' : d < 14 ? `${d} days ago` : d < 60 ? `${Math.floor(d / 7)} weeks ago` : `${Math.floor(d / 30)} months ago`
  }
  const normalizeTag = (t: string) => t.replace(/^v/i, '')
  /** Home "What's new": the running version's changelog, or the newest one, as short bullet lines. */
  let newsSection = $state<'glacier' | 'latite' | 'launcher'>('glacier')
  let homeRelease = $state<{ tag: string; published_at: string; lines: string[] } | null>(null)
  function changelogLines(md: string): string[] {
    md = md.replace(/^.*Full Changelog.*$/gim, '')
    const clean = (l: string) => l.replace(/^\s*(?:[-*+]|\d+\.)\s+/, '').replace(/\*\*|__|`/g, '').replace(/\[([^\]]+)\]\([^)]*\)/g, '$1').trim()
    const bullets = md.split(/\r?\n/).filter((l) => /^\s*(?:[-*+]|\d+\.)\s+/.test(l)).map(clean).filter(Boolean)
    if (bullets.length) return bullets
    return md.split(/\r?\n/).map((l) => l.replace(/^#+\s*/, '').trim()).filter((l) => l && !/^#/.test(l)).map(clean)
  }
  $effect(() => {
    if (currentView !== 'home') return
    let live = true
    invokeCached<{ tag: string; published_at: string; changelog: string }[]>('list_launcher_releases', { max: 12 }, 10 * 60 * 1000)
      .then((r) => { const x = r?.find((v) => normalizeTag(v.tag) === normalizeTag(currentVersion)) ?? r?.[0]; if (live) homeRelease = x ? { tag: x.tag, published_at: x.published_at, lines: changelogLines(x.changelog ?? '') } : null })
      .catch(() => { if (live) homeRelease = null })
    return () => { live = false }
  })
  /** The notes shown belong to the version that runs, or are named as another one. */
  const homeReleaseIsInstalled = $derived(!!homeRelease && normalizeTag(homeRelease.tag) === normalizeTag(currentVersion))
  function openChangelog() { newsSection = 'launcher'; openPanel('news') }

  type HomeRow = { key: string; title: string; sub: string; when: string; icon: string; kind: 'world' | 'server'; open: () => void }
  let homeBedrockWorlds = $state<{ name: string; folder_path: string; modified_at: string; icon_path: string | null }[]>([])
  let homeJavaWorlds = $state<{ name: string; path: string; modified_at: string }[]>([])
  let homeServers = $state<{ name: string; address: string; port: number; icon: string; favorite?: boolean; edition: string }[]>([])
  /** Home "Worlds & servers" mixes both editions, like the board: Bedrock + Java worlds and saved servers. */
  $effect(() => {
    if (currentView !== 'home' || isGames) return
    const dir = (activeBedrockInstance as any)?.directory ?? ''
    void activeJavaInstance?.id
    let live = true
    invoke<typeof homeBedrockWorlds>('list_bedrock_worlds', { instanceDir: dir })
      .then((w) => { if (live) homeBedrockWorlds = w ?? [] }).catch(() => { if (live) homeBedrockWorlds = [] })
    invoke<typeof homeJavaWorlds>('list_java_worlds')
      .then((w) => { if (live) homeJavaWorlds = w ?? [] }).catch(() => { if (live) homeJavaWorlds = [] })
    invoke<typeof homeServers>('list_saved_servers')
      .then((v) => { if (live) homeServers = v ?? [] }).catch(() => { if (live) homeServers = [] })
    return () => { live = false }
  })
  function homeFileSrc(path: string | null | undefined): string {
    if (!path) return ''
    try { return convertFileSrc(path) } catch { return '' }
  }
  const homeRows = $derived.by(() => {
    const worlds: (HomeRow & { at: string })[] = [
      ...homeBedrockWorlds.map((w) => ({ key: 'b:' + w.folder_path, title: w.name, sub: `Bedrock · ${activeBedrockInstance?.name ?? 'Default'}`, when: homeAgo(w.modified_at), at: w.modified_at ?? '', icon: homeFileSrc(w.icon_path), kind: 'world' as const, open: () => openPanel('bedrockworlds') })),
      ...homeJavaWorlds.map((w) => ({ key: 'j:' + w.path, title: w.name, sub: `Java · ${activeJavaInstance?.name ?? 'Default'}`, when: homeAgo(w.modified_at), at: w.modified_at ?? '', icon: homeFileSrc(w.path ? w.path.replace(/[\\/]+$/, '') + '/icon.png' : ''), kind: 'world' as const, open: () => openPanel('java-backups') })),
    ].sort((a, b) => b.at.localeCompare(a.at))
    const servers: HomeRow[] = homeServers.filter((v) => v.edition === (isBedrock ? 'bedrock' : 'java')).sort((a, b) => Number(!!b.favorite) - Number(!!a.favorite)).slice(0, 1).map((v) => ({
      key: 's:' + v.address + ':' + v.port, title: v.name || v.address, sub: v.address, when: 'Server', icon: v.icon || '', kind: 'server' as const, open: () => openPanel('servers'),
    }))
    const rows: HomeRow[] = worlds.slice(0, servers.length ? 5 : 6)
    rows.splice(Math.min(2, rows.length), 0, ...servers)
    return rows
  })

  /** Home > Needs attention: only what is already known, so it costs no check of its own. */
  type Attention = { key: string; icon: string; title: string; sub: string; action: string; run: () => void }
  const attention = $derived.by<Attention[]>(() => {
    const items: Attention[] = []
    if (launchFailure) items.push({ key: 'launch', icon: 'fa-solid fa-circle-exclamation', title: 'The last launch failed', sub: launchFailure, action: 'Check', run: () => openPanel('system-check') })
    if (isJava) prelaunchWarnings.forEach((w, i) => items.push({ key: 'pre' + i, icon: 'fa-solid fa-triangle-exclamation', title: 'Before you play', sub: w.message, action: 'Open', run: () => openPanel('instance-detail') }))
    // Defender exclusions and Developer Mode are choices, not missing parts.
    const repairs = systemCheck.results.filter((c) => c.fix && c.id !== 'defender_exclusions' && c.id !== 'developer_mode')
    if (repairs.length) items.push({ key: 'pc', icon: 'fa-solid fa-wrench', title: `This PC misses ${repairs.length} ${repairs.length === 1 ? 'part' : 'parts'}`, sub: repairs.map((c) => c.title).join(', '), action: 'Repair', run: () => openPanel('system-check') })
    if (launcherUpdateAvailable) items.push({ key: 'update', icon: 'fa-solid fa-arrow-up', title: 'Launcher update', sub: `${availableUpdateInfo?.tag ?? 'A new version'} is ready`, action: 'Update', run: () => (updateModalOpen = true) })
    return items
  })

  /** Top-bar account switch: applies a saved Microsoft account the same way
   *  Settings does, so Launch and Horizon both use it from now on. */
  async function quickSwitchAccount(id: string) {
    if (!settings || id === settings.ActiveJavaAccountId) return
    const account = settings.JavaAccounts.find((a) => a.Id === id)
    if (!account) return
    await saveSettings({ ...settings, ActiveJavaAccountId: id, ...accountSettingsPatch(account) })
    showToast(`Switched to ${account.Username || account.Gamertag || 'that account'}`, 'success')
  }

  async function quickSwitchInstance(id: string) {
    if (!settings || id === settings.JavaActiveInstanceId) return
    await saveSettings({ ...settings, JavaActiveInstanceId: id })
    await loadActiveJavaInstance()
    await loadPrelaunchWarnings()
  }

  /** Makes `id` the selected instance (what Home's Launch button starts and
   *  what the Mods/Worlds/Screenshots/Logs panels act on). */
  async function selectJavaInstance(id: string) {
    if (!settings) return
    if (id !== settings.JavaActiveInstanceId) {
      await saveSettings({ ...settings, JavaActiveInstanceId: id })
    }
    await loadJavaInstances()
    void loadPrelaunchWarnings()
  }

  /** Opens an instance's own page. */
  async function openJavaInstance(id: string) {
    await selectJavaInstance(id)
    openPanel('instance-detail')
  }

  /** Play button on an instance tile / instance page: starts exactly that
   *  instance. Unlike Home's Launch button this ignores the client chip
   *  (Horizon/Lunar are separate apps, not something an instance runs in). */
  /** `server` (host:port) joins that server once the game has started. */
  async function playJavaInstance(id: string, server: string | null = null) {
    if (!settings || isLaunching) return
    isLaunching = true
    launchFailure = null
    try {
      await selectJavaInstance(id)
      await backupBeforeJavaLaunch()
      await invoke('launch_java_instance', { instanceId: id, server })
      status = 'ready'
      void afterLaunch()
    } catch (e) {
      console.error('Launch failed:', e)
      status = `Launch failed: ${String(e)}`
      showToast(`Launch failed: ${String(e)}`, 'error')
    } finally {
      isLaunching = false
    }
  }

  // Game files that are missing get downloaded as part of a launch; surface
  // that on the status line so a long first launch doesn't look frozen.
  listen<{ version_id: string; stage: string; percent: number }>('java-install-progress', (e) => {
    if (!isLaunching) return
    status = `Downloading Minecraft ${e.payload.version_id}… ${Math.round(e.payload.percent)}%`
  })

  listen<{ stage: string }>('horizon-progress', (e) => {
    if (isLaunching && isHorizon) status = e.payload.stage
  })

  // Playtime and "last played" are written when the game exits.
  listen<LauncherSettings>('settings-changed', (e) => adoptSettings(e.payload))
  listen('java-process-changed', () => {
    if (isJava || isHorizon) void loadJavaInstances()
    if (settings?.Edition === 'horizon') {
      void loadHorizonInstances()
      void loadHorizonLook()
    }
  })

  // --------------------------------------------------- pre-launch warnings

  /** Feature 1: non-blocking pre-launch health check (Java version match,
   *  configured heap vs available RAM, free disk space). Never blocks
   *  Launch — just an advisory banner above the launch button. */
  let prelaunchWarnings = $state<{ level: string; message: string }[]>([])

  async function loadPrelaunchWarnings() {
    if (!settings || isBedrock || isGames) {
      prelaunchWarnings = []
      return
    }
    try {
      prelaunchWarnings = await invoke('java_prelaunch_check', { id: null })
    } catch {
      prelaunchWarnings = []
    }
  }

  async function loadNews() {
    try {
      const posts = await invoke<any[] | null>('get_news')
      newsItems = (posts ?? []).map((p) => ({
        icon: p.icon || 'fa-solid fa-newspaper',
        title: p.title ?? p.Title ?? '',
        subtitle: p.subtitle ?? p.Subtitle ?? '',
        url: p.url ?? p.Url ?? '',
      }))
    } catch {
      newsItems = []
    }
  }

  // Ported from Home.Announcement.cs. Fetches the dismissible top-of-window
  // banner and hides it once its id matches the persisted dismissal.
  async function loadAnnouncement() {
    try {
      announcement = await invoke<Announcement | null>('get_announcement')
    } catch {
      announcement = null
    }
  }

  const showAnnouncementBanner = $derived(
    !!announcement && announcement.id !== settings?.LastDismissedAnnouncementId,
  )

  async function dismissAnnouncement() {
    if (!announcement || !settings) return
    await saveSettings({ ...settings, LastDismissedAnnouncementId: announcement.id })
  }

  async function loadSettings() {
    try {
      settings = savedSettings = await invoke<LauncherSettings>('get_settings')
      status = 'ready'
      applyTheme()
      // Settings > UI scale is stored; apply it on every start, not only when the slider moves.
      if (settings.UiScalePct && settings.UiScalePct !== 100) window.setUiScale?.(settings.UiScalePct)
      // Independent reads run together instead of queueing behind each
      // other; the news feed and announcement (network) never hold up the
      // parts of the home screen that only need local data.
      void loadNews()
      void loadAnnouncement()
      await Promise.all([loadActiveBedrockInstance(), loadJavaInstances(), pollMcRunning()])
      void loadPrelaunchWarnings()
      setInterval(pollMcRunning, 5000)
    } catch (e) {
      status = `error: ${e}`
    }
  }

  // Single-level "undo last settings change": the previous values of just the
  // keys that changed. A whole snapshot would also bring back login tokens
  // that were renewed in between.
  let lastChange: SettingsPatch | null = null
  let canUndoSettings = $state(false)

  const settingsSaver = new SettingsSaver(adoptSettings, (patch, error) => {
    // Put back what could not be saved, unless it has been changed again since.
    if (settings && savedSettings) {
      const unsaved = Object.entries(patch).filter(([k, v]) => settings?.[k as keyof LauncherSettings] === v)
      settings = { ...settings, ...pickSettings(savedSettings, Object.fromEntries(unsaved) as SettingsPatch) }
      applyTheme()
    }
    showToast(`Could not save settings: ${error}`, 'error')
  })

  /** The settings as last confirmed by the backend. */
  let savedSettings: LauncherSettings | null = null

  /** Takes over the backend's settings, after a save or when it changed them
   *  itself (token refresh, login, window size). */
  function adoptSettings(fresh: LauncherSettings) {
    savedSettings = fresh
    // Mid-save the answer is already outdated; the save brings a newer one.
    if (settingsSaver.busy) return
    if (settings && Object.keys(diffSettings(settings, fresh)).length === 0) return
    settings = fresh
    applyTheme()
  }

  /** Shows `next` at once and saves the keys that changed. */
  async function saveSettings(next: LauncherSettings) {
    if (!settings) return
    const patch = diffSettings(settings, next)
    if (Object.keys(patch).length === 0) return
    lastChange = pickSettings(settings, patch)
    canUndoSettings = true
    settings = next
    applyTheme()
    await settingsSaver.save(patch)
  }

  async function undoLastSettingsChange() {
    if (!lastChange || !settings) return
    const restore = lastChange
    await saveSettings({ ...settings, ...restore })
    lastChange = null
    canUndoSettings = false
  }

  function applyTheme() {
    if (!settings) return
    // Delegates to the ported interop.js helpers so accent-derived tokens
    // (--accent-hover/--accent-glow/--accent-bg), blur, compact mode, and
    // animation speed are computed exactly like the original app instead of
    // being reimplemented here.
    window.applyStoredSettings?.(
      settings.AccentColor,
      settings.ThemePreset,
      settings.BlurIntensity,
      settings.CustomBackgroundPath,
      settings.CompactMode,
      settings.AnimationsEnabled,
      settings.AnimationSpeed,
    )
    window.setKeyboardShortcuts?.(settings.KeyboardShortcuts)
    window.setTooltipDelay?.(settings.TooltipDelayMs)
    void applyActiveCustomTheme(settings.ActiveThemeId)
  }

  // A saved custom theme overrides the quick-look preset. Without this the
  // theme only showed while Theme Studio was open and vanished on restart.
  let appliedThemeId = ''
  async function applyActiveCustomTheme(id: string | undefined) {
    if (!id) {
      if (appliedThemeId) {
        appliedThemeId = ''
        window.clearThemeVars?.()
        window.setFont?.(settings?.FontFamily ?? '')
        window.setCustomCss?.('')
      }
      return
    }
    try {
      const themes = await invoke<any[]>('list_themes')
      const theme = themes.find((t) => t.Id === id)
      if (!theme || settings?.ActiveThemeId !== id) return
      // A `system` theme takes its surfaces from the current Windows light/dark setting.
      const light = window.matchMedia('(prefers-color-scheme: light)').matches
      const vars = await invoke<Record<string, string>>('theme_css_vars', { theme, light })
      window.setTheme?.(theme.BasePreset === 'system' ? (light ? 'light' : 'dark') : theme.BasePreset)
      window.setThemeVars?.(vars)
      window.setFont?.(theme.FontFamily)
      window.setBlurIntensity?.(theme.Blur)
      window.setAnimationSpeed?.(theme.AnimationSpeed)
      window.setCustomCss?.(theme.CustomCss)
      window.setBackgroundFit?.(theme.BackgroundFit, theme.BackgroundOpacity)
      if (theme.BackgroundImage) window.setCustomBackground?.(theme.BackgroundImage)
      appliedThemeId = id
    } catch {
      // A broken theme file must not brick the UI; the preset stays applied.
    }
  }

  // Follow Windows when it switches between light and dark while Glacier is open.
  $effect(() => {
    const scheme = window.matchMedia('(prefers-color-scheme: light)')
    const reapply = () => void applyActiveCustomTheme(settings?.ActiveThemeId)
    scheme.addEventListener('change', reapply)
    return () => scheme.removeEventListener('change', reapply)
  })

  function setEdition(ed: string) {
    if (!settings) return
    moreOpen = false
    if (settings.Edition === ed) {
      // Choosing the edition already shown goes back to its home.
      if (currentView !== 'home') navigate(() => { currentView = 'home' })
      return
    }
    saveSettings({ ...settings, Edition: ed })
    currentView = 'home'
    void loadJavaInstances()
    void loadPrelaunchWarnings()
    if (ed === 'bedrock') {
      // The Bedrock home card reads the instance list, which only loads for Bedrock.
      activeBedrockInstance = null
      void loadActiveBedrockInstance()
    }
    if (ed === 'horizon') {
      void loadHorizonInstances()
      void loadHorizonLook()
    }
  }

  /// Panel navigation runs inside a View Transition when the platform
  /// supports one, mirroring how the original wrapped `ApplyPendingNav`.
  /// `interop.js` falls back to applying the change directly when view
  /// transitions are unavailable or animations are disabled.
  function navigate(apply: () => void) {
    if (window.glacierViewTransition) window.glacierViewTransition(apply)
    else apply()
  }

  /// The ported panels emit the *original* app's view keys (the strings
  /// `BedrockTabs`/`JavaTabs`/`SubTabs` were built with). Map them onto this
  /// rewrite's `View` union rather than renaming them inside the panels,
  /// which would break their fidelity to the source.
  const ORIGINAL_VIEW_MAP: Record<string, View> = {
    settings: 'settings',
    clients: 'clients',
    packs: 'bedrockpacks',
    mcversions: 'bedrock-versions',
    worlds: 'bedrockworlds',
    servers: 'servers',
    utilities: 'utilities',
    'system-check': 'system-check',
    credits: 'credits',
    clientlib: 'clientlibrary',
    stats: 'stats',
    skinlibrary: 'skinlibrary',
    logs: 'logs',
    tweaks: 'tweaks',
    launchers: 'launchers',
    mods: 'java-mods',
    profile: 'profile',
    levilaminamods: 'levilamina-mods',
    modpacks: 'modpacks',
    levimods: 'levilamina-mods',
    themestudio: 'settings',
  }

  /**
   * Keys the Utilities sub-tab strip owns internally (`SwitchUtilTab` in
   * Home.MergedPanels.cs:46-49). They are only Utilities tabs when they come
   * FROM that strip: `clients` from `BedrockTabs` is the Clients panel.
   */
  const UTILITIES_SUBTABS = ['options', 'shaders', 'clients', 'system']

  /**
   * `photos` and `backups` mean different panels per edition:
   * `JavaTabs`' photos is `OpenJavaScreenshots` (Home.BigFeatures.cs:49) and
   * its backups is the World Backups panel, while the Utilities strip's are
   * the Bedrock gallery and Bedrock backups (Home.MergedPanels.cs:50-51).
   */
  const EDITION_VIEW_MAP: Record<string, { bedrock: View; java: View }> = {
    photos: { bedrock: 'bedrockscreenshots', java: 'java-screenshots' },
    backups: { bedrock: 'bedrockbackups', java: 'java-backups' },
    // `addons` ("Browse") in the `packs-addons` strip is CurseForge browsing.
    // Bedrock has a dedicated browser (BrowseAddonsView); Java's CurseForge/
    // Modrinth browsing already lives inline as tabs on JavaModsView itself,
    // so the Java side of this key just lands back there.
    addons: { bedrock: 'bedrock-addons', java: 'java-mods' },
    // `versions` means the Java version browser on the Java edition
    // (JavaTabs:34 and the javaclients panel's Versions button, both
    // OpenJavaVersions) and the Latite/OderSo client-DLL picker on Bedrock
    // (reached from the Clients panel). The Bedrock *game* version browser is
    // `mcversions`, and the versions-instances strip's own `versions` key is
    // handled before this map because it means that one instead.
    versions: { bedrock: 'versions', java: 'mc-versions' },
    // The versions-instances strip's `instances` tab — Bedrock already had
    // its own InstancesView; Java's equivalent used to be a local tab
    // buried inside Profile with no cross-nav at all.
    instances: { bedrock: 'instances', java: 'java-instances' },
  }

  /// Human-readable labels for breadcrumbs and navHistory entries. Kept
  /// separate from the i18n `t()` labels used on the Home buttons since
  /// several views (e.g. leveldat) have no Home button at all.
  const VIEW_LABELS: Record<View, string> = {
    'pack-tools': 'Pack tools',
    home: 'Home',
    horizon: 'Horizon Versions',
    'horizon-instances': 'Horizon Instances',
    'horizon-mods': 'Horizon Mods',
    'horizon-worlds': 'Horizon Worlds',
    'horizon-servers': 'Horizon Servers',
    'horizon-launch': 'Horizon Launch',
    clients: 'Clients',
    instances: 'Instances',
    'java-instances': 'Instances',
    bedrockworlds: 'Worlds',
    bedrockpacks: 'Packs',
    'bedrock-addons': 'Browse Addons',
    bedrockbackups: 'Backups',
    bedrockscreenshots: 'Screenshots',
    leveldat: 'Level Editor',
    settings: 'Settings',
    'java-mods': 'Mods',
    modpacks: 'Modpacks',
    versions: 'Versions',
    tweaks: 'Tweaks',
    servers: 'Servers',
    logs: 'Logs & crashes',
    stats: 'Play stats',
    'levilamina-mods': 'LeviLamina Mods',
    'mc-versions': 'Versions',
    launchers: 'Launchers',
    'bedrock-versions': 'Versions & Instances',
    profile: 'Profile',
    'java-screenshots': 'Screenshots',
    'java-backups': 'World backups',
    skinlibrary: 'Skin Library',
    utilities: 'Utilities',
    clientlibrary: 'Client Library',
    downloads: 'Downloads',
    news: 'News',
    credits: 'Credits',
    'instance-wizard': 'New Instance',
    'instance-detail': 'Instance',
    'system-check': 'System check',
    'sync-packs': 'Sync Packs',
    'import-launcher': 'Import',
    game: 'Game',
    'games-versions': 'Versions',
    'games-mods': 'Mods',
    'games-packs': 'Texture packs',
    'games-saves': 'Saves and settings',
  }

  /** The icon rail from the Revamp boards: logo, seven destinations, and
   *  Downloads pinned to the bottom with Settings. Each destination resolves
   *  to the view for the active edition and lights up for its sub-panels. */
  type RailEntry = { id: string; label: string; d: string; view: View; family: View[] }

  const RAIL_PATHS: Record<string, string> = {
    gamepage: 'M73 39c-14.8-9.1-33.4-9.4-48.5-.9S0 62.6 0 80V432c0 17.4 9.4 33.4 24.5 41.9s33.7 8.1 48.5-.9L361 297c14.3-8.7 23-24.2 23-41s-8.7-32.2-23-41L73 39z',
    gameversions: 'M32 32H480c17.7 0 32 14.3 32 32V96c0 17.7-14.3 32-32 32H32C14.3 128 0 113.7 0 96V64C0 46.3 14.3 32 32 32zm0 128H480V416c0 35.3-28.7 64-64 64H96c-35.3 0-64-28.7-64-64V160zm128 80c0 8.8 7.2 16 16 16H336c8.8 0 16-7.2 16-16s-7.2-16-16-16H176c-8.8 0-16 7.2-16 16z',
    gamepacks: 'M0 96C0 60.7 28.7 32 64 32H448c35.3 0 64 28.7 64 64V416c0 35.3-28.7 64-64 64H64c-35.3 0-64-28.7-64-64V96zM323.8 202.5c-4.5-6.6-11.9-10.5-19.8-10.5s-15.4 3.9-19.8 10.5l-87 127.6L170.7 297c-4.6-5.7-11.5-9-18.7-9s-14.2 3.3-18.7 9l-64 80c-5.8 7.2-6.9 17.1-2.9 25.4s12.4 13.6 21.6 13.6h96 32H424c8.9 0 17.1-4.9 21.2-12.8s3.6-17.4-1.4-24.7l-120-176zM112 192a48 48 0 1 0 0-96 48 48 0 1 0 0 96z',
    gamesaves: 'M64 32C28.7 32 0 60.7 0 96V416c0 35.3 28.7 64 64 64H384c35.3 0 64-28.7 64-64V173.3c0-17-6.7-33.3-18.7-45.3L352 50.7C340 38.7 323.7 32 306.7 32H64zm0 96c0-17.7 14.3-32 32-32H288c17.7 0 32 14.3 32 32v64c0 17.7-14.3 32-32 32H96c-17.7 0-32-14.3-32-32V128zM224 288a64 64 0 1 1 0 128 64 64 0 1 1 0-128z',
    home: 'M575.8 255.5c0 18-15 32.1-32 32.1h-32l.7 160.2c0 2.7-.2 5.4-.5 8.1V472c0 22.1-17.9 40-40 40H456c-1.1 0-2.2 0-3.3-.1c-1.4 .1-2.8 .1-4.2 .1H416 392c-22.1 0-40-17.9-40-40V448 384c0-17.7-14.3-32-32-32H256c-17.7 0-32 14.3-32 32v64 24c0 22.1-17.9 40-40 40H160 128.1c-1.5 0-3-.1-4.5-.2c-1.2 .1-2.4 .2-3.6 .2H104c-22.1 0-40-17.9-40-40V360c0-.9 0-1.9 .1-2.8V287.6H32c-18 0-32-14-32-32.1c0-9 3-17 10-24L266.4 8c7-7 15-8 22-8s15 2 21 7L564.8 231.5c8 7 12 15 11 24z',
    instances: 'M264.5 5.2c14.9-6.9 32.1-6.9 47 0l218.6 101c8.5 3.9 13.9 12.4 13.9 21.8s-5.4 17.9-13.9 21.8l-218.6 101c-14.9 6.9-32.1 6.9-47 0L45.9 149.8C37.4 145.8 32 137.3 32 128s5.4-17.9 13.9-21.8L264.5 5.2zM476.9 209.6l53.2 24.6c8.5 3.9 13.9 12.4 13.9 21.8s-5.4 17.9-13.9 21.8l-218.6 101c-14.9 6.9-32.1 6.9-47 0L45.9 277.8C37.4 273.8 32 265.3 32 256s5.4-17.9 13.9-21.8l53.2-24.6 152 70.2c23.4 10.8 50.4 10.8 73.8 0l152-70.2zm-152 198.2l152-70.2 53.2 24.6c8.5 3.9 13.9 12.4 13.9 21.8s-5.4 17.9-13.9 21.8l-218.6 101c-14.9 6.9-32.1 6.9-47 0L45.9 405.8C37.4 401.8 32 393.3 32 384s5.4-17.9 13.9-21.8l53.2-24.6 152 70.2c23.4 10.8 50.4 10.8 73.8 0z',
    mods: 'M192 104.8c0-9.2-5.8-17.3-13.2-22.8C167.2 73.3 160 61.3 160 48c0-26.5 28.7-48 64-48s64 21.5 64 48c0 13.3-7.2 25.3-18.8 34c-7.4 5.5-13.2 13.6-13.2 22.8c0 12.8 10.4 23.2 23.2 23.2H336c26.5 0 48 21.5 48 48v56.8c0 12.8 10.4 23.2 23.2 23.2c9.2 0 17.3-5.8 22.8-13.2c8.7-11.6 20.7-18.8 34-18.8c26.5 0 48 28.7 48 64s-21.5 64-48 64c-13.3 0-25.3-7.2-34-18.8c-5.5-7.4-13.6-13.2-22.8-13.2c-12.8 0-23.2 10.4-23.2 23.2V464c0 26.5-21.5 48-48 48H279.2c-12.8 0-23.2-10.4-23.2-23.2c0-9.2 5.8-17.3 13.2-22.8c11.6-8.7 18.8-20.7 18.8-34c0-26.5-28.7-48-64-48s-64 21.5-64 48c0 13.3 7.2 25.3 18.8 34c7.4 5.5 13.2 13.6 13.2 22.8c0 12.8-10.4 23.2-23.2 23.2H48c-26.5 0-48-21.5-48-48V343.2C0 330.4 10.4 320 23.2 320c9.2 0 17.3 5.8 22.8 13.2C54.7 344.8 66.7 352 80 352c26.5 0 48-28.7 48-64s-21.5-64-48-64c-13.3 0-25.3 7.2-34 18.8C40.5 250.2 32.4 256 23.2 256C10.4 256 0 245.6 0 232.8V176c0-26.5 21.5-48 48-48H168.8c12.8 0 23.2-10.4 23.2-23.2z',
    clients: 'M156.6 384.9L125.7 354c-8.5-8.5-11.5-20.8-7.7-32.2c3-8.9 7-20.5 11.8-33.8L24 288c-8.6 0-16.6-4.6-20.9-12.1s-4.2-16.7 .2-24.1l52.5-88.5c13-21.9 36.5-35.3 61.9-35.3l82.3 0c2.4-4 4.8-7.7 7.2-11.3C289.1-4.1 411.1-8.1 483.9 5.3c11.6 2.1 20.6 11.2 22.8 22.8c13.4 72.9 9.3 194.8-111.4 276.7c-3.5 2.4-7.3 4.8-11.3 7.2v82.3c0 25.4-13.4 49-35.3 61.9l-88.5 52.5c-7.4 4.4-16.6 4.5-24.1 .2s-12.1-12.2-12.1-20.9V380.8c-14.1 4.9-26.4 8.9-35.7 11.9c-11.2 3.6-23.4 .5-31.8-7.8zM384 168a40 40 0 1 0 0-80 40 40 0 1 0 0 80z',
    skins: 'M224 256A128 128 0 1 0 224 0a128 128 0 1 0 0 256zm-45.7 48C79.8 304 0 383.8 0 482.3C0 498.7 13.3 512 29.7 512H418.3c16.4 0 29.7-13.3 29.7-29.7C448 383.8 368.2 304 269.7 304H178.3z',
    downloads: 'M288 32c0-17.7-14.3-32-32-32s-32 14.3-32 32V274.7l-73.4-73.4c-12.5-12.5-32.8-12.5-45.3 0s-12.5 32.8 0 45.3l128 128c12.5 12.5 32.8 12.5 45.3 0l128-128c12.5-12.5 12.5-32.8 0-45.3s-32.8-12.5-45.3 0L288 274.7V32zM64 352c-35.3 0-64 28.7-64 64v32c0 35.3 28.7 64 64 64H448c35.3 0 64-28.7 64-64V416c0-35.3-28.7-64-64-64H346.5l-45.3 45.3c-25 25-65.5 25-90.5 0L165.5 352H64zm368 56a24 24 0 1 1 0 48 24 24 0 1 1 0-48z',
    settings: 'M495.9 166.6c3.2 8.7 .5 18.4-6.4 24.6l-43.3 39.4c1.1 8.3 1.7 16.8 1.7 25.4s-.6 17.1-1.7 25.4l43.3 39.4c6.9 6.2 9.6 15.9 6.4 24.6c-4.4 11.9-9.7 23.3-15.8 34.3l-4.7 8.1c-6.6 11-14 21.4-22.1 31.2c-5.9 7.2-15.7 9.6-24.5 6.8l-55.7-17.7c-13.4 10.3-28.2 18.9-44 25.4l-12.5 57.1c-2 9.1-9 16.3-18.2 17.8c-13.8 2.3-28 3.5-42.5 3.5s-28.7-1.2-42.5-3.5c-9.2-1.5-16.2-8.7-18.2-17.8l-12.5-57.1c-15.8-6.5-30.6-15.1-44-25.4L83.1 425.9c-8.8 2.8-18.6 .3-24.5-6.8c-8.1-9.8-15.5-20.2-22.1-31.2l-4.7-8.1c-6.1-11-11.4-22.4-15.8-34.3c-3.2-8.7-.5-18.4 6.4-24.6l43.3-39.4C64.6 273.1 64 264.6 64 256s.6-17.1 1.7-25.4L22.4 191.2c-6.9-6.2-9.6-15.9-6.4-24.6c4.4-11.9 9.7-23.3 15.8-34.3l4.7-8.1c6.6-11 14-21.4 22.1-31.2c5.9-7.2 15.7-9.6 24.5-6.8l55.7 17.7c13.4-10.3 28.2-18.9 44-25.4l12.5-57.1c2-9.1 9-16.3 18.2-17.8C227.3 1.2 241.5 0 256 0s28.7 1.2 42.5 3.5c9.2 1.5 16.2 8.7 18.2 17.8l12.5 57.1c15.8 6.5 30.6 15.1 44 25.4l55.7-17.7c8.8-2.8 18.6-.3 24.5 6.8c8.1 9.8 15.5 20.2 22.1 31.2l4.7 8.1c6.1 11 11.4 22.4 15.8 34.3zM256 336a80 80 0 1 0 0-160 80 80 0 1 0 0 160z',
  }
  const RAIL_VB: Record<string, string> = {
    gamepage: '0 0 384 512',
    gameversions: '0 0 512 512',
    gamepacks: '0 0 512 512',
    gamesaves: '0 0 448 512',
    home: '0 0 576 512',
    instances: '0 0 576 512',
    mods: '0 0 512 512',
    clients: '0 0 512 512',
    skins: '0 0 448 512',
    downloads: '0 0 512 512',
    settings: '0 0 512 512',
  }

  const railItems = $derived.by<RailEntry[]>(() => {
    if (isGames) {
      const rail = (id: string, label: string, view: View, family: View[] = []) => ({ id, label, d: RAIL_PATHS[id], view, family })
      return [
        rail('home', 'All games', 'home', ['news']),
        rail('gamepage', gameState.game?.name ?? 'Game', 'game'),
        rail('gameversions', 'Versions', 'games-versions'),
        rail('mods', 'Mods', 'games-mods'),
        rail('gamepacks', 'Texture packs', 'games-packs'),
        rail('gamesaves', 'Saves and settings', 'games-saves'),
        rail('downloads', 'Downloads', 'downloads'),
        rail('settings', 'Settings', 'settings', ['utilities', 'system-check', 'logs', 'credits']),
      ]
    }
    const instancesView: View = isJava ? 'java-instances' : isHorizon ? 'horizon-instances' : 'instances'
    const modsView: View = isJava ? 'java-mods' : isHorizon ? 'horizon-mods' : 'bedrockpacks'
    const clientsView: View = isJava ? 'launchers' : isHorizon ? 'horizon' : 'clients'
    // Every screen lights up the place it belongs to.
    const instancesFamily: View[] = ['java-instances', 'instances', 'horizon-instances', 'instance-detail', 'instance-wizard', 'import-launcher', 'bedrock-versions', 'mc-versions']
    const modsFamily: View[] = [
      'java-mods', 'modpacks', 'sync-packs', 'bedrockpacks', 'bedrock-addons', 'levilamina-mods', 'horizon-mods', 'pack-tools', 'tweaks',
      'bedrockworlds', 'horizon-worlds', 'leveldat', 'servers', 'horizon-servers', 'bedrockbackups', 'java-backups', 'bedrockscreenshots', 'java-screenshots',
    ]
    const clientsFamily: View[] = ['clients', 'versions', 'clientlibrary', 'launchers', 'horizon', 'horizon-launch']
    const skinsFamily: View[] = ['skinlibrary', 'profile', 'stats']
    return [
      { id: 'home', label: 'Home', d: RAIL_PATHS.home, view: 'home', family: ['news'] },
      { id: 'instances', label: 'Instances', d: RAIL_PATHS.instances, view: instancesView, family: instancesFamily },
      { id: 'mods', label: 'Mods & content', d: RAIL_PATHS.mods, view: modsView, family: modsFamily },
      { id: 'clients', label: 'Clients', d: RAIL_PATHS.clients, view: clientsView, family: clientsFamily },
      { id: 'skins', label: 'Skins', d: RAIL_PATHS.skins, view: 'skinlibrary', family: skinsFamily },
      { id: 'downloads', label: 'Downloads', d: RAIL_PATHS.downloads, view: 'downloads', family: [] },
      { id: 'settings', label: 'Settings', d: RAIL_PATHS.settings, view: 'settings', family: ['utilities', 'system-check', 'logs', 'credits'] },
    ]
  })

  function railActive(entry: RailEntry): boolean {
    if (currentView === entry.view) return true
    return entry.family.includes(currentView)
  }

  function railGo(entry: RailEntry) {
    if (entry.view === 'home') {
      closePanel()
      return
    }
    openPanel(entry.view)
  }

  /** Title + count shown in the 60px header, matching the boards. */
  const viewTitle = $derived(currentView === 'home' ? (moreOpen ? 'All panels' : 'Home') : currentView === 'game' ? (gameState.game?.name ?? 'Game') : (VIEW_LABELS[currentView] ?? 'Home'))

  // Dev builds only: lets tooling open a panel by its key for screenshots.
  if (import.meta.env.DEV) {
    ;(window as unknown as { __glacierOpen?: (v: string) => void }).__glacierOpen = (v: string) => {
      if (v === 'home') closePanel()
      else if (v in VIEW_LABELS) openPanel(v as View)
    }
  }

  function navigateFromPanel(originalView: string, strip?: string) {
    if (strip === 'utilities' && UTILITIES_SUBTABS.includes(originalView)) {
      utilInitialTab = originalView
      openPanel('utilities')
      return
    }
    // The versions-instances strip's `versions` tab means "the game-version
    // browser for the current edition" (Bedrock's `OpenMcVersions`,
    // Home.MergedPanels.cs:36, or Java's own MC Versions panel) - not the
    // client-DLL picker the bare `versions` key otherwise means. Now that
    // both editions' Versions panels carry this strip (Java's links to its
    // own Instances the same way Bedrock's does), this has to branch on
    // edition instead of hardcoding the Bedrock panel.
    if (strip === 'versions-instances' && originalView === 'versions') {
      openPanel(isBedrock ? 'bedrock-versions' : 'mc-versions')
      return
    }
    if (strip === 'packs-addons' && !isBedrock && (originalView === 'installed' || originalView === 'addons')) {
      openPanel('java-mods', originalView === 'installed' ? 'mods' : '')
      return
    }
    const perEdition = EDITION_VIEW_MAP[originalView]
    if (perEdition) {
      // The Utilities strip is Bedrock-only, so a `photos`/`backups` from it
      // is always the Bedrock panel regardless of the current edition.
      const useBedrock = strip === 'utilities' || isBedrock
      openPanel(useBedrock ? perEdition.bedrock : perEdition.java)
      return
    }
    const target = ORIGINAL_VIEW_MAP[originalView]
    if (target) {
      openPanel(target)
      return
    }
    // Newer panels navigate with this rewrite's own view keys
    // ('instance-wizard', 'sync-packs', 'import-launcher', 'java-mods'...).
    // Those aren't in the legacy key map above, so they used to fall
    // through here and do nothing at all — honour them directly.
    if (originalView in VIEW_LABELS) openPanel(originalView as View)
  }

  // Applies `panelExpanded` to the CSS var every time it changes, including
  // the very first render — the effect (not the individual setters) is what
  // actually keeps the CSS in sync with the shared preference now.
  // Keeps the reactive i18n module (`i18n.svelte.ts`) in sync with the
  // persisted setting — every `t()` call anywhere in the app re-renders
  // once this fires, since `setLanguage` writes a shared `$state`.
  $effect(() => {
    setLanguage(settings?.Language ?? 'en')
  })

  // The very first start speaks the language of Windows, if Glacier knows it.
  let languageGuessed = false
  $effect(() => {
    if (!settings || languageGuessed) return
    languageGuessed = true
    if (settings.OnboardingCompleted || settings.Language !== 'en') return
    const wanted = navigator.language.toLowerCase().split('-')[0]
    const code = wanted === 'tl' ? 'fil' : wanted
    if (code !== 'en' && LANGUAGES.some((l) => l.code === code)) saveSettings({ ...settings, Language: code })
  })

  $effect(() => {
    if (panelExpanded) {
      document.documentElement.style.setProperty('--sidebar-w-user', '860px')
    } else {
      document.documentElement.style.removeProperty('--sidebar-w-user')
    }
  })

  function setPanelExpanded(expanded: boolean) {
    panelExpanded = expanded
  }

  // QOL "copy panel link": a `glacier://open/<view>` URL for whatever
  // panel is currently open — pasted anywhere (a chat, a note, a shortcut)
  // and clicked, it relaunches/refocuses the launcher straight into that
  // panel. `VIEW_LABELS` is a `Record<View, string>`, so its keys are
  // exactly every valid `View` — reused here as the validation set rather
  // than hand-maintaining a second list that could drift out of sync.
  function copyText(text: string, okMessage: string) {
    window.copyToClipboard?.(text).then((ok) =>
      showToast(ok ? okMessage : 'Could not copy to clipboard.', ok ? 'success' : 'error'),
    )
  }

  function copyCurrentPanelLink() {
    copyText(`glacier://open/${currentView}`, 'Panel link copied to clipboard.')
  }

  /// `glacier://horizon/play?instance=<id>`, the link Horizon shortcuts open.
  /// A web page can also send this link, and the launch runs the user's own
  /// pre-launch command, so it always asks first.
  /** A question before something a link, a file or a risky launch asked for. */
  type Ask = { title: string; text: string; label: string; run: () => void; second?: { label: string; run: () => void } }
  let linkAsk = $state<Ask | null>(null)

  function playHorizonFromLink(instance: string) {
    const shown = (instance || "Horizon's default folder").slice(0, 60)
    linkAsk = {
      title: 'Start Horizon?',
      text: `A shortcut or link asks to play ${shown}. A pre-launch command in your Horizon launch options runs first.`,
      label: 'Play',
      run: async () => {
        try {
          await invoke('horizon_launch', { instance: instance || null })
          showToast('Horizon is starting…', 'success')
        } catch (e) {
          showToast(String(e), 'error')
        }
      },
    }
  }

  /** Shortcuts, links and opened files need settings and instances first. */
  async function whenLoaded() {
    for (let i = 0; i < 100 && !settings; i++) await new Promise((r) => setTimeout(r, 100))
    return !!settings
  }

  async function ensureEdition(edition: 'java' | 'bedrock') {
    if (!settings) return
    const now = isBedrock ? 'bedrock' : isGames ? '' : 'java'
    if (now !== edition) await saveSettings({ ...settings, Edition: edition })
    if (edition === 'bedrock') await loadActiveBedrockInstance()
    else await loadJavaInstances()
  }

  async function playJavaFromLink(id: string) {
    const list = await invoke<JavaInstance[]>('list_java_instances').catch(() => [])
    const inst = list.find((i) => i.id === id)
    if (!inst) {
      showToast('That instance no longer exists. Delete the shortcut.', 'error')
      return
    }
    linkAsk = {
      title: `Play ${inst.name}?`,
      text: 'A shortcut or link asks to start this Java instance.',
      label: 'Play',
      run: async () => {
        await ensureEdition('java')
        await playJavaInstance(id)
      },
    }
  }

  async function playBedrockFromLink(id: string) {
    const [list, active] = await Promise.all([
      invoke<BedrockInstance[]>('list_bedrock_instances').catch(() => []),
      invoke<string | null>('active_bedrock_instance_id').catch(() => null),
    ])
    const inst = list.find((i) => i.id === id)
    if (!inst) {
      showToast('That instance no longer exists. Delete the shortcut.', 'error')
      return
    }
    const swap = active !== null && active.toLowerCase() !== id.toLowerCase()
    linkAsk = {
      title: `Play ${inst.name}?`,
      text: swap
        ? 'Your worlds and packs are saved to the current instance first, then this one is loaded.'
        : 'A shortcut or link asks to start this Bedrock instance.',
      label: 'Play',
      run: async () => {
        try {
          await ensureEdition('bedrock')
          if (swap) {
            const warning = await invoke<string>('switch_bedrock_instance', { id })
            if (warning) showToast(warning, 'warning')
          }
          await loadActiveBedrockInstance()
          await selectBedrockInstance(id)
          await handleLaunch()
        } catch (e) {
          showToast(String(e), 'error')
        }
      },
    }
  }

  async function openFileFromWindows(path: string) {
    const name = path.split(/[\\/]/).pop() ?? path
    const ext = extensionOf(path)
    const bedrock = BEDROCK_CONTENT_EXTENSIONS.includes(ext)
    if (!bedrock && ext !== 'mrpack') return
    if (bedrock) await ensureEdition('bedrock')
    const target = bedrock ? activeBedrockInstance?.name : null
    linkAsk = {
      title: `Add ${name}?`,
      text: bedrock
        ? `It goes into ${target ? `the Bedrock instance ${target}` : 'Minecraft Bedrock'}. Only add files you trust.`
        : 'Glacier makes a new Java instance from this modpack. Only add files you trust.',
      label: bedrock ? 'Add' : 'Make instance',
      run: () => void importDroppedFile(path),
    }
  }

  async function handleDeepLink(url: string) {
    let parsed: URL
    try {
      parsed = new URL(url)
    } catch {
      return
    }
    if (!(await whenLoaded())) return
    const path = decodeURIComponent(parsed.pathname).replace(/^\/+|\/+$/g, '')
    const instance = parsed.searchParams.get('instance') ?? ''
    if (parsed.hostname === 'horizon' && path === 'play') return playHorizonFromLink(instance)
    if (parsed.hostname === 'bedrock' && path === 'play') return playBedrockFromLink(instance)
    if (parsed.hostname === 'play') return playJavaFromLink(path)
    // The backend only lets files through that were opened in Windows.
    if (parsed.hostname === 'open-file') return openFileFromWindows(parsed.searchParams.get('path') ?? '')
    if (parsed.hostname === 'install') {
      // glacier://install/modrinth/<project>: shows the project, whose own
      // Install button is the player's yes.
      const [source, project] = path.split('/')
      if (source !== 'modrinth' || !/^[\w!@$().+-]{2,64}$/.test(project ?? '')) return
      await ensureEdition('java')
      openPanel('java-mods', `project:${project}`)
      return
    }
    const target = path || parsed.hostname
    if ((Object.keys(VIEW_LABELS) as string[]).includes(target)) {
      if (isGameView(target as View) && !isGames) setEdition('glacier')
      openPanel(target as View)
    }
  }

  if (import.meta.env.DEV) (window as any).__glDialog = (d: { crash?: CrashReport; repair?: string; link?: string; ask?: Ask }) => {
    if (d.ask) linkAsk = d.ask
    if (d.crash) crashReport = d.crash
    if (d.repair) repairInstanceId = d.repair
    if (d.link) void handleDeepLink(d.link)
  }
  if (import.meta.env.DEV) (window as any).__glOpen = (v: View, tab?: string) => openPanel(v, tab)
  // Read by scripts/reachability.mjs to see where a click led.
  if (import.meta.env.DEV) (window as any).__glView = () => currentView

  function openPanel(v: View, tab?: string) {
    navigate(() => {
      // All panels lies over every page, so a page opened from the rail would stay hidden.
      moreOpen = false
      contentInitialTab = tab ?? ''
      // Track the chain so `goBack` can return to the actual parent panel
      // instead of always falling back to Home. Opening straight from Home
      // starts a fresh chain; re-opening the view already on screen (e.g. a
      // tab switch that reuses the same View key) is not a navigation.
      if (currentView === 'home') {
        navHistory = []
      } else if (currentView !== v) {
        navHistory = [...navHistory, { view: currentView, label: VIEW_LABELS[currentView] ?? currentView }]
      }
      currentView = v
    })
  }

  /** A Horizon build id as people read it: `nightly-2026-11-13-9f42064` is
   *  "Nightly · Nov 13", `native-66f3981-…` is "Native build · 66f3981". */
  function horizonBuildLabel(id: string): string {
    const nightly = /^nightly-(\d{4})-(\d{2})-(\d{2})-/.exec(id)
    if (nightly) {
      const d = new Date(Number(nightly[1]), Number(nightly[2]) - 1, Number(nightly[3]))
      return `Nightly · ${d.toLocaleDateString(undefined, { month: 'short', day: 'numeric' })}`
    }
    const native = /^native-([0-9a-f]{7,})/.exec(id)
    if (native) return `Native build · ${native[1].slice(0, 7)}`
    return id
  }

  /// Second line of the Launch button: what exactly will start.
  const launchSub = $derived.by(() => {
    if (isHorizon) {
      if (!horizonChecked) return 'Checking…'
      if (!horizonInstalled) return 'Not installed'
      const parts = []
      if (horizonSelection.id && horizonSelection.id !== 'horizon' && horizonLaunchName) parts.push(horizonLaunchName)
      if (horizonBuild) parts.push(horizonBuildLabel(horizonBuild))
      return parts.join(' · ')
    }
    if (isBedrock || !activeJavaInstance) return ''
    const mc = describeInstance(activeJavaInstance).mc
    return mc ? `${activeJavaInstance.name} \u00b7 ${mc}` : activeJavaInstance.name
  })

  function closePanel() {
    navHistory = []
    // A category asked for by one entry point (Horizon's Settings button,
    // Theme Studio) applies to that visit only.
    settingsInitialCategory = 'all'
    refreshJavaClientOptions()
    navigate(() => {
      moreOpen = false
      currentView = 'home'
    })
  }

  /// Pops the last entry off `navHistory` and returns to it, so a panel's
  /// back button lands on the panel that actually opened it (e.g.
  /// Instances -> MC Versions -> back goes to Instances) instead of always
  /// jumping to Home. Falls back to `closePanel` when the stack is empty,
  /// which is also what a single-level Home -> Panel back button should do.
  function goBack() {
    refreshClientsBadge()
    settingsInitialCategory = 'all'
    if (navHistory.length === 0) {
      closePanel()
      return
    }
    const prev = navHistory[navHistory.length - 1]
    navHistory = navHistory.slice(0, -1)
    navigate(() => {
      currentView = prev.view
    })
  }

  /// QOL: jump back several levels of `navHistory` at once via a breadcrumb
  /// segment, instead of clicking Back repeatedly. `index` is the clicked
  /// segment's position in `breadcrumbTrail` (0 = Home, then one per
  /// `navHistory` entry) — the current/last segment is never clickable
  /// (PanelHeader excludes it), so this only ever runs for an actual
  /// ancestor.
  function jumpToBreadcrumb(index: number) {
    if (index === 0) {
      closePanel()
      return
    }
    const target = navHistory[index - 1]
    if (!target) return
    navHistory = navHistory.slice(0, index - 1)
    navigate(() => {
      currentView = target.view
    })
  }

  /// Full "Home / Parent / Current" trail for the current view, handed to
  /// PanelHeader's optional `breadcrumb` prop. Panels that don't pass it
  /// render exactly as before.
  const breadcrumbTrail = $derived([
    VIEW_LABELS.home,
    ...navHistory.map((h) => h.label),
    VIEW_LABELS[currentView] ?? currentView,
  ])

  /// Port of `OpenUrl` (Home.razor.cs:670). `window.open` is inert inside the
  /// WebView2 host, so this goes through the `open_url` command.
  function openUrl(url: string) {
    if (url) invoke('open_url', { url }).catch(() => {})
  }

  /// Double-click / Ctrl+L spam guard: re-entry while a launch is in flight is ignored.
  function handleLaunch() {
    return once('launch', () => (isGames ? playGame() : launchImpl()))
  }

  /** Set by "Launch anyway": the client and game version it was said for. */
  let supportAccepted = ''
  const SUPPORT_KEYS: Record<string, string> = { 'Flarial Client': 'flarial', 'LeviLamina Client': 'levilamina', LeviLamina: 'levilamina' }

  /** False when the client's makers don't list the installed Minecraft and the
   *  player still has to decide. No answer in time counts as fine. */
  async function clientFitsOrAsk(): Promise<boolean> {
    const name = settings?.SelectedClient ?? ''
    const client = SUPPORT_KEYS[name]
    if (!client) return true
    type Support = { supported: boolean | null; versions: string[]; installed: string }
    const answer = await Promise.race([
      invoke<Support>('client_support', { client }).catch(() => null),
      new Promise<null>((r) => setTimeout(() => r(null), 4000)),
    ])
    if (answer?.supported !== false || supportAccepted === name + answer.installed) return true
    linkAsk = {
      title: `${name} is not made for ${answer.installed}`,
      text: `It works with ${answer.versions.join(', ')}. The game may close or misbehave with it.`,
      label: 'Play without it',
      run: async () => {
        try {
          await invoke('launch_bedrock_instance', { dllPath: null })
          mcRunning = true
          void afterLaunch()
        } catch (e) {
          showToast(`Launch failed: ${String(e)}`, 'error')
        }
      },
      second: {
        label: 'Launch anyway',
        run: () => {
          supportAccepted = name + answer.installed
          void handleLaunch()
        },
      },
    }
    return false
  }

  async function launchImpl() {
    if (!settings || isLaunching) return
    isLaunching = true
    launchFailure = null
    try {
      if (isHorizon) {
        if (!horizonInstalled) {
          openHorizon('versions')
          return
        }
        await invoke('horizon_launch', { instance: horizonSelection.id || null })
        showToast('Horizon is starting…', 'success')
        void afterLaunch()
      } else if (isBedrock) {
        // A stale client DLL is the usual reason injection stops working after
        // a game update: refresh the selected one first (capped, best effort).
        if (settings.CheckUpdatesOnStartup && settings.AutoUpdateClients) {
          await Promise.race([updateClientsInBackground(settings.SelectedClient), new Promise((r) => setTimeout(r, 20000))])
        }
        const dllPath = await resolveBedrockDll()
        if (dllPath && !(await clientFitsOrAsk())) return
        await invoke('launch_bedrock_instance', { dllPath })
        // Launched here, so the Auto inject watcher must not inject again.
        mcRunning = true
        recordLaunchOutcome(settings.SelectedClient, true)
      } else if (activeJavaClient === 'Horizon') {
        await invoke('horizon_launch')
        showToast('Horizon is starting…', 'success')
      } else if (activeJavaClient === 'Lunar' && lunarExe) {
        await invoke('launch_client_exe', { exePath: lunarExe })
        showToast('Opening Lunar Client…', 'success')
      } else if (MOD_CLIENTS.includes(activeJavaClient)) {
        // These clients are standalone mods: put the right jar in the active
        // instance's mods folder, then launch that instance as usual.
        const inst = activeJavaInstance
        const instInfo = inst ? describeInstance(inst) : null
        const loader = instInfo?.loader
        if (!inst || !instInfo || !loader || loader === 'vanilla') {
          throw new Error(`${activeJavaClient} needs a modded instance (Fabric${activeJavaClient === 'Dawn' ? '' : ', Forge or NeoForge'}). Create one in Versions → Instances first.`)
        }
        if (await invoke<boolean>('ensure_client_mod_installed', {
          instanceId: inst.id,
          client: activeJavaClient,
          gameVersion: instInfo.mc || inst.version_id,
          loader,
        })) {
          showToast(`Added ${activeJavaClient} to ${inst.name}`, 'success')
        }
        await backupBeforeJavaLaunch()
        await invoke('launch_java_instance', { instanceId: inst.id })
      } else {
        await backupBeforeJavaLaunch()
        await invoke('launch_java_instance', { instanceId: null })
      }
      void afterLaunch()
    } catch (e) {
      console.error('Launch failed:', e)
      status = `Launch failed: ${String(e)}`
      showToast(`Launch failed: ${String(e)}`, 'error')
      launchFailure = String(e)
      if (isBedrock && settings) recordLaunchOutcome(settings.SelectedClient, false)
    } finally {
      isLaunching = false
    }
  }

  /**
   * Tail of `HandleVersionLaunch` (Home.Clients.cs:322) and
   * `HandleOderSoEntryLaunch` (:397): both go home, show a launching status,
   * inject the DLL the panel picked, and report. The panels resolve the path;
   * the shell owns the launch, exactly as in the original where these lived on
   * `Home` rather than in the panel markup.
   */
  function launchWithDll(dllPath: string, label: string) {
    return once('inject', () => launchWithDllImpl(dllPath, label))
  }

  async function launchWithDllImpl(dllPath: string, label: string) {
    closePanel()
    if (isLaunching) return
    isLaunching = true
    launchFailure = null
    status = `Launching ${label}…`
    try {
      await invoke('launch_bedrock_instance', { dllPath })
      mcRunning = true
      isLaunching = false
      status = 'Injected! Have fun.'
      void afterLaunch()
      showToast('Injection successful!', 'success')
      if (settings) recordLaunchOutcome(settings.SelectedClient, true)
    } catch (e) {
      isLaunching = false
      status = String(e)
      showToast(String(e), 'error')
      launchFailure = String(e)
      if (settings) recordLaunchOutcome(settings.SelectedClient, false)
    }
  }

  async function forceCloseLaunch() {
    isLaunching = false
    try {
      await invoke('cancel_launch')
    } catch (e) {
      console.error('Cancel launch failed:', e)
    }
  }

  /// Window controls' fullscreen button + the F11 shortcut. `interop.js`
  /// owns the actual Tauri call and broadcasts the resulting state, so the
  /// button label stays correct even when F11 drives the change.
  function toggleFullscreen() {
    window.toggleFullscreen?.()
  }

  window.addEventListener('glacier:fullscreen-changed', (e: Event) => {
    isFullscreen = (e as CustomEvent<boolean>).detail
  })

  /// Real launcher version + update availability, replacing a hardcoded
  /// 'v0.1.0' and the missing `launcherUpdateAvailable` branch of the
  /// update pill.
  ///
  /// Previously this only ran once at startup, so a launcher session left
  /// open for hours (very normal for something that sits in the tray while
  /// you play) would never learn a new release had shipped until the next
  /// full restart. It now re-checks on an interval and only toasts the
  /// *first* time a given tag is seen, so it doesn't nag on every poll.
  ///
  /// The pill used to route to the News panel's changelog tab — a dead end
  /// with no way to actually start the update from there. It now opens
  /// `UpdateAvailableModal` directly with the full release info already in
  /// hand, so clicking "Update" goes straight to a changelog + one-click
  /// download-and-install instead of a scavenger hunt through Settings.
  type UpdateInfo = { tag: string; download_url: string; changelog: string; asset_size: number }
  let availableUpdateInfo = $state<UpdateInfo | null>(null)
  let updateModalOpen = $state(false)
  let lastAnnouncedUpdateTag = ''
  /// The first check after the launcher starts may install straight away; later
  /// 30-minute polls only download, so an update never interrupts a session.
  let startupUpdateCheckDone = false
  /// Background checks (startup, the 30-minute poll) only run while "Check for
  /// updates on startup" is on. A check the user asks for ("Check now") always runs.
  async function loadVersionInfo(manual = false) {
    try {
      currentVersion = await invoke<string>('launcher_version')
    } catch {
      currentVersion = ''
    }
    if (!manual && settings && !settings.CheckUpdatesOnStartup) return
    try {
      const update = await invoke<UpdateInfo | null>('check_launcher_update')
      launcherUpdateAvailable = update !== null
      availableUpdateInfo = update
      if (settings) {
        // Not through saveSettings: a background check is nothing to undo.
        const LastUpdateCheck = new Date().toISOString()
        settings = { ...settings, LastUpdateCheck }
        void settingsSaver.save({ LastUpdateCheck })
      }
      if (update && update.tag !== lastAnnouncedUpdateTag) {
        lastAnnouncedUpdateTag = update.tag
        if (settings?.AutoUpdateLauncher) void predownloadLauncherUpdate(update, !startupUpdateCheckDone)
        else {
          showToast(`Glacier Launcher ${update.tag} is available — click Update to install.`, 'info')
          sendDesktopNotification('Update available', `Glacier Launcher ${update.tag} is ready to install.`)
        }
      }
    } catch {
      launcherUpdateAvailable = false
    } finally {
      startupUpdateCheckDone = true
    }
  }

  /// Downloads the new installer in the background (it shows in Downloads),
  /// then offers a restart. Installing has to close the launcher, so that
  /// last step is always the user's click.
  async function predownloadLauncherUpdate(update: UpdateInfo, installNow: boolean) {
    try {
      await invoke('download_launcher_update')
    } catch {
      // The download failed (offline, blocked): fall back to the normal prompt.
      showToast(`Glacier Launcher ${update.tag} is available — click Update to install.`, 'info')
      return
    }
    const install = () =>
      invoke('install_launcher_update').catch((e) =>
        showToast(`Couldn't start the installer: ${e}`, 'error'),
      )
    // Right after startup nothing is running yet, so the update can simply
    // happen: a short countdown with a Cancel, then the installer takes over.
    // Never while a game is running or a launch is in progress, and never
    // in a dev build (it would close the dev app).
    if (installNow && !import.meta.env.DEV && !isLaunching && !mcRunning) {
      let cancelled = false
      showToast(`Updating Glacier Launcher to ${update.tag} in a few seconds...`, 'info', {
        label: 'Cancel',
        icon: 'fa-solid fa-xmark',
        run: () => {
          cancelled = true
          showToast('Update postponed. Use the Update button when you are ready.', 'info')
        },
      })
      setTimeout(() => {
        if (!cancelled && !isLaunching && !mcRunning) install()
      }, 6000)
      return
    }
    showToast(`Glacier Launcher ${update.tag} is ready.`, 'success', {
      label: 'Restart and update',
      icon: 'fa-solid fa-rotate',
      run: install,
    })
    sendDesktopNotification('Update ready', `Glacier Launcher ${update.tag} is ready to install.`)
  }

  /// Keeps Horizon on the newest nightly (Settings > Keep Horizon up to date).
  /// Quiet when there is nothing to do; toasts when a new build is installed.
  async function updateHorizonInBackground() {
    if (!settings?.CheckUpdatesOnStartup || !settings.AutoUpdateHorizon) return
    try {
      const built = await invoke<string | null>('horizon_auto_update')
      if (built) {
        showToast(`Horizon updated to ${built}. It plays on the next launch.`, 'success')
        void refreshJavaClientOptions()
      }
    } catch {
      // Best effort: offline or a busy Horizon step never blocks anything.
    }
  }

  /// Keeps the Bedrock clients current. `only` limits it to the client about to launch.
  async function updateClientsInBackground(only: string | null) {
    try {
      const names = await invoke<string[]>('run_client_auto_updates', { only })
      if (names.length > 0) {
        showToast(`Updated ${names.join(', ')}.`, 'success')
        refreshClientsBadge()
      }
    } catch {
      // Best effort: a failed check never blocks anything.
    }
  }

  // QOL "What's new": pops the changelog for the version that was just
  // installed, once, the first time the launcher runs after an update.
  // Gated on `OnboardingCompleted` so this can never fire alongside/before
  // the first-run onboarding modal, and on `LastSeenChangelogVersion`
  // already being non-empty so upgrading an *existing* install (which has
  // never set this field before) silently seeds the baseline instead of
  // popping up for a version the user already has installed and running.
  let whatsNewOpen = $state(false)
  let whatsNewChangelog = $state('')
  async function maybeShowWhatsNew() {
    if (!settings || !currentVersion || !settings.OnboardingCompleted) return
    if (settings.LastSeenChangelogVersion === currentVersion) return
    if (!settings.LastSeenChangelogVersion) {
      saveSettings({ ...settings, LastSeenChangelogVersion: currentVersion })
      return
    }
    try {
      const releases = await invoke<{ tag: string; changelog: string }[]>('list_launcher_releases', { max: 20 })
      const match = releases.find((r) => normalizeTag(r.tag) === normalizeTag(currentVersion))
      if (match?.changelog) {
        whatsNewChangelog = match.changelog
        whatsNewOpen = true
      }
    } catch {
      // Non-fatal — just skip the popup this run.
    }
    saveSettings({ ...settings, LastSeenChangelogVersion: currentVersion })
  }

  // The version check waits for settings: it has to know whether updates are switched off.
  loadSettings().then(() => loadVersionInfo()).then(() => {
    void maybeShowWhatsNew()
    // Clients update a few seconds after startup so first paint is never delayed.
    setTimeout(() => {
      if (settings?.CheckUpdatesOnStartup && settings.AutoUpdateClients) void updateClientsInBackground(null)
      void updateHorizonInBackground()
    }, 8000)
  })
  // Re-check every 30 minutes while the launcher is open, instead of only
  // ever once at startup.
  setInterval(() => {
    // Skip while a game is running: network checks compete with the game for
    // the CPU and bandwidth it needs. The next tick after it closes runs them.
    if (mcRunning) return
    void loadVersionInfo()
    void updateHorizonInBackground()
  }, 30 * 60 * 1000)

  // Warm the most-used panel chunks after first paint so opening them is
  // instant, without paying for the rest during startup.
  setTimeout(() => {
    for (const k of ['ClientsView', 'InstancesView', 'JavaInstancesView', 'BedrockWorldsView', 'SettingsView'] as const) {
      void views[k]().catch(() => {})
    }
  }, 1500)

  // QOL: auto-clear-finished-downloads sweep. A no-op server-side when the
  // setting is 0/disabled; run at startup and hourly rather than adding a
  // backend timer, so it only ever runs while the launcher is open.
  // Deferred 4s so these housekeeping calls never compete with first paint.
  setTimeout(() => {
    invoke('sweep_old_downloads').catch(() => {})
    invoke('auto_export_settings_if_due').catch(() => {})
  }, 4000)
  setInterval(() => invoke('sweep_old_downloads').catch(() => {}), 60 * 60 * 1000)

  // QOL: rolling settings auto-backup, separate from the manual "Export
  // settings" button — the command itself no-ops until 24h have passed.
  setInterval(() => invoke('auto_export_settings_if_due').catch(() => {}), 60 * 60 * 1000)

  /// Settings' "Check for updates now" button drives the exact same check
  /// as the background poll, then opens the same modal regardless of the
  /// result — `UpdateAvailableModal` renders an "up to date" state when
  /// `availableUpdateInfo` comes back null, so this is one update UI
  /// everywhere instead of Settings having its own separate inline
  /// download/install flow that could drift from the pill's.
  let checkingUpdatesManual = $state(false)
  async function checkForUpdatesNow() {
    checkingUpdatesManual = true
    try {
      await loadVersionInfo(true)
    } finally {
      checkingUpdatesManual = false
      updateModalOpen = true
    }
  }
  loadNotifications()
  refreshClientsBadge()
  refreshJavaClientOptions()

  window.addEventListener('glacier:kbshortcut', (e: Event) => {
    const name = (e as CustomEvent<string>).detail
    if (name === 'escape') {
      if (searchOpen) closeSearch()
      else if (moreOpen) closeMore()
      else if (isLaunching) forceCloseLaunch()
      else goBack()
    }
    else if (name === 'settings') openPanel('settings')
    else if (name === 'clients' || name === 'addons') railGo(railItems.find((r) => r.id === (name === 'addons' ? 'mods' : isGames ? 'gamepacks' : 'clients'))!)
    else if (name === 'versions') openPanel(isGames ? 'games-versions' : isBedrock ? 'bedrock-versions' : isHorizon ? 'horizon' : 'mc-versions')
    else if (name === 'servers') openPanel(isGames ? 'games-saves' : isHorizon ? 'horizon-servers' : 'servers')
    else if (name === 'cycle' || name === 'cycleback') {
      const at = railItems.findIndex(railActive)
      railGo(railItems[(Math.max(at, 0) + (name === 'cycle' ? 1 : railItems.length - 1)) % railItems.length])
    }
    else if (name === 'launch') handleLaunch()
    else if (name === 'fullscreen') toggleFullscreen()
    else if (name === 'search') openSearch()
  })

  // A Java game that ended by itself with an error: say why and offer a fix.
  // The backend tells a crash from a normal end or a Stop.
  let crashReport = $state<CrashReport | null>(null)
  let repairInstanceId = $state<string | null>(null)

  listen<{ instance_id: string; status: string; exit_code?: number }>('java-process-changed', async (evt) => {
    const { instance_id, status, exit_code } = evt.payload
    if (status !== 'exited' || exit_code === 0 || instance_id.startsWith('game:')) return
    try {
      const report = await invoke<CrashReport | null>('diagnose_crash', { instanceId: instance_id })
      if (report) crashReport = report
    } catch (e) {
      console.error('Crash check failed:', e)
    }
  })

  // QOL: confirm before quitting while a download is still in flight — the
  // Rust `CloseRequested` handler already prevented the close and is
  // waiting on `force_quit`; this is just the dialog.
  let confirmQuitDownloadsOpen = $state(false)
  // QOL: global (system-wide) quick-launch hotkey — the Rust side already
  // brought the window to front on trigger (see lib.rs's global-shortcut
  // handler); this just runs the same launch path the button uses.
  listen('quick-launch-hotkey', () => {
    if (!isLaunching) handleLaunch()
  })

  // QOL "copy panel link": a `glacier://` URL opened while this instance is
  // already running arrives as this event (see lib.rs's single-instance and
  // deep-link setup); one cold-started with the app arrives instead as
  // `take_pending_deep_link`, checked once here since no listener existed
  // yet at the moment Rust would have emitted it.
  listen<string>('deep-link-open', (e) => handleDeepLink(e.payload))
  invoke<string | null>('take_pending_deep_link').then((url) => {
    if (url) handleDeepLink(url)
  }).catch(() => {})

  window.addEventListener('horizon-look-changed', () => void loadHorizonLook())

  listen('confirm-quit-downloads', () => {
    confirmQuitDownloadsOpen = true
  })
</script>

<svelte:window
  onkeydown={(e) => {
    // Escape dismisses the top bar's dropdowns (outside click is the backdrop).
    if (e.key !== 'Escape') return
    if (clientMenuOpen) clientMenuOpen = false
    if (notifOpen) notifOpen = false
  }}
/>

<div
  class="window"
  role="presentation"
  ondragenter={onWindowDragEnter}
  ondragleave={onWindowDragLeave}
  ondragover={onWindowDragOver}
  ondrop={onWindowDrop}
>
  {#if currentView === 'game' && gameState.game}
    <Panorama
      game={gameState.game.id}
      mood={moodNow(gameState.game.background.moods, gameState.game.background.default)}
      turn={look.turn}
      paused={isLaunching || !!gameState.status?.running || searchOpen || moreOpen}
    />
  {/if}
  <div class="window-bg" class:off={currentView !== 'home' || moreOpen || isGames} style="background-image: url('/images/bg.jpg');"></div>
  <div class="drag-zone" role="presentation" onmousedown={onDragStart}></div>

  <!-- Icon rail (Revamp boards): logo, the seven destinations, Downloads
       pinned above Settings at the bottom. -->
  <nav class="rail" aria-label="Main">
    <button type="button" class="rail-logo" aria-label="Home" data-tooltip="Home" data-tooltip-pos="right" onclick={closePanel} onmousedown={(e) => e.stopPropagation()}>
      <img src="/images/icon.svg" alt="" />
    </button>
    {#each railItems as entry (entry.id)}
      {#if entry.id === 'downloads' || entry.id === 'settings'}
        {#if entry.id === 'downloads'}<div class="rail-spacer"></div>{/if}
        <button
          type="button"
          class="rail-item"
          class:on={railActive(entry)}
          aria-label={entry.label}
          aria-current={railActive(entry) ? 'page' : undefined}
          data-tooltip={entry.label}
          data-tooltip-pos="right"
          onclick={() => railGo(entry)}
          onmousedown={(e) => e.stopPropagation()}
        >
          <svg viewBox={RAIL_VB[entry.id] ?? '0 0 512 512'} fill="currentColor" aria-hidden="true"><path d={entry.d}></path></svg>
        </button>
      {:else}
        <button
          type="button"
          class="rail-item"
          class:on={railActive(entry)}
          aria-label={entry.label}
          aria-current={railActive(entry) ? 'page' : undefined}
          data-tooltip={entry.label}
          data-tooltip-pos="right"
          onclick={() => railGo(entry)}
          onmousedown={(e) => e.stopPropagation()}
        >
          <svg viewBox={RAIL_VB[entry.id] ?? '0 0 512 512'} fill="currentColor" aria-hidden="true"><path d={entry.d}></path></svg>
        </button>
      {/if}
    {/each}
  </nav>


  <div class="drop-zone-overlay">
    <span class="dz-icon"><i class="fa-solid fa-file-arrow-down"></i></span>
    <span class="dz-title">Drop .mcpack, .mcworld, .jar or .dll</span>
    <span class="dz-sub">Drop it on the window to import it into the selected instance or client</span>
    <div class="dz-exts">
      {#each ['.mcpack', '.mcworld', '.mctemplate', '.mcaddon', '.jar', '.mrpack', '.zip', '.dll', '.png'] as ext (ext)}
        <span class="dz-ext">{ext}</span>
      {/each}
    </div>
    <small>Other file types are ignored</small>
  </div>

  {#if settings && !settings.OnboardingCompleted}
    <OnboardingModal {settings} onChange={saveSettings} />
  {/if}

  {#snippet directoryCard(r: SearchResult, sel: boolean, onHover: (() => void) | undefined, query: string)}
    <div
      class="client-card {sel ? 'client-active' : ''} {r.disabled ? 'disabled' : ''}"
      role="button"
      tabindex="0"
      data-tooltip={r.disabled ? 'Not available yet' : undefined}
      onclick={() => { if (!r.disabled) r.run() }}
      onkeydown={(e) => { if (!r.disabled && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); r.run() } }}
      onmouseenter={onHover}
      onpointerenter={() => prewarmEntry(r)}
      onfocus={() => prewarmEntry(r)}
      style="cursor:{r.disabled ? 'not-allowed' : 'pointer'};"
    >
      <div class="client-card-header">
        <div class="client-card-icon" style="background:var(--accent-bg); color:var(--accent);">
          {#if r.icon.startsWith('/images/')}
            <img src={r.icon} alt="" style="width:16px;height:16px;object-fit:contain;" />
          {:else}
            <i class={r.icon}></i>
          {/if}
        </div>
        <div class="client-card-meta">
          <span class="client-card-name">{@html highlight(r.label, query)}</span>
          {#if r.sub}<span class="client-card-sub">{@html highlight(r.sub, query)}</span>{/if}
          {#if r.shortcut}
            <span class="kbd-group dir-keys" aria-hidden="true">{#each r.shortcut.split('+') as k}<kbd class="kbd">{k}</kbd>{/each}</span>
          {/if}
        </div>
        {#if !r.disabled}
          <button
            type="button"
            class="panel-icon-btn {isPinned(r) ? 'active' : ''}"
            data-tooltip={isPinned(r) ? 'Unpin from Home' : 'Pin to Home'}
            aria-label={isPinned(r) ? 'Unpin from Home' : 'Pin to Home'}
            onclick={(e) => { e.stopPropagation(); togglePinned(r) }}
            onmousedown={(e) => e.stopPropagation()}
          >
            <i class="{isPinned(r) ? 'fa-solid' : 'fa-regular'} fa-star"></i>
          </button>
          <i class="fa-solid fa-arrow-right news-ext" style="opacity:0.5;"></i>
        {/if}
      </div>
    </div>
  {/snippet}

  {#if searchOpen}
    <div class="panel-overlay directory-panel-overlay search-dlg" role="presentation">
      <div class="search-dlg-card">
      <PanelHeader inline title={t('panel.search', settings?.Language)} onBack={closeSearch}>
        {#snippet extraActions()}
          {#if searchQuery}
            <span class="search-result-count">{searchFlat.length} result{searchFlat.length === 1 ? '' : 's'}</span>
          {/if}
        {/snippet}
      </PanelHeader>

      <div class="panel-search-wrap">
        <i class="fa-solid fa-magnifying-glass"></i>
        <!-- svelte-ignore a11y_autofocus -->
        <input
          bind:this={searchInputEl}
          class="panel-search-input"
          placeholder="Search clients, versions, settings..."
          bind:value={searchQuery}
          oninput={() => (searchSelIdx = 0)}
          onkeydown={onSearchKeydown}
        />
      </div>

      <div class="mcv-filter-bar">
        <div class="mcv-channel-tabs">
          <button type="button" class="mcv-channel-tab {!searchCategoryFilter ? 'active' : ''}" onclick={() => selectSearchCategory(null)}>All</button>
          {#each searchCategories as c (c)}
            <button type="button" class="mcv-channel-tab {searchCategoryFilter === c ? 'active' : ''}" onclick={() => selectSearchCategory(c)}>{c}</button>
          {/each}
        </div>
      </div>

      <div class="panel-body">
        {#if showingSearchList}
          {#if searchMatches.length === 0}
            <div class="empty-state">
              <i class="fa-solid fa-magnifying-glass"></i>
              <span>No results for "{searchQuery}"</span>
            </div>
          {:else}
            {#each searchGroups as grp (grp.category)}
              <span class="panel-section-label">{grp.category}</span>
              <div class="news-card-col">
                {#each grp.results as r (r.key ?? r.label)}
                  {@const fi = searchFlat.indexOf(r)}
                  {@render directoryCard(r, searchSelIdx === fi, () => (searchSelIdx = fi), searchQuery)}
                {/each}
              </div>
            {/each}
          {/if}
        {:else}
          <span class="panel-section-label">Quick Actions</span>
          <div class="news-card-col">
            {#each quickActions as r, idx (r.label)}
              {@render directoryCard(r, searchSelIdx === idx, () => (searchSelIdx = idx), '')}
            {/each}
          </div>
        {/if}
      </div>

      <div class="search-footer">
        <span class="search-footer-hint"><kbd class="kbd">&#8593;</kbd><kbd class="kbd">&#8595;</kbd> Navigate</span>
        <span class="search-footer-hint"><kbd class="kbd">&#8629;</kbd> Select</span>
        <span class="search-footer-hint"><kbd class="kbd">ESC</kbd> Close</span>
      </div>
      </div>
    </div>
  {/if}

  {#if moreOpen}
    <div class="panel-overlay directory-panel-overlay" role="presentation">
      <PanelHeader title={t('panel.everyPanel', settings?.Language)} onBack={closeMore} />

      <div class="settings-layout">
        <nav class="settings-nav-rail" aria-label="Quick action categories">
          {#each searchCategories as c (c)}
            <button
              type="button"
              class="settings-nav-btn {moreCategory === c ? 'active' : ''}"
              onclick={() => (moreCategory = c)}
              onmousedown={(e) => e.stopPropagation()}
            >
              <i class={CATEGORY_ICONS[c] ?? 'fa-solid fa-folder'}></i> {c}
              <span class="settings-nav-btn-count">{searchIndex.filter((r) => r.category === c).length}</span>
            </button>
          {/each}
        </nav>
        <div class="settings-content">
          <div class="panel-body">
            <span class="panel-section-label">{moreCategory}</span>
            <div class="qa-grid">
              {#each moreItems as r (r.label)}
                {@render directoryCard(r, false, undefined, '')}
              {/each}
            </div>
          </div>
        </div>
      </div>
    </div>
  {/if}

  {#snippet clientChips()}
    {#if settings}
      {#if isBedrock}
        <div class="topbar-client-chip {clientMenuOpen ? 'open' : ''}" style="position:relative;">
          <button
            class="topbar-client-chip-btn"
            style="all:unset; display:flex; align-items:center; gap:inherit; cursor:pointer;"
            onclick={toggleClientMenu}
            onmousedown={(e) => e.stopPropagation()}
            aria-haspopup="listbox"
            aria-expanded={clientMenuOpen}
            data-tooltip={clientMenuOpen ? undefined : `Select client (${settings.SelectedClient})`}
          >
            <div class="chip-dot" class:live={mcRunning}></div>
            {#if CLIENT_IMAGES[settings.SelectedClient]}
              <img class="chip-icon" src={CLIENT_IMAGES[settings.SelectedClient]} alt="" style="width:14px;height:14px;object-fit:contain;" />
            {:else}
              <i class="chip-icon {CLIENT_ICONS[settings.SelectedClient] ?? ''}"></i>
            {/if}
            <span>{settings.SelectedClient}</span>
            <i class="fa-solid fa-chevron-down chip-arrow"></i>
          </button>
          {#if clientMenuOpen}
            <div class="tw-dropdown-menu" role="listbox" tabindex="-1" onmousedown={(e) => e.stopPropagation()}>
              {#each CYCLE_CLIENTS as name (name)}
                <button
                  class="tw-dropdown-item {settings.SelectedClient === name ? 'active' : ''}"
                  role="option"
                  aria-selected={settings.SelectedClient === name}
                  onclick={() => selectClientFromMenu(name)}
                >
                  {#if CLIENT_IMAGES[name]}
                    <img src={CLIENT_IMAGES[name]} alt="" style="width:14px;height:14px;object-fit:contain;" />
                  {:else}
                    <i class="fa-solid {CLIENT_ICONS[name] ?? ''}"></i>
                  {/if}
                  <span style="flex:1;">{name}</span>
                  {#if settings.SelectedClient === name}
                    <i class="fa-solid fa-check"></i>
                  {/if}
                </button>
              {/each}
              <div class="client-update-section" style="padding:8px 10px 4px; border-top:1px solid var(--border, rgba(255,255,255,0.1)); margin-top:4px;">
                <ClientUpdateBadge onToast={(msg, kind) => showToast(msg, kind)} />
              </div>
            </div>
          {/if}
        </div>
      {/if}
      {#if isJava && javaClients.length > 1}
        <div class="topbar-client-chip {clientMenuOpen ? 'open' : ''}" style="position:relative;">
          <button
            class="topbar-client-chip-btn"
            style="all:unset; display:flex; align-items:center; gap:inherit; cursor:pointer;"
            onclick={toggleClientMenu}
            onmousedown={(e) => e.stopPropagation()}
            aria-haspopup="listbox"
            aria-expanded={clientMenuOpen}
            data-tooltip={clientMenuOpen ? undefined : `Select client (${activeJavaClient})`}
          >
            <div class="chip-dot" class:live={mcRunning}></div>
            <img class="chip-icon" src={JAVA_CLIENT_IMAGES[activeJavaClient]} alt="" style="width:14px;height:14px;object-fit:contain;border-radius:3px;" />
            <span>{activeJavaClient}</span>
            <i class="fa-solid fa-chevron-down chip-arrow"></i>
          </button>
          {#if clientMenuOpen}
            <div class="tw-dropdown-menu jc-menu" role="listbox" tabindex="-1" onmousedown={(e) => e.stopPropagation()}>
              <span class="jc-head">Launcher</span>
              {#each javaClients as name (name)}
                {#if name === MOD_CLIENTS[0]}<span class="jc-head jc-group">Mods</span>{/if}
                <button
                  class="tw-dropdown-item {activeJavaClient === name ? 'active' : ''}"
                  role="option"
                  aria-selected={activeJavaClient === name}
                  onclick={() => selectJavaClient(name)}
                >
                  <img src={JAVA_CLIENT_IMAGES[name]} alt="" style="width:14px;height:14px;object-fit:contain;border-radius:3px;" />
                  <span style="flex:1;">{name}</span>
                  {#if activeJavaClient === name}
                    <i class="fa-solid fa-check"></i>
                  {/if}
                </button>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
      {#if clientMenuOpen}
        <div class="notif-backdrop" role="presentation" onclick={() => (clientMenuOpen = false)}></div>
      {/if}
    {/if}
  {/snippet}

  <div class="top-bar" class:on-home={currentView === 'home'} class:no-art={moreOpen || isGames} class:on-game={currentView === 'game'}>
    <div class="tb-left">
      <div id="tb-back" class="tb-slot"></div>
      <div class="view-title-block">
        <span class="view-title">{viewTitle}</span>
        {#if currentView === 'home' && settings}
          <span class="view-title-meta">{isBedrock ? 'Bedrock' : isJava ? 'Java' : isGames ? 'Glacier Games' : 'Horizon'}</span>
        {/if}
      </div>
      <div id="tb-lead"></div>
    </div>
    <div class="tb-center" id="tb-center">

    {#if settings}
      <div class="edition-switcher" role="presentation" onmousedown={(e) => e.stopPropagation()} data-tooltip={t('tt.switchMinecraftEdition', settings?.Language)}>
        <button class="edition-tab" class:active={isBedrock} aria-label="Bedrock" aria-pressed={isBedrock} onclick={() => setEdition('bedrock')}>
          <img class="chip-icon" src="images/mc-logo.png" alt="" style="width:14px;height:14px;object-fit:contain;"><span>Bedrock</span>
        </button>
        <button class="edition-tab" class:active={isJava} aria-label="Java" aria-pressed={isJava} onclick={() => setEdition('java')}>
          <img class="chip-icon" src="images/mc-java-logo.png" alt="" style="width:18px;height:18px;object-fit:contain;"><span>Java</span>
        </button>
        <button class="edition-tab" class:active={isHorizon} aria-label="Horizon" aria-pressed={isHorizon} onclick={() => setEdition('horizon')}>
          <img class="chip-icon" src="images/clients/horizon.svg" alt="" style="width:14px;height:14px;object-fit:contain;"><span>Horizon</span>
        </button>
        <button class="edition-tab" class:active={isGames} aria-label="Glacier Games" aria-pressed={isGames} onclick={() => setEdition('glacier')}>
          <img class="chip-icon" src="images/icon.svg" alt="" style="width:14px;height:14px;object-fit:contain;"><span>Glacier Games</span>
        </button>
      </div>
    {/if}
    </div>

    <div class="tb-right">
    <div id="tb-actions"></div>
    {#if settings}


      {#if isJava && (settings?.JavaAccounts?.length ?? 0) > 1}
        <select
          class="setting-select"
          style="max-width:150px;"
          value={settings?.ActiveJavaAccountId ?? ''}
          onchange={(e) => quickSwitchAccount(e.currentTarget.value)}
          onmousedown={(e) => e.stopPropagation()}
          data-tooltip="Switch account"
          aria-label="Switch account"
        >
          {#each settings?.JavaAccounts ?? [] as acc (acc.Id)}
            <option value={acc.Id}>{acc.Username || acc.Gamertag || acc.Id}</option>
          {/each}
        </select>
      {/if}

      {#if isJava && quickSwitchInstances.length > 1}
        <select
          class="setting-select"
          style="max-width:150px;"
          value={activeJavaInstance?.id ?? ''}
          onchange={(e) => quickSwitchInstance(e.currentTarget.value)}
          onmousedown={(e) => e.stopPropagation()}
          data-tooltip={t('tt.quickSwitchJavaInstance', settings?.Language)}
          aria-label={t('tt.quickSwitchJavaInstance', settings?.Language)}
        >
          {#each quickSwitchInstances as inst (inst.id)}
            <option value={inst.id}>{inst.name ?? inst.id}</option>
          {/each}
        </select>
      {/if}

      {#if mcRunning}
        <div class="mc-running-pill" data-tooltip={t('tt.minecraftIsCurrentlyRunning', settings?.Language)}>
          <i class="fa-solid fa-circle"></i>
          <span>MC</span>
        </div>
      {/if}
    {/if}

    {#if currentView !== 'home'}
      <button
        class="search-trigger"
        onclick={copyCurrentPanelLink}
        onmousedown={(e) => e.stopPropagation()}
        data-tooltip={t('tt.copyLinkThisPanel', settings?.Language)}
        aria-label={t('tt.copyPanelLink', settings?.Language)}
      >
        <i class="fa-solid fa-link"></i>
      </button>
    {/if}

    <button
      class="search-trigger"
      onclick={openSearch}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.searchCtrlK', settings?.Language)}
      aria-label={t('tt.search', settings?.Language)}
    >
      <i class="fa-solid fa-magnifying-glass"></i>
    </button>

    {#if settings}
      <button
        class="search-trigger topbar-bell"
        class:active={notifOpen}
        onclick={toggleNotifPanel}
        onmousedown={(e) => e.stopPropagation()}
        data-tooltip={t('tt.notificationsDownloads', settings?.Language)}
        aria-label={t('tt.notificationsDownloads', settings?.Language)}
        aria-expanded={notifOpen}
      >
        <i class="fa-solid fa-bell"></i>
        {#if bellBadgeCount > 0}
          <span class="topbar-bell-badge">{bellBadgeCount > 9 ? '9+' : bellBadgeCount}</span>
        {/if}
      </button>
    {/if}

    <div id="tb-account" class="tb-slot"></div>

    <div class="window-controls">
      <button class="wnd-btn minimize-btn" data-tooltip={t('tt.minimize', settings?.Language)} aria-label={t('tt.minimize', settings?.Language)} onmousedown={(e) => e.stopPropagation()} onclick={() => window.minimizeWindow?.()}>
        <i class="fa-solid fa-minus"></i>
      </button>
      <button class="wnd-btn maximize-btn" data-tooltip={t('tt.maximize', settings?.Language)} aria-label={t('tt.maximize', settings?.Language)} onmousedown={(e) => e.stopPropagation()} onclick={() => window.maximizeWindow?.()}>
        <i class="fa-solid fa-square"></i>
      </button>
      <button class="wnd-btn close-btn" data-tooltip={t('tt.close', settings?.Language)} aria-label={t('tt.close', settings?.Language)} onmousedown={(e) => e.stopPropagation()} onclick={() => window.closeWindow?.()}>
        <i class="fa-solid fa-xmark"></i>
      </button>
    </div>
    </div>
  </div>

  {#if notifOpen}
    <NotificationsFlyout
      {downloads}
      {notifications}
      categoryOf={notificationCategory}
      onClose={closeNotifPanel}
      onRemove={removeNotification}
      onClearAll={clearNotifications}
      onViewDownloads={() => { closeNotifPanel(); openPanel('downloads') }}
      onOpenUrl={(url) => openUrl(url)}
    />
  {/if}

  {#if showAnnouncementBanner && announcement}
    <div class="announcement-banner {announcement.kind}">
      <i class={announcement.kind === 'maintenance' ? 'fa-solid fa-triangle-exclamation' : 'fa-solid fa-bullhorn'}></i>
      <div class="announcement-banner-text">
        <span class="announcement-banner-title">{announcement.title}</span>
        <span class="announcement-banner-msg">{announcement.message}</span>
      </div>
      {#if announcement.url}
        <button class="btn-sm" onclick={() => openUrl(announcement?.url ?? '')}>Learn more</button>
      {/if}
      {#if announcement.kind !== 'maintenance'}
        <button class="announcement-banner-close" onclick={dismissAnnouncement} data-tooltip={t('tt.dismiss', settings?.Language)} aria-label={t('tt.dismiss', settings?.Language)}>
          <i class="fa-solid fa-xmark"></i>
        </button>
      {/if}
    </div>
  {/if}

  <div class="main-content" class:panel-open={currentView !== 'home'}>
    {#if settings}
      {#if currentView === 'home' && isGames}
        <LazyView loader={views.GamesGridView} onOpen={openGame} />
      {:else if currentView === 'home'}
        <div class="home-grid">
          <div class="home-main">
            <h1 class="home-h1">Your world is still waiting</h1>
            <section class="home-hero-card">
              {#if settings.JavaUuid}
              <div class="home-hero-left">
        <HomeSkin
          javaUuid={settings.JavaUuid ?? ''}
          slim={settings.SkinViewerModel === 'slim'}
          version={settings.SkinChangedTicks ?? 0}
          paused={currentView !== 'home'}
          name={settings.JavaUsername ?? ''}
          hidden={settings.HomeSkinVisible === false}
          onToggle={() => settings && saveSettings({ ...settings, HomeSkinVisible: settings.HomeSkinVisible === false })}
        />
              </div>
              {/if}
              <div class="home-hero-right">
      <div class="btn-row">
        <button
          class="action-btn launch-btn btn-wide btn-blue {isLaunching ? 'launching' : ''}"
          onclick={handleLaunch}
          disabled={isLaunching || isBusy('launch') || isBusy('inject')}
          data-tooltip={t('tt.launchCtrlL', settings?.Language)}
        >
          {#if isLaunching}
            <span class="spinner"></span><span>Launching...</span>
          {:else}
            <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 4v16l13-8z"/></svg>
            <span class="launch-text">
              <span class="btn-label">{t('nav.launch', settings?.Language)}</span>
              {#if launchSub}<small>{launchSub}</small>{/if}
            </span>
          {/if}
        </button>

        {#if isLaunching}
          <button class="action-btn btn-sq force-close-btn" onclick={forceCloseLaunch} data-tooltip={t('tt.forceCloseLaunchEsc', settings?.Language)} aria-label={t('tt.forceCloseLaunch', settings?.Language)}>
            <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6" y="6" width="12" height="12" rx="2"/></svg>
          </button>
        {/if}

        <button
          type="button"
          class="action-btn btn-sq home-settings-btn"
          aria-label="Settings"
          onclick={() => (isHorizon ? openHorizon('settings') : openPanel('settings'))}
          onpointerenter={() => prewarm('settings')}
          onfocus={() => prewarm('settings')}
          onmousedown={(e) => e.stopPropagation()}
          data-tooltip={t('tt.settingsCtrl', settings?.Language)}
        >
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M4 7h10M18 7h2M4 17h4M12 17h8M16 5v4M10 15v4"/></svg>
        </button>
        <button
          type="button"
          class="action-btn home-chip-btn"
          onclick={() => (isHorizon ? openHorizon('worlds') : openPanel(isBedrock ? 'bedrockbackups' : 'java-backups'))}
          onmousedown={(e) => e.stopPropagation()}
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7h18v4H3zM5 11v9h14v-9"/></svg>Backups
        </button>
        <button
          type="button"
          class="action-btn home-chip-btn"
          onclick={() => (isHorizon ? openHorizon('launch') : isBedrock ? openPanel('utilities') : openPanel('logs'))}
          onmousedown={(e) => e.stopPropagation()}
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 4h14v16H5zM8 8h8M8 12h8M8 16h5"/></svg>{isHorizon ? 'Launch options' : isBedrock ? 'Utilities' : 'Logs'}
        </button>
        <div class="home-more">
          <button
            type="button"
            class="action-btn home-chip-btn"
            aria-haspopup="menu"
            aria-expanded={homeMoreOpen}
            onclick={() => (homeMoreOpen = !homeMoreOpen)}
            onmousedown={(e) => e.stopPropagation()}
          >
            More
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>
          </button>
          {#if homeMoreOpen}
            <div class="notif-backdrop" role="presentation" onclick={() => (homeMoreOpen = false)}></div>
            <div class="home-more-menu" use:keepInsideHome role="menu" tabindex="-1" onmousedown={(e) => e.stopPropagation()}>
              {#each homeMoreItems as [view, label] (view)}
                <button type="button" role="menuitem" onclick={() => { homeMoreOpen = false; openPanel(view) }}>{label}</button>
              {/each}
              <button type="button" role="menuitem" onclick={() => { homeMoreOpen = false; void openGameFolder() }}>Open folder</button>
              <button type="button" role="menuitem" onclick={() => { homeMoreOpen = false; openMore() }}>All panels</button>
            </div>
          {/if}
        </div>
        {@render clientChips()}
      </div>

      {#if currentView === 'home' && isHorizon}
        <HomeInstanceCard
          eyebrow={horizonInstalled ? 'Ready to play' : 'Not installed'}
          name={!horizonChecked ? 'Checking…' : horizonInstalled ? horizonLaunchName || 'Horizon' : 'Install Horizon to play'}
          meta={horizonInstalled ? (horizonBuild ? horizonBuildLabel(horizonBuild) : 'Newest installed build') : 'Pick a build in Versions'}
          iconSrc="/images/clients/horizon.svg"
          tint="#8b8cf5"
          options={horizonInstances.map((i) => ({ id: i.id, name: i.name }))}
          selectedId={horizonSelection.id}
          onSelect={(id) => (horizonSelection.id = id)}
          onOpen={() => openHorizon(horizonInstalled ? 'instances' : 'versions')}
          onAll={() => openHorizon('instances')}
          onPrewarm={() => prewarm('horizon-instances')}
          openLabel={horizonInstalled ? 'Open this instance' : 'Install Horizon'}
        />
      {/if}
        {#if isJava && activeJavaInstance && activeJavaClient !== 'Horizon' && activeJavaClient !== 'Lunar'}
          {@const heroInfo = describeInstance(activeJavaInstance)}
          <HomeInstanceCard
            name={activeJavaInstance.name}
            meta={`${loaderMeta(heroInfo.loader).label} · ${heroInfo.mc || 'Default version'}`}
            initials={instanceInitials(activeJavaInstance.name)}
            tint={instanceColor(activeJavaInstance)}
            options={quickSwitchInstances.map((i) => ({ id: i.id, name: i.name }))}
            selectedId={activeJavaInstance.id}
            onSelect={(id) => selectJavaInstance(id)}
            onOpen={() => openJavaInstance(activeJavaInstance!.id)}
            onAll={() => openPanel('java-instances')}
            onPrewarm={() => prewarm('java-instances')}
            openLabel="Open this instance"
          />
        {/if}
        {#if isBedrock && activeBedrockInstance}
          <HomeInstanceCard
            name={activeBedrockInstance.name}
            meta={activeBedrockInstance.version_tag || 'Default version'}
            initials={activeBedrockInstance.name.trim().charAt(0).toUpperCase() || 'B'}
            tint={activeBedrockInstance.accent_color || 'var(--accent)'}
            options={bedrockInstances.map((i) => ({ id: i.id, name: i.name }))}
            selectedId={activeBedrockInstance.id}
            onSelect={(id) => selectBedrockInstance(id)}
            onOpen={() => openPanel('instances')}
            onAll={() => openPanel('instances')}
            onPrewarm={() => prewarm('instances')}
            openLabel="Open this instance"
          />
        {/if}
        {#if status && status !== 'ready'}<p class="status-msg visible home-status">{status}</p>{/if}
              </div>
            </section>
            {#if homeRows.length > 0}
              <section class="home-worlds">
                <div class="home-section-head">
                  <h2>Continue playing</h2>
                  <span>Bedrock and Java, newest first</span>
                  <button type="button" class="home-card-link" onclick={() => openPanel('servers')} onmousedown={(e) => e.stopPropagation()}>See all</button>
                </div>
                <div class="home-world-rows">
                  {#each homeRows as row (row.key)}
                    <button class="home-world-row" onclick={row.open} onmousedown={(e) => e.stopPropagation()}>
                      <span class="home-world-ico" class:server={row.kind === 'server'} aria-hidden="true">{#if row.icon}<img src={row.icon} alt="" loading="lazy" decoding="async" onerror={(e) => ((e.currentTarget as HTMLImageElement).style.display = 'none')} />{/if}</span>
                      <span class="home-world-meta"><strong>{row.title}</strong>{#if row.sub}<small>{row.sub}</small>{/if}</span>
                      {#if row.when}<span class="home-world-when">{row.when}</span>{/if}
                    </button>
                  {/each}
                </div>
              </section>
            {/if}
          </div>

          <aside class="home-aside">
            {#if attention.length > 0}
              <section class="home-card">
                <h2 class="home-card-title">Needs attention <small>{attention.length}</small></h2>
                <div class="home-attention">
                  {#each attention as a (a.key)}
                    <button type="button" onclick={a.run} onmousedown={(e) => e.stopPropagation()}>
                      <i class={a.icon} aria-hidden="true"></i>
                      <span><strong>{a.title}</strong><small>{a.sub}</small></span>
                      <em>{a.action}</em>
                    </button>
                  {/each}
                </div>
              </section>
            {/if}

            {#if settings.OnboardingCompleted && !settings.OnboardingChecklistDismissed}
              <OnboardingChecklist {settings} onChange={saveSettings} onNavigate={(v) => openPanel(v as View)} />
            {/if}

            {#if !isBedrock}
            <section class="home-card home-mods">
              <h2 class="home-card-title">{isHorizon ? 'Horizon mods' : 'Mods'} <small>{homeMods.length}</small><button type="button" class="home-card-link home-manage" onclick={() => (isHorizon ? openHorizon('mods') : openPanel('java-mods'))} onmousedown={(e) => e.stopPropagation()}>Manage</button></h2>
              {#if homeMods.length > 0}
                <div class="home-mod-list">
                  {#each homeMods.slice(0, 3) as m (m.file_name)}
                    <div class="home-mod" class:off={m.disabled}>
                      <span class="home-mod-ico" aria-hidden="true">{(m.name || m.mod_id || '?').slice(0, 2)}</span>
                      <span class="home-mod-text"><strong>{m.name || m.mod_id}</strong><small>{m.loader}{m.disabled ? ' · disabled' : ''}</small></span>
                    </div>
                  {/each}
                </div>
              {:else}
                <p class="home-card-body">No mods installed yet.</p>
              {/if}
            </section>
            {/if}

            {#if pinnedPanels.length > 0}
              <section class="home-card">
                <h2 class="home-card-title">Quick actions</h2>
                <div class="pinned-panels-row">
                  {#each pinnedPanels as r (r.label)}
                    <button type="button" class="vcs-btn" onclick={r.run} onpointerenter={() => prewarmEntry(r)} onfocus={() => prewarmEntry(r)} onmousedown={(e) => e.stopPropagation()}>
                      {#if r.icon.startsWith('/images/')}<img src={r.icon} alt="" style="width:13px;height:13px;object-fit:contain;" />{:else}<i class={r.icon}></i>{/if}
                      {r.label}
                    </button>
                  {/each}
                </div>
              </section>
            {/if}

            <section class="home-card home-whatsnew">
              <h2 class="home-card-title">{!homeRelease || homeReleaseIsInstalled ? "What's new" : 'Latest release'}<span class="home-card-link">{homeRelease?.tag ? (homeRelease.tag.startsWith('v') ? homeRelease.tag : 'v' + homeRelease.tag) : 'v' + currentVersion}</span></h2>
              {#if announcement}
                <p class="home-card-body"><strong>{announcement.title}.</strong> {announcement.message}</p>
              {/if}
              {#if homeRelease && homeRelease.lines.length}
                <ul class="home-changelog">
                  {#each homeRelease.lines.slice(0, 4) as line, i (i)}
                    <li>{line}</li>
                  {/each}
                </ul>
              {:else if !announcement}
                <p class="home-card-body">No changelog available right now.</p>
              {/if}
              <div class="home-board-actions">
                <button type="button" class="btn-sm" onclick={openChangelog} onmousedown={(e) => e.stopPropagation()}>More</button>
                {#if announcement?.url}
                  <button type="button" class="btn-sm" onclick={() => openUrl(announcement?.url ?? '')}>Read more</button>
                {/if}
                {#if launcherUpdateAvailable}
                  <button type="button" class="btn-sm home-board-update" onclick={() => (updateModalOpen = true)}>Update to {availableUpdateInfo?.tag ?? ''}</button>
                {/if}
              </div>
            </section>

            <Footer {settings} onChange={saveSettings} onOpenMcVersions={() => openPanel('bedrock-versions')} onOpenProfile={() => openPanel('profile')} />
          </aside>
        </div>
      {/if}
    {:else}
      <div class="skeleton-row" aria-hidden="true">
        <div class="skeleton-block skeleton-icon"></div>
        <div class="skeleton-meta"><div class="skeleton-block skeleton-line"></div><div class="skeleton-block skeleton-line skeleton-line-sm"></div></div>
      </div>
      <p class="status-msg visible">{status}</p>
    {/if}
  </div>


  <div class="toast-container">
    {#each toasts as toast (toast.id)}
      <div class="toast {toast.kind} {toast.closing ? 'closing' : ''} {toast.action ? 'has-action' : ''}">
        <i class={toast.icon}></i>
        {toast.message}
        {#if toast.action}
          <button
            type="button"
            class="toast-action"
            onclick={() => { toast.action?.run(); toasts = toasts.filter((x) => x.id !== toast.id) }}
          >
            {#if toast.action.icon}<i class={toast.action.icon}></i>{/if}
            {toast.action.label}
          </button>
        {/if}
      </div>
    {/each}
  </div>

  {#if vanillaFallbackPrompt}
    <div class="vanilla-fallback-prompt" role="alertdialog" aria-label={t('tt.repeatedInjectionFailures', settings?.Language)}>
      <i class="fa-solid fa-triangle-exclamation"></i>
      <span>{vanillaFallbackPrompt.client} failed to inject 3 times in a row.</span>
      <button class="btn-sm" onclick={launchVanillaFallback} onmousedown={(e) => e.stopPropagation()}>
        Launch Vanilla instead
      </button>
      <button class="icon-btn icon-btn-ghost" data-tooltip={t('tt.dismiss', settings?.Language)} aria-label={t('tt.dismiss', settings?.Language)} onclick={dismissVanillaFallbackPrompt} onmousedown={(e) => e.stopPropagation()}>
        <i class="fa-solid fa-xmark"></i>
      </button>
    </div>
  {/if}

  <div class="news-strip">
    <div class="news-track">
      {#each newsItems.length ? [...newsItems, ...newsItems] : [] as item}
        <span
          class="news-item"
          role="link"
          tabindex="0"
          onclick={() => openUrl(item.url)}
          onkeydown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault()
              openUrl(item.url)
            }
          }}
        >
          <i class={item.icon}></i>
          <span class="news-title">{item.title}</span>
          <span>{item.subtitle}</span>
        </span>
      {/each}
    </div>
  </div>

  {#if currentView === 'game'}
    <main class="game-stage">
      <LazyView loader={views.GamePage}
        launching={isLaunching}
        onBack={goBack}
        onNavigate={(v: string) => openPanel(v as View)}
        onPlay={playGame}
        onToast={showToast}
      />
    </main>
  {:else if currentView !== 'home' && settings}
    <button
      class="panel-expand-btn"
      onclick={togglePanelExpand}
      onmousedown={(e) => e.stopPropagation()}
      title={panelExpanded ? 'Collapse panel' : 'Expand panel'}
      aria-label={panelExpanded ? 'Collapse panel' : 'Expand panel'}
    >
      {#if panelSide === 'left'}
        <i class="fa-solid {panelExpanded ? 'fa-chevron-left' : 'fa-chevron-right'}"></i>
      {:else}
        <i class="fa-solid {panelExpanded ? 'fa-chevron-right' : 'fa-chevron-left'}"></i>
      {/if}
    </button>
    <div class="panel-overlay">
      {#if currentView === 'clients'}
        <LazyView loader={views.ClientsView}
          {settings}
          onChange={saveSettings}
          onBack={goBack}
          onOpenVersions={() => openPanel('versions')}
          onNavigate={navigateFromPanel}
          breadcrumb={breadcrumbTrail}
          onBreadcrumbJump={jumpToBreadcrumb}
        />
      {:else if currentView === 'instances'}
        <LazyView loader={views.InstancesView}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onToast={(m: string, k?: string) => showToast(m, k ?? 'info')}
        />
      {:else if currentView === 'java-instances'}
        <LazyView loader={views.JavaInstancesView}
          {settings}
          onChange={async (next: LauncherSettings) => { await saveSettings(next); await loadJavaInstances() }}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onToast={(m: string, k?: string) => showToast(m, k ?? 'info')}
          onOpenInstance={openJavaInstance}
          onPlayInstance={playJavaInstance}
          onListChanged={loadJavaInstances}
          launchingId={isLaunching ? (activeJavaInstance?.id ?? '') : ''}
        />
      {:else if currentView === 'bedrockworlds'}
        <LazyView loader={views.BedrockWorldsView}
          instance={activeBedrockInstance}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onEditLevelDat={(dir: string) => { levelDatWorldDir = dir; openPanel('leveldat') }}
          onToast={showToast}
        />
      {:else if currentView === 'bedrockpacks'}
        <LazyView loader={views.BedrockPacksView}
          instance={activeBedrockInstance}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onToast={showToast}
        />
      {:else if currentView === 'bedrock-addons'}
        <LazyView loader={views.BrowseAddonsView}
          {settings}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onToast={showToast}
        />
      {:else if currentView === 'bedrockbackups'}
        <LazyView loader={views.BedrockBackupsView}
          instance={activeBedrockInstance}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onToast={showToast}
        />
      {:else if currentView === 'bedrockscreenshots'}
        <LazyView loader={views.BedrockScreenshotsView}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onToast={showToast}
        />
      {:else if currentView === 'leveldat'}
        <LazyView loader={views.LevelDatEditorView} worldDir={levelDatWorldDir} onBack={goBack} />
      {:else if currentView === 'settings'}
        <LazyView loader={views.SettingsView}
          {settings}
          onChange={saveSettings}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          initialCategory={settingsInitialCategory}
          onCheckForUpdates={checkForUpdatesNow}
          checkingUpdates={checkingUpdatesManual}
          updateAvailable={launcherUpdateAvailable}
          onUndoLastChange={undoLastSettingsChange}
          {canUndoSettings}
        />
      {:else if currentView === 'java-mods'}
        <LazyView loader={views.JavaModsView} {settings} initialTab={contentInitialTab} onBack={goBack} onNavigate={navigateFromPanel} onToast={showToast} />
      {:else if currentView === 'modpacks'}
        <LazyView loader={views.ModpacksView} {settings} onBack={goBack} onNavigate={navigateFromPanel} />
      {:else if currentView === 'versions'}
        <LazyView loader={views.VersionsView}
          {settings}
          onBack={goBack}
          onSaveSettings={saveSettings}
          onSelectClient={(name: string) => settings && saveSettings({ ...settings, SelectedClient: name })}
          onLaunchDll={launchWithDll}
          onToast={showToast}
          breadcrumb={breadcrumbTrail}
          onBreadcrumbJump={jumpToBreadcrumb}
        />
      {:else if currentView === 'tweaks'}
        <LazyView loader={views.TweaksView}
          edition={isBedrock ? 'Bedrock' : 'Java'}
          minecraftDir={(isBedrock ? activeBedrockInstance?.directory : activeJavaInstance?.directory) ?? ''}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onToast={showToast}
        />
      {:else if currentView === 'servers'}
        <LazyView loader={views.ServersView}
          edition={isBedrock ? 'bedrock' : 'java'}
          onJoinJava={(address: string) => activeJavaInstance ? playJavaInstance(activeJavaInstance.id, address) : showToast('Create a Java instance first.', 'error')}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onToast={(m: string, k?: string) => showToast(m, k ?? 'info')}
        />
      {:else if currentView === 'logs'}
        <LazyView loader={views.LogsPanel}
          instanceDir={(isHorizon ? '' : isBedrock ? activeBedrockInstance?.directory : activeJavaInstance?.directory) ?? ''}
          instanceId={isJava ? activeJavaInstance?.id : undefined}
          edition={isHorizon ? 'horizon' : isBedrock ? 'bedrock' : 'java'}
          geminiApiKey={settings?.GeminiApiKey ?? ''}
          onBack={goBack}
        />
      {:else if currentView === 'stats'}
        <LazyView loader={views.StatsPanel} onBack={goBack} />
      {:else if currentView === 'skinlibrary'}
        <LazyView loader={views.SkinLibraryView}
          {settings}
          onBack={goBack}
          onSaveSettings={saveSettings}
          onToast={showToast}
        />
      {:else if currentView === 'java-backups'}
        <LazyView loader={views.JavaBackupsView}
          instanceName={activeJavaInstance?.name ?? ''}
          onBack={goBack}
          onToast={showToast}
        />
      {:else if currentView === 'levilamina-mods'}
        <LazyView loader={views.LeviLaminaModsView} onBack={goBack} onToast={showToast} onOpenClients={() => openPanel('clients')} />
      {:else if currentView === 'mc-versions'}
        <LazyView loader={views.MCVersionsView}
          {settings}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onSaveSettings={saveSettings}
          onToast={showToast}
        />
      {:else if currentView === 'launchers'}
        <LazyView loader={views.LauncherClientsView}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onToast={showToast}
          activeClient={activeJavaClient}
          onSelectClient={selectJavaClient}
        />
      {:else if currentView === 'pack-tools'}
        <LazyView loader={views.PackToolsView}
          onBack={goBack}
          onToast={showToast}
        />
      {:else if currentView === 'horizon'}
        <LazyView loader={views.HorizonVersionsView}
          onBack={goBack}
          onNavigate={openHorizon}
          onToast={showToast}
        />
      {:else if currentView === 'horizon-instances'}
        <LazyView loader={views.HorizonInstancesView}
          onBack={goBack}
          onNavigate={openHorizon}
          onToast={showToast}
        />
      {:else if currentView === 'horizon-mods'}
        <LazyView loader={views.HorizonModsView}
          onBack={goBack}
          onNavigate={openHorizon}
          onToast={showToast}
        />
      {:else if currentView === 'horizon-worlds'}
        <LazyView loader={views.HorizonWorldsView}
          onBack={goBack}
          onNavigate={openHorizon}
          onToast={showToast}
        />
      {:else if currentView === 'horizon-servers'}
        <LazyView loader={views.HorizonServersView}
          onBack={goBack}
          onNavigate={openHorizon}
          onToast={showToast}
        />
      {:else if currentView === 'horizon-launch'}
        <LazyView loader={views.HorizonLaunchView}
          onBack={goBack}
          onNavigate={openHorizon}
          onToast={showToast}
        />
      {:else if currentView === 'bedrock-versions'}
        <LazyView loader={views.BedrockVanillaVersionsView}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onToast={(m: string, k?: string) => showToast(m, k ?? 'info')}
        />
      {:else if currentView === 'profile'}
        <LazyView loader={views.ProfileView}
          {settings}
          {mcRunning}
          onChange={saveSettings}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onToast={showToast}
        />
      {:else if currentView === 'import-launcher'}
        <LazyView loader={views.ImportLauncherView}
          onBack={goBack}
          onToast={showToast}
          onImported={() => {}}
        />
      {:else if currentView === 'java-screenshots'}
        <LazyView loader={views.JavaScreenshotsView} onBack={goBack} onNavigate={navigateFromPanel} />
      {:else if currentView === 'instance-wizard'}
        <LazyView loader={views.InstanceWizard}
          defaultMaxRamMb={settings.JavaMaxRamMb}
          onDone={async (instance: JavaInstance) => {
            // Select it for real (this used to only swap a local variable,
            // so "Play" on the toast launched the previously active instance).
            await selectJavaInstance(instance.id)
            goBack()
            showToast(`Created "${instance.name}".`, 'success', {
              label: 'Play',
              icon: 'fa-solid fa-play',
              run: () => void playJavaInstance(instance.id),
            })
          }}
          onCancel={goBack}
          onToast={showToast}
        />
      {:else if currentView === 'instance-detail'}
        {#if activeJavaInstance}
          <LazyView loader={views.InstanceDetailView}
            instance={activeJavaInstance}
            {settings}
            launchingId={isLaunching ? activeJavaInstance.id : ''}
            onBack={goBack}
            onToast={showToast}
            onPlay={playJavaInstance}
            onNavigate={navigateFromPanel}
            onCheckFiles={(id: string) => (repairInstanceId = id)}
            onChanged={loadJavaInstances}
            onDeleted={async () => { await loadJavaInstances(); goBack() }}
          />
        {:else}
          <div class="panel-body">
            <div class="empty-state">
              <i class="fa-solid fa-layer-group"></i>
              <span>No instance selected</span>
              <button type="button" class="btn-sm btn-primary" onclick={() => openPanel('java-instances')}>Open instances</button>
            </div>
          </div>
        {/if}
      {:else if currentView === 'system-check'}
        <LazyView loader={views.SystemCheckView}
          reason={launchFailure}
          onBack={goBack}
          onClearReason={() => (launchFailure = null)}
          onNavigate={(v: string) => openPanel(v as View)}
          onToast={showToast}
        />
      {:else if currentView === 'sync-packs'}
        <LazyView loader={views.SyncPacksView} onBack={goBack} onToast={showToast} />
      {:else if currentView === 'utilities'}
        <LazyView loader={views.UtilitiesView}
          instanceDir={activeBedrockInstance?.directory ?? ''}
          initialTab={utilInitialTab}
          onBack={goBack}
          onNavigate={navigateFromPanel}
          onToast={showToast}
        />
      {:else if currentView === 'clientlibrary'}
        <LazyView loader={views.ClientLibraryView}
          instanceDir={activeBedrockInstance?.directory ?? ''}
          onBack={goBack}
          onNavigate={navigateFromPanel}
        />
      {:else if currentView === 'downloads'}
        <LazyView loader={views.DownloadsView} onBack={goBack} onOpenSettings={() => openPanel('settings')} onOpenCredits={() => openPanel('credits')} />
      {:else if currentView === 'news'}
        <LazyView loader={views.NewsView} initialSection={newsSection} onBack={goBack} onOpenSettings={() => openPanel('settings')} onOpenCredits={() => openPanel('credits')} />
      {:else if currentView.startsWith('games-')}
        {#if gameState.game}{#key currentView}
          <LazyView
            loader={currentView === 'games-versions' ? views.GamesVersionsView : currentView === 'games-mods' ? views.GamesModsView : currentView === 'games-packs' ? views.GamesPacksView : views.GamesSavesView}
            game={gameState.game}
            onBack={goBack}
            onNavigate={(v: string) => openPanel(v as View)}
            onToast={showToast}
          />
        {/key}{/if}
      {:else if currentView === 'credits'}
        <LazyView loader={views.CreditsView}
          edition={isBedrock ? 'bedrock' : 'java'}
          onBack={goBack}
          onNavigate={navigateFromPanel}
        />
      {/if}

    </div>
  {/if}

  <CrashFixDialog
    report={crashReport}
    onClose={() => (crashReport = null)}
    onLaunch={(id) => void playJavaInstance(id)}
    onRepair={(id) => (repairInstanceId = id)}
    onToast={showToast}
  />
  <RepairDialog
    instanceId={repairInstanceId}
    onClose={() => (repairInstanceId = null)}
    onReinstallLoader={(id) => { repairInstanceId = null; void openJavaInstance(id) }}
    onToast={showToast}
  />

  <Modal
    open={!!linkAsk}
    title={linkAsk?.title ?? ''}
    class="dlg"
    onClose={() => (linkAsk = null)}
  >
    <p class="setting-hint">{linkAsk?.text}</p>
    <div class="crash-modal-actions">
      <button type="button" class="btn-sm" onclick={() => (linkAsk = null)}>Cancel</button>
      {#if linkAsk?.second}
        <button type="button" class="btn-sm" onclick={() => { const run = linkAsk?.second?.run; linkAsk = null; run?.() }}>{linkAsk.second.label}</button>
      {/if}
      <button type="button" class="btn-sm btn-primary" onclick={() => { const run = linkAsk?.run; linkAsk = null; run?.() }}>{linkAsk?.label}</button>
    </div>
  </Modal>

  <UpdateAvailableModal
    open={updateModalOpen}
    update={availableUpdateInfo}
    {currentVersion}
    onClose={() => (updateModalOpen = false)}
    onToast={showToast}
  />

  <Modal
    open={confirmQuitDownloadsOpen}
    title="Downloads in progress"
    icon="fa-solid fa-triangle-exclamation"
    iconColor="var(--orange)"
    class="dlg dlg-quit"
    onClose={() => (confirmQuitDownloadsOpen = false)}
  >
    <p class="setting-hint">Quitting now will cancel any downloads still in progress. Quit anyway?</p>
    <div class="modal-footer-actions" style="display:flex; justify-content:flex-end; gap:10px; margin-top:16px;">
      <button class="modal-btn modal-btn-cancel" onclick={() => (confirmQuitDownloadsOpen = false)}>Keep waiting</button>
      <button class="btn-sm lib-btn-danger" onclick={() => invoke('force_quit').catch((e) => showToast(`Quit failed: ${e}`, 'error'))}>Quit anyway</button>
    </div>
  </Modal>

  <Modal
    open={whatsNewOpen}
    title="What's new in v{currentVersion}"
    class="dlg dlg-whatsnew"
    icon="fa-solid fa-wand-magic-sparkles"
    onClose={() => (whatsNewOpen = false)}
  >
    <div class="update-modal-changelog">
      <ChangelogPreview limit={8} onToast={showToast} />
    </div>
    <div class="modal-footer-actions" style="display:flex; justify-content:flex-end; margin-top:16px;">
      <button class="btn-sm btn-primary" onclick={() => (whatsNewOpen = false)}>Got it</button>
    </div>
  </Modal>
</div>

<style>
  /* Centered dialogs (board: DlgCrash, DlgQuitDownloads, DlgWhatsNew) */
  :global(.modal-box.dlg) {
    width: 560px;
    border-radius: 20px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.5);
    animation: none;
  }
  :global(.modal-box.dlg-quit) {
    width: 460px;
  }
  :global(.modal-box.dlg .modal-header) {
    padding: 24px 24px 0;
    border-bottom: 0;
    gap: 12px;
    justify-content: flex-start;
  }
  :global(.modal-box.dlg .modal-title) {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    flex: 1;
    font-size: 18px;
    font-weight: 600;
    line-height: 1.3;
  }
  :global(.modal-box.dlg .modal-title i) {
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: 12px;
    background: var(--bg-raised);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    margin-right: 0 !important;
    font-size: 16px;
  }
  :global(.modal-box.dlg .modal-close-btn) {
    width: 32px;
    height: 32px;
    border-radius: 10px;
    box-shadow: none;
    flex: none;
  }
  :global(.modal-box.dlg .modal-body) {
    padding: 16px 24px 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  :global(.modal-box.dlg .modal-body p) {
    margin: 0;
    font-size: 14px;
    line-height: 1.5;
    color: var(--text-muted);
  }
  :global(.modal-box.dlg .modal-footer-actions),
  :global(.modal-box.dlg .crash-modal-actions) {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 8px !important;
  }
  :global(.modal-box.dlg .btn-sm),
  :global(.modal-box.dlg .modal-btn) {
    height: 36px;
    padding: 0 16px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    color: var(--text-muted);
    font-size: 13px;
    font-weight: 600;
    box-shadow: none;
  }
  :global(.modal-box.dlg .btn-sm.btn-primary) {
    background: var(--accent);
    color: var(--on-accent);
  }
  :global(.modal-box.dlg .lib-btn-danger) {
    background: var(--red);
    color: #fff;
  }
  :global(.modal-box.dlg .crash-modal-message),
  :global(.modal-box.dlg .crash-modal-fix) {
    font-size: 14px;
    line-height: 1.5;
  }
  :global(.modal-box.dlg .crash-modal-fix) {
    padding: 12px 16px;
    border-radius: 10px;
    background: var(--bg-inset);
    color: var(--text);
  }

  :global(.modal-box.dlg .crash-modal-details) {
    margin: 0;
    display: grid;
    grid-template-columns: 96px 1fr;
    gap: 8px 12px;
    font-size: 12px;
  }
  :global(.modal-box.dlg .crash-modal-details dt) {
    color: var(--text-dim);
  }
  :global(.modal-box.dlg .crash-modal-details dd) {
    margin: 0;
    color: var(--text);
  }
  :global(.modal-box.dlg .crash-modal-fix) {
    display: flex;
    gap: 8px;
    align-items: flex-start;
  }
  /* Search dialog (board: DlgSearch) */
  .search-dlg {
    position: absolute;
    inset: 0;
    z-index: 70;
    padding: 24px;
    box-sizing: border-box;
    background: rgba(5, 6, 12, 0.6);
    align-items: center;
    justify-content: center;
  }
  .search-dlg-card {
    width: 640px;
    max-width: 100%;
    max-height: 600px;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    border-radius: 20px;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.5);
  }
  .search-dlg-card :global(.panel-header) {
    display: none;
  }
  .search-dlg-card .panel-search-wrap {
    height: 56px;
    flex: none;
    padding: 0 20px;
    gap: 12px;
    box-sizing: border-box;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
  }
  .search-dlg-card .panel-search-input {
    font-size: 15px;
  }
  .search-dlg-card .mcv-filter-bar {
    padding: 8px 12px 0;
  }
  .search-dlg-card .panel-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 8px 8px 4px;
  }
  .search-dlg-card .panel-section-label {
    padding: 8px 12px 4px;
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text-dim);
  }
  .search-dlg-card .panel-section-label::after {
    display: none;
  }
  .search-dlg-card .search-footer {
    height: 44px;
    flex: none;
    box-sizing: border-box;
    padding: 0 20px;
    gap: 16px;
    border-top: 1px solid var(--line);
    color: var(--text-dim);
    font-size: 12px;
  }

  /* Topbar: edition switch, client chip, search, bell (board: Main) */
  .edition-switcher {
    padding: 3px;
    gap: 2px;
    border-radius: 14px;
    background: color-mix(in srgb, var(--bg-inset) 70%, transparent);
    border: 1px solid var(--line-strong);
  }
  .edition-tab {
    height: 34px;
    padding: 0 12px 0 9px;
    border-radius: 11px;
    font-size: 13px;
    font-weight: 600;
  }
  .search-trigger,
  .topbar-bell {
    border-radius: 10px;
    background: color-mix(in srgb, var(--bg-inset) 70%, transparent);
    border: 1px solid var(--line-strong);
  }
  .topbar-client-chip .tw-dropdown-menu {
    top: calc(100% + 8px);
    right: 0;
    min-width: 264px;
    padding: 8px;
    gap: 4px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.5);
  }
  .topbar-client-chip .tw-dropdown-item {
    height: 40px;
    padding: 0 12px;
    border-radius: 10px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text-muted);
  }
  .topbar-client-chip .tw-dropdown-item.active {
    background: var(--bg-raised);
    color: var(--text);
    font-weight: 600;
  }
  .topbar-client-chip .jc-head {
    padding: 8px 12px 4px;
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text-dim);
  }

  /* Launch: one flat accent primary, no glow (board: Main) */
  .launch-btn.btn-blue,
  .launch-btn.btn-blue:not(:disabled):hover {
    box-shadow: none;
  }
  .launch-btn::after {
    display: none;
  }

  /* Toasts: stacked bottom-right cards (board: DlgToasts) */
  .toast-container {
    left: auto;
    right: 24px;
    bottom: 24px;
    transform: none;
    width: 380px;
    align-items: stretch;
  }
  .toast-container .toast {
    display: flex;
    width: 100%;
    box-sizing: border-box;
    padding: 12px 12px 12px 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.45);
    font-size: 13px;
    font-weight: 500;
  }

  /* Drop zone (board: DlgDropZone) */
  .drop-zone-overlay {
    inset: 24px;
    gap: 16px;
    border-radius: 20px;
    background: color-mix(in srgb, var(--bg) 80%, transparent);
    border: 2px dashed var(--accent);
  }
  .drop-zone-overlay i {
    width: 80px;
    height: 80px;
    border-radius: 16px;
    background: var(--bg-raised);
    color: var(--text-muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 32px;
  }
  .drop-zone-overlay span {
    font-size: 20px;
    font-weight: 600;
  }
  .drop-zone-overlay small {
    font-size: 13px;
    color: var(--text-dim);
  }
  .dir-keys {
    align-self: flex-start;
    margin-top: 6px;
  }
  .home-board-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .home-board-update {
    margin-left: auto;
    font-weight: 600;
  }
  .game-stage {
    position: absolute;
    inset: var(--view-header-h) 0 0 var(--nav-rail-w);
    z-index: 20;
  }
  /* Its back button and title live in the bar above. */
  .game-stage :global(.panel-header) {
    display: none;
  }
  /* The game's page is dark in every theme, and so is the bar above it. */
  .top-bar.on-game {
    border-bottom-color: transparent;
  }
  .top-bar.on-game :global(.view-title) {
    color: #ede3cf;
  }
  @font-face {
    font-family: 'Laterne';
    src: url('/games/lost-in-the-forest/fonts/laterne-regular.ttf');
    font-display: swap;
  }
</style>
