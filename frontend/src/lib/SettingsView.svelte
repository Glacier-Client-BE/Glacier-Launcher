<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'
  import { open, save } from '@tauri-apps/plugin-dialog'
  import PanelHeader from './components/PanelHeader.svelte'
  import Toggle from './components/Toggle.svelte'
  import ThemeStudioView from './ThemeStudioView.svelte'
  import { t, LANGUAGES } from './i18n'
  import { loadFilterPref, saveFilterPref } from './filterMemory'
  import type { LauncherSettings, JavaAccount } from './settings'
  import { accountSettingsPatch } from './settings'
  import { once, isBusy } from './ui/once'
  import { deferDelete } from './ui/undo'
  import DataFolderSection from './horizon/DataFolderSection.svelte'
  import HorizonSettingsSection from './horizon/HorizonSettingsSection.svelte'

  // 1:1 port of the `settings` panel — Home.razor lines 1013-1928 plus
  // Pages/Home.Settings.cs. Every label, hint and option string below is
  // transcribed from the original; the category strip is the panel's own
  // inline `.versions-client-switcher` (NOT the shared SubTabs). Inline styles
  // live in the scoped <style> block at the bottom; the shared row, label and
  // toggle classes still come from app.css.

  let {
    settings,
    onChange,
    onBack,
    onNavigate = () => {},
    initialCategory,
    onCheckForUpdates,
    checkingUpdates = false,
    updateAvailable = false,
    onUndoLastChange,
    canUndoSettings = false,
  }: {
    settings: LauncherSettings
    onChange: (s: LauncherSettings) => void
    onBack?: () => void
    onNavigate?: (view: string) => void
    initialCategory?: string
    /** Drives the same check the top-bar pill polls with, then opens the
     *  shared `UpdateAvailableModal` — see App.svelte's `checkForUpdatesNow`. */
    onCheckForUpdates?: () => void
    checkingUpdates?: boolean
    updateAvailable?: boolean
    /** QOL: single-level undo, restoring the snapshot from right before the
     *  most recent settings save — see App.svelte's `undoLastSettingsChange`. */
    onUndoLastChange?: () => void
    canUndoSettings?: boolean
  } = $props()

  function update<K extends keyof LauncherSettings>(key: K, value: LauncherSettings[K]) {
    onChange({ ...settings, [key]: value })
  }

  async function toggleDiscordRpc() {
    await once('settings-discord-rpc', async () => {
      const prev = !!settings.DiscordRichPresence
      const enabling = !prev
      // Optimistic: the switch flips at once; if the backend refuses, put it back so the
      // persisted preference never disagrees with what is actually running.
      update('DiscordRichPresence', enabling)
      try {
        await invoke(enabling ? 'start_discord_presence' : 'stop_discord_presence')
      } catch (e) {
        update('DiscordRichPresence', prev)
        actionMessage = 'Discord presence failed: ' + String(e)
      }
    })
  }

  async function connectDiscord() {
    await once('settings-discord-connect', connectDiscordInner)
  }
  async function connectDiscordInner() {
    discordConnecting = true
    actionMessage = ''
    try {
      const profile = await invoke<{ username: string; avatar: string }>('login_discord')
      onChange({ ...settings, DiscordLoggedIn: true, DiscordUsername: profile.username, DiscordAvatar: profile.avatar })
      actionMessage = 'Signed in as ' + profile.username
    } catch (e) {
      actionMessage = 'Discord login failed: ' + String(e)
    } finally {
      discordConnecting = false
    }
  }

  async function disconnectDiscord() {
    discordConnecting = true
    actionMessage = ''
    try {
      await invoke('logout_discord')
      onChange({ ...settings, DiscordLoggedIn: false, DiscordUsername: '', DiscordAvatar: '' })
      actionMessage = 'Discord disconnected'
    } catch (e) {
      actionMessage = 'Discord disconnect failed: ' + String(e)
    } finally {
      discordConnecting = false
    }
  }

  type SignInResult = {
    xbox_profile: {
      gamertag: string
      xuid: string
      gamer_picture_url: string
      gamerscore: string
      account_tier: string
      bio: string
    }
    minecraft_profile: { uuid: string; name: string; skin_url: string }
    minecraft_access_token: string
    minecraft_access_token_expiry_unix: number
    live_refresh_token: string | null
  }

  let xboxSigningIn = $state(false)

  /** Unix seconds → the RFC-3339-ish string `resolve_java_auth`
   * (`src-tauri/src/commands/launch.rs`) expects in `JavaAccessTokenExpiry`. */
  function unixToIso(secs: number): string {
    return new Date(secs * 1000).toISOString().replace(/\.\d+Z$/, 'Z')
  }

  /** Port of `PersistAccount`: add-or-update the signed-in account in
   * `JavaAccounts` (keyed by Minecraft UUID, falling back to the Xbox XUID
   * when Minecraft auth didn't resolve a profile), and make it active. */
  function applySignIn(result: SignInResult) {
    const xbox = result.xbox_profile
    const mc = result.minecraft_profile
    const id = mc.uuid || xbox.xuid
    const expiry = unixToIso(result.minecraft_access_token_expiry_unix)

    const accounts = [...settings.JavaAccounts]
    const idx = accounts.findIndex((a) => a.Id.toLowerCase() === id.toLowerCase())
    const account: JavaAccount = {
      Id: id,
      Username: mc.name,
      Uuid: mc.uuid,
      Gamertag: xbox.gamertag,
      Xuid: xbox.xuid,
      GamerPictureUrl: xbox.gamer_picture_url,
      MinecraftAccessToken: result.minecraft_access_token,
      MinecraftAccessTokenExpiry: expiry,
      MinecraftSkinUrl: mc.skin_url,
      RefreshToken: result.live_refresh_token || accounts[idx]?.RefreshToken || '',
      LastUsedAt: new Date().toISOString(),
    }
    if (idx >= 0) accounts[idx] = account
    else accounts.push(account)

    onChange({
      ...settings,
      XboxGamertag: xbox.gamertag,
      XboxXuid: xbox.xuid,
      XboxGamerPictureUrl: xbox.gamer_picture_url,
      XboxGamerscore: xbox.gamerscore,
      XboxAccountTier: xbox.account_tier,
      XboxBio: xbox.bio,
      XboxLiveRefreshToken: result.live_refresh_token ?? settings.XboxLiveRefreshToken,
      JavaUsername: mc.name,
      JavaUuid: mc.uuid,
      JavaAccessToken: result.minecraft_access_token,
      JavaAccessTokenExpiry: expiry,
      JavaSkinUrl: mc.skin_url,
      JavaOfflineMode: false,
      JavaAccounts: accounts,
      ActiveJavaAccountId: id,
    })
  }

  /** Adds a new account (or refreshes the current one) via the interactive
   * Microsoft sign-in popup. Port of `XboxAddAccount`/plain `XboxSignIn`. */
  async function connectXbox() {
    await once('settings-xbox-connect', connectXboxInner)
  }
  async function connectXboxInner() {
    xboxSigningIn = true
    actionMessage = ''
    try {
      const result = await invoke<SignInResult>('sign_in')
      applySignIn(result)
      actionMessage = `Signed in as ${result.xbox_profile.gamertag}`
    } catch (e) {
      actionMessage = 'Xbox sign-in failed: ' + String(e)
    } finally {
      xboxSigningIn = false
    }
  }

  /** Port of `XboxSignOut`: clears the active profile/tokens but leaves
   * other saved accounts in `JavaAccounts` untouched. */
  function disconnectXbox() {
    onChange({
      ...settings,
      XboxGamertag: '',
      XboxXuid: '',
      XboxGamerPictureUrl: '',
      XboxGamerscore: '',
      XboxAccountTier: '',
      XboxBio: '',
      JavaUsername: '',
      JavaUuid: '',
      JavaAccessToken: '',
      JavaAccessTokenExpiry: '',
      ActiveJavaAccountId: '',
      JavaOfflineMode: true,
    })
    actionMessage = 'Xbox account disconnected'
  }

  /** Port of `SwitchJavaAccount`: applies a saved account's tokens without
   * re-authenticating over the network. */
  function switchJavaAccount(account: JavaAccount) {
    onChange({
      ...settings,
      ActiveJavaAccountId: account.Id,
      ...accountSettingsPatch(account),
    })
    actionMessage = `Switched to ${account.Username}`
  }

  /** Port of `RemoveJavaAccount`: drops the saved account, signing out if
   * it was the active one. */
  function removeJavaAccount(account: JavaAccount) {
    const accounts = settings.JavaAccounts.filter((a) => a.Id !== account.Id)
    if (settings.ActiveJavaAccountId === account.Id) {
      onChange({
        ...settings,
        JavaAccounts: accounts,
        ActiveJavaAccountId: '',
        XboxGamertag: '',
        XboxXuid: '',
        XboxGamerPictureUrl: '',
        XboxGamerscore: '',
        XboxAccountTier: '',
        XboxBio: '',
        JavaUsername: '',
        JavaUuid: '',
        JavaAccessToken: '',
        JavaAccessTokenExpiry: '',
        JavaOfflineMode: true,
      })
    } else {
      onChange({ ...settings, JavaAccounts: accounts })
    }
    actionMessage = 'Account removed'
  }

  const isBedrock = $derived(settings.Edition === 'bedrock')
  const isJava = $derived(!isBedrock)

  // QOL: remembers the last-open Settings category across restarts when the
  // caller didn't ask for a specific one (`initialCategory` unset).
  type SettingsCategory = 'general' | 'appearance' | 'injection' | 'java' | 'account' | 'downloads' | 'storage' | 'updates' | 'about'
  const NAV_CATS: [SettingsCategory, string][] = [
    ['general', 'General'], ['appearance', 'Looks'], ['injection', 'Injection'], ['java', 'Java'],
    ['account', 'Accounts'], ['downloads', 'Downloads'], ['storage', 'Storage'], ['updates', 'Updates'], ['about', 'About'],
  ]
  function normCategory(c: string): SettingsCategory {
    if (c === 'horizon') return 'java'
    if (c === 'system' || c === 'all') return 'general'
    return (NAV_CATS.some(([id]) => id === c) ? c : 'general') as SettingsCategory
  }
  let category = $state<SettingsCategory>(
    normCategory(initialCategory ?? loadFilterPref('settings.category', 'general')),
  )
  let filter = $state('')
  /** Collapsed by default; a non-empty search always opens it so matches show. */
  let javaAdvancedOpen = $state(false)
  const javaAdvancedShown = $derived(javaAdvancedOpen || q() !== '')

  /** Port of `Home.razor.cs`'s `_accentSwatches` — verbatim hex values. */
  const accentSwatches = ['var(--accent)', '#5865f2', '#3ba55d', 'var(--orange)', 'var(--red)', '#eb459e', '#00d8ff', '#ff7043', '#a855f7', '#22d3ee', '#84cc16', '#f59e0b']

  function q() {
    return filter.trim().toLowerCase()
  }

  /** Port of `CategoryMatches`. */
  function categoryVisible(section: string): boolean {
    if (isJava && section === 'injection') return false
    if (isBedrock && section === 'java') return false
    if (q()) return true
    return category === (section === 'horizon' ? 'java' : section)
  }

  /** Port of `SH()` — true when the row carries `hidden-by-search`. */
  function hidden(label: string, keywords: string): boolean {
    const query = q()
    if (!query) return false
    return !label.toLowerCase().includes(query) && !keywords.toLowerCase().includes(query)
  }

  /** Port of `SectionMatch()`. */
  function sectionVisible(...items: [string, string][]): boolean {
    const query = q()
    if (!query) return true
    return items.some(([l, k]) => l.toLowerCase().includes(query) || k.toLowerCase().includes(query))
  }

  /** Verbatim port of `_settingDefs` (Home.Settings.cs:73-124). */
  const settingDefs: [string, string, string][] = [
    ['injection', 'Active client', 'active client injection vanilla'],
    ['injection', 'Injection delay', 'injection delay wait'],
    ['injection', 'Auto-inject', 'auto inject automatic'],
    ['injection', 'Close after launch', 'close minimize launch'],

    ['java', 'Maximum RAM', 'ram memory java heap'],
    ['java', 'Minecraft folder', 'minecraft folder dot directory'],
    ['java', 'Java runtime', 'java runtime jre jdk javaw'],
    ['java', 'Show snapshots', 'snapshots experimental'],
    ['java', 'Show beta and alpha', 'beta alpha historical old'],
    ['java', 'Close after launch', 'close minimize launch java'],
    ['java', 'Offline mode', 'offline mode cracked no account username'],
    ['java', 'Custom JVM args', 'jvm args java options garbage collector gc'],
    ['java', 'Open Minecraft folder', 'minecraft folder dot directory open'],
    ['java', 'Latest crash report', 'crash report log latest open view java'],

    ['appearance', 'Accent colour', 'accent color theme'],
    ['appearance', 'Theme preset', 'theme dark legacy midnight slate ocean forest sunset light'],
    ['appearance', 'Panel side', 'panel side left right sidebar position'],
    ['appearance', 'Compact mode', 'compact dense small'],
    ['appearance', 'Animations', 'animations smooth motion'],
    ['appearance', 'Accessibility features', 'accessibility a11y reduced motion focus outline screen reader'],
    ['appearance', 'Animation speed', 'animation speed motion fast slow multiplier'],
    ['appearance', 'Background blur', 'blur background'],
    ['appearance', 'Remember window size', 'window size remember'],
    ['appearance', 'Custom background wallpaper', 'background wallpaper image custom'],
    ['appearance', 'Background fit', 'background fit cover contain tile center'],
    ['appearance', 'UI scale', 'ui scale zoom size interface'],
    ['appearance', 'Font', 'font family typeface typography'],

    ['account', 'Display name', 'username name display account'],
    ['account', 'Profile display', 'profile display footer xbox discord switch which'],
    ['account', 'Discord Rich Presence', 'discord rpc social'],
    ['account', 'Discord account', 'discord login account'],
    ['account', 'Xbox profile', 'xbox gamertag account microsoft'],

    ['horizon', 'Accent colour', 'horizon accent colour color'],
    ['horizon', 'Custom colour', 'horizon accent hex colour color'],
    ['horizon', 'Home background', 'horizon background picture wallpaper'],
    ['horizon', 'Desktop shortcut', 'horizon shortcut desktop'],
    ['general', 'Show recently launched', 'recent history'],
    ['general', 'Show launch console', 'console log launch window java bedrock output stdout'],
    ['general', 'Collapse instance groups', 'library instances folders collapse expand sections'],
    ['general', 'Minimize to tray', 'tray minimize system'],
    ['storage', 'Clear recent history', 'clear history recent'],
    ['updates', 'Check for updates on startup', 'update auto check startup'],
    ['updates', 'Check for updates now', 'update manual check'],
    ['storage', 'Open launcher folder', 'launcher folder downloads location'],
    ['storage', 'Open Minecraft folder', 'minecraft com mojang folder'],
    ['downloads', 'CurseForge API key', 'curseforge api key addons'],
    ['storage', 'Copy settings summary', 'copy diagnostic summary support troubleshooting clipboard'],
    ['storage', 'Export settings', 'export backup settings save'],
    ['storage', 'Import settings', 'import restore settings load'],
    ['storage', 'Reset settings', 'reset default factory settings'],
    ['about', 'Keyboard shortcuts', 'shortcuts keyboard help'],
    ['downloads', 'Concurrent downloads', 'download concurrency parallel limit'],
    ['downloads', 'Desktop notifications', 'desktop system os notification toast'],
    ['downloads', 'Mute notification categories', 'mute notifications toast category downloads updates social'],
    ['downloads', 'Auto-clear finished downloads', 'downloads cleanup auto clear'],
    ['general', 'Gemini API key', 'gemini google ai crash explain assistant'],
    ['storage', 'Diagnostics', 'diagnostics disk space crash startup'],
    ['storage', 'Config profiles', 'config profiles presets streaming setup save load switch'],
    ['storage', 'Undo last change', 'undo revert last settings change'],
    ['storage', 'Delete all data', 'wipe factory reset uninstall data folder'],
    ['updates', 'Update the launcher automatically', 'launcher auto update download'],
    ['updates', 'Keep clients up to date', 'clients auto update flarial oderso levilamina'],
    ['updates', 'Keep Horizon up to date', 'horizon auto update nightly'],
    ['updates', 'Update mods before launching', 'mods auto update modrinth'],
    ['about', 'Global quick-launch hotkey', 'global hotkey quick launch shortcut system-wide'],
    ['about', 'Credits', 'credits about launcher'],
  ]

  const navCat = (c: string) => (c === 'horizon' ? 'java' : c)
  const defApplies = (cat: string) => !(isJava && cat === 'injection') && !(isBedrock && cat === 'java')

  /** Port of `VisibleSettingsCount()`. */
  const visibleCount = $derived(
    settingDefs.filter(([cat, label, keywords]) => {
      if (isJava && cat === 'injection') return false
      if (isBedrock && cat === 'java') return false
      const query = q()
      if (!query && category !== navCat(cat)) return false
      if (query && !label.toLowerCase().includes(query) && !keywords.toLowerCase().includes(query)) return false
      return true
    }).length,
  )

  /** Count of settings that belong to a category, ignoring the current
   *  filter/search — used for the nav rail's count badges. */
  function categoryCount(cat: string): number {
    return settingDefs.filter(([c]) => navCat(c) === cat && defApplies(c)).length
  }

  /** Total settings applicable to the current edition, ignoring category and
   *  filter — the "All" nav button's count badge. */

  /** QOL: how many settings match the current filter text, shown next to
   *  the search box — same match rule as `hidden()`/`sectionVisible()`
   *  (label or keywords contains the query), so it's consistent with what
   *  actually gets shown/hidden rather than a separate approximation. */
  const filterMatchCount = $derived.by(() => {
    const query = q()
    if (!query) return -1
    return settingDefs.filter(
      ([cat, label, keywords]) =>
        !(isJava && cat === 'injection') &&
        !(isBedrock && cat === 'java') &&
        (label.toLowerCase().includes(query) || keywords.toLowerCase().includes(query)),
    ).length
  })

  function setCategory(c: typeof category) {
    category = c
    saveFilterPref('settings.category', c)
  }
  function clearFilter() {
    filter = ''
  }

  let exporting = $state(false)
  let importing = $state(false)
  let resetting = $state(false)
  let resetConfirmOpen = $state(false)
  let deletingAllData = $state(false)
  let deleteAllConfirmOpen = $state(false)
  let lastUpdateCheckLabel = $derived(
    updateAvailable
      ? 'Update available'
      : settings.LastUpdateCheck
        ? 'Last checked ' + formatRelativeTime(settings.LastUpdateCheck)
        : 'Never checked'
  )
  let actionMessage = $state('')
  let discordConnecting = $state(false)

  // QOL: compact startup-diagnostics summary instead of a whole separate
  // panel — disk space, last update check, and last crash are each already
  // available via existing commands (System tab, `check_launcher_update`,
  // `latest_java_crash_report`); this just surfaces the three together in
  // one glance for a bug report instead of hunting through three places.
  type Diagnostics = { diskName: string; diskFreeLabel: string; lastCrash: string | null }
  let diagnostics = $state<Diagnostics | null>(null)
  let diagnosticsFailed = $state(false)

  function formatGb(bytes: number): string {
    return `${(bytes / 1024 / 1024 / 1024).toFixed(1)} GB`
  }

  async function loadDiagnostics() {
    try {
      const root = await invoke<string>('get_launcher_root')
      const driveLetter = root[0]?.toUpperCase() ?? 'C'
      const snapshot = await invoke<{ disks: { name: string; free_bytes: number }[] }>('get_system_snapshot')
      const disk = snapshot.disks.find((d) => d.name === driveLetter) ?? snapshot.disks[0]
      let lastCrash: string | null = null
      if (settings.JavaMinecraftDir) {
        const crash = await invoke<{ name: string } | null>('latest_java_crash_report', {
          minecraftDir: settings.JavaMinecraftDir,
        }).catch(() => null)
        lastCrash = crash?.name ?? null
      }
      diagnostics = {
        diskName: disk ? `${disk.name}:` : '?',
        diskFreeLabel: disk ? formatGb(disk.free_bytes) : 'unknown',
        lastCrash,
      }
      diagnosticsFailed = false
    } catch {
      diagnostics = null
      diagnosticsFailed = true
    }
  }
  loadDiagnostics()

  /** Port of `FormatRelativeTime` (Home.razor.cs:677-690). */
  function formatRelativeTime(isoTimestamp: string): string {
    try {
      const dt = new Date(isoTimestamp)
      if (isNaN(dt.getTime())) return ''
      const diffMs = Date.now() - dt.getTime()
      const minutes = diffMs / 60000
      const hours = minutes / 60
      const days = hours / 24
      if (minutes < 2) return 'just now'
      if (hours < 1) return `${Math.floor(minutes)}m ago`
      if (days < 1) return `${Math.floor(hours)}h ago`
      if (days < 7) return `${Math.floor(days)}d ago`
      return dt.toLocaleDateString(undefined, { month: 'short', day: 'numeric' })
    } catch {
      return ''
    }
  }

  async function openFolder(path: string) {
    try {
      await invoke('open_folder', { path })
    } catch (e) {
      actionMessage = String(e)
    }
  }

  type CrashReportInfo = { name: string; path: string; modified_at: string }
  let latestCrash = $state<CrashReportInfo | null>(null)

  const latestCrashLabel = $derived(
    latestCrash
      ? `${latestCrash.name} · ${formatRelativeTime(new Date(Number(latestCrash.modified_at) * 1000).toISOString())}`
      : 'No crash reports yet',
  )

  $effect(() => {
    const dir = settings.JavaMinecraftDir
    if (!dir) {
      latestCrash = null
      return
    }
    invoke<CrashReportInfo | null>('latest_java_crash_report', { minecraftDir: dir })
      .then((info) => (latestCrash = info))
      .catch(() => (latestCrash = null))
  })

  function openLatestCrash() {
    if (!latestCrash) return
    invoke('open_path', { path: latestCrash.path }).catch((e) => (actionMessage = String(e)))
  }

  async function openLauncherFolder() {
    try {
      const root = await invoke<string>('get_launcher_root')
      await openFolder(root)
    } catch (e) {
      actionMessage = String(e)
    }
  }

  async function openMinecraftDataFolder() {
    try {
      const path = await invoke<string>('resolve_com_mojang_folder')
      await openFolder(path)
    } catch (e) {
      actionMessage = String(e)
    }
  }

  /** One-click plain-text diagnostic snapshot for support/bug reports —
   * distinct from `exportSettings`'s full JSON backup: this is meant to be
   * pasted straight into a Discord message or GitHub issue, not restored. */
  async function copySettingsSummary() {
    let launcherVersion = 'unknown'
    try {
      launcherVersion = await invoke<string>('launcher_version')
    } catch {
      // best-effort — still produce a summary without it
    }
    const lines = [
      `Glacier Launcher ${launcherVersion}`,
      `Edition: ${settings.Edition}`,
      `Selected client: ${settings.SelectedClient}`,
      `Java: max ${settings.JavaMaxRamMb} MB / min ${settings.JavaMinRamMb} MB, runtime: ${settings.JavaRuntimePath || 'auto'}`,
      `Discord Rich Presence: ${settings.DiscordRichPresence ? 'on' : 'off'}`,
      `Show launch console: ${settings.ShowLaunchConsole ? 'on' : 'off'}`,
      `Prevent game suspend: ${settings.PreventGameSuspend ? 'on' : 'off'}`,
      diagnostics
        ? `Disk: ${diagnostics.diskFreeLabel} free on ${diagnostics.diskName}${diagnostics.lastCrash ? ` · Last crash: ${diagnostics.lastCrash}` : ''}`
        : 'Disk: unknown',
      `Last update check: ${settings.LastUpdateCheck ? formatRelativeTime(settings.LastUpdateCheck) : 'never'}`,
    ]
    const summary = lines.join('\n')
    try {
      await navigator.clipboard.writeText(summary)
      actionMessage = 'Settings summary copied to clipboard'
    } catch (e) {
      actionMessage = 'Could not copy to clipboard: ' + String(e)
    }
  }

  async function exportSettings() {
    await once('settings-export', exportSettingsInner)
  }
  async function exportSettingsInner() {
    const target = await save({
      title: 'Export Glacier Launcher settings',
      defaultPath: 'glacier-settings.json',
      filters: [{ name: 'JSON', extensions: ['json'] }],
    })
    if (!target) return
    exporting = true
    actionMessage = ''
    try {
      const path = await invoke<string>('export_settings', { path: target })
      actionMessage = `Settings exported. (${path})`
    } catch (e) {
      actionMessage = 'Export failed: ' + String(e)
    } finally {
      exporting = false
    }
  }

  async function importSettings() {
    await once('settings-import', importSettingsInner)
  }
  async function importSettingsInner() {
    const source = await open({
      title: 'Import Glacier Launcher settings',
      multiple: false,
      filters: [{ name: 'JSON', extensions: ['json'] }],
    })
    if (!source || typeof source !== 'string') return
    importing = true
    actionMessage = ''
    try {
      const imported = await invoke<LauncherSettings>('import_latest_settings', { path: source })
      onChange(imported)
      actionMessage = 'Settings imported'
    } catch (e) {
      actionMessage = 'Import failed: ' + String(e)
    } finally {
      importing = false
    }
  }

  // QOL: config profiles — named settings snapshots, separate from the
  // single rolling manual/auto "export" file.
  type ConfigProfile = { name: string; path: string; modified_at: string }
  let profiles = $state<ConfigProfile[]>([])
  let newProfileName = $state('')

  async function loadProfiles() {
    try {
      profiles = (await invoke<ConfigProfile[]>('list_config_profiles')).filter((x) => !pendingProfileDeletes.has(x.path))
    } catch {
      profiles = []
    }
  }
  loadProfiles()

  async function saveProfile() {
    await once('settings-profile-save', saveProfileInner)
  }
  async function saveProfileInner() {
    const name = newProfileName.trim()
    if (!name) return
    try {
      await invoke('save_config_profile', { name })
      newProfileName = ''
      actionMessage = `Profile "${name}" saved`
      await loadProfiles()
    } catch (e) {
      actionMessage = String(e)
    }
  }

  async function loadProfile(p: ConfigProfile) {
    await once('settings-profile-load', () => loadProfileInner(p))
  }
  async function loadProfileInner(p: ConfigProfile) {
    try {
      const loaded = await invoke<LauncherSettings>('load_config_profile', { path: p.path })
      onChange(loaded)
      actionMessage = `Profile "${p.name}" loaded`
    } catch (e) {
      actionMessage = String(e)
    }
  }

  /** Profiles inside their Undo window stay hidden even if the list reloads meanwhile. */
  const pendingProfileDeletes = new Set<string>()

  function deleteProfile(p: ConfigProfile) {
    if (pendingProfileDeletes.has(p.path)) return
    const idx = profiles.findIndex((x) => x.path === p.path)
    pendingProfileDeletes.add(p.path)
    deferDelete({
      label: `Deleted profile "${p.name}"`,
      hide: () => {
        profiles = profiles.filter((x) => x.path !== p.path)
      },
      restore: () => {
        pendingProfileDeletes.delete(p.path)
        if (!profiles.some((x) => x.path === p.path)) {
          const next = [...profiles]
          next.splice(Math.min(Math.max(idx, 0), next.length), 0, p)
          profiles = next
        }
      },
      commit: async () => {
        try {
          await invoke('delete_config_profile', { path: p.path })
        } finally {
          pendingProfileDeletes.delete(p.path)
        }
      },
      onError: () => {
        void loadProfiles()
      },
    })
  }

  async function doReset() {
    await once('settings-reset', doResetInner)
  }
  async function doResetInner() {
    resetting = true
    try {
      const fresh = await invoke<LauncherSettings>('reset_settings')
      onChange(fresh)
      actionMessage = 'Settings reset'
    } catch (e) {
      actionMessage = String(e)
    } finally {
      resetting = false
      resetConfirmOpen = false
    }
  }

  /**
   * Wipes the entire `%USERPROFILE%\Glacier Launcher` data folder via the
   * backend's `delete_all_data` (best-effort - keeps deleting past any
   * individual locked file rather than aborting) and relaunches into a
   * clean install. The relaunch means a success response never actually
   * reaches this function - only a partial-failure `Err` does, which is
   * surfaced so the user knows a few files were skipped rather than
   * assuming everything is gone.
   */
  async function doDeleteAllData() {
    deletingAllData = true
    try {
      await invoke('delete_all_data')
    } catch (e) {
      actionMessage = String(e)
    } finally {
      deletingAllData = false
      deleteAllConfirmOpen = false
    }
  }

  /// "Check for updates now" - actually checking, downloading, and
  /// installing all now live in one place (App.svelte's `checkForUpdatesNow`
  /// + `UpdateAvailableModal`), reached through `onCheckForUpdates`. This
  /// used to be its own separate inline check/download/install flow with
  /// its own copy of all three `invoke` calls, which could silently drift
  /// from the top-bar pill's version of the same flow.
  function manualUpdateCheck() {
    onChange({ ...settings, LastUpdateCheck: new Date().toISOString() })
    onCheckForUpdates?.()
  }

  function clearRecentHistory() {
    update('RecentlyLaunched', [])
  }

  // Appearance changes go through the ported interop.js helpers, exactly as
  // the original called them from OnThemeChanged/SetAccent/etc.
  function setAccent(color: string) {
    update('AccentColor', color)
    window.setAccentColor?.(color)
  }

  /** Drives every slider's filled-track gradient (`--pct` custom property,
   *  see `input[type=range]` in app.css) from its own value/min/max. */
  function pct(value: number, min: number, max: number): string {
    return `${max > min ? Math.round(((value - min) / (max - min)) * 100) : 0}%`
  }

  function setThemePreset(val: string) {
    update('ThemePreset', val)
    window.setTheme?.(val)
  }

  function setUiScale(v: number) {
    const clamped = Math.min(150, Math.max(75, v))
    update('UiScalePct', clamped)
    window.setUiScale?.(clamped)
  }

  function setBlur(v: number) {
    update('BlurIntensity', v)
    window.setBlurIntensity?.(v)
  }

  function setAnimSpeed(v: number) {
    const clamped = Math.min(2, Math.max(0.25, v))
    update('AnimationSpeed', clamped)
    window.setAnimationSpeed?.(clamped)
  }

  function setFont(family: string) {
    update('FontFamily', family.trim())
    window.setFont?.(family.trim())
  }

  function setBackgroundFit(val: string) {
    const v = val === 'contain' || val === 'tile' || val === 'center' ? val : 'cover'
    update('BackgroundFit', v)
    window.setBackgroundFit?.(v, 1.0)
  }

  /**
   * Optimistic toggle: persist + apply live at once; if applying throws, restore both the
   * stored value and the live state so nothing is left half-changed.
   */
  function applyToggle<K extends keyof LauncherSettings>(key: K, next: LauncherSettings[K], live: (v: LauncherSettings[K]) => void) {
    const prev = settings[key]
    update(key, next)
    try {
      live(next)
    } catch (e) {
      update(key, prev)
      try {
        live(prev)
      } catch {
        /* already reverting */
      }
      actionMessage = 'Could not apply setting: ' + String(e)
    }
  }

  function setCompactMode(on: boolean) {
    applyToggle('CompactMode', on, (v) => window.setCompactMode?.(v as boolean))
  }

  function setPanelSide(side: 'left' | 'right') {
    applyToggle('PanelSide', side, (v) => window.setPanelSide?.(v as 'left' | 'right'))
  }


  const lookPresets: [string, string, string, string, string][] = [
    ['dark', 'Dark', 'var(--bg)', 'var(--bg-raised)', 'var(--border-strong)'],
    ['light', 'Light', '#eef1f7', '#d7dcea', '#c3c9dc'],
    ['midnight', 'Midnight', '#141520', '#1c1e30', '#2f3350'],
    ['slate', 'Slate', '#2a2d35', '#33373f', '#4a4f5c'],
    ['ocean', 'Ocean', '#0e1f2a', '#13293a', '#25506b'],
    ['forest', 'Forest', '#16241a', '#1d2f22', '#2f5238'],
    ['sunset', 'Sunset', '#2a1a26', '#33212f', '#5a3550'],
    ['legacy', 'Legacy', '#23272a', '#2c2f33', '#40454a'],
  ]
  const motionLevel = $derived(
    !settings.AnimationsEnabled ? 'Off' : settings.AnimationSpeed < 0.9 ? 'Fast' : settings.AnimationSpeed > 1.1 ? 'Silky' : 'Fluid',
  )
  const motionHint = $derived(({ Off: 'No animation', Fast: 'Snappy', Fluid: 'Default', Silky: 'Slow and soft' } as Record<string, string>)[motionLevel])
  function setMotion(m: string) {
    if (m === 'Off') {
      setAnimationsEnabled(false)
      return
    }
    if (!settings.AnimationsEnabled) setAnimationsEnabled(true)
    setAnimSpeed(m === 'Fast' ? 0.5 : m === 'Silky' ? 1.5 : 1)
  }

  function setAnimationsEnabled(on: boolean) {
    applyToggle('AnimationsEnabled', on, (v) => window.setAnimationsEnabled?.(v as boolean))
  }

  function setAccessibilityMode(on: boolean) {
    applyToggle('AccessibilityMode', on, (v) => window.setAccessibilityMode?.(v as boolean))
  }

  // Feature 37: rebindable keyboard shortcuts. `KeyboardShortcuts` is a JSON
  // string ({} by default) mapping action -> normalized combo, mirroring the
  // format `interop.js`'s `comboFromEvent`/`setKeyboardShortcuts` use.
  const REBINDABLE_SHORTCUTS: { action: string; label: string; defaultCombo: string }[] = [
    { action: 'search', label: 'Open search', defaultCombo: 'ctrl+k' },
    { action: 'launch', label: 'Launch game', defaultCombo: 'ctrl+l' },
    { action: 'fullscreen', label: 'Toggle fullscreen', defaultCombo: 'f11' },
  ]

  let capturingShortcut = $state<string | null>(null)

  function parsedShortcuts(): Record<string, string> {
    try {
      return JSON.parse(settings.KeyboardShortcuts || '{}') ?? {}
    } catch {
      return {}
    }
  }

  function shortcutFor(action: string, defaultCombo: string): string {
    return parsedShortcuts()[action] || defaultCombo
  }

  function comboLabel(combo: string): string {
    return combo
      .split('+')
      .map((p) => (p.length === 1 ? p.toUpperCase() : p[0].toUpperCase() + p.slice(1)))
      .join('+')
  }

  function startCaptureShortcut(action: string) {
    capturingShortcut = action
  }

  function captureShortcutKeydown(e: KeyboardEvent, action: string) {
    e.preventDefault()
    e.stopPropagation()
    if (e.key === 'Escape') {
      capturingShortcut = null
      return
    }
    if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) return
    const parts: string[] = []
    if (e.ctrlKey) parts.push('ctrl')
    if (e.altKey) parts.push('alt')
    if (e.shiftKey) parts.push('shift')
    parts.push(e.key.length === 1 ? e.key.toLowerCase() : e.key)
    const combo = parts.join('+')
    const next = { ...parsedShortcuts(), [action]: combo }
    update('KeyboardShortcuts', JSON.stringify(next))
    window.setKeyboardShortcuts?.(JSON.stringify(next))
    capturingShortcut = null
  }

  function resetShortcut(action: string) {
    const next = { ...parsedShortcuts() }
    delete next[action]
    update('KeyboardShortcuts', JSON.stringify(next))
    window.setKeyboardShortcuts?.(JSON.stringify(next))
  }

  // QOL: global (system-wide, works even minimized/unfocused) quick-launch
  // hotkey — a separate mechanism from the in-app-only shortcuts above
  // (those are plain JS keydown listeners, dead the moment the window
  // isn't focused). Registered backend-side via `set_quick_launch_hotkey`
  // (tauri-plugin-global-shortcut), which also persists it to settings.
  let capturingQuickLaunchHotkey = $state(false)
  let quickLaunchHotkeyError = $state('')

  function quickLaunchHotkeyLabel(): string {
    if (!settings.QuickLaunchHotkey) return 'Not set'
    return settings.QuickLaunchHotkey.replace('CommandOrControl', 'Ctrl')
  }

  async function captureQuickLaunchHotkey(e: KeyboardEvent) {
    e.preventDefault()
    e.stopPropagation()
    if (e.key === 'Escape') {
      capturingQuickLaunchHotkey = false
      return
    }
    if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) return
    const parts: string[] = []
    if (e.ctrlKey || e.metaKey) parts.push('CommandOrControl')
    if (e.altKey) parts.push('Alt')
    if (e.shiftKey) parts.push('Shift')
    // Tauri accelerators want e.g. "L", "F9", "Space" — single letters
    // uppercased, named keys passed through as-is.
    const key = e.key.length === 1 ? e.key.toUpperCase() : e.key
    parts.push(key)
    if (parts.length < 2) {
      // A bare key with no modifier would hijack that key system-wide for
      // every other app — refuse rather than silently registering it.
      quickLaunchHotkeyError = 'Include at least one modifier (Ctrl/Alt/Shift)'
      return
    }
    const combo = parts.join('+')
    capturingQuickLaunchHotkey = false
    quickLaunchHotkeyError = ''
    try {
      await invoke('set_quick_launch_hotkey', { combo })
      update('QuickLaunchHotkey', combo)
    } catch (e) {
      quickLaunchHotkeyError = String(e)
    }
  }

  async function clearQuickLaunchHotkey() {
    try {
      await invoke('set_quick_launch_hotkey', { combo: '' })
      update('QuickLaunchHotkey', '')
      quickLaunchHotkeyError = ''
    } catch (e) {
      quickLaunchHotkeyError = String(e)
    }
  }

  function resetWallpaper() {
    update('CustomBackgroundPath', '')
    window.setCustomBackground?.('')
  }

  async function chooseWallpaper() {
    try {
      const picked = await open({
        multiple: false,
        filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'bmp', 'gif'] }],
      })
      if (typeof picked !== 'string') return
      update('CustomBackgroundPath', picked)
      window.setCustomBackground?.(picked)
    } catch (e) {
      actionMessage = String(e)
    }
  }

  function fileName(path: string): string {
    return path.replace(/\\/g, '/').split('/').pop() ?? path
  }

  const MINECRAFT_DIR_DISABLED = 'Unavailable: set a custom Minecraft folder above, or add a backend command that resolves it'
</script>

<PanelHeader title={t('panel.settings', settings.Language)} {onBack} />

<!--
  Restructured from a horizontal pill switcher (which only ever showed one
  category name at a time and pushed the actual settings down a whole extra
  row) into a persistent vertical rail, like every other multi-category
  settings surface (VS Code, Discord, Windows Settings): every category is
  visible and one click away at all times, and the content pane gets the
  full remaining height to itself instead of fighting the switcher for it.
-->
<div class="settings-layout">
  <nav class="settings-nav-rail set-rail" aria-label={t('tt.settingsCategories', settings.Language)}>
    {#each NAV_CATS as [id, label] (id)}
      {#if categoryCount(id) > 0 || id === 'about'}
        <button
          type="button"
          class="settings-nav-btn {category === id ? 'active' : ''}"
          onclick={() => setCategory(id)}
          onmousedown={(e) => e.stopPropagation()}
        >
          {label}
          {#if id !== 'about'}<span class="settings-nav-btn-count">{categoryCount(id)}</span>{/if}
        </button>
      {/if}
    {/each}
  </nav>

  <div class="settings-content set-content">
    <div class="panel-search-wrap settings-search-wrap">
      <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>
      <input
        class="panel-search-input"
        placeholder={t('ph.filterSettings', settings.Language)}
        bind:value={filter}
        onkeydown={(e) => e.stopPropagation()}
      />
      {#if filter}
        <span class="panel-search-count">{filterMatchCount} match{filterMatchCount === 1 ? '' : 'es'}</span>
        <button class="panel-search-clear" title="Clear filter" aria-label="Clear filter" onclick={clearFilter} onmousedown={(e) => e.stopPropagation()}>
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
        </button>
      {/if}
    </div>

    <div class="panel-body settings-body">
      {#if visibleCount === 0}
    <div class="empty-state">
      <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v1H3zM3 10h18l-2 9H5z"/></svg>
      <span>{t('empty.noMatchingSettings', settings.Language)}</span>
      <small>
        {#if filter.trim()}
          Nothing matches "{filter}".
        {:else}
          This category is empty.
        {/if}
      </small>
      {#if filter.trim()}
        <button class="vcs-btn" onclick={clearFilter} onmousedown={(e) => e.stopPropagation()}>
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg> Clear filter
        </button>
      {/if}
    </div>
  {/if}

  {#if categoryVisible('injection')}
    <div class="settings-section">
      {#if sectionVisible(['Active client', 'active client injection vanilla'], ['Injection delay', 'injection delay wait'], ['Auto-inject', 'auto inject automatic'], ['Close after launch', 'close minimize launch'])}
        <span class="panel-section-label">{t('settings.section.injection', settings.Language)}</span>
      {/if}

      <div class="setting-row {hidden('Active client', 'active client injection vanilla') ? 'hidden-by-search' : ''}">
        <span class="setting-label">{t('x.activeClient', settings.Language)}</span>
        <select
          class="setting-select"
          value={settings.SelectedClient}
          onchange={(e) => update('SelectedClient', (e.currentTarget as HTMLSelectElement).value)}
          onclick={(e) => e.stopPropagation()}
        >
          <option value="Latite Client">Latite Client</option>
          <option value="Flarial Client">Flarial Client</option>
          <option value="OderSo Client">OderSo Client</option>
          <option value="LeviLamina">LeviLamina</option>
          {#if settings.CustomDllPath || settings.DefaultCustomClientId}
            <option value="Custom DLL">{t('x.customDll', settings.Language)}</option>
          {/if}
          <option value="Vanilla">Vanilla (no client)</option>
        </select>
      </div>

      <div class="setting-row {hidden('Injection delay', 'injection delay wait') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.injectionDelay', settings.Language)}</span>
          <span class="setting-hint">
            How long to wait after game launches before injecting
            {#if settings.SelectedClient === 'Vanilla'}<span class="setting-muted"> · ignored in Vanilla</span>{/if}
          </span>
        </div>
        <div class="setting-control">
          <input
            type="range"
            min="500"
            max="15000"
            step="500"
            value={settings.InjectionDelayMs}
            style="--pct:{pct(settings.InjectionDelayMs, 500, 15000)}"
            oninput={(e) => update('InjectionDelayMs', Number((e.currentTarget as HTMLInputElement).value))}
            disabled={settings.SelectedClient === 'Vanilla'}
          />
          <span class="slider-value">
            {settings.InjectionDelayMs / 1000}s
          </span>
        </div>
      </div>

      <div
        class="setting-row clickable {hidden('Auto-inject', 'auto inject automatic') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('AutoInject', !settings.AutoInject)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('AutoInject', !settings.AutoInject) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.autoInject', settings.Language)}</span>
          <span class="setting-hint">{t('x.injectAutomaticallyOnceTheGameProcessIsD', settings.Language)}</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.AutoInject} onChanged={() => update('AutoInject', !settings.AutoInject)} />
        </span>
      </div>

      <div
        class="setting-row clickable {hidden('Close after launch', 'close minimize launch') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('CloseAfterLaunch', !settings.CloseAfterLaunch)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('CloseAfterLaunch', !settings.CloseAfterLaunch) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.closeAfterLaunch', settings.Language)}</span>
          <span class="setting-hint">{t('x.minimiseTheLauncherOnceInjectionSucceeds', settings.Language)}</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.CloseAfterLaunch} onChanged={() => update('CloseAfterLaunch', !settings.CloseAfterLaunch)} />
        </span>
      </div>

      <div
        class="setting-row clickable {hidden('Verify injection', 'verify injection module confirm') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('VerifyInjection', !settings.VerifyInjection)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('VerifyInjection', !settings.VerifyInjection) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.verifyInjection', settings.Language)}</span>
          <span class="setting-hint">Confirm the DLL really appears in Minecraft's module list instead of trusting LoadLibrary alone</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.VerifyInjection} onChanged={() => update('VerifyInjection', !settings.VerifyInjection)} />
        </span>
      </div>

      <div
        class="setting-row clickable {hidden('Prevent game suspend', 'prevent suspend alt tab background lifecycle') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('PreventGameSuspend', !settings.PreventGameSuspend)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('PreventGameSuspend', !settings.PreventGameSuspend) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.preventGameSuspend', settings.Language)}</span>
          <span class="setting-hint">Stop Windows throttling Bedrock when it isn't the focused window (needs AppLifecycleOptOut)</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.PreventGameSuspend} onChanged={() => update('PreventGameSuspend', !settings.PreventGameSuspend)} />
        </span>
      </div>

      <div class="setting-row {hidden('Accelerate loading', 'accelerate loading runtimebroker faster startup') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.accelerateLoading', settings.Language)}</span>
          <span class="setting-hint">
            Stop RuntimeBroker this long after launch to shorten Bedrock's loading screen
            {#if settings.AccelerateLoadingMs === 0}<span class="setting-muted"> · off</span>{/if}
          </span>
        </div>
        <div class="setting-control">
          <input
            type="range"
            min="0"
            max="20000"
            step="1000"
            value={settings.AccelerateLoadingMs}
            style="--pct:{pct(settings.AccelerateLoadingMs, 0, 20000)}"
            oninput={(e) => update('AccelerateLoadingMs', Math.min(20000, Math.max(0, Number((e.currentTarget as HTMLInputElement).value))))}
          />
          <span class="slider-value">
            {settings.AccelerateLoadingMs === 0 ? 'Off' : `${settings.AccelerateLoadingMs / 1000}s`}
          </span>
        </div>
      </div>
    </div>
  {/if}

  {#if categoryVisible('java')}
    <div class="settings-section">
      {#if sectionVisible(['Maximum RAM', 'ram memory java heap'], ['Minecraft folder', 'minecraft folder dot directory'], ['Java runtime', 'java runtime jre jdk javaw'])}
        <span class="panel-section-label">{t('settings.section.javaEdition', settings.Language)}</span>
      {/if}

      {#if !q()}<span class="settings-group-label">Memory</span>{/if}
      <div class="setting-row {hidden('Maximum RAM', 'ram memory java heap') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.maximumRam', settings.Language)}</span>
          <span class="setting-hint">Heap size cap for the Minecraft JVM (-Xmx)</span>
        </div>
        <div class="setting-control">
          <input
            type="range"
            min="1024"
            max="16384"
            step="512"
            value={settings.JavaMaxRamMb}
            style="--pct:{pct(settings.JavaMaxRamMb, 1024, 16384)}"
            oninput={(e) => update('JavaMaxRamMb', Number((e.currentTarget as HTMLInputElement).value))}
          />
          <span class="slider-value">
            {settings.JavaMaxRamMb} MB
          </span>
        </div>
      </div>

      <div class="setting-row {hidden('Minimum RAM', 'ram memory java heap xms') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.minimumRam', settings.Language)}</span>
          <span class="setting-hint">Initial heap size for the Minecraft JVM (-Xms)</span>
        </div>
        <div class="setting-control">
          <input
            type="range"
            min="256"
            max={settings.JavaMaxRamMb}
            step="256"
            value={settings.JavaMinRamMb}
            style="--pct:{pct(settings.JavaMinRamMb, 256, settings.JavaMaxRamMb)}"
            oninput={(e) => update('JavaMinRamMb', Number((e.currentTarget as HTMLInputElement).value))}
          />
          <span class="slider-value">
            {settings.JavaMinRamMb} MB
          </span>
        </div>
      </div>

      {#if !q()}<span class="settings-group-label">Game folder</span>{/if}
      <div
        class="setting-row clickable {hidden('Game files location','minecraft folder glacier location dot directory store') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('JavaUseDotMinecraft', !settings.JavaUseDotMinecraft)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('JavaUseDotMinecraft', !settings.JavaUseDotMinecraft) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.storeGameFilesInMinecraft', settings.Language)}</span>
          <span class="setting-hint">On: use %APPDATA%\.minecraft. Off: keep versions & saves in the Glacier Launcher folder.</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.JavaUseDotMinecraft} onChanged={() => update('JavaUseDotMinecraft', !settings.JavaUseDotMinecraft)} />
        </span>
      </div>

      <div class="setting-row {hidden('Open Minecraft folder', 'minecraft folder dot directory open') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.openMinecraftFolder', settings.Language)}</span>
          <span class="setting-hint truncate" title={settings.JavaMinecraftDir || '%APPDATA%\\.minecraft'}>{settings.JavaMinecraftDir || '%APPDATA%\\.minecraft'}</span>
        </div>
        <button
          class="btn-sm"
          onclick={() => openFolder(settings.JavaMinecraftDir)}
          onmousedown={(e) => e.stopPropagation()}
          disabled={!settings.JavaMinecraftDir}
          data-tooltip={settings.JavaMinecraftDir ? undefined : MINECRAFT_DIR_DISABLED}
        >
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v1H3zM3 10h18l-2 9H5z"/></svg> Open
        </button>
      </div>

      {#if !q()}<span class="settings-group-label">Launch</span>{/if}
      <div
        class="setting-row clickable {hidden('Close after launch', 'close minimize launch java')? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('CloseAfterLaunch', !settings.CloseAfterLaunch)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('CloseAfterLaunch', !settings.CloseAfterLaunch) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.closeAfterLaunch', settings.Language)}</span>
          <span class="setting-hint">{t('x.minimiseTheLauncherOnceTheGameStarts', settings.Language)}</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.CloseAfterLaunch} onChanged={() => update('CloseAfterLaunch', !settings.CloseAfterLaunch)} />
        </span>
      </div>

      <div
        class="setting-row clickable {hidden('Offline mode', 'offline mode cracked no account username') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('JavaOfflineMode', !settings.JavaOfflineMode)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('JavaOfflineMode', !settings.JavaOfflineMode) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.offlineMode', settings.Language)}</span>
          <span class="setting-hint">Launch without signing in — online-mode servers will reject it</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.JavaOfflineMode} onChanged={() => update('JavaOfflineMode', !settings.JavaOfflineMode)} />
        </span>
      </div>

      {#if settings.JavaOfflineMode}
        <div class="setting-row {hidden('Offline username', 'offline username name player') ? 'hidden-by-search' : ''}">
          <div class="setting-meta">
            <span class="setting-label">{t('x.offlineUsername', settings.Language)}</span>
            <span class="setting-hint">{t('x.theNameUsedForOfflineLaunches', settings.Language)}</span>
          </div>
          <input
            class="setting-input setting-input-md"
            type="text"
            maxlength="16"
            placeholder={t('ph.player', settings.Language)}
            value={settings.JavaOfflineUsername}
            onchange={(e) => update('JavaOfflineUsername', (e.currentTarget as HTMLInputElement).value.trim() || 'Player')}
            onclick={(e) => e.stopPropagation()}
          />
        </div>
      {/if}

      <div
        class="setting-row clickable {hidden('Backup saves before launch', 'world backup saves zip') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('JavaBackupSavesBeforeLaunch', !settings.JavaBackupSavesBeforeLaunch)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('JavaBackupSavesBeforeLaunch', !settings.JavaBackupSavesBeforeLaunch) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.backupSavesBeforeLaunch', settings.Language)}</span>
          <span class="setting-hint">{t('x.createsAZipOfTheActiveInstanceSavesFolde', settings.Language)}</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.JavaBackupSavesBeforeLaunch} onChanged={() => update('JavaBackupSavesBeforeLaunch', !settings.JavaBackupSavesBeforeLaunch)} />
        </span>
      </div>

      <div class="setting-row {hidden('Server auto-connect', 'server port multiplayer quick play') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.serverAutoConnect', settings.Language)}</span>
          <span class="setting-hint">{t('x.optionalServerAndPortLaunchInjection', settings.Language)}</span>
        </div>
        <div class="setting-control-tight">
          <input
            class="setting-input setting-input-md"
            type="text"
            placeholder="server address"
            value={settings.JavaServerAddress}
            onchange={(e) => update('JavaServerAddress', (e.currentTarget as HTMLInputElement).value)}
            onkeydown={(e) => e.stopPropagation()}
          />
          <input
            class="setting-input setting-input-sm"
            type="number"
            value={settings.JavaServerPort}
            onchange={(e) => update('JavaServerPort', Number((e.currentTarget as HTMLInputElement).value))}
            onkeydown={(e) => e.stopPropagation()}
          />
        </div>
      </div>

      {#if !q()}<span class="settings-group-label">Display</span>{/if}
      <div
        class="setting-row clickable {hidden('Fullscreen', 'window fullscreen resolution') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('JavaFullscreen', !settings.JavaFullscreen)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('JavaFullscreen', !settings.JavaFullscreen) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('label.fullscreen', settings.Language)}</span>
          <span class="setting-hint">Adds --fullscreen to Java launches</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.JavaFullscreen} onChanged={() => update('JavaFullscreen', !settings.JavaFullscreen)} />
        </span>
      </div>

      <div
        class="setting-row clickable {hidden('Custom resolution', 'window fullscreen resolution width height') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('JavaUseCustomResolution', !settings.JavaUseCustomResolution)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('JavaUseCustomResolution', !settings.JavaUseCustomResolution) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.customResolution', settings.Language)}</span>
          <span class="setting-hint">Starts windowed Minecraft at the selected size</span>
        </div>
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div class="setting-control-tight" onclick={(e) => e.stopPropagation()}>
          <input
            class="setting-input setting-input-sm"
            type="number"
            value={settings.JavaWindowWidth}
            onchange={(e) => update('JavaWindowWidth', Number((e.currentTarget as HTMLInputElement).value))}
            onkeydown={(e) => e.stopPropagation()}
          />
          <input
            class="setting-input setting-input-sm"
            type="number"
            value={settings.JavaWindowHeight}
            onchange={(e) => update('JavaWindowHeight', Number((e.currentTarget as HTMLInputElement).value))}
            onkeydown={(e) => e.stopPropagation()}
          />
          <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
            <Toggle on={settings.JavaUseCustomResolution} onChanged={() => update('JavaUseCustomResolution', !settings.JavaUseCustomResolution)} />
          </span>
        </div>
      </div>

      {#if !q()}
        <button class="settings-advanced-toggle" type="button" aria-expanded={javaAdvancedShown} onclick={() => (javaAdvancedOpen = !javaAdvancedOpen)}>
          <svg class="set-ico" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="{javaAdvancedShown ? 'M6 9l6 6 6-6' : 'M9 6l6 6-6 6'}"/></svg> Advanced
        </button>
      {/if}
      {#if javaAdvancedShown}
      <div class="setting-row {hidden('Minecraft folder', 'minecraft folder dot directory') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">Custom Minecraft folder</span>
          <span class="setting-hint">{t('x.overridesTheToggleAboveLeaveEmptyToUseIt', settings.Language)}</span>
        </div>
        <input
          class="setting-input"
          type="text"
          placeholder="%APPDATA%\.minecraft"
          value={settings.JavaMinecraftDir}
          onchange={(e) => update('JavaMinecraftDir', (e.currentTarget as HTMLInputElement).value)}
          onkeydown={(e) => e.stopPropagation()}
        />
      </div>

      <div class="setting-row {hidden('Java runtime', 'java runtime jre jdk javaw') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">Java runtime (javaw.exe)</span>
          <span class="setting-hint">Auto-detected from runtime/JAVA_HOME/PATH/registry when blank</span>
        </div>
        <input
          class="setting-input"
          type="text"
          placeholder="C:\Program Files\Java\jdk-21\bin\javaw.exe"
          value={settings.JavaRuntimePath}
          onchange={(e) => update('JavaRuntimePath', (e.currentTarget as HTMLInputElement).value)}
          onkeydown={(e) => e.stopPropagation()}
        />
      </div>

      <div
        class="setting-row clickable {hidden('Show snapshots', 'snapshots experimental') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('JavaShowSnapshots', !settings.JavaShowSnapshots)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('JavaShowSnapshots', !settings.JavaShowSnapshots) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.showSnapshots', settings.Language)}</span>
          <span class="setting-hint">{t('x.includeExperimentalBuildsInTheVersionsLi', settings.Language)}</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.JavaShowSnapshots} onChanged={() => update('JavaShowSnapshots', !settings.JavaShowSnapshots)} />
        </span>
      </div>

      <div
        class="setting-row clickable {hidden('Show beta and alpha', 'beta alpha historical old') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('JavaShowHistorical', !settings.JavaShowHistorical)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('JavaShowHistorical', !settings.JavaShowHistorical) }}
      >
        <div class="setting-meta">
          <span class="setting-label">Show beta & alpha</span>
          <span class="setting-hint">{t('x.includeTheOriginalPreReleaseBuilds', settings.Language)}</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.JavaShowHistorical} onChanged={() => update('JavaShowHistorical', !settings.JavaShowHistorical)} />
        </span>
      </div>

      <div class="setting-row {hidden('Custom JVM args', 'jvm args java options garbage collector gc') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.customJvmArgs', settings.Language)}</span>
          <span class="setting-hint">Appended after -Xmx (e.g. -XX:+UseG1GC -Dfile.encoding=UTF-8)</span>
        </div>
        <input
          class="setting-input"
          type="text"
          placeholder="(none)"
          value={settings.JavaCustomJvmArgs}
          onchange={(e) => update('JavaCustomJvmArgs', (e.currentTarget as HTMLInputElement).value)}
          onkeydown={(e) => e.stopPropagation()}
        />
      </div>

      <div class="setting-row {hidden('Latest crash report','crash report log latest open view java') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.latestCrashReport', settings.Language)}</span>
          <span class="setting-hint truncate" title={latestCrashLabel}>{latestCrashLabel}</span>
        </div>
        <button class="btn-sm" onclick={openLatestCrash} onmousedown={(e) => e.stopPropagation()} disabled={!latestCrash}>
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 8V6a3 3 0 0 1 6 0v2M5 13h14M8 8h8v8a4 4 0 0 1-8 0zM4 9l3 2M20 9l-3 2"/></svg> Open
        </button>
      </div>
      {/if}
    </div>
  {/if}

  {#if categoryVisible('appearance')}
    <div class="settings-section">
      <!--
        Redesign: the whole Looks tab, not just the Theme Studio piece of it.
        "Appearance" used to be 13 flat setting-rows followed by the theme
        editor at the very bottom — you'd scroll past everything before ever
        seeing what your look actually does. The live preview now leads the
        whole tab (it's the first thing rendered), with the theme picker and
        its editor right under it; Layout & Behavior and Quick Look — the
        settings a theme doesn't/does override, respectively — follow below
        as the detail content, same relationship as everywhere else in this
        overhaul (viewer/selector on top, the thing it's driving under it).
      -->
      <span class="panel-section-label first-label">Theme</span>
      <div class="lk-themes" role="radiogroup" aria-label="Theme preset">
        {#each lookPresets as [id, label, bg, rail, line] (id)}
          {@const on = settings.ThemePreset === id}
          <button type="button" role="radio" aria-checked={on} class="lk-theme" class:on onclick={() => setThemePreset(id)} onmousedown={(e) => e.stopPropagation()}>
            <span class="lk-prev" style="background:{bg}">
              <span class="lk-prev-rail" style="background:{rail}"></span>
              <span class="lk-prev-body">
                <span style="width:60%;background:{line}"></span>
                <span style="width:85%;background:{line}"></span>
                <span class="lk-prev-acc" style="background:{settings.AccentColor}"></span>
              </span>
            </span>
            <span class="lk-theme-label">{label}{#if on}<span class="lk-check" style="background:{settings.AccentColor}"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12l5 5 9-10"/></svg></span>{/if}</span>
          </button>
        {/each}
      </div>
      <div class="lk-pair">
        <div class="lk-card">
          <strong>Accent</strong>
          <div class="lk-swatches">
            {#each accentSwatches as c (c)}
              <button type="button" class="lk-sw" class:on={settings.AccentColor === c} style="background:{c}" aria-label={`Accent color ${c}`} aria-pressed={settings.AccentColor === c} onclick={() => setAccent(c)} onmousedown={(e) => e.stopPropagation()}></button>
            {/each}
          </div>
        </div>
        <div class="lk-card">
          <div class="lk-card-top"><strong>Motion</strong><span>{motionHint}</span></div>
          <div class="lk-seg" role="radiogroup" aria-label="Motion">
            {#each ['Off', 'Fast', 'Fluid', 'Silky'] as m (m)}
              <button type="button" role="radio" aria-checked={motionLevel === m} class:on={motionLevel === m} onclick={() => setMotion(m)} onmousedown={(e) => e.stopPropagation()}>{m}</button>
            {/each}
          </div>
        </div>
      </div>

      <span class="panel-section-label first-label">{t('settings.section.customThemes', settings.Language)}</span>
      <p class="setting-hint setting-intro">
        Build a full custom look — every color, radius, blur, wallpaper and font in one saved theme that overrides Quick Look below while it's active.
      </p>
      <ThemeStudioView {settings} onChange={onChange} onToast={(m) => (actionMessage = m)} embedded />

      {#if sectionVisible(['Panel side', 'panel side left right sidebar position'], ['Compact mode', 'compact dense small'], ['Animations', 'animations smooth motion'], ['Accessibility features', 'accessibility a11y reduced motion focus outline screen reader'], ['Remember window size', 'window size remember'], ['UI scale', 'ui scale zoom size interface'])}
        <span class="panel-section-label">{t('settings.section.layoutAndBehavior', settings.Language)}</span>
      {/if}

      <div class="setting-row {hidden('Panel side', 'panel side left right sidebar position') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.panelSide', settings.Language)}</span>
          <span class="setting-hint">{t('x.whichEdgeOfTheWindowPanelsSlideInFrom', settings.Language)}</span>
        </div>
        <div class="seg-control" onclick={(e) => e.stopPropagation()}>
          <button
            type="button"
            class="seg-btn {settings.PanelSide === 'right' ? 'active' : ''}"
            onclick={() => setPanelSide('right')}
          >
            Right
          </button>
          <button
            type="button"
            class="seg-btn {settings.PanelSide === 'left' ? 'active' : ''}"
            onclick={() => setPanelSide('left')}
          >
            Left
          </button>
        </div>
      </div>

      <div
        class="setting-row clickable {hidden('Compact mode', 'compact dense small') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => setCompactMode(!settings.CompactMode)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') setCompactMode(!settings.CompactMode) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.compactMode', settings.Language)}</span>
          <span class="setting-hint">Tighter spacing — fits more on screen</span>
        </div>
        <Toggle on={settings.CompactMode} onChanged={(v) => setCompactMode(v)} />
      </div>

      <div
        class="setting-row clickable {hidden('Animations', 'animations smooth motion') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => setAnimationsEnabled(!settings.AnimationsEnabled)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') setAnimationsEnabled(!settings.AnimationsEnabled) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.animations', settings.Language)}</span>
          <span class="setting-hint">{t('x.disableForLowEndDevicesOrReducedMotion', settings.Language)}</span>
        </div>
        <Toggle on={settings.AnimationsEnabled} onChanged={(v) => setAnimationsEnabled(v)} />
      </div>

      {#if settings.AnimationsEnabled}
        <div class="setting-row {hidden('Animation speed', 'animation speed motion fast slow multiplier') ? 'hidden-by-search' : ''}">
          <div class="setting-meta">
            <span class="setting-label">{t('x.animationSpeed', settings.Language)}</span>
            <span class="setting-hint">0.25× slow-mo to 2× snappy — 1× is default</span>
          </div>
          <div class="setting-control">
            <input
              type="range"
              min="0.25"
              max="2"
              step="0.25"
              value={settings.AnimationSpeed}
              style="--pct:{pct(settings.AnimationSpeed, 0.25, 2)}"
              oninput={(e) => setAnimSpeed(Number((e.currentTarget as HTMLInputElement).value))}
            />
            <span class="slider-value">
              {settings.AnimationSpeed}×
            </span>
          </div>
        </div>
      {/if}

      <div
        class="setting-row clickable {hidden('Accessibility features', 'accessibility a11y reduced motion focus outline screen reader') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => setAccessibilityMode(!settings.AccessibilityMode)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') setAccessibilityMode(!settings.AccessibilityMode) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.accessibilityFeatures', settings.Language)}</span>
          <span class="setting-hint">{t('x.reducedMotionStrongerFocusOutlinesLarger', settings.Language)}</span>
        </div>
        <Toggle on={settings.AccessibilityMode} onChanged={(v) => setAccessibilityMode(v)} />
      </div>

      <div
        class="setting-row clickable {hidden('Remember window size', 'window size remember') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('RememberWindowSize', !settings.RememberWindowSize)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('RememberWindowSize', !settings.RememberWindowSize) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.rememberWindowSize', settings.Language)}</span>
          <span class="setting-hint">{t('x.restoreLastUsedSizeOnNextLaunch', settings.Language)}</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.RememberWindowSize} onChanged={() => update('RememberWindowSize', !settings.RememberWindowSize)} />
        </span>
      </div>

      <div class="setting-row {hidden('UI scale', 'ui scale zoom size interface') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.uiScale', settings.Language)}</span>
          <span class="setting-hint">On top of the automatic window fit — 100% is default</span>
        </div>
        <div class="setting-control">
          <input
            type="range"
            min="75"
            max="150"
            step="5"
            value={settings.UiScalePct}
            style="--pct:{pct(settings.UiScalePct, 75, 150)}"
            oninput={(e) => setUiScale(Number((e.currentTarget as HTMLInputElement).value))}
          />
          <span class="slider-value">
            {settings.UiScalePct}%
          </span>
        </div>
      </div>

      {#if sectionVisible(['Accent colour', 'accent color theme'], ['Theme preset', 'theme dark midnight slate ocean forest sunset light'], ['Background blur', 'blur background'], ['Custom background wallpaper', 'background wallpaper image custom'], ['Background fit', 'background fit cover contain tile center'], ['Font', 'font family typeface typography'])}
        <span class="panel-section-label">{t('settings.section.quickLook', settings.Language)}</span>
      {/if}

      {#if settings.ActiveThemeId}
        <div class="cache-notice">
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8v.01"/></svg>
          <span>A custom theme is active, so it overrides the colors/blur/font/wallpaper below — edit it in Custom Themes instead.</span>
        </div>
      {/if}

      <div class="setting-row {hidden('Theme preset', 'theme dark midnight slate ocean forest sunset light') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.themePreset', settings.Language)}</span>
          <span class="setting-hint">Background tone — affects panels and overlays</span>
        </div>
        <select
          class="setting-select"
          value={settings.ThemePreset}
          onchange={(e) => setThemePreset((e.currentTarget as HTMLSelectElement).value)}
          onclick={(e) => e.stopPropagation()}
        >
          <option value="dark">{t('x.dark', settings.Language)}</option>
          <option value="legacy">Legacy</option>
          <option value="darker">{t('x.darker', settings.Language)}</option>
          <option value="midnight">{t('x.midnight', settings.Language)}</option>
          <option value="slate">{t('x.slate', settings.Language)}</option>
          <option value="ocean">{t('x.ocean', settings.Language)}</option>
          <option value="forest">{t('x.forest', settings.Language)}</option>
          <option value="sunset">{t('x.sunset', settings.Language)}</option>
          <option value="light">{t('x.light', settings.Language)}</option>
        </select>
      </div>

      <div class="setting-row {hidden('Background blur', 'blur background') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.backgroundBlur', settings.Language)}</span>
          <span class="setting-hint">{t('x.backdropBlurIntensityForPanels', settings.Language)}</span>
        </div>
        <div class="setting-control">
          <input
            type="range"
            min="0"
            max="30"
            step="2"
            value={settings.BlurIntensity}
            style="--pct:{pct(settings.BlurIntensity, 0, 30)}"
            oninput={(e) => setBlur(Number((e.currentTarget as HTMLInputElement).value))}
          />
          <span class="slider-value">
            {settings.BlurIntensity}px
          </span>
        </div>
      </div>

      <div class="setting-row {hidden('Tooltip delay', 'tooltip hover delay speed') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.tooltipDelay', settings.Language)}</span>
          <span class="setting-hint">{t('x.howLongToHoverBeforeATooltipAppears', settings.Language)}</span>
        </div>
        <select
          class="setting-select"
          value={settings.TooltipDelayMs}
          onchange={(e) => { update('TooltipDelayMs', Number(e.currentTarget.value)); window.setTooltipDelay?.(Number(e.currentTarget.value)) }}
        >
          <option value={0}>{t('x.instant', settings.Language)}</option>
          <option value={150}>{t('x.short', settings.Language)}</option>
          <option value={350}>{t('x.normal', settings.Language)}</option>
          <option value={700}>{t('x.long', settings.Language)}</option>
        </select>
      </div>

      <div class="setting-row {hidden('Custom background wallpaper', 'background wallpaper image custom') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.backgroundWallpaper', settings.Language)}</span>
          <span class="setting-hint">
            {#if settings.CustomBackgroundPath}
              Custom — {fileName(settings.CustomBackgroundPath)}
            {:else}
              Default background
            {/if}
          </span>
        </div>
        <div class="setting-control-tight">
          {#if settings.CustomBackgroundPath}
            <button class="btn-sm" onclick={resetWallpaper} onmousedown={(e) => e.stopPropagation()} data-tooltip={t('tt.resetDefault', settings.Language)}>
              <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12a8 8 0 1 0 2.3-5.6M4 4v4h4"/></svg> Default
            </button>
          {/if}
          <button class="btn-sm" onclick={chooseWallpaper} onmousedown={(e) => e.stopPropagation()}>
            <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4"/></svg> Choose
          </button>
        </div>
      </div>

      <div class="setting-row {hidden('Background fit', 'background fit cover contain tile center') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.backgroundFit', settings.Language)}</span>
          <span class="setting-hint">{t('x.howTheWallpaperFillsTheWindow', settings.Language)}</span>
        </div>
        <div class="seg-control" onclick={(e) => e.stopPropagation()}>
          {#each [['cover', 'Fill'], ['contain', 'Fit'], ['tile', 'Tile'], ['center', 'Center']] as [v, label] (v)}
            <button
              type="button"
              class="seg-btn {settings.BackgroundFit === v ? 'active' : ''}"
              onclick={() => setBackgroundFit(v)}
            >
              {label}
            </button>
          {/each}
        </div>
      </div>

      <div class="setting-row {hidden('Font', 'font family typeface typography') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.font', settings.Language)}</span>
          <span class="setting-hint">Any installed font — empty uses Segoe UI</span>
        </div>
        <input
          class="setting-input setting-input-md"
          list="font-suggestions"
          placeholder="Segoe UI"
          value={settings.FontFamily}
          onchange={(e) => setFont((e.currentTarget as HTMLInputElement).value)}
          onclick={(e) => e.stopPropagation()}
        />
        <datalist id="font-suggestions">
          <option value="Segoe UI"></option><option value="Inter"></option><option value="Roboto"></option>
          <option value="Arial"></option><option value="Verdana"></option><option value="Tahoma"></option>
          <option value="Trebuchet MS"></option><option value="Georgia"></option><option value="Cascadia Code"></option>
          <option value="Consolas"></option><option value="JetBrains Mono"></option><option value="Comic Sans MS"></option>
        </datalist>
      </div>

    </div>
  {/if}

  {#if categoryVisible('horizon') && sectionVisible(['Accent colour', 'horizon accent colour color'], ['Home background', 'horizon background picture wallpaper'], ['Desktop shortcut', 'horizon shortcut desktop'])}
    <HorizonSettingsSection />
  {/if}

  {#if categoryVisible('account')}
    <div class="settings-section">
      {#if sectionVisible(['Display name', 'username name display account'], ['Profile display', 'profile display footer xbox discord switch which'])}
        <span class="panel-section-label">{t('settings.section.account', settings.Language)}</span>
      {/if}

      <div class="setting-row {hidden('Display name', 'username name display account') ? 'hidden-by-search' : ''}">
        <span class="setting-label">{t('label.displayName', settings.Language)}</span>
        <input
          class="setting-input setting-input-xs"
          value={settings.Username}
          placeholder={t('ph.player', settings.Language)}
          onchange={(e) => update('Username', (e.currentTarget as HTMLInputElement).value)}
          onclick={(e) => e.stopPropagation()}
        />
      </div>

      <div class="setting-row {hidden('Profile display', 'profile display footer xbox discord switch which') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.profileDisplay', settings.Language)}</span>
          <span class="setting-hint">Which account fills the bottom-left avatar & name.</span>
        </div>
        <div class="seg-control" onclick={(e) => e.stopPropagation()}>
          {#each [['auto', 'Auto'], ['xbox', 'Xbox'], ['discord', 'Discord']] as [v, label] (v)}
            <button
              type="button"
              class="seg-btn {settings.ProfileDisplayMode === v ? 'active' : ''}"
              data-tooltip={v === 'auto' ? 'Prefer Xbox when both are signed in' : undefined}
              onclick={() => update('ProfileDisplayMode', v)}
            >
              {label}
            </button>
          {/each}
        </div>
      </div>

      <div class="setting-row {hidden('Language', 'language locale translation') ? 'hidden-by-search' : ''}">
        <span class="setting-label">{t('settings.language', settings.Language)}</span>
        <select
          class="setting-select"
          value={settings.Language}
          onchange={(e) => {
            const code = (e.currentTarget as HTMLSelectElement).value
            update('Language', LANGUAGES.some((l) => l.code === code) ? code : 'en')
          }}
          onclick={(e) => e.stopPropagation()}
        >
          {#each LANGUAGES as lang (lang.code)}
            <option value={lang.code}>{lang.label}</option>
          {/each}
        </select>
      </div>
    </div>

    <div class="settings-section">
      {#if sectionVisible(['Discord Rich Presence', 'discord rpc social'], ['Discord account', 'discord login account'])}
        <span class="panel-section-label">{t('settings.section.social', settings.Language)}</span>
      {/if}

      <div
        class="setting-row clickable {hidden('Discord Rich Presence', 'discord rpc social') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={toggleDiscordRpc}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') toggleDiscordRpc() }}
      >
        <span class="setting-label">Discord Rich Presence</span>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.DiscordRichPresence} onChanged={() => toggleDiscordRpc()} />
        </span>
      </div>

      <div class="setting-row {hidden('Discord account', 'discord login account') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">Discord account</span>
          <span class="setting-hint">
            {#if settings.DiscordLoggedIn}<span class="status-ok"><svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M8 12l3 3 5-6"/></svg> Connected as {settings.DiscordUsername}</span>{:else}<span class="status-muted"><svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/></svg> Not connected</span>{/if}
          </span>
        </div>
        <button
          class="btn-sm"
          disabled={discordConnecting}
          onclick={() => (settings.DiscordLoggedIn ? disconnectDiscord() : connectDiscord())}
        >
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 6h14v10H9l-4 3z"/></svg>
          {#if discordConnecting}
            Working...
          {:else}
            {settings.DiscordLoggedIn ? 'Manage' : 'Connect'}
          {/if}
        </button>
      </div>

      <div class="setting-row {hidden('Xbox profile', 'xbox gamertag account microsoft') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">Xbox profile</span>
          <span class="setting-hint">
            {#if settings.XboxGamertag}<span class="status-ok"><svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M8 12l3 3 5-6"/></svg> Signed in as {settings.XboxGamertag}</span>{:else}<span class="status-muted"><svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/></svg> Not connected</span>{/if}
          </span>
        </div>
        <button
          class="btn-sm"
          disabled={xboxSigningIn}
          onclick={() => (settings.XboxGamertag ? disconnectXbox() : connectXbox())}
        >
          <svg class="set-ico xbox-icon" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9h12a4 4 0 0 1 4 4v1a3 3 0 0 1-5 2l-2-2h-2l-2 2a3 3 0 0 1-5-2v-1a4 4 0 0 1 4-4zM8 12v2M7 13h2M15 13h.01"/></svg>
          {#if xboxSigningIn}
            Working...
          {:else}
            {settings.XboxGamertag ? 'Disconnect' : 'Sign in'}
          {/if}
        </button>
      </div>

      {#if settings.JavaAccounts.length > 0}
        <div class="setting-row setting-stack">
          <div class="setting-split">
            <span class="setting-label">{t('x.savedAccounts', settings.Language)}</span>
            <button class="btn-sm" disabled={xboxSigningIn || isBusy('settings-xbox-connect')} onclick={connectXbox}>
              <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg> Add account
            </button>
          </div>
          {#each settings.JavaAccounts as account (account.Id)}
            {@const isActive = account.Id === settings.ActiveJavaAccountId}
            <div class="instance-row {isActive ? 'active' : ''}">
              <button class="instance-name-btn" onclick={() => switchJavaAccount(account)} disabled={isActive}>
                {#if isActive}<svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M8 12l3 3 5-6"/></svg>{:else}<svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/></svg>{/if}
                <span class="truncate" title={account.Username || account.Gamertag || account.Id}>{account.Username || account.Gamertag || account.Id}</span>
              </button>
              <button
                class="instance-icon-btn"
                onclick={() => removeJavaAccount(account)}
                data-tooltip={t('tt.remove', settings.Language)} aria-label={t('tt.removeAccount', settings.Language)}
              ><svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/></svg></button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {/if}

  {#if categoryVisible('storage') && !q()}
    <div class="settings-section">
      <span class="settings-group-label">Storage</span>
      <DataFolderSection />
    </div>
  {/if}
  {#if categoryVisible('general')}
    <div class="settings-section">
      {#if sectionVisible(['Show recently launched', 'recent history'], ['Minimize to tray', 'tray minimize system'], ['Clear recent history', 'clear history recent'])}
        <span class="panel-section-label">{t('settings.section.qualityOfLife', settings.Language)}</span>
      {/if}


      {#if !q()}<span class="settings-group-label">Launcher &amp; tray</span>{/if}
      <div
        class="setting-row clickable {hidden('Show recently launched','recent history') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('ShowRecentlyLaunched', !settings.ShowRecentlyLaunched)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('ShowRecentlyLaunched', !settings.ShowRecentlyLaunched) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.showRecentlyLaunched', settings.Language)}</span>
          <span class="setting-hint">{t('x.quickAccessChipsOnTheHomeScreen', settings.Language)}</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.ShowRecentlyLaunched} onChanged={() => update('ShowRecentlyLaunched', !settings.ShowRecentlyLaunched)} />
        </span>
      </div>

      <div
        class="setting-row clickable {hidden('Show launch console', 'console log launch window java bedrock output stdout') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('ShowLaunchConsole', !settings.ShowLaunchConsole)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('ShowLaunchConsole', !settings.ShowLaunchConsole) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.showLaunchConsole', settings.Language)}</span>
          <span class="setting-hint">Pops a window with live game output (Java) or launcher events (Bedrock) on every launch</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.ShowLaunchConsole} onChanged={() => update('ShowLaunchConsole', !settings.ShowLaunchConsole)} />
        </span>
      </div>

      <div
        class="setting-row clickable {hidden('Collapse instance groups', 'library instances folders collapse expand sections') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('CollapseInstanceGroups', !settings.CollapseInstanceGroups)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('CollapseInstanceGroups', !settings.CollapseInstanceGroups) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.collapseInstanceGroups', settings.Language)}</span>
          <span class="setting-hint">Start each folder section collapsed when you open Instances (pinned instances always stay visible)</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.CollapseInstanceGroups} onChanged={() => update('CollapseInstanceGroups', !settings.CollapseInstanceGroups)} />
        </span>
      </div>

      <div
        class="setting-row clickable {hidden('Minimize to tray', 'tray minimize system') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('MinimizeToTray', !settings.MinimizeToTray)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('MinimizeToTray', !settings.MinimizeToTray) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.minimizeToTray', settings.Language)}</span>
          <span class="setting-hint">{t('x.minimizeButtonSendsToSystemTray', settings.Language)}</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.MinimizeToTray} onChanged={() => update('MinimizeToTray', !settings.MinimizeToTray)} />
        </span>
      </div>

    </div>
    {/if}
    {#if categoryVisible('downloads')}
    <div class="settings-section">
      {#if !q()}<span class="settings-group-label">Downloads &amp; alerts</span>{/if}
      <div class="setting-row {hidden('Concurrent downloads','download concurrency parallel limit') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.concurrentDownloads', settings.Language)}</span>
          <span class="setting-hint">Max downloads running at once — takes effect next launch</span>
        </div>
        <select
          class="setting-select"
          value={settings.MaxConcurrentDownloads}
          onchange={(e) => update('MaxConcurrentDownloads', Number(e.currentTarget.value))}
        >
          <option value={1}>1</option>
          <option value={2}>2</option>
          <option value={4}>4</option>
          <option value={8}>8</option>
        </select>
      </div>

      <div
        class="setting-row clickable {hidden('Desktop notifications', 'desktop system os notification toast') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('DesktopNotificationsEnabled', !settings.DesktopNotificationsEnabled)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('DesktopNotificationsEnabled', !settings.DesktopNotificationsEnabled) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.desktopNotifications', settings.Language)}</span>
          <span class="setting-hint">System notifications for things like finished downloads while the window isn't focused</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.DesktopNotificationsEnabled} onChanged={() => update('DesktopNotificationsEnabled', !settings.DesktopNotificationsEnabled)} />
        </span>
      </div>

      <div class="setting-row {hidden('Mute notification categories', 'mute notifications toast category downloads updates social') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.muteNotificationCategories', settings.Language)}</span>
          <span class="setting-hint">Stop these from being recorded in the notification bell / toast history</span>
        </div>
        <div class="checkbox-group">
          {#each ['downloads', 'updates', 'social'] as cat (cat)}
            <label class="checkbox-item">
              <input
                type="checkbox"
                checked={settings.MutedNotificationCategories.includes(cat)}
                onchange={(e) => {
                  const next = e.currentTarget.checked
                    ? [...settings.MutedNotificationCategories, cat]
                    : settings.MutedNotificationCategories.filter((c) => c !== cat)
                  update('MutedNotificationCategories', next)
                }}
              />
              {cat[0].toUpperCase() + cat.slice(1)}
            </label>
          {/each}
        </div>
      </div>

      <div class="setting-row {hidden('Auto-clear finished downloads', 'downloads cleanup auto clear') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.autoClearFinishedDownloads', settings.Language)}</span>
          <span class="setting-hint">Removes completed/failed entries from the Downloads panel automatically</span>
        </div>
        <select
          class="setting-select"
          value={settings.AutoClearDownloadsAfterDays}
          onchange={(e) => update('AutoClearDownloadsAfterDays', Number(e.currentTarget.value))}
        >
          <option value={0}>{t('x.never', settings.Language)}</option>
          <option value={1}>{t('x.after1Day', settings.Language)}</option>
          <option value={7}>{t('x.after7Days', settings.Language)}</option>
          <option value={30}>{t('x.after30Days', settings.Language)}</option>
        </select>
      </div>

    </div>
    {/if}
    {#if categoryVisible('storage')}
    <div class="settings-section">
      <div class="setting-row {hidden('Clear recent history', 'clear history recent') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.clearRecentHistory', settings.Language)}</span>
          <span class="setting-hint">{settings.RecentlyLaunched.length} item(s)</span>
        </div>
        <button class="btn-sm" onclick={clearRecentHistory} onmousedown={(e) => e.stopPropagation()}>
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/></svg> Clear
        </button>
      </div>
    </div>
    {/if}

    {#if categoryVisible('updates')}
    <div class="settings-section">
      {#if sectionVisible(['Check for updates on startup', 'update auto check startup'], ['Check for updates now', 'update manual check'])}
        <span class="panel-section-label">{t('settings.section.updates', settings.Language)}</span>
      {/if}

      <div
        class="setting-row clickable {hidden('Check for updates on startup', 'update auto check startup') ? 'hidden-by-search' : ''}"
        role="button"
        tabindex="0"
        onclick={() => update('CheckUpdatesOnStartup', !settings.CheckUpdatesOnStartup)}
        onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') update('CheckUpdatesOnStartup', !settings.CheckUpdatesOnStartup) }}
      >
        <div class="setting-meta">
          <span class="setting-label">{t('x.checkForUpdatesOnStartup', settings.Language)}</span>
          <span class="setting-hint">Master switch. Off stops every automatic check and update below.</span>
        </div>
        <span role="presentation" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.stopPropagation()}>
          <Toggle on={settings.CheckUpdatesOnStartup} onChanged={() => update('CheckUpdatesOnStartup', !settings.CheckUpdatesOnStartup)} />
        </span>
      </div>

      <div class="setting-row {hidden('Update the launcher automatically', 'launcher auto update download') ? 'hidden-by-search' : ''}" class:is-disabled={!settings.CheckUpdatesOnStartup}>
        <div class="setting-meta">
          <span class="setting-label">Update the launcher automatically</span>
          <span class="setting-hint">Installs a new launcher version when it starts (a few seconds to cancel). While running it only downloads, then asks you to restart</span>
        </div>
        <Toggle on={settings.AutoUpdateLauncher && settings.CheckUpdatesOnStartup} onChanged={() => settings.CheckUpdatesOnStartup && update('AutoUpdateLauncher', !settings.AutoUpdateLauncher)} />
      </div>

      <div class="setting-row {hidden('Keep clients up to date', 'clients auto update flarial oderso levilamina') ? 'hidden-by-search' : ''}" class:is-disabled={!settings.CheckUpdatesOnStartup}>
        <div class="setting-meta">
          <span class="setting-label">Keep clients up to date</span>
          <span class="setting-hint">Flarial, OderSo, LeviLamina and web clients update on startup and before they launch</span>
        </div>
        <Toggle on={settings.AutoUpdateClients && settings.CheckUpdatesOnStartup} onChanged={() => settings.CheckUpdatesOnStartup && update('AutoUpdateClients', !settings.AutoUpdateClients)} />
      </div>

      <div class="setting-row {hidden('Keep Horizon up to date', 'horizon auto update nightly') ? 'hidden-by-search' : ''}" class:is-disabled={!settings.CheckUpdatesOnStartup}>
        <div class="setting-meta">
          <span class="setting-label">Keep Horizon up to date</span>
          <span class="setting-hint">Installs the newest Horizon nightly on startup and every 30 minutes. Native mods are not rebuilt; rebuild them in Horizon &gt; Mods</span>
        </div>
        <Toggle on={settings.AutoUpdateHorizon && settings.CheckUpdatesOnStartup} onChanged={() => settings.CheckUpdatesOnStartup && update('AutoUpdateHorizon', !settings.AutoUpdateHorizon)} />
      </div>

      <div class="setting-row {hidden('Update mods before launching', 'mods auto update modrinth') ? 'hidden-by-search' : ''}" class:is-disabled={!settings.CheckUpdatesOnStartup}>
        <div class="setting-meta">
          <span class="setting-label">Update mods before launching</span>
          <span class="setting-hint">Installs newer compatible mod versions when an instance starts</span>
        </div>
        <Toggle on={settings.AutoUpdateMods && settings.CheckUpdatesOnStartup} onChanged={() => settings.CheckUpdatesOnStartup && update('AutoUpdateMods', !settings.AutoUpdateMods)} />
      </div>

      <div class="setting-row {hidden('Check for updates now', 'update manual check') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.checkForUpdatesNow', settings.Language)}</span>
          <span class="setting-hint">{checkingUpdates ? 'Checking...' : lastUpdateCheckLabel}</span>
        </div>
        <button
          class="btn-sm"
          onclick={manualUpdateCheck}
          onmousedown={(e) => e.stopPropagation()}
          disabled={checkingUpdates}
        >
          {#if checkingUpdates}
            <span class="spinner spinner-sm"></span>
          {:else}
            <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12a8 8 0 1 0 2.3-5.6M4 4v4h4"/></svg>
          {/if}
          Check
        </button>
      </div>
    </div>
    {/if}

    {#if categoryVisible('storage')}
    <div class="settings-section">
      {#if sectionVisible(['Open launcher folder', 'launcher folder downloads location'], ['Open Minecraft folder', 'minecraft com mojang folder'])}
        <span class="panel-section-label">{t('settings.section.folders', settings.Language)}</span>
      {/if}

      <div class="setting-row {hidden('Open launcher folder', 'launcher folder downloads location') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.launcherFolder', settings.Language)}</span>
          <span class="setting-hint">{t('x.settingsDownloadedClientsAndDllsLiveHere', settings.Language)}</span>
        </div>
        <button class="btn-sm" onclick={openLauncherFolder} onmousedown={(e) => e.stopPropagation()}>
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v1H3zM3 10h18l-2 9H5z"/></svg> Open
        </button>
      </div>

      <div class="setting-row {hidden('Open Minecraft folder', 'minecraft com mojang folder') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">Minecraft data folder</span>
          <span class="setting-hint">com.mojang — resource packs, worlds, behaviour packs</span>
        </div>
        <button class="btn-sm" onclick={openMinecraftDataFolder} onmousedown={(e) => e.stopPropagation()}>
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9zM12 12l8-4.5M12 12v9M12 12L4 7.5"/></svg> Open
        </button>
      </div>
    </div>
    {/if}

    {#if categoryVisible('downloads')}
    <div class="settings-section">
      {#if sectionVisible(['CurseForge API key', 'curseforge api key addons'])}
        <span class="panel-section-label">{t('settings.section.curseforge', settings.Language)}</span>
      {/if}

      <div class="setting-row {hidden('CurseForge API key', 'curseforge api key addons') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">CurseForge API key</span>
          <span class="setting-hint">
            {#if settings.CurseForgeApiKey.trim()}
              <span class="key-status"><svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M8 12l3 3 5-6"/></svg> Custom key set</span>
            {:else}
              Required for Addons tab — get one free from CurseForge
            {/if}
          </span>
        </div>
        <div class="setting-control-tight">
          <input
            class="setting-input setting-input-key"
            type="password"
            value={settings.CurseForgeApiKey}
            placeholder={t('ph.pasteApiKey', settings.Language)}
            onchange={(e) => update('CurseForgeApiKey', (e.currentTarget as HTMLInputElement).value)}
            onclick={(e) => e.stopPropagation()}
            onkeydown={(e) => e.stopPropagation()}
          />
          <a
            class="btn-sm"
            href="https://console.curseforge.com/"
            target="_blank"
            rel="noreferrer"
            data-tooltip={t('tt.getApiKey', settings.Language)}
            aria-label={t('tt.getApiKey', settings.Language)}
            onmousedown={(e) => e.stopPropagation()}
          >
            <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/></svg>
          </a>
        </div>
      </div>
    </div>
    {/if}

    {#if categoryVisible('general')}
    <div class="settings-section">
      {#if sectionVisible(['Gemini API key', 'gemini google ai crash explain assistant'])}
        <span class="panel-section-label">{t('settings.section.ai', settings.Language)}</span>
      {/if}

      <div class="setting-row {hidden('Gemini API key', 'gemini google ai crash explain assistant') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.geminiApiKey', settings.Language)}</span>
          <span class="setting-hint">
            {#if settings.GeminiApiKey.trim()}
              <span class="key-status"><svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M8 12l3 3 5-6"/></svg> Custom key set</span>
            {:else}
              Optional — enables "Explain with AI" on crash logs. Your own key, used directly from your machine.
            {/if}
          </span>
        </div>
        <div class="setting-control-tight">
          <input
            class="setting-input setting-input-key"
            type="password"
            value={settings.GeminiApiKey}
            placeholder={t('ph.pasteApiKey', settings.Language)}
            onchange={(e) => update('GeminiApiKey', (e.currentTarget as HTMLInputElement).value)}
            onclick={(e) => e.stopPropagation()}
            onkeydown={(e) => e.stopPropagation()}
          />
          <a
            class="btn-sm"
            href="https://aistudio.google.com/app/apikey"
            target="_blank"
            rel="noreferrer"
            data-tooltip={t('tt.getApiKey', settings.Language)}
            aria-label={t('tt.getApiKey', settings.Language)}
            onmousedown={(e) => e.stopPropagation()}
          >
            <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/></svg>
          </a>
        </div>
      </div>
    </div>
    {/if}

    {#if categoryVisible('storage')}
    <div class="settings-section">
      {#if sectionVisible(['Diagnostics', 'diagnostics disk space crash startup'], ['Copy settings summary', 'copy diagnostic summary support troubleshooting clipboard'])}
        <span class="panel-section-label">{t('settings.section.diagnostics', settings.Language)}</span>
      {/if}

      <div class="setting-row {hidden('Diagnostics', 'diagnostics disk space crash startup') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.launcherStatus', settings.Language)}</span>
          <span class="setting-hint">
            {#if diagnostics}
              {diagnostics.diskFreeLabel} free on {diagnostics.diskName} · Last update check: {settings.LastUpdateCheck ? formatRelativeTime(settings.LastUpdateCheck) : 'never'}
              {#if diagnostics.lastCrash}· Last crash: {diagnostics.lastCrash}{/if}
            {:else if diagnosticsFailed}
              <span class="status-error"><svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 8v5M12 16v.01"/></svg> Could not load diagnostics</span>
            {:else}
              Loading…
            {/if}
          </span>
        </div>
        <button class="btn-sm" onclick={loadDiagnostics} onmousedown={(e) => e.stopPropagation()}>
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12a8 8 0 1 0 2.3-5.6M4 4v4h4"/></svg> {t('common.refresh', settings.Language)}
        </button>
      </div>

      <div class="setting-row {hidden('Copy settings summary', 'copy diagnostic summary support troubleshooting clipboard') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.copySettingsSummary', settings.Language)}</span>
          <span class="setting-hint">Copies a short plain-text snapshot of your settings — handy to paste into a bug report</span>
        </div>
        <button class="btn-sm" onclick={copySettingsSummary} onmousedown={(e) => e.stopPropagation()}>
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 4h6v3H9zM8 5H6v16h12V5h-2M9 12h6M9 16h6"/></svg> {t('common.copy', settings.Language)}
        </button>
      </div>
    </div>
    {/if}

    {#if categoryVisible('storage')}
    <div class="settings-section">
      {#if sectionVisible(['Export settings', 'export backup settings save'], ['Import settings', 'import restore settings load'], ['Reset settings', 'reset default factory settings'])}
        <span class="panel-section-label">{t('settings.section.backup', settings.Language)}</span>
      {/if}

      <div class="setting-row {hidden('Export settings', 'export backup settings save') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.exportSettings', settings.Language)}</span>
          <span class="setting-hint">{t('x.saveYourSettingsAsAJsonBackup', settings.Language)}</span>
        </div>
        <button class="btn-sm" onclick={exportSettings} onmousedown={(e) => e.stopPropagation()} disabled={exporting || isBusy('settings-export')}>
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 3H6v18h12V7zM14 3v4h4M12 11v6m-3-3 3 3 3-3"/></svg> {t('common.export', settings.Language)}
        </button>
      </div>

      <div class="setting-row {hidden('Import settings', 'import restore settings load') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.importSettings', settings.Language)}</span>
          <span class="setting-hint">{t('x.restoreFromAPreviouslyExportedJson', settings.Language)}</span>
        </div>
        <button class="btn-sm" onclick={importSettings} onmousedown={(e) => e.stopPropagation()} disabled={importing || isBusy('settings-import')}>
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 3H6v18h12V7zM14 3v4h4M12 17v-6m-3 3 3-3 3 3"/></svg> {t('common.import', settings.Language)}
        </button>
      </div>

      <div class="setting-row {hidden('Config profiles', 'config profiles presets streaming setup save load switch') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.saveCurrentSettingsAsAProfile', settings.Language)}</span>
          <span class="setting-hint">Named presets you can switch between (e.g. "Streaming", "Solo play")</span>
        </div>
        <div class="setting-control-tight">
          <input
            class="modal-input setting-input-md"
            placeholder={t('ph.profileName', settings.Language)}
            bind:value={newProfileName}
            onkeydown={(e) => { e.stopPropagation(); if (e.key === 'Enter') saveProfile() }}
          />
          <button class="btn-sm" onclick={saveProfile} onmousedown={(e) => e.stopPropagation()} disabled={!newProfileName.trim() || isBusy('settings-profile-save')}>
            <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 3h11l3 3v15H5zM8 3v5h7V3M8 21v-7h8v7"/></svg> {t('common.save', settings.Language)}
          </button>
        </div>
      </div>

      {#if profiles.length > 0}
        <div class="setting-row setting-stack">
          {#each profiles as p (p.path)}
            <div class="setting-control">
              <span class="setting-label setting-label-grow truncate">{p.name}</span>
              <button class="btn-sm" onclick={() => loadProfile(p)} disabled={isBusy('settings-profile-load')} onmousedown={(e) => e.stopPropagation()}>
                <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v4h-4"/></svg> Load
              </button>
              <button class="btn-sm btn-danger" onclick={() => deleteProfile(p)} onmousedown={(e) => e.stopPropagation()} aria-label="Delete profile {p.name}" data-tooltip="Delete profile">
                <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/></svg>
              </button>
            </div>
          {/each}
        </div>
      {/if}

      {#if canUndoSettings}
        <div class="setting-row {hidden('Undo last change', 'undo revert last settings change') ? 'hidden-by-search' : ''}">
          <div class="setting-meta">
            <span class="setting-label">{t('x.undoLastChange', settings.Language)}</span>
            <span class="setting-hint">{t('x.restoresSettingsToJustBeforeYourMostRece', settings.Language)}</span>
          </div>
          <button class="btn-sm" onclick={onUndoLastChange} onmousedown={(e) => e.stopPropagation()}>
            <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12a8 8 0 1 0 2.3-5.6M4 4v4h4"/></svg> Undo
          </button>
        </div>
      {/if}

      {#if sectionVisible(['Reset settings', 'reset default factory settings'], ['Delete all data', 'wipe factory reset uninstall data folder'])}
        <div class="danger-zone">
          <span class="danger-zone-label">Danger zone</span>
          <div class="setting-row {hidden('Reset settings', 'reset default factory settings') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.resetToDefaults', settings.Language)}</span>
          <span class="setting-hint">Clears all preferences — does not delete clients</span>
        </div>
        {#if resetConfirmOpen}
          <div class="setting-control-tight">
            <button
              class="btn-sm btn-danger"
              onclick={doReset}
              onmousedown={(e) => e.stopPropagation()}
              disabled={resetting}
            >
              <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg> Confirm
            </button>
            <button class="btn-sm" onclick={() => (resetConfirmOpen = false)} onmousedown={(e) => e.stopPropagation()}>
              Cancel
            </button>
          </div>
        {:else}
          <button
            class="btn-sm btn-danger"
            onclick={() => (resetConfirmOpen = true)}
            onmousedown={(e) => e.stopPropagation()}
          >
            <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12a8 8 0 1 0 2.3-5.6M4 4v4h4"/></svg> {t('common.reset', settings.Language)}
          </button>
        {/if}
      </div>

      <div class="setting-row {hidden('Delete all data', 'wipe factory reset uninstall data folder') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.deleteAllData', settings.Language)}</span>
          <span class="setting-hint">Wipes the entire Glacier Launcher data folder — settings, instances, backups, clients, everything. Cannot be undone.</span>
        </div>
        {#if deleteAllConfirmOpen}
          <div class="setting-control-tight">
            <button
              class="btn-sm btn-danger"
              onclick={doDeleteAllData}
              onmousedown={(e) => e.stopPropagation()}
              disabled={deletingAllData}
            >
              {#if deletingAllData}<span class="spinner spinner-sm"></span>{:else}<svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg>{/if} Confirm delete everything
            </button>
            <button class="btn-sm" onclick={() => (deleteAllConfirmOpen = false)} onmousedown={(e) => e.stopPropagation()} disabled={deletingAllData}>
              Cancel
            </button>
          </div>
        {:else}
          <button
            class="btn-sm btn-danger"
            onclick={() => (deleteAllConfirmOpen = true)}
            onmousedown={(e) => e.stopPropagation()}
          >
            <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/></svg> Delete everything
          </button>
        {/if}
      </div>

        </div>
      {/if}

      {#if actionMessage}
        <div class="setting-row"><span class="setting-hint">{actionMessage}</span></div>
      {/if}
    </div>
    {/if}

    {#if categoryVisible('about')}
    <div class="settings-section">
      {#if sectionVisible(['Keyboard shortcuts', 'shortcuts keyboard help'], ['Credits', 'credits about launcher'])}
        <span class="panel-section-label">{t('settings.section.about', settings.Language)}</span>
      {/if}

      <div class="setting-row {hidden('Keyboard shortcuts', 'shortcuts keyboard help') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.keyboardShortcuts', settings.Language)}</span>
          <span class="setting-hint">Ctrl+1/2/3/4/5 panels · Ctrl+, settings · Ctrl+Tab cycle · Esc close — the three below can be rebound</span>
        </div>
        <div class="kbs"><kbd>?</kbd></div>
      </div>

      {#each REBINDABLE_SHORTCUTS as { action, label, defaultCombo } (action)}
        <div class="setting-row {hidden(label, 'shortcut rebind keybind ' + action) ? 'hidden-by-search' : ''}">
          <div class="setting-meta">
            <span class="setting-label">{label}</span>
            <span class="setting-hint">
              {#if capturingShortcut === action}
                Press a key… (Esc to cancel)
              {:else}
                Click to rebind
              {/if}
            </span>
          </div>
          <div class="setting-control-tight">
            <button
              type="button"
              class="kbs-rebind-btn {capturingShortcut === action ? 'capturing' : ''}"
              onclick={() => startCaptureShortcut(action)}
              onkeydown={(e) => { if (capturingShortcut === action) captureShortcutKeydown(e, action) }}
              onmousedown={(e) => e.stopPropagation()}
            >
              <kbd>{capturingShortcut === action ? 'Press key…' : comboLabel(shortcutFor(action, defaultCombo))}</kbd>
            </button>
            {#if shortcutFor(action, defaultCombo) !== defaultCombo}
              <button
                type="button"
                class="btn-sm"
                onclick={() => resetShortcut(action)}
                onmousedown={(e) => e.stopPropagation()}
                data-tooltip={t('tt.resetDefault', settings.Language)}
                aria-label={t('tt.resetDefault', settings.Language)}
              >
                <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12a8 8 0 1 0 2.3-5.6M4 4v4h4"/></svg>
              </button>
            {/if}
          </div>
        </div>
      {/each}

      <div class="setting-row {hidden('Global quick-launch hotkey', 'global hotkey quick launch shortcut system-wide') ? 'hidden-by-search' : ''}">
        <div class="setting-meta">
          <span class="setting-label">{t('x.globalQuickLaunchHotkey', settings.Language)}</span>
          <span class="setting-hint">
            {#if capturingQuickLaunchHotkey}
              Press a combo with a modifier… (Esc to cancel)
            {:else if quickLaunchHotkeyError}
              <span class="error-text">{quickLaunchHotkeyError}</span>
            {:else}
              Works even when the launcher isn't focused/is minimized
            {/if}
          </span>
        </div>
        <div class="setting-control-tight">
          <button
            type="button"
            class="kbs-rebind-btn {capturingQuickLaunchHotkey ? 'capturing' : ''}"
            onclick={() => (capturingQuickLaunchHotkey = true)}
            onkeydown={(e) => { if (capturingQuickLaunchHotkey) captureQuickLaunchHotkey(e) }}
            onmousedown={(e) => e.stopPropagation()}
          >
            <kbd>{capturingQuickLaunchHotkey ? 'Press combo…' : quickLaunchHotkeyLabel()}</kbd>
          </button>
          {#if settings.QuickLaunchHotkey}
            <button
              type="button"
              class="btn-sm"
              onclick={clearQuickLaunchHotkey}
              onmousedown={(e) => e.stopPropagation()}
              data-tooltip="Clear hotkey"
              aria-label="Clear hotkey"
            >
              <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
            </button>
          {/if}
        </div>
      </div>

      <div class="setting-row {hidden('Credits', 'credits about launcher') ? 'hidden-by-search' : ''}">
        <span class="setting-label">{t('nav.credits', settings.Language)}</span>
        <button class="btn-sm" onclick={() => onNavigate('credits')} onmousedown={(e) => e.stopPropagation()}>
          <svg class="set-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20s-7-4.5-7-10a4 4 0 0 1 7-2.5A4 4 0 0 1 19 10c0 5.5-7 10-7 10z"/></svg> View
        </button>
      </div>
    </div>
    {/if}

    </div>
  </div>
</div>

<style>
  .lk-themes { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 12px; }
  .lk-theme { padding: 8px 8px 12px; border-radius: 16px; background: var(--bg-panel); border: 1.5px solid var(--line); color: var(--text); text-align: left; font: 600 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer; display: flex; flex-direction: column; gap: 8px; }
  .lk-theme.on { background: var(--accent-bg); border-color: var(--accent); }
  .lk-prev { height: 80px; border-radius: 10px; overflow: hidden; display: flex; gap: 6px; padding: 8px; box-sizing: border-box; }
  .lk-prev-rail { width: 10px; border-radius: 4px; }
  .lk-prev-body { flex: 1; display: flex; flex-direction: column; gap: 5px; }
  .lk-prev-body > span { height: 6px; border-radius: 3px; }
  .lk-prev-body > .lk-prev-acc { margin-top: auto; height: 10px; width: 40%; border-radius: 4px; }
  .lk-theme-label { padding: 0 4px; display: flex; align-items: center; }
  .lk-check { margin-left: auto; width: 18px; height: 18px; border-radius: 999px; color: var(--on-accent); display: grid; place-items: center; }
  .lk-pair { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  .lk-card { border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); padding: 16px; display: flex; flex-direction: column; gap: 12px; }
  .lk-card strong { font-size: 14px; font-weight: 600; }
  .lk-card-top { display: flex; align-items: center; }
  .lk-card-top span { margin-left: auto; color: var(--text-dim); font-size: 12px; }
  .lk-swatches { display: flex; flex-wrap: wrap; gap: 8px; }
  .lk-sw { width: 32px; height: 32px; border-radius: 999px; border: 2px solid transparent; cursor: pointer; }
  .lk-sw.on { border-color: var(--text); }
  .lk-seg { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 4px; padding: 4px; border-radius: 14px; background: var(--bg-inset); }
  .lk-seg button { height: 32px; border-radius: 10px; border: 0; background: transparent; color: var(--text-muted); font: 600 12px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer; }
  .lk-seg button.on { background: var(--accent); color: var(--on-accent); }
  @container (max-width: 640px) { .lk-themes { grid-template-columns: repeat(2, minmax(0, 1fr)); } .lk-pair { grid-template-columns: minmax(0, 1fr); } }
  /* Settings content column: the board's scrolling card stack. The 232px
     section list beside it is drawn by revamp.css; here we only lay out a
     44px filter field, 12px section headings, and 16px-radius cards. */
  .set-content {
    container-type: inline-size;
  }
  .settings-layout { grid-template-columns: 255px minmax(0, 1fr) !important; }
  .settings-layout .settings-nav-rail.set-rail {
    width: auto !important;
    border-right: 1px solid var(--line-strong) !important;
    box-sizing: border-box;
    padding: 20px 12px !important;
    gap: 2px;
  }
  .settings-search-wrap {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    box-sizing: border-box;
    width: calc(100% - 56px);
    max-width: none;
    height: 44px;
    margin: 12px 28px 4px;
    padding: 0 14px;
    flex-shrink: 0;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    border-radius: 10px;
  }
  .settings-search-wrap > .set-ico {
    color: var(--text-dim);
  }
  .settings-search-wrap .panel-search-input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 92px 0 0;
    background: transparent;
    border: 0;
    border-radius: 0;
    box-shadow: none;
    font-size: 13px;
  }
  .settings-search-wrap .panel-search-input:focus {
    background: transparent;
    border: 0;
    box-shadow: none;
  }
  .settings-search-wrap:focus-within {
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .settings-search-wrap .panel-search-count {
    right: 40px;
    font-size: 11px;
    color: var(--text-dim);
  }
  .settings-search-wrap .panel-search-clear {
    right: 6px;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    background: var(--bg-item);
  }
  .settings-search-wrap .panel-search-clear:hover {
    background: var(--accent);
    color: var(--on-accent);
  }
  .settings-body {
    padding: 12px 28px 28px;
    gap: 16px;
  }
  .set-content :global(.settings-section) {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    grid-template-columns: none;
    /* Cards are made of consecutive rows: no gap inside a section, the
       headings and card radii do the grouping. */
    gap: 0;
    max-width: none;
    width: 100%;
    margin: 0;
    padding: 0;
    background: none;
    border: none;
    border-radius: 0;
    box-sizing: border-box;
  }
  .set-content :global(.settings-section > *) {
    width: 100%;
    min-width: 0;
  }
  .set-content :global(.settings-section > :not(.setting-row):not(.settings-group-label)) {
    margin-bottom: 8px;
  }
  .set-content :global(.settings-section > .panel-section-label) {
    margin: 4px 0 16px;
    padding: 0;
    font-size: 12px;
    font-weight: 600;
    line-height: 1.4;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text-dim);
  }
  .set-content :global(.settings-section > .first-label) {
    margin-top: 2px;
  }
  .set-content :global(.settings-group-label) {
    display: block;
    margin: 16px 0 8px;
    padding: 0 2px;
    font-size: 12px;
    font-weight: 600;
    line-height: 1.4;
    color: var(--text-dim);
  }
  /* One row per setting: 13px/600 title, 12px dim hint, trailing control.
     Consecutive rows read as a single 16px card with 1px hairlines between
     them (the shared .setting-row surface from revamp.css, regrouped). */
  .set-content :global(.setting-row) {
    position: relative;
    flex-wrap: wrap;
    justify-content: space-between;
    box-sizing: border-box;
    min-height: 56px;
    padding: 12px 16px;
    gap: 12px 16px;
    border: 1px solid var(--line);
    border-radius: 16px;
    box-shadow: none;
    background: var(--bg-panel);
    transition: background-color 120ms ease;
  }
  .set-content :global(.setting-row:hover) {
    background: var(--bg-item-hover);
  }
  .set-content :global(.setting-row + .setting-row) {
    margin-top: -1px;
    border-top-color: var(--line-strong);
    border-top-left-radius: 0;
    border-top-right-radius: 0;
  }
  .set-content :global(.setting-row:has(+ .setting-row)) {
    border-bottom-color: var(--line-strong);
    border-bottom-left-radius: 0;
    border-bottom-right-radius: 0;
  }
  .set-content :global(.setting-meta) {
    flex: 1 1 0;
    min-width: 0;
  }
  .set-content :global(.setting-row > .setting-label) {
    flex: 1 1 0;
    min-width: 0;
  }
  .set-content :global(.setting-label) {
    font-size: 14px;
    font-weight: 600;
    line-height: 1.3;
    color: var(--text);
  }
  .set-content :global(.setting-hint) {
    display: block;
    margin-top: 2px;
    max-width: 65ch;
    font-size: 12px;
    line-height: 1.45;
    text-wrap: pretty;
    color: var(--text-dim);
  }
  .set-content :global(.setting-row > :not(.setting-meta):not(.setting-label)) {
    flex-shrink: 0;
    max-width: 100%;
  }
  @container (max-width: 560px) {
    .set-content :global(.setting-row) {
      row-gap: 8px;
    }
    .set-content :global(.setting-meta) {
      flex: 1 1 100%;
    }
  }
  .danger-zone {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    gap: 0;
    margin-top: 8px;
    padding-top: 12px;
    border-top: 1px solid color-mix(in srgb, var(--red) 30%, transparent);
  }
  .danger-zone-label {
    margin: 0 2px 8px;
    font-size: 12px;
    line-height: 1.3;
    font-weight: 600;
    color: var(--red);
  }
  .setting-row.setting-stack {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }
  /* Controls share one right-aligned column; text takes the remaining width. */
  .setting-control,
  .setting-control-tight {
    display: flex;
    align-items: center;
    flex-shrink: 0;
    margin-left: auto;
  }
  .setting-control {
    gap: 8px;
  }
  .setting-control-tight {
    gap: 8px;
  }
  .setting-split {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
  }
  .setting-label-grow {
    flex: 1;
    min-width: 0;
  }
  .setting-muted {
    color: var(--text-dim);
    opacity: 0.7;
  }
  .setting-intro {
    margin: 0;
    padding: 0 2px;
    max-width: 65ch;
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-dim);
    text-wrap: pretty;
  }
  .first-label {
    margin-top: 0;
  }
  .settings-advanced-toggle {
    display: flex;
    grid-column: 1 / -1;
    align-items: center;
    gap: 8px;
    width: 100%;
    margin: 12px 0 8px;
    min-height: 32px;
    padding: 0 2px;
    background: none;
    border: none;
    color: var(--text-dim);
    font-size: 12px;
    font-weight: 600;
    line-height: 1.4;
    cursor: pointer;
    transition: color var(--dur-fast, 120ms) ease-out, transform var(--dur-fast, 120ms) ease-out;
  }
  .settings-advanced-toggle:hover {
    color: var(--text);
  }
  .settings-advanced-toggle:active {
    transform: scale(0.97);
  }
  .settings-advanced-toggle:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .settings-advanced-toggle i {
    width: 12px;
    font-size: 12px;
  }
  .slider-value {
    min-width: 44px;
    font-size: 12px;
    color: var(--text-dim);
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  /* Fields: 36px high, radius 10, var(--bg-panel) with a .08 ring; focus is the
     accent at 55% plus a 3px accent glow, exactly as on the board. */
  .set-content :global(input.setting-input),
  .set-content :global(.setting-select),
  .set-content :global(.modal-input) {
    box-sizing: border-box;
    height: 36px;
    min-height: 36px;
    padding: 0 12px;
    background-color: var(--bg-panel);
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    color: var(--text);
    font-size: 13px;
  }
  .set-content :global(.setting-select) {
    padding: 0 28px 0 12px;
    font-weight: 600;
  }
  .set-content :global(input.setting-input:focus),
  .set-content :global(.setting-select:focus),
  .set-content :global(.modal-input:focus) {
    outline: none;
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .set-content :global(textarea.setting-input) {
    box-sizing: border-box;
    padding: 10px 12px;
    background-color: var(--bg-panel);
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    color: var(--text);
    font-size: 13px;
  }
  .setting-input-xs {
    width: 130px;
  }
  .setting-input-sm {
    width: 70px;
    font-variant-numeric: tabular-nums;
  }
  .setting-input-md {
    width: 150px;
  }
  .setting-input-key {
    width: 160px;
  }
  .checkbox-group {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
  }
  .checkbox-item {
    display: flex;
    align-items: center;
    gap: 4px;
    min-height: 32px;
    font-size: 12px;
    line-height: 1.4;
    cursor: pointer;
  }
  .checkbox-item:has(input:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    border-radius: var(--r-sm);
  }
  /* Segmented controls: 4px-padded var(--bg-inset) track, 32px options, active fill
     is the one accent in that control. */
  .set-content :global(.seg-control) {
    display: inline-flex;
    gap: 4px;
    padding: 4px;
    border: 0;
    border-radius: 12px;
    background: var(--bg-rail);
    flex-shrink: 0;
  }
  .set-content :global(.seg-btn) {
    height: 32px;
    padding: 0 12px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 600;
    line-height: 1;
    white-space: nowrap;
  }
  .set-content :global(.seg-btn:hover) {
    background: var(--bg-item);
    color: var(--text);
  }
  .set-content :global(.seg-btn.active) {
    background: var(--accent);
    color: var(--on-accent);
  }
  .set-content :global(.cache-notice) {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 8px;
    padding: 12px 16px;
    border: 1px solid rgba(250, 166, 26, 0.22);
    border-radius: 16px;
    background: rgba(250, 166, 26, 0.08);
    color: #f0c674;
    font-size: 12px;
    line-height: 1.45;
  }
  /* Saved-account rows inside a card keep the smaller row surface. */
  .set-content :global(.instance-row) {
    margin-top: 8px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-left: 1px solid var(--line);
    border-radius: 10px;
    background: var(--bg-rail);
  }
  .set-content :global(.instance-row.active) {
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }
  .spinner-sm {
    width: 11px;
    height: 11px;
    border-width: 1.5px;
  }
  .nav-logo {
    width: 18px;
    height: 18px;
    object-fit: contain;
  }
  .xbox-icon {
    color: var(--green);
  }
  /* Accent swatches: 32px circles; selected = 2px white ring inside a 2px
     accent ring, so the chosen hex reads at a glance. */
  .color-swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    justify-content: flex-end;
    max-width: none;
    flex: 0 1 auto;
  }
  .color-swatch {
    width: 32px;
    height: 32px;
    margin: 2px;
    border-radius: 999px;
    background: var(--swatch);
    border: 2px solid transparent;
    cursor: pointer;
    box-shadow: none;
    transition: border-color 120ms ease;
  }
  .color-swatch:hover {
    border-color: color-mix(in srgb, var(--text) 50%, transparent);
  }
  .color-swatch.active {
    border-color: var(--text);
    box-shadow: 0 0 0 2px var(--accent);
  }
  .truncate {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  /* Status = colour + icon + word, on a tinted token fill. */
  .key-status,
  .status-ok,
  .status-muted,
  .status-error {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border-radius: var(--r-sm);
    font-size: 11px;
    line-height: 1.4;
    font-variant-numeric: tabular-nums;
    transition: background-color var(--dur-base, 180ms) ease-out, color var(--dur-base, 180ms) ease-out;
  }
  .key-status,
  .status-ok {
    color: var(--accent-hover);
    background: var(--accent-bg);
  }
  .status-ok {
    color: var(--green);
    background: var(--green-bg);
  }
  .status-muted {
    color: var(--text-dim);
  }
  .status-error {
    color: var(--red);
    background: var(--red-bg);
  }
  .danger-zone .setting-row {
    border: 1px solid color-mix(in srgb, var(--red) 22%, transparent);
  }
  .set-content :global(.setting-row.is-disabled) {
    opacity: 0.5;
  }
  .set-content :global(.settings-group-label) {
    text-wrap: balance;
  }
  /* The 232px section list: 40px flat rows, 10px radius, translucent accent
     fill for the active section and a dim count on the right. */
  .settings-layout .settings-nav-rail .settings-nav-btn {
    height: 40px;
    min-height: 40px;
    padding: 0 12px;
    border-radius: 10px;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 10px;
    background: transparent;
    color: var(--text-muted);
    font-size: 14px;
    font-weight: 400;
    text-align: left;
    box-shadow: none;
    transition: background-color 120ms ease, color 120ms ease;
  }
  .settings-layout .settings-nav-rail .settings-nav-btn:hover {
    background: var(--bg-item);
    color: var(--text);
  }
  .settings-layout .settings-nav-rail .settings-nav-btn.active {
    background: var(--bg-raised);
    color: var(--text);
    font-weight: 600;
  }
  .settings-layout .settings-nav-rail .settings-nav-btn-count {
    margin-left: auto;
    padding: 0;
    border-radius: 0;
    background: none;
    color: var(--text-dim);
    font-size: 11px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    flex-shrink: 0;
  }
  .settings-layout .settings-nav-rail .settings-nav-btn.active .settings-nav-btn-count {
    background: none;
    color: var(--text-dim);
  }
  /* Inline stroke icons (replaces the icon font), colored by the text role. */
  .set-ico {
    flex: none;
    display: inline-block;
    vertical-align: -3px;
    color: currentColor;
  }
  .settings-nav-btn .set-ico {
    color: var(--text-dim);
  }
  .settings-nav-btn.active .set-ico {
    color: var(--text);
  }
  @media (prefers-reduced-motion: reduce) {
    .settings-advanced-toggle,
    .key-status,
    .status-ok,
    .status-muted,
    .status-error {
      transition: none;
    }
    .settings-advanced-toggle:active {
      transform: none;
    }
  }
</style>
