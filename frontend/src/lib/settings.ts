// Hand-written mirror of the Rust `gl_settings::LauncherSettings` struct.
// TODO(Phase 0 follow-up): generate this via tauri-specta instead of
// hand-maintaining it once the command surface grows past a handful of
// commands.
export interface SavedServer {
  Name: string
  Address: string
  Port: number
  Icon: string
  IconColor: string
}

export interface JavaAccount {
  Id: string
  Username: string
  Uuid: string
  Gamertag: string
  Xuid: string
  GamerPictureUrl: string
  MinecraftAccessToken: string
  MinecraftAccessTokenExpiry: string
  MinecraftSkinUrl: string
  RefreshToken: string
  LastUsedAt: string
}

export interface LauncherSettings {
  Edition: string
  SelectedClient: string
  DiscordRichPresence: boolean
  DiscordPresenceMode: 'all' | 'game' | 'playing'
  DiscordShowVersion: boolean
  DiscordShowServer: boolean
  DiscordShowTime: boolean
  DiscordShowButton: boolean
  DiscordCustomText: string
  LastUsedVersion: string
  Username: string
  UserHandle: string
  CloseAfterLaunch: boolean
  AutoInject: boolean
  InjectionDelayMs: number

  AccentColor: string
  ThemePreset: string
  BlurIntensity: number
  BackgroundOpacity: number
  CustomBackgroundPath: string
  CompactMode: boolean
  AnimationsEnabled: boolean
  AnimationSpeed: number
  ActiveThemeId: string
  FontFamily: string
  UiScalePct: number
  BackgroundFit: string

  PanelSide: 'left' | 'right'
  PanelWidthPx: number

  WindowWidth: number
  WindowHeight: number
  RememberWindowSize: boolean
  MinimizeToTray: boolean
  TrayKeepRunningWhilePlaying: boolean
  AutoClearDownloadsAfterDays: number
  TooltipDelayMs: number
  MaxConcurrentDownloads: number
  MutedNotificationCategories: string[]
  DesktopNotificationsEnabled: boolean
  PinnedPanels: string[]
  QuickLaunchHotkey: string
  LastSeenChangelogVersion: string

  ShowRecentlyLaunched: boolean
  RecentlyLaunched: string[]

  TotalPlaytimeSeconds: number
  LastPlayed: string

  PinnedVersions: string[]

  VersionSortMode: string
  ShowOnlyDownloaded: boolean

  ActiveVanillaVersion: string

  JavaActiveVersion: string
  JavaLastUsedVersion: string
  JavaActiveInstanceId: string

  JavaUseDotMinecraft: boolean
  JavaMinecraftDir: string

  JavaRuntimePath: string
  JavaMinRamMb: number
  JavaMaxRamMb: number

  JavaCustomJvmArgs: string
  JavaBackupSavesBeforeLaunch: boolean
  JavaFullscreen: boolean
  JavaWindowWidth: number
  JavaWindowHeight: number
  JavaUseCustomResolution: boolean
  JavaServerAddress: string
  JavaServerPort: number

  ShowLaunchConsole: boolean

  CollapseInstanceGroups: boolean

  JavaShowSnapshots: boolean
  JavaShowHistorical: boolean

  JavaUsername: string
  JavaUuid: string
  JavaAccessToken: string

  JavaOfflineMode: boolean
  JavaOfflineUsername: string
  JavaAccessTokenExpiry: string
  JavaSkinUrl: string

  JavaSkinSlimModel: boolean

  HomeSkinVisible: boolean
  HomeSkinPath: string
  AutoUpdateLauncher: boolean
  AutoUpdateClients: boolean
  AutoUpdateHorizon: boolean
  AutoUpdateMods: boolean
  SkinViewerMode: string
  SkinViewerModel: string
  SkinViewerCapeMode: string

  SkinChangedTicks: number

  LastAppliedSkinPath: string
  ActiveJavaAccountId: string
  JavaAccounts: JavaAccount[]

  CustomDllPath: string

  DefaultCustomClientId: string

  AccelerateLoadingMs: number

  PreventGameSuspend: boolean

  VerifyInjection: boolean

  CurseForgeApiKey: string
  GeminiApiKey: string

  CheckUpdatesOnStartup: boolean
  SkippedLauncherVersion: string
  LastUpdateCheck: string

  XboxGamertag: string
  XboxXuid: string
  XboxGamerPictureUrl: string
  XboxGamerscore: string
  XboxAccountTier: string
  XboxBio: string

  XboxLiveRefreshToken: string

  DiscordLoggedIn: boolean
  DiscordUserId: string
  DiscordUsername: string
  DiscordAvatar: string
  DiscordToken: string

  ProfileDisplayMode: string

  SavedServers: SavedServer[]

  BedrockActiveInstanceId: string

  OnboardingCompleted: boolean

  AccessibilityMode: boolean

  Language: string

  LastDismissedAnnouncementId: string

  KeyboardShortcuts: string
  OnboardingChecklistDismissed: boolean

  StarredModIds: string[]
}

export type ModLoaderKind = 'vanilla' | 'fabric' | 'quilt' | 'forge' | 'neoforge'

export interface JavaInstance {
  id: string
  name: string
  version_id: string
  directory: string
  min_ram_mb: number
  max_ram_mb: number
  accent_color?: string | null
  extra_jvm_args?: string[]
  jvm_args_preset?: string | null
  group?: string | null
  loader?: ModLoaderKind | null
  loader_version?: string | null
  loader_profile_id?: string | null
  playtime_seconds?: number
  /** ISO timestamp of the last finished play session, if any. */
  last_played_at?: string | null
  created_at?: string
  sync_pack_ids?: string[]
  pinned?: boolean
  /** Absolute path of the custom icon (`icon.png` in the instance folder). */
  icon?: string | null
  updated_at?: string
}

/** Mirrors `gl_java::InstanceSettings` (Rust). Every field is an override —
 * `undefined`/`null` means "inherit from the global default". */
export interface InstanceSettings {
  java_path?: string | null
  memory?: [number, number] | null
  resolution?: [number, number] | null
  use_custom_resolution?: boolean | null
  fullscreen?: boolean | null
  extra_game_args?: string[]
  custom_jvm_args?: string | null
  quick_play?: string | null
}

/** Mirrors `gl_java::EffectiveLaunchConfig` (Rust) — the resolved
 * global-defaults-layered-with-overrides view used by settings UI. */
export interface EffectiveLaunchConfig {
  max_ram_mb: number
  min_ram_mb: number
  custom_jvm_args: string
  extra_game_args: string[]
  fullscreen: boolean
  use_custom_resolution: boolean
  window_width: number
  window_height: number
  server_address: string
  server_port: number
  java_path?: string | null
  quick_play?: string | null
  /** Field names resolved from per-instance overrides rather than global defaults. */
  overridden: string[]
}

export interface JvmPreset {
  id: string
  label: string
  description: string
  args: string[]
}

export interface PrelaunchWarning {
  level: string
  message: string
}

export interface JavaVersion {
  id: string
  type: string
  url: string
  sha1: string
  release_time: string
  time: string
  compliance_level: number
  is_installed: boolean
  has_jar: boolean
  is_active: boolean
}

export interface BedrockInstance {
  id: string
  name: string
  version_tag: string
  directory: string
  accent_color?: string | null
}

/** The launcher settings a saved account supplies. The Settings page and the
 * top-bar account switch both apply it, so the two cannot drift apart. */
export function accountSettingsPatch(account: JavaAccount): Partial<LauncherSettings> {
  return {
    XboxLiveRefreshToken: account.RefreshToken,
    XboxGamertag: account.Gamertag,
    XboxXuid: account.Xuid,
    XboxGamerPictureUrl: account.GamerPictureUrl,
    JavaUsername: account.Username,
    JavaUuid: account.Uuid,
    JavaAccessToken: account.MinecraftAccessToken,
    JavaAccessTokenExpiry: account.MinecraftAccessTokenExpiry,
    JavaSkinUrl: account.MinecraftSkinUrl,
    JavaOfflineMode: false,
  }
}

/** What a Microsoft sign-in returns (`sign_in`). */
export interface SignInResult {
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

/** Signs in: makes the account active and adds it to the saved accounts (or
 * updates it there), keyed by Minecraft UUID, else by Xbox XUID. */
export function signInPatch(settings: LauncherSettings, result: SignInResult): Partial<LauncherSettings> {
  const xbox = result.xbox_profile
  const mc = result.minecraft_profile
  const id = mc.uuid || xbox.xuid
  // The form `resolve_java_auth` (launch.rs) reads.
  const expiry = new Date(result.minecraft_access_token_expiry_unix * 1000).toISOString().replace(/\.\d+Z$/, 'Z')
  const known = settings.JavaAccounts.find((a) => a.Id.toLowerCase() === id.toLowerCase())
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
    RefreshToken: result.live_refresh_token || known?.RefreshToken || '',
    LastUsedAt: new Date().toISOString(),
  }
  return {
    ...accountSettingsPatch(account),
    XboxGamerscore: xbox.gamerscore,
    XboxAccountTier: xbox.account_tier,
    XboxBio: xbox.bio,
    JavaAccounts: known
      ? settings.JavaAccounts.map((a) => (a === known ? account : a))
      : [...settings.JavaAccounts, account],
    ActiveJavaAccountId: id,
  }
}

/** Signs the active account out. Clears its refresh token too: with that left
 * behind, the next Horizon launch would sign straight back in. Accounts in
 * `JavaAccounts` stay saved. */
export const SIGNED_OUT: Partial<LauncherSettings> = {
  XboxGamertag: '',
  XboxXuid: '',
  XboxGamerPictureUrl: '',
  XboxGamerscore: '',
  XboxAccountTier: '',
  XboxBio: '',
  XboxLiveRefreshToken: '',
  JavaUsername: '',
  JavaUuid: '',
  JavaAccessToken: '',
  JavaAccessTokenExpiry: '',
  JavaSkinUrl: '',
  ActiveJavaAccountId: '',
  JavaOfflineMode: true,
}
