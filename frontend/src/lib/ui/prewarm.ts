/**
 * Preload a lazy panel's chunk on hover/focus so opening it feels instant.
 *
 *   <button onpointerenter={() => prewarm('settings')} onfocus={() => prewarm('settings')} ...>
 *
 * Accepts either a panel id (the `currentView` values in App.svelte, e.g. 'settings',
 * 'java-mods') or a component key of App.svelte's `views` map (e.g. 'SettingsView').
 * App.svelte registers its `views` map once via registerPrewarm(views). Each loader is invoked
 * at most once (dynamic import() is cached by the module system anyway); failures are swallowed
 * and allowed to retry on a later hover. Unknown names are ignored.
 */
type Loader = () => Promise<unknown>

let loaders: Record<string, Loader> = {}
const started = new Set<string>()

/** panel id -> key in App.svelte `views` */
const PANEL_TO_VIEW: Record<string, string> = {
  clients: 'ClientsView',
  horizon: 'HorizonVersionsView',
  'horizon-instances': 'HorizonInstancesView',
  'horizon-mods': 'HorizonModsView',
  'horizon-worlds': 'HorizonWorldsView',
  'horizon-servers': 'HorizonServersView',
  'horizon-launch': 'HorizonLaunchView',
  instances: 'InstancesView',
  'java-instances': 'JavaInstancesView',
  bedrockworlds: 'BedrockWorldsView',
  bedrockpacks: 'BedrockPacksView',
  'bedrock-addons': 'BrowseAddonsView',
  bedrockbackups: 'BedrockBackupsView',
  bedrockscreenshots: 'BedrockScreenshotsView',
  leveldat: 'LevelDatEditorView',
  settings: 'SettingsView',
  'java-mods': 'JavaModsView',
  modpacks: 'ModpacksView',
  versions: 'VersionsView',
  tweaks: 'TweaksView',
  servers: 'ServersView',
  logs: 'LogsPanel',
  stats: 'StatsPanel',
  skinlibrary: 'SkinLibraryView',
  'java-backups': 'JavaBackupsView',
  'levilamina-mods': 'LeviLaminaModsView',
  'mc-versions': 'MCVersionsView',
  launchers: 'LauncherClientsView',
  'bedrock-versions': 'BedrockVanillaVersionsView',
  profile: 'ProfileView',
  'import-launcher': 'ImportLauncherView',
  'java-screenshots': 'JavaScreenshotsView',
  'instance-wizard': 'InstanceWizard',
  'instance-detail': 'InstanceDetailView',
  'system-check': 'SystemCheckView',
  'sync-packs': 'SyncPacksView',
  utilities: 'UtilitiesView',
  clientlibrary: 'ClientLibraryView',
  downloads: 'DownloadsView',
  news: 'NewsView',
  credits: 'CreditsView',
  game: 'GamePage',
  'games-versions': 'GamesVersionsView',
  'games-mods': 'GamesModsView',
  'games-packs': 'GamesPacksView',
  'games-saves': 'GamesSavesView',
}

export function registerPrewarm(map: Record<string, Loader>) {
  loaders = map
}

export function prewarm(name: string) {
  const key = PANEL_TO_VIEW[name] ?? name
  if (started.has(key)) return
  const load = loaders[key]
  if (!load) return
  started.add(key)
  try {
    load().catch(() => started.delete(key))
  } catch {
    started.delete(key)
  }
}
