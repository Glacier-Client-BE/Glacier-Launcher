<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { onMount, untrack } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { listen } from '@tauri-apps/api/event'
  import { patchSettings } from './settingsStore'
  import { open, save } from '@tauri-apps/plugin-dialog'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import InlineProgress from './components/InlineProgress.svelte'
  import IconBtn from './components/IconBtn.svelte'
  import Spinner from './components/Spinner.svelte'
  import ViewModeToggle from './components/ViewModeToggle.svelte'
  import Modal from './components/Modal.svelte'
  import { loadViewMode, saveViewMode, type ViewMode } from './viewMode'
  import type { LauncherSettings, JavaInstance } from './settings'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import Cover from './components/Cover.svelte'
  import LoaderPicker from './components/LoaderPicker.svelte'
  import { describeInstance, instanceColor, instanceInitials, loaderMeta } from './javaInstances'
  import { swr, peek, invalidate } from './ui/swr'
  import { once } from './ui/once'
  import { deferDelete } from './ui/undo'

  /**
   * 1:1 port of the Java (`IsJava`) half of the `addons` panel -
   * `Pages/Home.razor:2362-2987` ("Mods & Addons", the largest panel in the
   * app). The Bedrock (`IsBedrock`) branches of that same panel live in
   * `BedrockPacksView.svelte` and are deliberately NOT duplicated here.
   *
   * All seven sub-tabs of `javaModsTab` are present: loaders, mods, assets,
   * datapacks, tools, curseforge, modrinth (Home.razor:2392-2419).
   *
   * Backend reality check - the loaders/mods tabs are fully wired to the
   * java_mods.rs commands. The file-count, backup and modpack-export controls
   * are backed by real commands; the other controls are unchanged here.
   */
  let {
    settings,
    onBack,
    onNavigate = () => {},
    onToast,
    initialTab = '',
  }: {
    settings: LauncherSettings
    /** 'mods' opens on the installed mods instead of the browser. */
    initialTab?: string
    onBack?: () => void
    onNavigate?: (view: string, strip?: string) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  type ModInfo = {
    file_name: string
    mod_id: string
    name: string
    provides: string[]
    required_deps: string[]
    loader: string
    disabled: boolean
    version: string
    minecraft: string[]
    made_for: string | null
  }
  type ModReport = { mods: ModInfo[]; warnings: string[] }

  type JavaModsTab =
    | 'loaders'
    | 'mods'
    | 'assets'
    | 'datapacks'
    | 'tools'
    | 'curseforge'
    | 'modrinth'

  // search_modrinth_projects / install_modrinth_mod now exist
  // (src-tauri/src/commands/java_mods.rs); the Modrinth tab below is wired up
  // for real. CurseForge mod search/install is now wired up for real too, via
  // the unified commands::java_packs::{search_mods,install_curseforge_mod}
  // (Phase 3) — it needs a CurseForge API key in Settings, same as the
  // CurseForge modpack browser.

  // svelte-ignore state_referenced_locally
  let javaModsTab = $state<JavaModsTab>(initialTab === 'mods' ? 'mods' : 'modrinth')
  let javaModsViewMode = $state<ViewMode>(loadViewMode('java-mods'))
  function setJavaModsViewMode(m: ViewMode) {
    javaModsViewMode = m
    saveViewMode('java-mods', m)
  }
  let instances = $state<JavaInstance[]>([])
  let activeInstanceId = $state('')
  /** Files in the active instance's schematics folder; null until counted. */
  let schematicCount = $state<number | null>(null)
  $effect(() => {
    const inst = activeInstanceId
    schematicCount = null
    if (!inst) return
    let cancelled = false
    invoke<unknown[]>('list_java_schematics', { instanceId: inst })
      .then((files) => {
        if (!cancelled) schematicCount = files.length
      })
      .catch(() => {
        if (!cancelled) schematicCount = null
      })
    return () => {
      cancelled = true
    }
  })
  let report = $state<ModReport>({ mods: [], warnings: [] })
  let error = $state('')
  // UI-only loading flags for skeleton states (no data-flow change).
  let modsLoading = $state(false)
  let packsLoading = $state(false)
  let datapacksLoading = $state(false)
  let bulkBusy = $state(false)

  // Assets tab counts. Only screenshots have a backing command
  // (list_java_screenshots); the rest stay null and render as "-".
  let javaScreenshotsCount = $state<number | null>(null)

  // Datapacks tab state (Home.Datapacks.cs), backed by
  // list_java_worlds / list_java_datapacks / import_java_datapack /
  // delete_java_datapack / open_java_datapacks_folder.
  type JavaWorld = { name: string; path: string; size: number; modified_at: string }
  type JavaInstanceFile = {
    name: string
    path: string
    kind: string
    size_bytes: number
    modified_at: string
    is_disabled: boolean
  }
  let datapacksWorldName = $state('')
  let javaWorldsList = $state<JavaWorld[]>([])
  let javaDatapacks = $state<JavaInstanceFile[]>([])
  let datapacksBusy = $state(false)

  async function loadJavaWorldsForDatapacks() {
    try {
      javaWorldsList = await invoke<JavaWorld[]>('list_java_worlds')
    } catch (e) {
      onToast?.(t('toast.failedToListWorlds', { error: String(e) }), 'error')
    }
  }

  async function loadJavaDatapacks() {
    datapacksLoading = true
    try {
      await loadJavaDatapacksInner()
    } finally {
      datapacksLoading = false
    }
  }

  async function loadJavaDatapacksInner() {
    if (!datapacksWorldName) {
      javaDatapacks = []
      return
    }
    try {
      const list = await invoke<JavaInstanceFile[]>('list_java_datapacks', {
        worldName: datapacksWorldName,
      })
      javaDatapacks = list.filter((p) => !pendingFileDeletes.has(p.path))
    } catch (e) {
      onToast?.(t('toast.failedToListDatapacks', { error: String(e) }), 'error')
    }
  }

  $effect(() => {
    void datapacksWorldName
    loadJavaDatapacks()
  })

  async function addJavaDatapack() {
    if (!datapacksWorldName) return
    const path = await open({
      multiple: false,
      title: 'Add datapack',
      filters: [{ name: 'Datapack (zip)', extensions: ['zip'] }],
    })
    if (typeof path !== 'string') return
    datapacksBusy = true
    try {
      await invoke('import_java_datapack', { worldName: datapacksWorldName, zipPath: path })
      await loadJavaDatapacks()
      onToast?.(t('toast.datapackInstalled'), 'success')
    } catch (e) {
      onToast?.(t('toast.failedToAddDatapack', { error: String(e) }), 'error')
    } finally {
      datapacksBusy = false
    }
  }

  /** Paths (datapacks / packs) whose delete is still inside its Undo window: reloads keep them hidden. */
  const pendingFileDeletes = new Set<string>()

  function deleteJavaDatapack(pack: JavaInstanceFile) {
    pendingFileDeletes.add(pack.path)
    deferDelete({
      label: t('toast.fileDeleted', { file: pack.name }),
      hide: () => {
        javaDatapacks = javaDatapacks.filter((p) => p.path !== pack.path)
      },
      restore: () => {
        pendingFileDeletes.delete(pack.path)
        void loadJavaDatapacks()
      },
      commit: async () => {
        try {
          await invoke('delete_java_datapack', { path: pack.path })
        } finally {
          pendingFileDeletes.delete(pack.path)
        }
        await loadJavaDatapacks()
        await loadInstalledPacks()
      },
    })
  }

  async function openJavaDatapacksFolder() {
    if (!datapacksWorldName) return
    try {
      await invoke('open_java_datapacks_folder', { worldName: datapacksWorldName })
    } catch (e) {
      onToast?.(t('toast.failedToOpenFolder', { error: String(e) }), 'error')
    }
  }

  let duplicateBusy = $state(false)
  async function duplicateActiveInstance() {
    if (!activeInstanceId) return
    const id = activeInstanceId
    await once('jm-dup:' + id, async () => {
      duplicateBusy = true
      try {
        await invoke('duplicate_java_instance', { id })
        invalidate('java-instances')
        onToast?.(t('toast.instanceDuplicated'), 'success')
      } catch (e) {
        onToast?.(t('toast.failedToDuplicateInstance', { error: String(e) }), 'error')
      } finally {
        duplicateBusy = false
      }
    })
  }

  // CurseForge browse state (Home.Clients.cs:839-930).
  const CF_CATEGORIES: { key: string; label: string; icon: string }[] = [
    { key: 'all', label: 'All', icon: 'fa-solid fa-layer-group' },
    { key: 'mods', label: 'Mods', icon: 'fa-solid fa-puzzle-piece' },
    { key: 'modpacks', label: 'Modpacks', icon: 'fa-solid fa-cubes' },
    { key: 'texturepacks', label: 'Resource Packs', icon: 'fa-solid fa-palette' },
    { key: 'shaders', label: 'Shaders', icon: 'fa-solid fa-droplet' },
    { key: 'worlds', label: 'Worlds', icon: 'fa-solid fa-globe' },
  ]
  const MR_CATEGORIES: { key: string; label: string; icon: string }[] = [
    { key: 'mod', label: 'Mods', icon: 'fa-solid fa-puzzle-piece' },
    { key: 'modpack', label: 'Modpacks', icon: 'fa-solid fa-cubes' },
    { key: 'resourcepack', label: 'Resource Packs', icon: 'fa-solid fa-palette' },
    { key: 'shader', label: 'Shaders', icon: 'fa-solid fa-droplet' },
    { key: 'datapack', label: 'Datapacks', icon: 'fa-solid fa-cubes-stacked' },
  ]

  type CfAddon = {
    Id: number
    Name: string
    AuthorName: string
    Summary: string
    ThumbnailUrl: string
    DownloadCount: number
    CategoryName: string
  }
  // Matches gl_modpack::models::MrProject field-for-field (plain serde, no
  // rename_all — snake_case on the wire).
  type MrProject = {
    id: string
    slug: string
    title: string
    author: string
    description: string
    icon_url: string
    downloads: number
    project_type: string
    category_name: string | null
  }
  type MrSearchResultPayload = { projects: MrProject[]; total_count: number }

  // Matches gl_modpack::models::MrVersion.
  type MrVersion = {
    id: string
    name: string
    file_name: string
    url: string
    size: number
    sha1: string
    changelog: string | null
    dependencies: { project_id: string | null; version_id: string | null; dependency_type: string }[]
  }
  type ModUpdateInfo = { file_name: string; mod_id: string; name: string; available: MrVersion }

  // `unified::search_mods` (Phase 3) only searches the "mods" CurseForge
  // class today — the category switcher above the search box is kept for
  // layout parity but only "all"/"mods" actually issue a request; picking
  // another category shows a note rather than a fake empty result.
  let cfCategory = $state('all')
  /** One search box for both sources. */
  let searchText = $state('')
  /** Query and instance filter of the last CurseForge search; null until there was one. */
  let cfSearchedSig: string | null = null
  let cfSearching = $state(false)
  let cfError = $state('')
  let cfHasSearched = $state(false)
  let cfResults = $state<UnifiedMod[]>([])
  let cfDownloadingId = $state<string | null>(null)
  const cfDownloadProgress = 0

  type UnifiedMod = {
    id: string
    provider: 'modrinth' | 'curseforge'
    name: string
    summary: string
    icon_url: string
    author: string
    downloads: number
    versions: { version_id: string; name: string; file_name: string; download_url: string; size: number; sha1: string }[]
  }

  /** Only the newest search may write its results; a slow older one is dropped. */
  let cfSeq = 0
  let mrSeq = 0

  async function searchCurseForgeMods(loadMore = false) {
    if (!activeInstanceId) {
      cfError = 'Select a Java instance first.'
      return
    }
    if (!settings.CurseForgeApiKey?.trim()) {
      cfError = 'Set a CurseForge API key in Settings first.'
      return
    }
    const seq = ++cfSeq
    cfSearching = true
    cfError = ''
    cfHasSearched = true
    const offset = loadMore ? cfResults.length : 0
    const query = searchText.trim()
    if (!loadMore) {
      cfSearchedSig = cfSig
      cfResults = []
    }
    try {
      const res = await invoke<UnifiedMod[]>('search_mods', {
        provider: 'curseforge',
        query,
        curseforgeApiKey: settings.CurseForgeApiKey,
        offset,
        instanceId: fitting ? activeInstanceId : null,
      })
      if (seq === cfSeq) {
        // CurseForge pages by 20, so a later page can repeat results already listed.
        const seen = new Set(loadMore ? cfResults.map((m) => m.id) : [])
        cfResults = loadMore ? [...cfResults, ...res.filter((m) => !seen.has(m.id))] : res
      }
    } catch (e) {
      if (seq === cfSeq) cfError = String(e)
    } finally {
      if (seq === cfSeq) cfSearching = false
    }
  }

  async function installCurseForgeMod(mod: UnifiedMod) {
    if (!activeInstanceId || cfDownloadingId) return
    await once('jm-cf-install:' + activeInstanceId + ':' + mod.id, () => installCurseForgeModInner(mod))
  }

  async function installCurseForgeModInner(mod: UnifiedMod) {
    cfDownloadingId = mod.id
    try {
      const versions =
        mod.versions.length > 0
          ? mod.versions
          : (
              await invoke<{ versions: UnifiedMod['versions'] }>('get_mod_versions', {
                provider: 'curseforge',
                projectId: mod.id,
                curseforgeApiKey: settings.CurseForgeApiKey,
                instanceId: activeInstanceId,
              })
            ).versions
      const latest = versions[0]
      if (!latest) {
        onToast?.(t('toast.noDownloadableFile', { name: mod.name }), 'error')
        return
      }
      await invoke('install_curseforge_mod', {
        instanceId: activeInstanceId,
        curseforgeApiKey: settings.CurseForgeApiKey,
        modId: Number(mod.id),
        fileId: Number(latest.version_id),
      })
      onToast?.(t('toast.installedName', { name: mod.name }), 'success')
await loadMods()
    } catch (e) {
      onToast?.(t('toast.failedToInstallName', { name: mod.name, error: String(e) }), 'error')
    } finally {
      cfDownloadingId = null
    }
  }

  // ── Modrinth search ──────────────────────────────────────────────────────
  // Loader, Minecraft version, category and sort are all filtered by Modrinth.
  const LOADER_CHIPS = ['fabric', 'forge', 'quilt', 'neoforge']
  const SORTS = [
    { id: 'relevance', label: 'Relevance' },
    { id: 'downloads', label: 'Downloads' },
    { id: 'newest', label: 'Newest' },
    { id: 'updated', label: 'Updated' },
    { id: 'name', label: 'Name (A-Z)' },
  ]
  /** Modrinth's mod categories; the first two are always shown. */
  const TOPICS = [
    { id: 'optimization', label: 'Performance' },
    { id: 'utility', label: 'Utility' },
    ...['adventure', 'decoration', 'equipment', 'food', 'game-mechanics', 'library', 'magic', 'management', 'mobs', 'social', 'storage', 'technology', 'transportation', 'worldgen'].map(
      (id) => ({ id, label: id[0].toUpperCase() + id.slice(1).replace('-', ' ') }),
    ),
  ]
  let mrType = $state('mod')
  let mrTopic = $state('')
  let mrSort = $state('relevance')
  let allTopics = $state(false)
  /** Off: only what the instance can load. On: the loader and version below apply. */
  let showUnfit = $state(false)
  let pickedLoaders = $state<string[]>([])
  let pickedVersion = $state('')
  /** Narrow windows only: the filter cards are folded away until asked for. */
  let filtersOpen = $state(false)

  let mrSearching = $state(false)
  let mrError = $state('')
  let mrHasSearched = $state(false)
  let mrResults = $state<MrProject[]>([])
  /** The type the listed results were searched as: Modrinth calls a datapack hit a "mod". */
  let mrResultsType = $state('mod')
  let mrTotalCount = $state(0)
  /** Filters of the last first-page search. */
  let mrSearchedSig = ''

  /** Loader and Minecraft version of the instance, read the way the install step reads them. */
  const target = $derived.by(() => {
    const inst = activeInstance
    if (!inst) return { mc: '', loader: 'vanilla' }
    const own = [inst.loader_profile_id, inst.version_id].map((v) => v?.trim() ?? '').filter(Boolean)
    const infos = (own.length ? own : [settings.JavaActiveVersion ?? '']).map((v) =>
      describeInstance({ version_id: v, loader: inst.loader, loader_version: null }),
    )
    return {
      mc: infos.find((i) => i.mc)?.mc ?? '',
      loader: infos.find((i) => i.loader !== 'vanilla')?.loader ?? 'vanilla',
    }
  })
  /** A modpack makes its own instance, and mods need a loader, so neither can "fit" then. */
  const canFit = $derived(
    !!target.mc &&
      (javaModsTab === 'curseforge' ? target.loader !== 'vanilla' : mrType !== 'modpack' && (mrType !== 'mod' || target.loader !== 'vanilla')),
  )
  const fitting = $derived(canFit && !showUnfit)
  const cfSig = $derived(JSON.stringify([searchText.trim(), fitting && [target.mc, target.loader]]))
  const usesLoaders = $derived(mrType === 'mod' || mrType === 'modpack')

  const mrArgs = $derived({
    query: searchText.trim(),
    projectType: mrType,
    // Resource packs and shaders have no mod loader: only the version applies to them.
    loaders: !usesLoaders
      ? []
      : fitting
        ? target.loader === 'quilt'
          ? ['quilt', 'fabric']
          : [target.loader]
        : [...pickedLoaders],
    gameVersion: fitting ? target.mc : pickedVersion.trim(),
    category: mrTopic.trim().toLowerCase(),
    sort: mrSort,
  })
  const mrSig = $derived(JSON.stringify(mrArgs))

  /** Modrinth has no name order, so that one is applied to the loaded results. */
  const mrShown = $derived(
    mrSort === 'name' ? [...mrResults].sort((a, b) => a.title.localeCompare(b.title)) : mrResults,
  )

  async function searchModrinth(loadMore = false) {
    if (!activeInstanceId) {
      mrError = 'Select a Java instance first.'
      return
    }
    // The filters changed and their own search is about to run: don't page the old list with them.
    if (loadMore && mrSig !== mrSearchedSig) return
    const seq = ++mrSeq
    const args = mrArgs
    const sig = mrSig
    mrSearching = true
    mrError = ''
    mrHasSearched = true
    const offset = loadMore ? mrResults.length : 0
    if (!loadMore) {
      mrSearchedSig = sig
      mrResultsType = args.projectType
      mrResults = []
      mrTotalCount = 0
    }
    try {
      const fetchPage = () =>
        invoke<MrSearchResultPayload>('search_modrinth_projects', {
          ...args,
          sort: args.sort === 'name' ? 'relevance' : args.sort,
          offset,
        })
      let res: MrSearchResultPayload
      if (loadMore) {
        res = await fetchPage()
      } else {
        // First page of a search is remote and changes slowly: 60s cache (a stale list is replaced in place).
        const key = `mr-search:${sig}`
        const cached = peek<MrSearchResultPayload>(key)
        if (cached) {
          mrResults = cached.projects
          mrTotalCount = cached.total_count
          mrSearching = false
        }
        res = await swr<MrSearchResultPayload>(key, fetchPage, {
          ttlMs: 60_000,
          onUpdate: (fresh) => {
            if (seq === mrSeq) {
              mrResults = fresh.projects
              mrTotalCount = fresh.total_count
            }
          },
        })
      }
      if (seq !== mrSeq) return
      const seen = new Set(loadMore ? mrResults.map((p) => p.id) : [])
      mrResults = loadMore ? [...mrResults, ...res.projects.filter((p) => !seen.has(p.id))] : res.projects
      mrTotalCount = res.total_count
    } catch (e) {
      if (seq !== mrSeq) return
      mrError = String(e)
    } finally {
      if (seq === mrSeq) mrSearching = false
    }
  }

  function selectType(key: string) {
    if (mrType === key) return
    mrType = key
    mrTopic = ''
  }

  function toggleLoader(l: string) {
    pickedLoaders = pickedLoaders.includes(l) ? pickedLoaders.filter((x) => x !== l) : [...pickedLoaders, l]
  }

  function setShowUnfit(on: boolean) {
    showUnfit = on
    if (!on) {
      pickedLoaders = []
      pickedVersion = ''
    }
  }

  function resetFilters() {
    searchText = ''
    mrType = 'mod'
    cfCategory = 'all'
    mrTopic = ''
    mrSort = 'relevance'
    allTopics = false
    setShowUnfit(false)
  }

  // Search when a browse tab opens and whenever the query, a filter or the instance changes.
  $effect(() => {
    if (javaModsTab !== 'modrinth' || !activeInstance) return
    const sig = mrSig
    if (sig === mrSearchedSig) return
    const timer = setTimeout(() => {
      if (sig !== mrSearchedSig) void searchModrinth()
    }, mrSearchedSig ? 250 : 0)
    return () => clearTimeout(timer)
  })
  $effect(() => {
    if (javaModsTab !== 'curseforge' || !activeInstanceId || !settings.CurseForgeApiKey?.trim()) return
    const sig = cfSig
    if (sig === cfSearchedSig) return
    const timer = setTimeout(() => {
      if (sig !== cfSearchedSig) void searchCurseForgeMods()
    }, cfSearchedSig === null ? 0 : 250)
    return () => clearTimeout(timer)
  })

  /** Ids and names of this instance's mods, to mark results that are already in it. */
  const norm = (v: string) => v.toLowerCase().replace(/[^a-z0-9]/g, '')
  const installedKeys = $derived(
    new Set(report.mods.flatMap((m) => [m.mod_id, m.name, ...m.provides]).map(norm).filter(Boolean)),
  )
  const isInstalled = (...names: string[]) => names.some((n) => installedKeys.has(norm(n)))

  // ── Project details: description, gallery and version list ───────────────
  type MrProjectDetails = {
    gallery: { url: string; title?: string | null }[]
    versions: {
      name: string
      version_number: string
      game_versions: string[]
      loaders: string[]
      date_published: string
    }[]
  }
  let detailProject = $state<MrProject | null>(null)
  let detailView = $state<'gallery' | 'versions' | null>(null)
  let details = $state<MrProjectDetails | null>(null)
  let detailsError = $state('')

  function openDetails(project: MrProject) {
    detailProject = project
    detailView = null
    details = null
    detailsError = ''
  }

  /** `project:<slug>` (an install link) opens that project's page. */
  async function openLinkedProject(slug: string) {
    try {
      openDetails(await invoke<MrProject>('get_modrinth_project', { projectId: slug }))
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  }
  // svelte-ignore state_referenced_locally
  if (initialTab.startsWith('project:')) void openLinkedProject(initialTab.slice(8))

  async function showDetails(view: 'gallery' | 'versions') {
    const pid = detailProject?.id
    if (!pid) return
    detailView = view
    detailsError = ''
    if (details) return
    try {
      const d = await swr<MrProjectDetails>(
        `modrinth:details:${pid}`,
        () => invoke<MrProjectDetails>('get_modrinth_project_details', { projectId: pid }),
        { ttlMs: 10 * 60_000 },
      )
      if (detailProject?.id === pid) details = d
    } catch (e) {
      if (detailProject?.id === pid) detailsError = String(e)
    }
  }

  function installFromDetails() {
    const project = detailProject
    if (!project) return
    detailProject = null
    const kind = packKind(project)
    if (kind) startPackInstall(project, kind)
    else void openDependencyModal(project)
  }

  // ── Resource packs, shaders and datapacks from Modrinth ──────────────────
  type PackKind = 'resourcepack' | 'shader' | 'datapack'
  type InstalledPack = { project_id: string; folder: string; file_name: string }
  type InstallPackResult = { file_name: string; replaced: boolean; note: string | null }

  function packKind(p: MrProject): PackKind | null {
    if (mrResultsType === 'resourcepack' || mrResultsType === 'shader' || mrResultsType === 'datapack') return mrResultsType
    return p.project_type === 'resourcepack' || p.project_type === 'shader' ? p.project_type : null
  }

  let installedPacks = $state<InstalledPack[]>([])
  let packWorlds = $state<string[]>([])
  /** Running installs, keyed `instanceId:projectId`. */
  let packBusy = $state<Record<string, boolean>>({})
  let packFiles = $state<Record<string, string>>({})
  let packProgress = $state<Record<string, number>>({})
  let worldPick = $state<MrProject | null>(null)
  let pickedWorld = $state('')
  let anywayPick = $state<{ project: MrProject; message: string } | null>(null)
  let needsShaderMod = $state(false)

  const busyKey = (projectId: string) => `${activeInstanceId}:${projectId}`
  const worldHasPack = (projectId: string, world: string) =>
    installedPacks.some((p) => p.project_id === projectId && p.folder === `saves/${world}/datapacks`)
  function packInstalled(projectId: string, kind: PackKind): boolean {
    // A datapack is per world: keep offering it while some world lacks it.
    if (kind === 'datapack') return packWorlds.length > 0 && packWorlds.every((w) => worldHasPack(projectId, w))
    return installedPacks.some((p) => p.project_id === projectId && !p.folder.startsWith('saves/'))
  }

  async function loadInstalledPacks() {
    const id = activeInstanceId
    if (!id) return
    const [packs, worlds] = await Promise.all([
      invoke<InstalledPack[]>('list_installed_java_packs', { instanceId: id }).catch(() => []),
      invoke<string[]>('list_java_pack_worlds', { instanceId: id }).catch(() => []),
    ])
    if (id !== activeInstanceId) return
    installedPacks = packs
    packWorlds = worlds
  }

  $effect(() => {
    void activeInstanceId
    void mrResultsType
    untrack(() => void loadInstalledPacks())
  })

  onMount(() => {
    const unlisten = [
      listen<{ project_id: string; file_name: string }>('java-pack-download', (e) => {
        packFiles = { ...packFiles, [e.payload.file_name]: e.payload.project_id }
      }),
      listen<{ label: string; progress: number }[]>('downloads-changed', (e) => {
        for (const d of e.payload) {
          const project = packFiles[d.label]
          if (project) packProgress[project] = d.progress
        }
      }),
    ]
    return () => unlisten.forEach((u) => void u.then((stop) => stop()))
  })

  async function startPackInstall(project: MrProject, kind: PackKind) {
    if (!activeInstanceId) return
    if (kind !== 'datapack') {
      void installPack(project, kind)
      return
    }
    await loadInstalledPacks()
    pickedWorld = packWorlds.find((w) => !worldHasPack(project.id, w)) ?? ''
    worldPick = project
  }

  function confirmWorld() {
    const project = worldPick
    if (!project || !pickedWorld) return
    worldPick = null
    void installPack(project, 'datapack', { world: pickedWorld })
  }

  async function installPack(
    project: MrProject,
    kind: PackKind,
    extra: { versionId?: string; world?: string } = {},
  ) {
    const instanceId = activeInstanceId
    const key = busyKey(project.id)
    if (!instanceId || packBusy[key]) return
    packBusy[key] = true
    packProgress[project.id] = 0
    try {
      const res = await invoke<InstallPackResult>('install_java_pack', {
        instanceId,
        projectId: project.id,
        kind,
        versionId: extra.versionId ?? null,
        world: extra.world ?? null,
      })
      onToast?.(t('toast.installedName', { name: project.title }), 'success')
      if (res.note?.includes('Iris')) needsShaderMod = true
      else if (res.note) onToast?.(res.note, 'info')
      await loadInstalledPacks()
      void loadPacks()
    } catch (e) {
      if (kind === 'resourcepack' && !extra.versionId && String(e).startsWith('No version for Minecraft')) {
        anywayPick = { project, message: String(e) }
      } else {
        onToast?.(t('toast.failedToInstallName', { name: project.title, error: String(e) }), 'error')
      }
    } finally {
      delete packBusy[key]
    }
  }

  async function installAnyway() {
    const pick = anywayPick
    if (!pick) return
    anywayPick = null
    try {
      const versionId = await invoke<string>('latest_java_pack_version', {
        projectId: pick.project.id,
        kind: 'resourcepack',
      })
      await installPack(pick.project, 'resourcepack', { versionId })
    } catch (e) {
      onToast?.(t('toast.failedToInstallName', { name: pick.project.title, error: String(e) }), 'error')
    }
  }

  function installShaderMod() {
    needsShaderMod = false
    if (target.loader === 'vanilla') {
      javaModsTab = 'loaders'
      return
    }
    // Iris has no Forge build; Oculus is its Forge port.
    const forge = target.loader === 'forge'
    void openDependencyModal({
      id: forge ? 'oculus' : 'iris',
      slug: forge ? 'oculus' : 'iris',
      title: forge ? 'Oculus' : 'Iris Shaders',
      author: '',
      description: '',
      icon_url: '',
      downloads: 0,
      project_type: 'mod',
      category_name: null,
    })
  }

  // Feature 17: starred/favorited mod project ids, persisted in settings.
  const starredModIds = $derived(new Set(settings.StarredModIds ?? []))
  function isStarred(id: string): boolean {
    return starredModIds.has(id)
  }
  async function toggleStar(project: MrProject) {
    const current = new Set(settings.StarredModIds ?? [])
    if (current.has(project.id)) current.delete(project.id)
    else current.add(project.id)
    try {
      await patchSettings({ StarredModIds: [...current] })
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  }

  // ── Dependency-confirm modal (Phase 3: gl_modpack::dependencies) ─────────
  type PlannedFile = {
    provider: 'modrinth' | 'curseforge'
    project_id: string
    version_id: string
    file_url: string
    filename: string
    sha1: string
    is_root: boolean
  }
  type InstallPlan = { files: PlannedFile[]; conflicts: string[] }

  type ModVersion = {
    version_id: string
    name: string
    file_name: string
    game_versions: string[]
    loaders: string[]
  }

  let depModalOpen = $state(false)
  let depPlan = $state<InstallPlan | null>(null)
  let depProject = $state<MrProject | null>(null)
  let depBusy = $state(false)
  let depError = $state('')
  let depVersions = $state<ModVersion[]>([])
  let depVersionId = $state('')
  /** Latest open/version-change wins: a slow earlier plan must not overwrite a newer one. */
  let depSeq = 0

  function depVersionLabel(v: ModVersion): string {
    const tags = [...v.loaders.slice(0, 2), ...v.game_versions.slice(0, 2)].join(', ')
    return tags ? `${v.name} (${tags})` : v.name
  }

  async function resolveDependencyPlan(seq: number, projectId: string, versionId: string | null) {
    depPlan = null
    depError = ''
    try {
      const plan = await invoke<InstallPlan>('resolve_mod_dependencies', {
        provider: 'modrinth',
        instanceId: activeInstanceId,
        projectId,
        versionId,
      })
      if (seq === depSeq) depPlan = plan
    } catch (e) {
      if (seq === depSeq) depError = String(e)
    }
  }

  async function openDependencyModal(project: MrProject) {
    if (!activeInstanceId) return
    const seq = ++depSeq
    depProject = project
    depPlan = null
    depError = ''
    depVersions = []
    depVersionId = ''
    depModalOpen = true
    try {
      const res = await invoke<{ versions: ModVersion[] }>('get_mod_versions', {
        provider: 'modrinth',
        projectId: project.id,
        curseforgeApiKey: null,
        instanceId: activeInstanceId,
      })
      if (seq !== depSeq) return
      depVersions = res.versions
      depVersionId = res.versions[0]?.version_id ?? ''
    } catch {
      // Version list is optional: without it the plan falls back to the newest version.
    }
    await resolveDependencyPlan(seq, project.id, depVersionId || null)
  }

  function setDependencyVersion(versionId: string) {
    if (!depProject || versionId === depVersionId) return
    depVersionId = versionId
    const seq = ++depSeq
    void resolveDependencyPlan(seq, depProject.id, versionId)
  }

  async function confirmDependencyInstall() {
    if (!activeInstanceId || !depPlan || !depProject) return
    if (depBusy) return
    depBusy = true
    try {
      await invoke('install_resolved_mods', { instanceId: activeInstanceId, plan: depPlan })
      onToast?.(
        `Installed '${depProject.title}'${depPlan.files.length > 1 ? ` + ${depPlan.files.length - 1} dependenc${depPlan.files.length - 1 === 1 ? 'y' : 'ies'}` : ''}.`,
        'success',
      )
      depModalOpen = false
      await loadMods()
    } catch (e) {
      depError = String(e)
    } finally {
      depBusy = false
    }
  }

  // ── Update checker + changelog viewer (features 11 & 16) ─────────────────
  let modUpdates = $state<ModUpdateInfo[]>([])
  let checkingUpdates = $state(false)
  let updateCheckError = $state('')
  let updatingFile = $state<string | null>(null)
  let updatingAll = $state(false)
  type ModSnapshot = { id: string; label: string; created_unix: number; files: string[] }
  let modSnapshots = $state<ModSnapshot[]>([])
  let rollingBack = $state(false)
  let changelogFor = $state<ModUpdateInfo | null>(null)

  /** Zips every world in the active instance (`backup_active_java_world`). */
  async function backupSaves() {
    if (!activeInstanceId) return
    try {
      const paths = await invoke<string[]>('backup_active_java_world')
      if (paths.length === 0) onToast?.('No worlds to back up', 'info')
      else onToast?.(`Backed up ${paths.length} world${paths.length === 1 ? '' : 's'}`, 'success')
    } catch (e) {
      onToast?.(t('toast.exportFailed', { error: String(e) }), 'error')
    }
  }

  /** Bundles the active instance into a modpack zip in the launcher's exports folder. */
  async function exportModpack() {
    if (!activeInstanceId) return
    try {
      const path = await invoke<string>('export_java_modpack', { id: activeInstanceId })
      onToast?.(`Exported to ${path}`, 'success')
    } catch (e) {
      onToast?.(t('toast.exportFailed', { error: String(e) }), 'error')
    }
  }

  /** QOL: export the active instance's mod list as a shareable text file
   *  (name, mod id, loader, enabled state per line) - handy for posting a
   *  modlist for support/comparison without screenshotting the panel. */
  async function exportModList() {
    if (report.mods.length === 0) return
    const lines = report.mods.map(
      (m) => `${m.disabled ? '[disabled] ' : ''}${m.name} (${m.mod_id}) — ${m.loader} — ${m.file_name}`,
    )
    const text = `Mod list — ${report.mods.length} mod${report.mods.length === 1 ? '' : 's'}\n\n${lines.join('\n')}\n`
    try {
      const path = await save({
        defaultPath: 'mod-list.txt',
        filters: [{ name: 'Text', extensions: ['txt'] }],
      })
      if (!path) return
      await invoke('write_text_file', { path, contents: text })
      onToast?.(t('toast.modListExported'), 'success')
    } catch (e) {
      onToast?.(t('toast.exportFailed', { error: String(e) }), 'error')
    }
  }

  async function checkForModUpdates() {
    if (!activeInstanceId) return
    checkingUpdates = true
    updateCheckError = ''
    modUpdates = []
    try {
      modUpdates = await invoke<ModUpdateInfo[]>('check_java_mod_updates', {
        instanceId: activeInstanceId,
      })
    } catch (e) {
      updateCheckError = String(e)
    } finally {
      checkingUpdates = false
      void loadModSnapshots()
    }
  }

  /** Files a fitting version was looked for and not found. */
  let noFitting = $state<Set<string>>(new Set())
  let findingFor = $state('')

  // The update check already asks for the instance's Minecraft version and loader.
  async function findFittingVersion(mod: ModInfo) {
    const id = activeInstanceId
    if (!id || findingFor || checkingUpdates) return
    findingFor = mod.file_name
    try {
      const found = await invoke<ModUpdateInfo[]>('check_java_mod_updates', { instanceId: id })
      if (id !== activeInstanceId) return
      modUpdates = found
      // The check covers the whole folder, so it answers for every mod at once.
      const updatable = new Set(found.map((u) => u.file_name))
      noFitting = new Set(report.mods.filter((m) => misfit(m) && !updatable.has(m.file_name)).map((m) => m.file_name))
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      findingFor = ''
    }
  }

  async function applyModUpdate(update: ModUpdateInfo) {
    if (updatingFile || updatingAll) return
    await once('jm-update:' + activeInstanceId + ':' + update.file_name, () => applyModUpdateInner(update))
  }

  async function applyModUpdateInner(update: ModUpdateInfo) {
    updatingFile = update.file_name
    try {
      await invoke('update_java_mod', {
        instanceId: activeInstanceId,
        oldFileName: update.file_name,
        version: update.available,
      })
      modUpdates = modUpdates.filter((u) => u.file_name !== update.file_name)
      if (changelogFor?.file_name === update.file_name) changelogFor = null
      onToast?.(t('toast.updatedName', { name: update.name }), 'success')
      await loadMods()
    } catch (e) {
      onToast?.(t('toast.failedToUpdateName', { name: update.name, error: String(e) }), 'error')
    } finally {
      updatingFile = null
    }
  }

  async function loadModSnapshots() {
    if (!activeInstanceId) return
    try {
      modSnapshots = await invoke<ModSnapshot[]>('list_mod_snapshots', {
        instanceId: activeInstanceId,
      })
    } catch {
      modSnapshots = []
    }
  }

  // Newest snapshot taken right before a bulk update (the one "Roll back" restores).
  const lastUpdateSnapshot = $derived(
    modSnapshots.find((s) => s.label.startsWith('before updating')) ?? null,
  )

  async function rollBackLastUpdate() {
    if (!lastUpdateSnapshot || rollingBack || updatingAll || updatingFile) return
    rollingBack = true
    try {
      const restored = await invoke<number>('rollback_mod_snapshot', {
        instanceId: activeInstanceId,
        snapshotId: lastUpdateSnapshot.id,
      })
      onToast?.(`Restored ${restored} mod(s) from before the update`, 'success')
      modUpdates = []
      await loadMods()
      await loadModSnapshots()
    } catch (e) {
      onToast?.(`Couldn't roll back: ${String(e)}`, 'error')
    } finally {
      rollingBack = false
    }
  }

  async function applyAllModUpdates() {
    if (modUpdates.length === 0 || updatingAll || updatingFile) return
    await once('jm-update-all:' + activeInstanceId, applyAllModUpdatesInner)
  }

  async function applyAllModUpdatesInner() {
    updatingAll = true
    try {
      await invoke('update_all_java_mods', {
        instanceId: activeInstanceId,
        updates: modUpdates.map((u) => ({ oldFileName: u.file_name, version: u.available })),
      })
      onToast?.(t('toast.updatedCountMods', { count: modUpdates.length }), 'success')
      modUpdates = []
      changelogFor = null
      await loadMods()
      await loadModSnapshots()
    } catch (e) {
      onToast?.(t('toast.failedToUpdateAll', { error: String(e) }), 'error')
      await loadModSnapshots()
    } finally {
      updatingAll = false
    }
  }

  // ── Disable-all / bisect mode (feature 14) ────────────────────────────────
  let bisectBusy = $state(false)
  const anyModEnabled = $derived(report.mods.some((m) => !m.disabled))

  async function toggleAllMods() {
    if (!activeInstanceId || bisectBusy) return
    const enable = !anyModEnabled
    bisectBusy = true
    try {
      const count = await invoke<number>('set_all_java_mods_enabled', {
        instanceId: activeInstanceId,
        enabled: enable,
      })
      onToast?.(enable ? t('toast.enabledCountMods', { count }) : t('toast.disabledCountMods', { count }), 'success')
      await loadMods()
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      bisectBusy = false
    }
  }

  // ── Modpack diffing (feature 13) ──────────────────────────────────────────
  type InstanceModDiff = {
    only_a: ModInfo[]
    only_b: ModInfo[]
    different_version: { a: ModInfo; b: ModInfo }[]
    same: ModInfo[]
  }
  let showDiff = $state(false)
  let diffOtherInstanceId = $state('')
  let diffResult = $state<InstanceModDiff | null>(null)
  let diffBusy = $state(false)
  let diffError = $state('')

  async function runDiff() {
    if (!activeInstanceId || !diffOtherInstanceId) return
    diffBusy = true
    diffError = ''
    try {
      diffResult = await invoke<InstanceModDiff>('diff_java_instances', {
        instanceA: activeInstanceId,
        instanceB: diffOtherInstanceId,
      })
    } catch (e) {
      diffError = String(e)
    } finally {
      diffBusy = false
    }
  }

  const activeInstance = $derived(instances.find((i) => i.id === activeInstanceId))

  /** Port of `FormatDownloads` (Home.razor.cs:729-734). */
  function formatDownloads(count: number): string {
    if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(1)}M downloads`
    if (count >= 1_000) return `${(count / 1_000).toFixed(1)}K downloads`
    return `${count} downloads`
  }

  /** Hues for generated search-result covers (no picture field on these results). */
  const COVER_HUES = [12, 38, 88, 150, 190, 215, 265, 318]

  /** Stable tint per project name, so a result keeps the same cover between renders. */
  function coverTint(seed: string): string {
    let h = 0
    for (let i = 0; i < seed.length; i++) h = (h * 31 + seed.charCodeAt(i)) >>> 0
    return `hsl(${COVER_HUES[h % COVER_HUES.length]} 55% 55%)`
  }

  /** Port of `FormatSize`. */
  function formatSize(bytes: number): string {
    if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`
    return `${bytes} B`
  }

  function applyInstances(list: JavaInstance[]) {
    instances = list
    if (!activeInstanceId || !list.some((i) => i.id === activeInstanceId)) {
      activeInstanceId = list.find((i) => i.id === settings.JavaActiveInstanceId)?.id ?? list[0]?.id ?? ''
    }
  }

  /** Cached list paints first; always revalidated (other views create/delete instances). */
  async function loadInstances() {
    const cached = peek<JavaInstance[]>('java-instances')
    if (cached) applyInstances(cached)
    try {
      applyInstances(
        await swr<JavaInstance[]>('java-instances', () => invoke<JavaInstance[]>('list_java_instances'), {
          ttlMs: 0,
          onUpdate: applyInstances,
        }),
      )
    } catch (e) {
      error = String(e)
    }
  }

  // Shared with InstanceDetailView, so a change made in either is never shown stale in the other.
  const modsKey = (id: string) => `java-mods:${id}`
  /** `instanceId\0fileName` of mods whose removal is still inside its Undo window: reloads keep them hidden. */
  const pendingModDeletes = new Set<string>()
  const pendingKey = (id: string, file: string) => `${id}\0${file}`

  function applyReport(id: string, r: ModReport) {
    if (id !== activeInstanceId) return
    report = { mods: r.mods.filter((m) => !pendingModDeletes.has(pendingKey(id, m.file_name))), warnings: r.warnings }
  }

  /**
   * Authoritative reload by default (every mutation calls this with no argument, so the cache is
   * dropped and nothing stale is shown). `fresh = false` is the first paint for an instance:
   * cached mods appear instantly and are revalidated in the background.
   */
  async function loadMods(fresh = true) {
    const id = activeInstanceId
    if (!id) {
      report = { mods: [], warnings: [] }
      modsLoading = false
      return
    }
    if (fresh) invalidate(modsKey(id))
    const cached = fresh ? undefined : peek<ModReport>(modsKey(id))
    if (cached) {
      applyReport(id, cached)
      modsLoading = false
    } else if (!fresh) {
      report = { mods: [], warnings: [] }
      modsLoading = true
    }
    error = ''
    try {
      applyReport(
        id,
        await swr<ModReport>(modsKey(id), () => invoke<ModReport>('list_java_mods', { instanceId: id }), {
          ttlMs: 0,
          onUpdate: (next) => applyReport(id, next),
        }),
      )
    } catch (e) {
      error = String(e)
    } finally {
      if (id === activeInstanceId) modsLoading = false
    }
  }

  async function loadScreenshotCount() {
    if (!activeInstanceId) {
      javaScreenshotsCount = null
      return
    }
    try {
      const shots = await invoke<unknown[]>('list_java_screenshots', {
        instanceId: activeInstanceId,
      })
      javaScreenshotsCount = shots.length
    } catch {
      javaScreenshotsCount = null
    }
  }

  // ── Resource packs / shader packs (Phase 3: gl_java::packs) ──────────────
  type JavaPackFile = {
    name: string
    path: string
    kind: string
    size_bytes: number
    modified_at: string
    is_disabled: boolean
  }
  let resourcePacks = $state<JavaPackFile[]>([])
  let shaderPacks = $state<JavaPackFile[]>([])

  async function loadPacks() {
    packsLoading = true
    try {
      await loadPacksInner()
    } finally {
      packsLoading = false
    }
  }

  async function loadPacksInner() {
    if (!activeInstanceId) {
      resourcePacks = []
      shaderPacks = []
      return
    }
    try {
      resourcePacks = (
        await invoke<JavaPackFile[]>('list_java_resourcepacks', {
          instanceId: activeInstanceId,
        })
      ).filter((p) => !pendingFileDeletes.has(p.path))
    } catch {
      resourcePacks = []
    }
    try {
      shaderPacks = (
        await invoke<JavaPackFile[]>('list_java_shaderpacks', {
          instanceId: activeInstanceId,
        })
      ).filter((p) => !pendingFileDeletes.has(p.path))
    } catch {
      shaderPacks = []
    }
  }

  async function addPack(kind: 'resourcepack' | 'shaderpack') {
    if (!activeInstanceId) return
    const selected = await open({ multiple: false, directory: false })
    if (!selected || typeof selected !== 'string') return
    try {
      await invoke(kind === 'resourcepack' ? 'import_java_resourcepack' : 'import_java_shaderpack', {
        instanceId: activeInstanceId,
        sourcePath: selected,
      })
      await loadPacks()
      onToast?.(t('toast.packImported'), 'success')
    } catch (e) {
      onToast?.(t('toast.failedToImportPack', { error: String(e) }), 'error')
    }
  }

  function deletePack(kind: 'resourcepack' | 'shaderpack', pack: JavaPackFile) {
    pendingFileDeletes.add(pack.path)
    deferDelete({
      label: t('toast.fileDeleted', { file: pack.name }),
      hide: () => {
        if (kind === 'resourcepack') resourcePacks = resourcePacks.filter((p) => p.path !== pack.path)
        else shaderPacks = shaderPacks.filter((p) => p.path !== pack.path)
      },
      restore: () => {
        pendingFileDeletes.delete(pack.path)
        void loadPacksInner()
      },
      commit: async () => {
        try {
          await invoke(kind === 'resourcepack' ? 'delete_java_resourcepack' : 'delete_java_shaderpack', {
            path: pack.path,
          })
        } finally {
          pendingFileDeletes.delete(pack.path)
        }
        await loadPacksInner()
        await loadInstalledPacks()
      },
    })
  }

  async function toggleJavaMod(mod: ModInfo) {
    const id = activeInstanceId
    await once('jm-toggle:' + id + ':' + mod.file_name, async () => {
      const enabled = mod.disabled
      const setDisabled = (disabled: boolean) => {
        report = { ...report, mods: report.mods.map((m) => (m.file_name === mod.file_name ? { ...m, disabled } : m)) }
      }
      // Optimistic flip; rolled back if the backend refuses. The authoritative reload replaces the row.
      setDisabled(!enabled)
      try {
        await invoke('set_java_mod_enabled', { instanceId: id, fileName: mod.file_name, enabled })
        await loadMods()
        onToast?.(enabled ? t('toast.fileEnabled', { file: mod.file_name }) : t('toast.fileDisabled', { file: mod.file_name }), 'success')
      } catch (e) {
        if (id === activeInstanceId) setDisabled(mod.disabled)
        error = String(e)
        onToast?.(String(e), 'error')
      }
    })
  }

  function deleteJavaFile(mod: ModInfo) {
    const id = activeInstanceId
    const key = pendingKey(id, mod.file_name)
    pendingModDeletes.add(key)
    deferDelete({
      label: t('toast.fileDeleted', { file: mod.file_name }),
      hide: () => {
        report = { ...report, mods: report.mods.filter((m) => m.file_name !== mod.file_name) }
        if (selectedModFiles.has(mod.file_name)) {
          const next = new Set(selectedModFiles)
          next.delete(mod.file_name)
          selectedModFiles = next
        }
      },
      restore: () => {
        pendingModDeletes.delete(key)
        void loadMods()
      },
      commit: async () => {
        try {
          await invoke('delete_java_mod', { instanceId: id, fileName: mod.file_name })
        } finally {
          pendingModDeletes.delete(key)
        }
        await loadMods()
      },
    })
  }

  // QOL: bulk-select mods for enable/disable/delete instead of one row at a
  // time — useful for e.g. disabling a whole batch while bisecting a crash.
  let modSelectMode = $state(false)
  let selectedModFiles = $state<Set<string>>(new Set())

  function toggleModSelectMode() {
    modSelectMode = !modSelectMode
    selectedModFiles = new Set()
  }
  function toggleModSelected(fileName: string) {
    const next = new Set(selectedModFiles)
    if (next.has(fileName)) next.delete(fileName)
    else next.add(fileName)
    selectedModFiles = next
  }
  const selectedMods = $derived(report.mods.filter((m) => selectedModFiles.has(m.file_name)))

  async function bulkSetEnabled(enabled: boolean) {
    if (bulkBusy) return
    bulkBusy = true
    try {
      await bulkSetEnabledInner(enabled)
    } finally {
      bulkBusy = false
    }
  }

  async function bulkSetEnabledInner(enabled: boolean) {
    for (const mod of selectedMods) {
      try {
        await invoke('set_java_mod_enabled', { instanceId: activeInstanceId, fileName: mod.file_name, enabled })
      } catch {
        // Best-effort — keep going through the rest of the selection.
      }
    }
    await loadMods()
    onToast?.(enabled ? t('toast.enabledCountMods', { count: selectedMods.length }) : t('toast.disabledCountMods', { count: selectedMods.length }), 'success')
  }

  function bulkDeleteMods() {
    if (bulkBusy) return
    const id = activeInstanceId
    const files = selectedMods.map((m) => m.file_name)
    if (files.length === 0) return
    const keys = files.map((f) => pendingKey(id, f))
    for (const k of keys) pendingModDeletes.add(k)
    selectedModFiles = new Set()
    modSelectMode = false
    deferDelete({
      label: t('toast.deletedCountMods', { count: files.length }),
      hide: () => {
        report = { ...report, mods: report.mods.filter((m) => !files.includes(m.file_name)) }
      },
      restore: () => {
        for (const k of keys) pendingModDeletes.delete(k)
        void loadMods()
      },
      commit: async () => {
        for (const fileName of files) {
          try {
            await invoke('delete_java_mod', { instanceId: id, fileName })
          } catch {
            // Best-effort — keep going through the rest of the selection.
          }
          pendingModDeletes.delete(pendingKey(id, fileName))
        }
        await loadMods()
      },
    })
  }

  // Installed-mods tab: filter (All / On / Off, plus Updates once an update
  // check has produced results) and sort (mods with an update first, then by
  // name). Both are derived from state; nothing here writes state it reads.
  type ModsFilter = 'all' | 'on' | 'off' | 'updates' | 'misfit'
  let modsFilter = $state<ModsFilter>('all')
  const updateFileNames = $derived(new Set(modUpdates.map((u) => u.file_name)))
  const misfit = (m: ModInfo) => !!m.made_for && !m.disabled
  const misfitCount = $derived(report.mods.filter(misfit).length)
  const visibleInstalledMods = $derived.by(() => {
    const list = report.mods.filter((m) => {
      if (modsFilter === 'on') return !m.disabled
      if (modsFilter === 'off') return m.disabled
      if (modsFilter === 'updates') return updateFileNames.has(m.file_name)
      if (modsFilter === 'misfit') return misfit(m)
      return true
    })
    list.sort((a, b) => {
      const byUpdate = Number(!updateFileNames.has(a.file_name)) - Number(!updateFileNames.has(b.file_name))
      return byUpdate || a.name.localeCompare(b.name)
    })
    return list
  })

  /**
   * Port of `OpenJavaFolder(kind)` (Home.Clients.cs:572). The original had a
   * JavaInstanceService.OpenFolder(kind) helper; here the instance directory
   * comes from `list_java_instances` and the subfolder is opened with the
   * existing generic `open_folder` command (which creates it if missing,
   * matching the original's behaviour). `mods` keeps the dedicated
   * `open_java_mods_folder` command.
   */
  async function openJavaFolder(kind: string) {
    try {
      if (kind === 'mods') {
        await invoke('open_java_mods_folder', { instanceId: activeInstanceId })
        return
      }
      if (kind === 'screenshots') {
        await invoke('open_java_screenshots_folder', { instanceId: activeInstanceId })
        return
      }
      const dir = activeInstance?.directory
      if (!dir) {
        error = 'No active Java instance.'
        return
      }
      await invoke('open_folder', { path: `${dir}\\${kind}` })
    } catch (e) {
      error = String(e)
    }
  }

  /** Port of `OnOpenDatapacksTab` (Home.Datapacks.cs:17). */
  function onOpenDatapacksTab() {
    javaModsTab = 'datapacks'
    loadJavaWorldsForDatapacks()
    // The original refreshed javaWorldsList / javaDatapacks here; no
    // list_java_worlds or list_java_datapacks command exists yet.
  }

  loadInstances().then(() => {
    void loadMods(false)
    loadScreenshotCount()
    loadPacks()
  })

  $effect(() => {
    activeInstanceId
    untrack(() => {
      noFitting = new Set()
      modUpdates = []
      modsFilter = 'all'
      void loadMods(false)
      loadScreenshotCount()
      loadPacks()
    })
  })
</script>

{#snippet errorRow(message: string, retry?: () => void)}
  <div class="jm-error-row" role="alert">
    <i class="fa-solid fa-circle-exclamation"></i>
    <span class="jm-error-msg">{message}</span>
    {#if retry}
      <button type="button" class="btn-sm" onclick={retry} onmousedown={(e) => e.stopPropagation()}>
        <i class="fa-solid fa-rotate"></i> {t('common.retry')}
      </button>
    {/if}
  </div>
{/snippet}

<PanelHeader title="Mods & content" {onBack}>
  {#snippet lead()}
    {#if activeInstance}
      <span class="jm-for">for</span>
      {#if instances.length > 1}
        <select class="setting-select jm-for-select" bind:value={activeInstanceId} aria-label="Instance to manage">
          {#each instances as inst (inst.id)}
            <option value={inst.id}>{inst.name}</option>
          {/each}
        </select>
      {:else}
        <span class="jm-for-name">{activeInstance.name}</span>
      {/if}
    {/if}
  {/snippet}
  {#snippet extraActions()}
    {#if javaModsTab === 'modrinth' || javaModsTab === 'curseforge' || javaModsTab === 'mods'}
      <ViewModeToggle mode={javaModsViewMode} onChange={setJavaModsViewMode} />
    {/if}
  {/snippet}
</PanelHeader>

<SubTabs
  strip="packs-addons"
  active={javaModsTab === 'modrinth' || javaModsTab === 'curseforge' ? 'addons' : javaModsTab === 'mods' ? 'installed' : ''}
  edition="java"
  onNavigate={(k, s) => {
    if (k === 'addons') javaModsTab = 'modrinth'
    else if (k === 'installed') javaModsTab = 'mods'
    else onNavigate?.(k, s)
  }}
/>

{#snippet sectionLinks()}
  <nav class="jm-aside-card" aria-label={t('tt.modsAddonsSections')}>
    <span class="jm-aside-label">More for this instance</span>
    <div class="jm-aside-chips">
      <button type="button" class="jm-chip" onclick={() => (javaModsTab = 'loaders')} onmousedown={(e) => e.stopPropagation()}>Loaders</button>
      <button type="button" class="jm-chip" onclick={() => (javaModsTab = 'assets')} onmousedown={(e) => e.stopPropagation()}>Assets</button>
      <button type="button" class="jm-chip" onclick={() => onOpenDatapacksTab()} onmousedown={(e) => e.stopPropagation()}>Datapacks</button>
      <button type="button" class="jm-chip" onclick={() => (javaModsTab = 'tools')} onmousedown={(e) => e.stopPropagation()}>Tools</button>
      <button type="button" class="jm-chip" onclick={() => onNavigate('sync-packs')} onmousedown={(e) => e.stopPropagation()}>Sync packs</button>
      <button type="button" class="jm-chip" onclick={() => onNavigate('pack-tools')} onmousedown={(e) => e.stopPropagation()}>Pack tools</button>
    </div>
  </nav>
{/snippet}

<!--
  IA change: "Mods & Addons" is the single biggest panel in the app (7
  sub-sections), and a wrapping horizontal tab strip meant the active
  section's content started at a different vertical position depending on
  how many rows the tabs themselves wrapped to. Master-detail — a fixed-width
  vertical rail (same pattern as SettingsView's category rail) + a content
  pane that always starts at the same place — needs the panel's wide mode to
  have room for a rail without squeezing the content (see
  WIDE_DASHBOARD_VIEWS in App.svelte).
-->
<div class={javaModsTab === 'curseforge' || javaModsTab === 'modrinth' ? 'jm-layout-browse' : 'settings-layout'}>
  {#if javaModsTab !== 'curseforge' && javaModsTab !== 'modrinth'}
  <nav class="settings-nav-rail" aria-label={t('tt.modsAddonsSections')}>
    <button
      type="button"
      class="settings-nav-btn {javaModsTab === 'loaders' ? 'active' : ''}"
      onclick={() => (javaModsTab = 'loaders')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <i class="fa-solid fa-screwdriver-wrench"></i> Loaders
    </button>
    <button
      type="button"
      class="settings-nav-btn {javaModsTab === 'mods' ? 'active' : ''}"
      onclick={() => (javaModsTab = 'mods')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <i class="fa-solid fa-puzzle-piece"></i> Mods
      <span class="settings-nav-btn-count">{report.mods.length}</span>
    </button>
    <button
      type="button"
      class="settings-nav-btn {javaModsTab === 'assets' ? 'active' : ''}"
      onclick={() => (javaModsTab = 'assets')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <i class="fa-solid fa-image"></i> Assets
    </button>
    <button
      type="button"
      class="settings-nav-btn {javaModsTab === 'datapacks' ? 'active' : ''}"
      onclick={() => onOpenDatapacksTab()}
      onmousedown={(e) => e.stopPropagation()}
    >
      <i class="fa-solid fa-cubes-stacked"></i> Datapacks
    </button>
    <button
      type="button"
      class="settings-nav-btn {javaModsTab === 'tools' ? 'active' : ''}"
      onclick={() => (javaModsTab = 'tools')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <i class="fa-solid fa-toolbox"></i> Tools
    </button>
    <button
      type="button"
      class="settings-nav-btn"
      onclick={() => (javaModsTab = 'curseforge')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <img class="jm-rail-logo" src="/images/loaders/curseforge.svg" alt="" /> CurseForge
    </button>
    <button
      type="button"
      class="settings-nav-btn"
      onclick={() => (javaModsTab = 'modrinth')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <img class="jm-rail-logo" src="/images/loaders/modrinth.svg" alt="" /> Modrinth
    </button>
    <button type="button" class="settings-nav-btn" onclick={() => onNavigate('sync-packs')} onmousedown={(e) => e.stopPropagation()}>
      <i class="fa-solid fa-arrows-rotate"></i> Sync packs
    </button>
    <button type="button" class="settings-nav-btn" onclick={() => onNavigate('pack-tools')} onmousedown={(e) => e.stopPropagation()}>
      <i class="fa-solid fa-compress"></i> Pack tools
    </button>
  </nav>
  {/if}

  <div class="settings-content">

{#if javaModsTab !== 'curseforge' && javaModsTab !== 'modrinth'}
  <div class="panel-body jm-pt6">
    {#if error}{@render errorRow(error, () => void loadMods())}{/if}

    {#if activeInstance}
      {@const ctxInfo = describeInstance(activeInstance)}
      <!-- Everything in this panel acts on one instance — say which, and
           let it be switched here, instead of a bare unlabeled dropdown
           that only appeared once there were two instances. -->
      <div class="jm-context" style="--inst: {instanceColor(activeInstance)}">
        <span class="lib-icon" aria-hidden="true">
          {instanceInitials(activeInstance.name)}
          <span class="lib-icon-badge"><img src={loaderMeta(ctxInfo.loader).img} alt="" /></span>
        </span>
        <span class="jm-context-text">
          <span class="jm-context-eyebrow">Managing</span>
          <span class="jm-context-name">{activeInstance.name}</span>
        </span>
        <span class="lib-meta">
          <span class="lib-loader loader-{ctxInfo.loader}">{loaderMeta(ctxInfo.loader).label}</span>
          <span>{ctxInfo.mc || 'Default version'}</span>
        </span>
        {#if instances.length > 1}
          <select class="setting-select" bind:value={activeInstanceId} aria-label="Instance to manage">
            {#each instances as inst (inst.id)}
              <option value={inst.id}>{inst.name}</option>
            {/each}
          </select>
        {/if}
      </div>
    {/if}

    {#if javaModsTab === 'loaders'}
      {#if activeInstance}
        <!-- The loader belongs to the instance (and its own Minecraft
             version), not to the launcher-wide "default version" this tab
             used to key off — which showed "No version selected" for a
             perfectly good Fabric instance. -->
        <div class="jm-loader-card">
          <span class="jm-row-title">Mod loader for {activeInstance.name}</span>
          <small class="jm-dim">
            Mods only load when their loader matches. Switching installs the loader for this instance's
            Minecraft version; already-downloaded mods stay in the mods folder.
          </small>
          <LoaderPicker instance={activeInstance} onChanged={() => void loadInstances()} {onToast} />
        </div>
      {:else}
        <div class="empty-state">
          <i class="fa-solid fa-layer-group"></i>
          <span>No instance yet</span>
          <small>Create an instance first, then pick its mod loader here.</small>
          <button type="button" class="btn-sm btn-primary" onclick={() => onNavigate?.('instance-wizard')}>
            <i class="fa-solid fa-plus"></i> New instance
          </button>
        </div>
      {/if}
    {:else if javaModsTab === 'mods'}
      {#if report.mods.length > 0}
        <div class="version-row jm-toolbar">
          <button
            class="btn-sm btn-primary"
            disabled={checkingUpdates || !activeInstanceId}
            onclick={checkForModUpdates}
            onmousedown={(e) => e.stopPropagation()}
          >
            {#if checkingUpdates}<span class="spinner"></span>{:else}<i class="fa-solid fa-cloud-arrow-down"
              ></i>{/if} Check for updates
          </button>
          <button
            class="btn-sm"
            disabled={bisectBusy}
            data-tooltip={t('tt.toggleEveryModOffAtOnce')}
            onclick={toggleAllMods}
            onmousedown={(e) => e.stopPropagation()}
          >
            {#if bisectBusy}<span class="spinner"></span>{:else}<i
                class="fa-solid {anyModEnabled ? 'fa-toggle-off' : 'fa-toggle-on'}"
              ></i>{/if}
            {anyModEnabled ? 'Disable all' : 'Enable all'}
          </button>
          {#if instances.length > 1}
            <button
              class="btn-sm"
              onclick={() => (showDiff = !showDiff)}
              onmousedown={(e) => e.stopPropagation()}
            >
              <i class="fa-solid fa-code-compare"></i> Compare instance
            </button>
          {/if}
          <button
            class="btn-sm"
            onclick={exportModList}
            onmousedown={(e) => e.stopPropagation()}
            data-tooltip={t('tt.saveThisInstanceSModList')}
          >
            <i class="fa-solid fa-file-export"></i> Export list
          </button>
          <button
            class="btn-sm {modSelectMode ? 'active' : ''}"
            onclick={toggleModSelectMode}
            onmousedown={(e) => e.stopPropagation()}
          >
            <i class="fa-solid fa-check-double"></i> {modSelectMode ? 'Cancel' : 'Select'}
          </button>
        </div>

        {#if modSelectMode}
          <div class="version-row jm-bulkbar">
            <span class="version-sub">{selectedModFiles.size} selected</span>
            <button class="btn-sm" onclick={() => bulkSetEnabled(false)} disabled={selectedModFiles.size === 0 || bulkBusy}>
              <i class="fa-solid fa-toggle-off"></i> Disable selected
            </button>
            <button class="btn-sm" onclick={() => bulkSetEnabled(true)} disabled={selectedModFiles.size === 0 || bulkBusy}>
              <i class="fa-solid fa-toggle-on"></i> Enable selected
            </button>
            <button class="btn-sm jm-danger" onclick={bulkDeleteMods} disabled={selectedModFiles.size === 0 || bulkBusy}>
              <i class="fa-solid fa-trash"></i> Delete selected
            </button>
          </div>
        {/if}

        {#if showDiff}
          <div class="mod-warnings jm-mb8">
            <div class="mod-warnings-head jm-split">
              <span><i class="fa-solid fa-code-compare"></i> Compare mods against another instance</span>
              <button
                class="panel-icon-btn"
                onclick={() => (showDiff = false)}
                onmousedown={(e) => e.stopPropagation()}
                aria-label={t('tt.close')}><i class="fa-solid fa-xmark"></i></button
              >
            </div>
            <div class="jm-diff-row">
              <select class="setting-select jm-grow" bind:value={diffOtherInstanceId}>
                <option value="">{t('x.chooseAnInstance')}</option>
                {#each instances.filter((i) => i.id !== activeInstanceId) as inst (inst.id)}
                  <option value={inst.id}>{inst.name}</option>
                {/each}
              </select>
              <button
                class="btn-sm"
                disabled={!diffOtherInstanceId || diffBusy}
                onclick={runDiff}
                onmousedown={(e) => e.stopPropagation()}
              >
                {#if diffBusy}<span class="spinner"></span>{:else}Diff{/if}
              </button>
            </div>
            {#if diffError}{@render errorRow(diffError, () => void runDiff())}{/if}
            {#if diffResult}
              <div class="mod-warning-item">
                <strong>Only in {activeInstance?.name ?? 'this instance'}</strong>
                ({diffResult.only_a.length}):
                {diffResult.only_a.map((m) => m.name).join(', ') || 'none'}
              </div>
              <div class="mod-warning-item">
                <strong>Only in {instances.find((i) => i.id === diffOtherInstanceId)?.name ?? 'the other instance'}</strong>
                ({diffResult.only_b.length}):
                {diffResult.only_b.map((m) => m.name).join(', ') || 'none'}
              </div>
              <div class="mod-warning-item">
                <strong>{t('x.differentVersionInBoth')}</strong> ({diffResult.different_version.length}):
                {diffResult.different_version.map((p) => p.a.name).join(', ') || 'none'}
              </div>
            {/if}
          </div>
        {/if}

        {#if updateCheckError}{@render errorRow(updateCheckError, () => void checkForModUpdates())}{/if}
        {#if lastUpdateSnapshot}
          <div class="mod-warnings jm-mb8">
            <div class="mod-warnings-head jm-split">
              <span
                ><i class="fa-solid fa-clock-rotate-left"></i>
                Snapshot from {new Date(lastUpdateSnapshot.created_unix * 1000).toLocaleString()}
                ({lastUpdateSnapshot.files.length} mod file{lastUpdateSnapshot.files.length === 1 ? '' : 's'})</span
              >
              <button
                class="btn-sm"
                disabled={rollingBack || updatingAll || updatingFile !== null}
                onclick={rollBackLastUpdate}
                onmousedown={(e) => e.stopPropagation()}
              >
                {#if rollingBack}<span class="spinner"></span>{:else}Roll back{/if}
              </button>
            </div>
          </div>
        {/if}
        {#if modUpdates.length > 0}
          <div class="mod-warnings jm-mb8">
            <div class="mod-warnings-head jm-split">
              <span
                ><i class="fa-solid fa-cloud-arrow-down"></i>
                {modUpdates.length} update{modUpdates.length === 1 ? '' : 's'} available</span
              >
              <button
                class="btn-sm btn-primary"
                disabled={updatingAll || updatingFile !== null}
                onclick={applyAllModUpdates}
                onmousedown={(e) => e.stopPropagation()}
              >
                {#if updatingAll}<span class="spinner"></span>{:else}Update all ({modUpdates.length}){/if}
              </button>
            </div>
            {#each modUpdates as u (u.file_name)}
              <div class="mod-warning-item jm-row-flex">
                <span class="jm-grow">{u.name} → {u.available.name}</span>
                {#if u.available.changelog}
                  <button
                    class="panel-icon-btn"
                    aria-label={t('tt.viewChangelog')}
                    onclick={() => (changelogFor = changelogFor?.file_name === u.file_name ? null : u)}
                    onmousedown={(e) => e.stopPropagation()}
                    data-tooltip={t('tt.viewChangelog')}
                  >
                    <i class="fa-solid fa-scroll"></i>
                  </button>
                {/if}
                <button
                  class="btn-sm"
                  disabled={updatingFile === u.file_name || updatingAll}
                  onclick={() => applyModUpdate(u)}
                  onmousedown={(e) => e.stopPropagation()}
                >
                  {#if updatingFile === u.file_name}<span class="spinner"></span>{:else}Update{/if}
                </button>
              </div>
              {#if changelogFor?.file_name === u.file_name}
                <pre class="mod-warning-item jm-changelog">{u.available.changelog}</pre>
              {/if}
            {/each}
          </div>
        {/if}
      {/if}

      {#if report.warnings.length > 0}
        <div class="mod-warnings">
          <div class="mod-warnings-head">
            <i class="fa-solid fa-triangle-exclamation"></i>
            {report.warnings.length} potential issue{report.warnings.length === 1 ? '' : 's'}
          </div>
          {#each report.warnings as w}
            <div class="mod-warning-item">{w}</div>
          {/each}
        </div>
      {/if}
      {#if modsLoading && report.mods.length === 0}
        <ListSkeleton rows={4} />
      {:else if report.mods.length === 0}
        <div class="empty-state">
          <i class="fa-solid fa-puzzle-piece"></i>
          <span>{t('empty.noLocalMods')}</span>
          <small>{t('empty.dropJarsIntoActiveInstanceMods')}</small>
          <button
            class="btn-sm jm-mt6"
            onclick={() => openJavaFolder('mods')}
            onmousedown={(e) => e.stopPropagation()}
          >
            <i class="fa-solid fa-folder-open"></i> Open mods folder
          </button>
        </div>
      {:else}
        {#if misfitCount > 1}
          <div class="jm-misfit-line" role="status">
            <span>{misfitCount} mods are made for another Minecraft version</span>
            <button type="button" class="btn-sm" aria-pressed={modsFilter === 'misfit'} onclick={() => (modsFilter = modsFilter === 'misfit' ? 'all' : 'misfit')}>
              {modsFilter === 'misfit' ? 'Show all mods' : 'Show only those'}
            </button>
          </div>
        {/if}
        <div class="jm-filter-row">
          <div class="inst-seg" role="group" aria-label="Filter installed mods">
            <button
              type="button"
              class:active={modsFilter === 'all'}
              aria-pressed={modsFilter === 'all'}
              onclick={() => (modsFilter = 'all')}
            >All</button>
            <button
              type="button"
              class:active={modsFilter === 'on'}
              aria-pressed={modsFilter === 'on'}
              onclick={() => (modsFilter = 'on')}
            >On</button>
            <button
              type="button"
              class:active={modsFilter === 'off'}
              aria-pressed={modsFilter === 'off'}
              onclick={() => (modsFilter = 'off')}
            >Off</button>
            {#if modUpdates.length > 0}
              <button
                type="button"
                class:active={modsFilter === 'updates'}
                aria-pressed={modsFilter === 'updates'}
                onclick={() => (modsFilter = 'updates')}
              >Updates</button>
            {/if}
          </div>
          <span class="jm-inst-head">Mods · {report.mods.filter((m) => !m.disabled).length} of {report.mods.length} enabled</span>
        </div>
        {#if visibleInstalledMods.length === 0}
          <div class="empty-state">
            <i class="fa-solid fa-filter"></i>
            <span>
              {modsFilter === 'on'
                ? 'No mods are turned on'
                : modsFilter === 'off'
                  ? 'No mods are turned off'
                  : modsFilter === 'updates'
                    ? 'No updates are available'
                    : modsFilter === 'misfit'
                      ? 'Every mod that is on fits this version'
                      : 'No mods to show'}
            </span>
            <button type="button" class="btn-sm" onclick={() => (modsFilter = 'all')}>Show all mods</button>
          </div>
        {:else}
        <div class="version-list jm-inst-list" class:jm-grid={javaModsViewMode === 'grid'}>
        {#each visibleInstalledMods as mod (mod.file_name)}
          {@const fix = modUpdates.find((u) => u.file_name === mod.file_name)}
          <div
            class="version-row jm-mod-row"
            class:jm-has-misfit={misfit(mod)}
            class:jm-selected={modSelectMode && selectedModFiles.has(mod.file_name)}
          >
            {#if modSelectMode}
              <button
                type="button"
                class="jm-icon-btn"
                onclick={() => toggleModSelected(mod.file_name)}
                onmousedown={(e) => e.stopPropagation()}
                aria-label={selectedModFiles.has(mod.file_name) ? `Deselect ${mod.name}` : `Select ${mod.name}`}
              >
                {#if selectedModFiles.has(mod.file_name)}
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="4"/><path d="M8 12l3 3 5-6"/></svg>
                {:else}
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="4"/></svg>
                {/if}
              </button>
            {/if}
            <span class="jm-mod-tile" aria-hidden="true">{mod.name.slice(0, 2)}</span>
            <div class="version-meta">
              <span class="version-name" class:jm-disabled={mod.disabled}>{mod.name}</span>
              <span class="version-sub" data-tooltip={mod.file_name}
                >{mod.file_name}{mod.required_deps.length === 0 ? '' : ` · Requires ${mod.required_deps.join(', ')}`}</span
              >
              {#if misfit(mod)}
                <span class="jm-misfit">
                  <span>Made for Minecraft {mod.made_for}</span>
                  {#if fix}
                    <button type="button" class="btn-sm" disabled={updatingFile !== null || updatingAll} onclick={() => applyModUpdate(fix)}>
                      {#if updatingFile === mod.file_name}<span class="spinner"></span>{/if}
                      Install {fix.available.name}
                    </button>
                  {:else if noFitting.has(mod.file_name)}
                    <span class="jm-dim">No fitting version found on Modrinth</span>
                  {:else}
                    <button type="button" class="btn-sm" disabled={findingFor !== '' || checkingUpdates} onclick={() => findFittingVersion(mod)}>
                      {#if findingFor === mod.file_name}<span class="spinner"></span>{/if}
                      Find a fitting version
                    </button>
                  {/if}
                </span>
              {/if}
            </div>
            <button
              type="button"
              class="jm-switch {mod.disabled ? '' : 'on'}"
              onclick={() => toggleJavaMod(mod)}
              onmousedown={(e) => e.stopPropagation()}
              aria-label={mod.disabled ? `Enable ${mod.name}` : `Disable ${mod.name}`}
              aria-pressed={!mod.disabled}
            >
              <span></span>
            </button>
            <details class="jm-more">
              <summary class="jm-icon-btn" aria-label="More actions" onmousedown={(e) => e.stopPropagation()}>
                <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.75"/><circle cx="12" cy="12" r="1.75"/><circle cx="19" cy="12" r="1.75"/></svg>
              </summary>
              <div class="jm-more-menu">
                <button
                  type="button"
                  class="jm-menu-item jm-danger"
                  onclick={() => deleteJavaFile(mod)}
                  aria-label={`Delete ${mod.name}`}
                >
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/></svg>
                  Delete
                </button>
              </div>
            </details>
          </div>
        {/each}
        </div>
        {/if}
        <div class="jm-center-pad-sm">
          <button
            class="btn-sm"
            onclick={() => openJavaFolder('mods')}
            onmousedown={(e) => e.stopPropagation()}
          >
            <i class="fa-solid fa-folder-open"></i> Open mods folder
          </button>
        </div>
      {/if}
    {:else if javaModsTab === 'assets'}
      <div class="client-card-cols">
      <div class="client-card">
        <div class="client-card-header">
          <div
            class="client-card-icon jm-tile jm-tile--green"
          >
            <i class="fa-solid fa-image"></i>
          </div>
          <div class="client-card-meta">
            <span class="client-card-name">{t('x.resourcePacks')}</span>
            <span class="client-card-sub jm-dim"
              >{resourcePacks.length} pack(s)</span
            >
          </div>
          <div class="client-card-actions">
            <IconBtn
              icon="fa-solid fa-upload"
              title="Import resource pack"
              onClick={() => addPack('resourcepack')}
              onMouseDown={(e) => e.stopPropagation()}
            />
            <IconBtn
              icon="fa-solid fa-folder-open"
              title="Open folder"
              onClick={() => openJavaFolder('resourcepacks')}
              onMouseDown={(e) => e.stopPropagation()}
            />
          </div>
        </div>
        {#if packsLoading && resourcePacks.length === 0}
          <ListSkeleton rows={2} />
        {:else if resourcePacks.length === 0}
          <div class="empty-state">
            <i class="fa-solid fa-image"></i>
            <span>No resource packs yet</span>
          </div>
        {/if}
        {#each resourcePacks as pack (pack.path)}
          <div class="version-row jm-indent">
            <div class="version-meta">
              <span class="version-name">{pack.name}</span>
              <span class="version-sub">{formatSize(pack.size_bytes)}</span>
            </div>
            <button
              class="btn-sm"
              onclick={() => deletePack('resourcepack', pack)}
              aria-label={`Delete ${pack.name}`}
              data-tooltip="Delete"
            >
              <i class="fa-solid fa-trash"></i>
            </button>
          </div>
        {/each}
      </div>
      <div class="client-card">
        <div class="client-card-header">
          <div
            class="client-card-icon jm-tile jm-tile--orange"
          >
            <i class="fa-solid fa-sun"></i>
          </div>
          <div class="client-card-meta">
            <span class="client-card-name">{t('x.shaderPacks')}</span>
            <span class="client-card-sub jm-dim"
              >{shaderPacks.length} pack(s)</span
            >
          </div>
          <div class="client-card-actions">
            <IconBtn
              icon="fa-solid fa-upload"
              title="Import shader pack"
              onClick={() => addPack('shaderpack')}
              onMouseDown={(e) => e.stopPropagation()}
            />
            <IconBtn
              icon="fa-solid fa-folder-open"
              title="Open folder"
              onClick={() => openJavaFolder('shaderpacks')}
              onMouseDown={(e) => e.stopPropagation()}
            />
          </div>
        </div>
        {#if packsLoading && shaderPacks.length === 0}
          <ListSkeleton rows={2} />
        {:else if shaderPacks.length === 0}
          <div class="empty-state">
            <i class="fa-solid fa-sun"></i>
            <span>No shader packs yet</span>
          </div>
        {/if}
        {#each shaderPacks as pack (pack.path)}
          <div class="version-row jm-indent">
            <div class="version-meta">
              <span class="version-name">{pack.name}</span>
              <span class="version-sub">{formatSize(pack.size_bytes)}</span>
            </div>
            <button
              class="btn-sm"
              onclick={() => deletePack('shaderpack', pack)}
              aria-label={`Delete ${pack.name}`}
              data-tooltip="Delete"
            >
              <i class="fa-solid fa-trash"></i>
            </button>
          </div>
        {/each}
      </div>
      <div class="client-card">
        <div class="client-card-header">
          <div
            class="client-card-icon jm-tile jm-tile--accent"
          >
            <i class="fa-solid fa-map"></i>
          </div>
          <div class="client-card-meta">
            <span class="client-card-name">{t('x.savesWorlds')}</span>
            <span class="client-card-sub jm-dim">{t('x.openYourWorldsFolder')}</span>
          </div>
          <div class="client-card-actions">
            <IconBtn
              icon="fa-solid fa-folder-open"
              title="Open folder"
              onClick={() => openJavaFolder('saves')}
              onMouseDown={(e) => e.stopPropagation()}
            />
          </div>
        </div>
      </div>
      <div class="client-card">
        <div class="client-card-header">
          <div
            class="client-card-icon jm-tile jm-tile--red"
          >
            <i class="fa-solid fa-camera"></i>
          </div>
          <div class="client-card-meta">
            <span class="client-card-name">{t('panel.screenshots')}</span>
            <span class="client-card-sub jm-dim"
              >{javaScreenshotsCount ?? '—'} screenshot(s)</span
            >
          </div>
          <div class="client-card-actions">
            <IconBtn
              icon="fa-solid fa-folder-open"
              title="Open folder"
              onClick={() => openJavaFolder('screenshots')}
              onMouseDown={(e) => e.stopPropagation()}
            />
          </div>
        </div>
      </div>
      <div class="client-card">
        <div class="client-card-header">
          <div
            class="client-card-icon jm-tile jm-tile--orange"
          >
            <i class="fa-solid fa-drafting-compass"></i>
          </div>
          <div class="client-card-meta">
            <span class="client-card-name">{t('x.schematics')}</span>
            <span class="client-card-sub jm-dim"
              >{schematicCount === null
                ? '—'
                : `${schematicCount} file${schematicCount === 1 ? '' : 's'}`}</span
            >
          </div>
          <div class="client-card-actions">
            <IconBtn
              icon="fa-solid fa-folder-open"
              title="Open folder"
              onClick={() => openJavaFolder('schematics')}
              onMouseDown={(e) => e.stopPropagation()}
            />
          </div>
        </div>
      </div>
      </div>
    {:else if javaModsTab === 'datapacks'}
      <label class="modal-input-label" for="datapacks-world">{t('label.world')}</label>
      <select
        id="datapacks-world"
        class="setting-select jm-select-full"
        bind:value={datapacksWorldName}
        onclick={(e) => e.stopPropagation()}
      >
        <option value="">Select a world…</option>
        {#each javaWorldsList as w (w.name)}
          <option value={w.name}>{w.name}</option>
        {/each}
      </select>

      {#if !datapacksWorldName}
        <div class="empty-state">
          <i class="fa-solid fa-cubes-stacked"></i>
          <span>{t('empty.pickWorldAbove')}</span>
          <small>{t('empty.datapacksAreInstalledPerWorldNot')}</small>
        </div>
      {:else if datapacksLoading && javaDatapacks.length === 0}
        <ListSkeleton rows={3} />
      {:else if javaDatapacks.length === 0}
        <div class="empty-state">
          <i class="fa-solid fa-cubes-stacked"></i>
          <span>No datapacks in "{datapacksWorldName}"</span>
          <button
            class="btn-sm jm-mt6"
            disabled={datapacksBusy}
            onclick={addJavaDatapack}
          >
            <i class="fa-solid fa-upload"></i> Add datapack (.zip)
          </button>
        </div>
      {:else}
        {#each javaDatapacks as pack (pack.path)}
          <div class="version-row">
            <div class="version-meta">
              <span class="version-name">{pack.name}</span>
              <span class="version-sub">{formatSize(pack.size_bytes)} · {pack.modified_at}</span>
            </div>
            <button
              class="btn-sm"
              disabled={datapacksBusy}
              onclick={() => deleteJavaDatapack(pack)}
              aria-label={`Delete ${pack.name}`}
              data-tooltip="Delete"
            >
              <i class="fa-solid fa-trash"></i>
            </button>
          </div>
        {/each}
        <div class="jm-center-pad">
          <button class="btn-sm" disabled={datapacksBusy} onclick={addJavaDatapack}>
            <i class="fa-solid fa-upload"></i> Add datapack (.zip)
          </button>
          <button class="btn-sm" onclick={openJavaDatapacksFolder}>
            <i class="fa-solid fa-folder-open"></i> Open folder
          </button>
        </div>
      {/if}
    {:else if javaModsTab === 'tools'}
      <div class="client-card">
        <div class="client-card-header">
          <div
            class="client-card-icon jm-tile jm-tile--accent"
          >
            <i class="fa-solid fa-box-archive"></i>
          </div>
          <div class="client-card-meta">
            <span class="client-card-name">{t('x.backupSaves')}</span>
            <span class="client-card-sub jm-dim"
              >{t('x.zipYourWorldsBeforeARiskyUpdate')}</span
            >
          </div>
          <div class="client-card-actions">
            <IconBtn icon="fa-solid fa-download" title="Back up worlds" onClick={backupSaves} />
          </div>
        </div>
      </div>
      <div class="client-card">
        <div class="client-card-header">
          <div
            class="client-card-icon jm-tile jm-tile--green"
          >
            <i class="fa-solid fa-file-zipper"></i>
          </div>
          <div class="client-card-meta">
            <span class="client-card-name">{t('x.exportModpack')}</span>
            <span class="client-card-sub jm-dim"
              >Bundle mods + config into a shareable zip</span
            >
          </div>
          <div class="client-card-actions">
            <IconBtn icon="fa-solid fa-file-export" title="Export modpack" onClick={exportModpack} />
          </div>
        </div>
      </div>
      <div class="client-card">
        <div class="client-card-header">
          <div
            class="client-card-icon jm-tile jm-tile--orange"
          >
            <i class="fa-solid fa-clone"></i>
          </div>
          <div class="client-card-meta">
            <span class="client-card-name">{t('x.duplicateInstance')}</span>
            <span class="client-card-sub jm-dim"
              >Clone your active instance with all mods &amp; config</span
            >
          </div>
          <div class="client-card-actions">
            <IconBtn
              disabled={duplicateBusy || !activeInstanceId}
              icon="fa-solid fa-copy"
              title="Duplicate active instance"
              onClick={duplicateActiveInstance}
            />
          </div>
        </div>
      </div>
    {/if}
  </div>
{/if}

{#if javaModsTab === 'curseforge' || javaModsTab === 'modrinth'}
  {@const mr = javaModsTab === 'modrinth'}
  <div class="panel-body jm-browse">
    <div class="jm-search-row">
      <label class="jm-search">
        <i class="fa-solid fa-magnifying-glass"></i>
        <input
          type="search"
          aria-label="Search mods"
          placeholder={mr ? t('ph.searchModrinth') : t('ph.searchCurseforgeJava')}
          bind:value={searchText}
          onkeydown={(e) => {
            e.stopPropagation()
            if (e.key === 'Enter') void (mr ? searchModrinth() : searchCurseForgeMods())
          }}
        />
      </label>
      <button type="button" class="jm-chip jm-filters-btn" class:on={filtersOpen} aria-expanded={filtersOpen} onclick={() => (filtersOpen = !filtersOpen)}>Filters</button>
    </div>

    <aside class="jm-browse-aside" class:open={filtersOpen}>
      <div class="jm-aside-card jm-fold">
        <div class="jm-aside-group">
          <span class="jm-aside-label">Source</span>
          <div class="jm-aside-chips">
            <button type="button" class="jm-chip" class:on={mr} aria-pressed={mr} onclick={() => (javaModsTab = 'modrinth')}>Modrinth</button>
            <button type="button" class="jm-chip" class:on={!mr} aria-pressed={!mr} onclick={() => (javaModsTab = 'curseforge')}>CurseForge</button>
          </div>
        </div>
        <div class="jm-aside-group">
          <span class="jm-aside-label">Type</span>
          <div class="jm-aside-chips">
            {#if mr}
              {#each MR_CATEGORIES as cat (cat.key)}
                <button type="button" class="jm-chip" class:on={mrType === cat.key} aria-pressed={mrType === cat.key} onclick={() => selectType(cat.key)}>{cat.label}</button>
              {/each}
            {:else}
              {#each CF_CATEGORIES as cat (cat.key)}
                <button type="button" class="jm-chip" class:on={cfCategory === cat.key} aria-pressed={cfCategory === cat.key} onclick={() => (cfCategory = cat.key)}>{cat.label}</button>
              {/each}
            {/if}
          </div>
        </div>
        {#if mr}
          <div class="jm-aside-group">
            <span class="jm-aside-label">Sort</span>
            <div class="jm-aside-chips">
              {#each SORTS as o (o.id)}
                <button type="button" class="jm-chip" class:on={mrSort === o.id} aria-pressed={mrSort === o.id} onclick={() => (mrSort = o.id)}>{o.label}</button>
              {/each}
            </div>
          </div>
          {#if mrType === 'mod'}
            <div class="jm-aside-group">
              <span class="jm-aside-label">Category</span>
              <div class="jm-aside-chips">
                {#each TOPICS.filter((c, i) => allTopics || i < 2 || c.id === mrTopic) as c (c.id)}
                  <button type="button" class="jm-chip" class:on={mrTopic === c.id} aria-pressed={mrTopic === c.id} onclick={() => (mrTopic = mrTopic === c.id ? '' : c.id)}>{c.label}</button>
                {/each}
                <button type="button" class="jm-chip" aria-expanded={allTopics} onclick={() => (allTopics = !allTopics)}>{allTopics ? 'Less' : 'More'}</button>
              </div>
            </div>
          {/if}
          <details class="jm-more-filters">
            <summary>More filters</summary>
            <div class="jm-more-body">
              {#if fitting}
                <span class="jm-dim">Loader and Minecraft version follow the instance. Turn on "Show what does not fit" to choose them.</span>
              {:else}
                {#if usesLoaders}
                  <div class="jm-aside-group">
                    <span class="jm-aside-label">Loader</span>
                    <div class="jm-aside-chips">
                      {#each LOADER_CHIPS as l (l)}
                        <button type="button" class="jm-chip" class:on={pickedLoaders.includes(l)} aria-pressed={pickedLoaders.includes(l)} onclick={() => toggleLoader(l)}>{loaderMeta(l).label}</button>
                      {/each}
                    </div>
                  </div>
                {/if}
                <label class="jm-aside-group">
                  <span class="jm-aside-label">{t('x.mcVersion')}</span>
                  <input class="setting-input" bind:value={pickedVersion} placeholder="e.g. 1.21.1" onkeydown={(e) => e.stopPropagation()} />
                </label>
              {/if}
              <label class="jm-aside-group">
                <span class="jm-aside-label">{t('label.category')}</span>
                <input class="setting-input" bind:value={mrTopic} placeholder="e.g. adventure" onkeydown={(e) => e.stopPropagation()} />
              </label>
            </div>
          </details>
        {/if}
        <button type="button" class="jm-aside-reset" onclick={resetFilters}>Reset filters</button>
      </div>
      {#if canFit}
        <div class="jm-aside-card jm-fold jm-fit">
          <span class="jm-fit-text">
            <span class="jm-row-title">Show what does not fit</span>
            <span class="jm-dim">Also show results for other versions and loaders</span>
          </span>
          <button type="button" class="jm-switch" class:on={showUnfit} aria-pressed={showUnfit} aria-label="Show what does not fit" data-tooltip="Show what does not fit" onclick={() => setShowUnfit(!showUnfit)}><span></span></button>
        </div>
      {/if}
      {@render sectionLinks()}
    </aside>

    <div class="jm-browse-main">
      {#if mr}
        <div class="jm-result-head">
          {#if activeInstance && fitting}
            <span>Only results that work in <strong>{activeInstance.name}</strong></span>
          {:else if activeInstance && mrType === 'mod' && target.loader === 'vanilla'}
            <span>{activeInstance.name} has no mod loader, so mods can't load.</span>
            <button type="button" class="jm-chip" onclick={() => (javaModsTab = 'loaders')}>Choose a loader</button>
          {/if}
          <span class="jm-dim jm-sorted">Sorted by {SORTS.find((o) => o.id === mrSort)?.label.toLowerCase()}</span>
        </div>
        {#if mrError}
          {@render errorRow(mrError, () => void searchModrinth(mrResults.length > 0))}
        {/if}
        {#if mrResults.length === 0}
          {#if mrSearching}
            <ListSkeleton rows={5} />
          {:else if mrHasSearched && !mrError}
            <div class="empty-state">
              <i class="fa-solid fa-box-open"></i>
              <span>{t('empty.noResultsFound')}</span>
              <small>{t('empty.tryDifferentSearchTermOrCategory')}</small>
            </div>
          {:else if !mrError}
            <div class="empty-state">
              <img class="jm-empty-logo" src="/images/loaders/modrinth.svg" alt="" />
              <span>{t('empty.browseModrinth')}</span>
              <small>{t('empty.searchModsModpacksResourcePacksOr')}</small>
            </div>
          {/if}
        {:else}
          <div class="jm-rows" class:jm-grid={javaModsViewMode === 'grid'}>
            {#each mrShown as p (p.id)}
              {@const kind = packKind(p)}
              <article class="jm-res">
                <span class="jm-res-icon">
                  {#if p.icon_url}<img src={p.icon_url} loading="lazy" decoding="async" alt="" />{:else}{p.title.slice(0, 2)}{/if}
                </span>
                <div class="jm-res-body">
                  <div class="jm-res-top"><strong>{p.title}</strong><span>by {p.author} · {formatDownloads(p.downloads)}</span></div>
                  <p class="jm-res-desc">{p.description}</p>
                </div>
                <div class="jm-res-side">
                  <button type="button" class="jm-icon-btn" aria-label={isStarred(p.id) ? 'Unstar' : 'Star'} data-tooltip={isStarred(p.id) ? 'Unstar' : 'Star'} onclick={() => toggleStar(p)}><i class={isStarred(p.id) ? 'fa-solid fa-star' : 'fa-regular fa-star'}></i></button>
                  <button type="button" class="jm-icon-btn" aria-label={`More about ${p.title}`} data-tooltip="Details" onclick={() => openDetails(p)}><i class="fa-solid fa-ellipsis"></i></button>
                  {#if kind}
                    {#if packBusy[busyKey(p.id)]}
                      <InlineProgress progress={packProgress[p.id] ?? 0} />
                    {:else if packInstalled(p.id, kind)}
                      <span class="jm-installed"><i class="fa-solid fa-check"></i> Installed</span>
                    {:else}
                      <button type="button" class="jm-res-btn" disabled={!activeInstanceId} onclick={() => startPackInstall(p, kind)}><i class="fa-solid fa-download"></i> Install</button>
                    {/if}
                  {:else if p.project_type === 'mod' && isInstalled(p.slug, p.title)}
                    <span class="jm-installed"><i class="fa-solid fa-check"></i> Installed</span>
                  {:else if p.project_type === 'mod'}
                    <button type="button" class="jm-res-btn" disabled={!activeInstanceId} onclick={() => openDependencyModal(p)}><i class="fa-solid fa-download"></i> Install</button>
                  {:else if p.project_type === 'modpack'}
                    <button type="button" class="jm-res-btn" onclick={() => onNavigate('modpacks', 'packs-addons')}>Open Modpacks</button>
                  {:else}
                    <span class="jm-dim">Can't install from here yet</span>
                  {/if}
                </div>
              </article>
            {/each}
          </div>
          {#if mrResults.length < mrTotalCount}
            <div class="jm-center-pad">
              <button class="btn-sm" disabled={mrSearching} onclick={() => searchModrinth(true)}>
                {#if mrSearching}<span class="spinner"></span>{:else}<i class="fa-solid fa-angles-down"></i>{/if}
                Load more ({mrResults.length} / {mrTotalCount})
              </button>
            </div>
          {/if}
        {/if}
      {:else if cfCategory !== 'all' && cfCategory !== 'mods'}
        <div class="empty-state">
          <i class="fa-solid fa-cube"></i>
          <span>{t('empty.modsOnlyNow')}</span>
          <small>{t('empty.curseforgeSearchIsWiredUpMods')}</small>
        </div>
      {:else}
        {#if activeInstance && fitting}
          <div class="jm-result-head"><span>Only results that work in <strong>{activeInstance.name}</strong></span></div>
        {/if}
        {#if cfError}
          {@render errorRow(cfError, () => void searchCurseForgeMods(cfResults.length > 0))}
        {/if}
        {#if cfResults.length === 0}
          {#if cfSearching}
            <ListSkeleton rows={5} />
          {:else if cfHasSearched && !cfError}
            <div class="empty-state">
              <i class="fa-solid fa-box-open"></i>
              <span>{t('empty.noModsFound')}</span>
              <small>{t('empty.tryDifferentSearchTerm')}</small>
            </div>
          {:else if !cfError}
            <div class="empty-state">
              <i class="fa-solid fa-magnifying-glass"></i>
              <span>{t('empty.browseCurseforge')}</span>
              <small>{t('empty.searchJavaModsAboveRequiresCurseforge')}</small>
            </div>
          {/if}
        {:else}
          <div class="jm-rows" class:jm-grid={javaModsViewMode === 'grid'}>
            {#each cfResults as a (a.id)}
              <article class="jm-res">
                <span class="jm-res-icon">
                  {#if a.icon_url}<img src={a.icon_url} loading="lazy" decoding="async" alt="" />{:else}{a.name.slice(0, 2)}{/if}
                </span>
                <div class="jm-res-body">
                  <div class="jm-res-top"><strong>{a.name}</strong><span>by {a.author} · {formatDownloads(a.downloads)}</span></div>
                  <p class="jm-res-desc">{a.summary}</p>
                </div>
                <div class="jm-res-side">
                  {#if cfDownloadingId === a.id}
                    <InlineProgress progress={cfDownloadProgress} />
                  {:else if isInstalled(a.name)}
                    <span class="jm-installed"><i class="fa-solid fa-check"></i> Installed</span>
                  {:else}
                    <button type="button" class="jm-res-btn" disabled={!activeInstanceId} onclick={() => installCurseForgeMod(a)}><i class="fa-solid fa-download"></i> Install</button>
                  {/if}
                </div>
              </article>
            {/each}
          </div>
          {#if cfResults.length % 20 === 0}
            <div class="jm-center-pad">
              <button class="btn-sm" disabled={cfSearching} onclick={() => searchCurseForgeMods(true)}>
                {#if cfSearching}<span class="spinner"></span>{:else}<i class="fa-solid fa-angles-down"></i>{/if} Load more
              </button>
            </div>
          {/if}
        {/if}
      {/if}
    </div>
  </div>
{/if}

  </div>
</div>

<Modal open={detailProject !== null} title={detailProject?.title ?? ''} onClose={() => (detailProject = null)}>
  {#if detailProject}
    <div class="jm-detail-head">
      <span class="jm-res-icon">
        {#if detailProject.icon_url}<img src={detailProject.icon_url} alt="" />{:else}{detailProject.title.slice(0, 2)}{/if}
      </span>
      <span class="jm-dim">by {detailProject.author} · {formatDownloads(detailProject.downloads)} · {detailProject.project_type}{detailProject.category_name ? ` · ${detailProject.category_name}` : ''}</span>
    </div>
    <p class="jm-detail-text">{detailProject.description}</p>
    <div class="jm-aside-chips">
      <button type="button" class="jm-chip" class:on={detailView === 'gallery'} aria-pressed={detailView === 'gallery'} onclick={() => showDetails('gallery')}>Gallery</button>
      <button type="button" class="jm-chip" class:on={detailView === 'versions'} aria-pressed={detailView === 'versions'} onclick={() => showDetails('versions')}>All versions</button>
    </div>
    {#if detailView}
      {#if detailsError}
        <p class="error-text">{detailsError}</p>
      {:else if !details}
        <ListSkeleton rows={2} />
      {:else if detailView === 'gallery'}
        {#if details.gallery.length === 0}
          <span class="jm-dim">This project has no gallery images</span>
        {:else}
          <div class="jm-gallery">
            {#each details.gallery as img (img.url)}
              <figure>
                <img src={img.url} alt={img.title ?? ''} loading="lazy" />
                {#if img.title}<figcaption class="jm-dim">{img.title}</figcaption>{/if}
              </figure>
            {/each}
          </div>
        {/if}
      {:else if details.versions.length === 0}
        <span class="jm-dim">No versions published</span>
      {:else}
        <ul class="jm-versions">
          {#each details.versions as v, i (i)}
            <li>
              <strong>{v.version_number}</strong>
              <span>{v.game_versions.slice(0, 3).join(', ')}{v.game_versions.length > 3 ? '…' : ''}</span>
              <span>{v.loaders.join(', ')}</span>
              <span>{v.date_published.slice(0, 10)}</span>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
    <div class="jm-dialog-foot">
      <button type="button" class="jm-btn-ghost" onclick={() => (detailProject = null)}>{t('common.close')}</button>
      {#if packKind(detailProject) && packInstalled(detailProject.id, packKind(detailProject)!)}
        <span class="jm-installed"><i class="fa-solid fa-check"></i> Installed</span>
      {:else if packKind(detailProject) || detailProject.project_type === 'mod'}
        <button type="button" class="jm-btn-primary" disabled={!activeInstanceId || packBusy[busyKey(detailProject.id)]} onclick={installFromDetails}><i class="fa-solid fa-download"></i> Install</button>
      {/if}
    </div>
  {/if}
</Modal>

<Modal open={worldPick !== null} title={worldPick ? `Install '${worldPick.title}'` : ''} onClose={() => (worldPick = null)}>
  {#if worldPick}
    {#if packWorlds.length === 0}
      <p class="jm-detail-text">{activeInstance?.name} has no worlds yet. Create one in the game, then add the datapack.</p>
    {:else}
      <label class="jm-dep-group">
        <span class="jm-dep-label">World in {activeInstance?.name}</span>
        <select class="setting-select jm-select-full" bind:value={pickedWorld}>
          <option value="" disabled>Choose a world</option>
          {#each packWorlds as w (w)}
            <option value={w} disabled={worldHasPack(worldPick.id, w)}>{w}{worldHasPack(worldPick.id, w) ? ' (installed)' : ''}</option>
          {/each}
        </select>
      </label>
    {/if}
    <div class="jm-dialog-foot">
      <button type="button" class="jm-btn-ghost" onclick={() => (worldPick = null)}>Cancel</button>
      {#if packWorlds.length > 0}
        <button type="button" class="jm-btn-primary" disabled={!pickedWorld} onclick={confirmWorld}>Install</button>
      {/if}
    </div>
  {/if}
</Modal>

<Modal open={anywayPick !== null} title={anywayPick ? `Install '${anywayPick.project.title}' anyway?` : ''} onClose={() => (anywayPick = null)}>
  {#if anywayPick}
    <p class="jm-detail-text">{anywayPick.message}</p>
    <p class="jm-detail-text">Resource packs for another version often still work.</p>
    <div class="jm-dialog-foot">
      <button type="button" class="jm-btn-ghost" onclick={() => (anywayPick = null)}>Cancel</button>
      <button type="button" class="jm-btn-primary" onclick={installAnyway}>Install anyway</button>
    </div>
  {/if}
</Modal>

<Modal open={needsShaderMod} title="Shaders need Iris" onClose={() => (needsShaderMod = false)}>
  <p class="jm-detail-text">
    {target.loader === 'vanilla'
      ? `The shader is installed, but ${activeInstance?.name} has no mod loader. Choose one, then install Iris.`
      : `The shader is installed, but ${activeInstance?.name} can't show it without ${target.loader === 'forge' ? 'Oculus (Iris for Forge)' : 'Iris'}.`}
  </p>
  <div class="jm-dialog-foot">
    <button type="button" class="jm-btn-ghost" onclick={() => (needsShaderMod = false)}>Not now</button>
    <button type="button" class="jm-btn-primary" onclick={installShaderMod}>
      {target.loader === 'vanilla' ? 'Choose a loader' : target.loader === 'forge' ? 'Install Oculus' : 'Install Iris'}
    </button>
  </div>
</Modal>

<Modal
  open={depModalOpen}
  title={depProject ? `Install '${depProject.title}'` : 'Install mod'}
  icon="fa-solid fa-download"
  onClose={() => (depModalOpen = false)}
>
  {#if depVersions.length > 0}
    <label class="jm-dep-group">
      <span class="jm-dep-label">Version</span>
      <select
        class="setting-select jm-select-full"
        aria-label="Version"
        value={depVersionId}
        onchange={(e) => setDependencyVersion(e.currentTarget.value)}
      >
        {#each depVersions as v, i (v.version_id)}
          <option value={v.version_id}>{depVersionLabel(v)}{i === 0 ? ' (latest)' : ''}</option>
        {/each}
      </select>
    </label>
  {/if}
  {#if depError}
    <p class="error-text">{depError}</p>
  {:else if !depPlan}
    <ListSkeleton rows={3} />
  {:else}
    {#if depPlan.conflicts.length > 0}
      <div class="jm-conflicts" role="status">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4l9 16H3zM12 10v4M12 17h.01"/></svg>
        <div>
          <span>Conflicts</span>
          {#each depPlan.conflicts as c}
            <span class="jm-block">{c}</span>
          {/each}
        </div>
      </div>
    {:else}
      <p class="jm-dim jm-no-conflicts" role="status">No version conflicts in this plan.</p>
    {/if}
    <div class="jm-dep-group">
      <span class="jm-dep-label">This will install {depPlan.files.length} file{depPlan.files.length === 1 ? '' : 's'}</span>
      <div class="jm-dep-list">
        {#each depPlan.files as f (f.filename)}
          <label class="jm-dep-row">
            <input type="checkbox" checked disabled aria-label={f.filename} />
            <span class="jm-dep-text">
              <strong>{f.filename}</strong>
              <span class="jm-dim">{f.is_root ? 'Requested mod' : 'Required dependency'} · {f.provider}</span>
            </span>
          </label>
        {/each}
      </div>
    </div>
    <div class="jm-dialog-foot">
      <button type="button" class="jm-btn-ghost" onclick={() => (depModalOpen = false)}>Cancel</button>
      <button type="button" class="jm-btn-primary" disabled={depBusy} onclick={confirmDependencyInstall}>
        {#if depBusy}
          <Spinner size={14} borderWidth={2} />
        {:else}
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-9"/></svg>
          Install {depPlan.files.length} file{depPlan.files.length === 1 ? '' : 's'}
        {/if}
      </button>
    </div>
  {/if}
</Modal>

<style>
  .jm-rail-logo {
    width: 14px;
    height: 14px;
    object-fit: contain;
    flex-shrink: 0;
  }
  /* Board language: one flat var(--bg-panel) surface with a hairline ring. The
     instance colour stays on the avatar only, never on the card chrome. */
  .jm-context {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 16px;
    border-radius: var(--r-md);
    border: 1px solid var(--line);
    background: var(--bg-panel);
    flex-shrink: 0;
    min-width: 0;
  }
  .jm-context :global(.lib-icon) {
    width: 38px;
    height: 38px;
    border-radius: 10px;
    font-size: 12px;
    font-weight: 600;
  }
  .jm-context-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }
  .jm-context-eyebrow {
    font-size: 11px;
    font-weight: 500;
    color: var(--text-dim);
  }
  .jm-context-name {
    font-size: 14px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .jm-context .setting-select {
    max-width: 150px;
    flex-shrink: 0;
  }
  .jm-loader-card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    border-radius: var(--r-md);
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  /* Spacing / layout helpers (replace former inline styles). */
  .jm-pt6 { padding-top: 8px; }
  .jm-mb8 { margin-bottom: 8px; }
  .jm-mt6 { margin-top: 8px; }
  .jm-select-full { width: 100%; margin-bottom: 8px; }
  .jm-grow { flex: 1; min-width: 0; }
  .jm-split { display: flex; justify-content: space-between; align-items: center; }
  .jm-row-flex { display: flex; align-items: center; gap: 8px; }
  /* The action bar is chrome, not a card: flat row of 36px controls. */
  .jm-toolbar {
    margin-bottom: 12px;
    padding: 0;
    gap: 8px;
    flex-wrap: wrap;
    background: transparent;
    border: 0;
    border-radius: 0;
  }
  .jm-filter-row { display: flex; align-items: center; flex-wrap: wrap; gap: 12px; margin-bottom: 12px; padding: 0 4px; min-height: 40px; }
  .jm-bulkbar { gap: 8px; padding: 8px 12px; flex-wrap: wrap; }
  .jm-diff-row { display: flex; gap: 8px; padding: 6px 0; }
  .jm-changelog { white-space: pre-wrap; max-height: 180px; overflow: auto; }
  .jm-danger { color: var(--danger-text); }
  .jm-center-pad { text-align: center; padding: 8px; }
  .jm-center-pad-sm { text-align: center; padding: 4px; }
  .jm-block { display: block; }
  .jm-indent { padding-left: 8px; }
  .jm-loader-card small { color: var(--text-muted); }

  /* Typography: eyebrow / row title / caption. */
  .jm-row-title { font-size: 14px; font-weight: 600; color: var(--text); line-height: 1.3; text-wrap: balance; }
  .jm-dim { font-size: 12px; color: var(--text-dim); line-height: 1.45; font-variant-numeric: tabular-nums; }
  .jm-context-eyebrow { line-height: 1.3; letter-spacing: 0.01em; }
  .jm-context-name { line-height: 1.3; font-variant-numeric: tabular-nums; }
  .settings-nav-btn-count { font-variant-numeric: tabular-nums; min-width: 2ch; text-align: center; }
  .jm-changelog { line-height: 1.5; font-variant-numeric: tabular-nums; scrollbar-gutter: stable; }
  .jm-error-row { line-height: 1.4; text-wrap: pretty; }
  .jm-empty-logo { aspect-ratio: 1; }

  /* Affordance: 32px hit height, press .97 on transform, visible keyboard ring. */
  .jm-rail-logo { aspect-ratio: 1; }
  .settings-nav-btn,
  .btn-sm,
  .panel-icon-btn {
    min-height: 32px;
    transition-property: background-color, border-color, color, opacity, transform;
  }
  .settings-nav-btn:active:not(:disabled),
  .btn-sm:active:not(:disabled),
  .panel-icon-btn:active:not(:disabled) {
    transform: scale(0.97);
  }
  .settings-nav-btn:focus-visible,
  .btn-sm:focus-visible,
  .panel-icon-btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  /* Error rows enter ease-out, opacity + 4px lift only. */
  .jm-error-row { animation: jm-row-in var(--dur-base, 180ms) var(--ease-out, ease-out) both; }
  @keyframes jm-row-in {
    from { opacity: 0; transform: translateY(4px); }
    to { opacity: 1; transform: none; }
  }
  @media (prefers-reduced-motion: reduce) {
    .jm-error-row { animation: none; }
    .settings-nav-btn:active:not(:disabled),
    .btn-sm:active:not(:disabled),
    .panel-icon-btn:active:not(:disabled) { transform: none; }
  }

  .jm-empty-logo { width: 34px; height: 34px; object-fit: contain; }

  /* Error row: one consistent treatment, with Retry where a retry exists. */
  .jm-error-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    margin-bottom: 8px;
    border-radius: var(--r-sm);
    background: var(--red-bg);
    color: var(--danger-text);
    font-size: 12px;
  }
  .jm-error-row .jm-error-msg { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .jm-error-row .btn-sm { color: var(--text); }

  /* Installed mod rows: tile + name + switch. */
  .version-list.jm-inst-list { display: flex; flex-direction: column; gap: 4px; }
  .jm-inst-list .jm-mod-row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 56px;
    box-sizing: border-box;
    padding: 0 12px;
    border-radius: 12px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    /* app.css contains rows, which would clip the row's menu. */
    contain: none;
    transition: background-color var(--t), border-color var(--t);
  }
  .jm-inst-list .jm-mod-row:hover { background: var(--bg-item-hover); border-color: var(--line-strong); }
  .jm-inst-list .jm-mod-row.jm-selected { background: var(--accent-bg); border-color: var(--accent); }
  .jm-inst-list .version-meta { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .jm-inst-list .version-name { font-size: 14px; font-weight: 600; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .jm-inst-list .version-name.jm-disabled { color: var(--text-muted); }
  .jm-inst-list:not(.jm-grid) .jm-mod-row.jm-has-misfit { height: auto; min-height: 64px; padding-top: 8px; padding-bottom: 8px; }
  .jm-misfit { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; font-size: 12px; color: var(--warn-text); }
  .jm-misfit-line { display: flex; align-items: center; flex-wrap: wrap; gap: 12px; margin-bottom: 12px; padding: 0 4px; font-size: 13px; color: var(--warn-text); }
  .jm-inst-list .version-sub { font-size: 12px; color: var(--text-dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .version-list.jm-inst-list.jm-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(260px, 100%), 1fr)); gap: 12px; }
  .jm-inst-list.jm-grid .jm-mod-row { height: auto; flex-wrap: wrap; padding: 12px; border-radius: 16px; }
  .jm-inst-list.jm-grid .version-meta { flex-basis: calc(100% - 60px); }
  .jm-inst-list.jm-grid .jm-switch { margin-left: auto; }
  .jm-mod-tile {
    width: 32px;
    height: 32px;
    flex: none;
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 600;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .jm-icon-btn {
    width: 36px;
    height: 36px;
    flex: none;
    padding: 0;
    border: 0;
    border-radius: 10px;
    background: transparent;
    color: var(--text-dim);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    list-style: none;
  }
  .jm-icon-btn::-webkit-details-marker { display: none; }
  .jm-icon-btn:hover { background: var(--line); color: var(--text); }
  /* Same 44x26 pill as the shared .toggle, but the row keeps its own markup. */
  .jm-switch {
    position: relative;
    width: 44px;
    height: 26px;
    flex: none;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: color-mix(in srgb, var(--text) 28%, transparent);
    cursor: pointer;
    transition: background-color var(--t);
  }
  .jm-switch span {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--text);
    /* transform, not left: keeps the knob animation off layout (N5100 rule). */
    transition: transform var(--t);
  }
  .jm-switch.on { background: var(--accent); }
  .jm-switch.on span { transform: translateX(18px); }
  .jm-more { position: relative; flex: none; }
  .jm-more-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 5;
    min-width: 148px;
    padding: 4px;
    border-radius: 12px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    display: flex;
    flex-direction: column;
  }
  .jm-menu-item {
    height: 32px;
    padding: 0 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text);
    font-family: inherit;
    font-size: 13px;
    font-weight: 600;
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }
  .jm-menu-item:hover { background: var(--line); }
  .jm-menu-item.jm-danger { color: var(--danger-text); }

  /* Install-mod dialog: file list with checkboxes, one accent action. */
  .jm-no-conflicts { margin: 0; }
  .jm-conflicts {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .jm-conflicts svg { flex: none; margin-top: 2px; color: var(--warn-text); }
  .jm-dep-group { display: flex; flex-direction: column; gap: 8px; }
  .jm-dep-label { font-size: 12px; font-weight: 500; color: var(--text-dim); }
  .jm-dep-list {
    display: flex;
    flex-direction: column;
    padding: 4px;
    border-radius: 16px;
    background: var(--bg-inset);
    border: 1px solid var(--line);
  }
  .jm-dep-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px;
    border-radius: 12px;
  }
  .jm-dep-row input { width: 16px; height: 16px; margin: 0; flex: none; accent-color: var(--accent); }
  .jm-dep-text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .jm-dep-text strong {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .jm-dialog-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 4px;
  }
  .jm-btn-ghost,
  .jm-btn-primary {
    height: 36px;
    padding: 0 16px;
    border: 0;
    border-radius: 10px;
    font-family: inherit;
    font-size: 13px;
    font-weight: 600;
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }
  .jm-btn-ghost { background: transparent; color: var(--text-dim); }
  .jm-btn-ghost:hover { color: var(--text); }
  .jm-btn-primary { background: var(--accent); color: var(--on-accent); }
  .jm-btn-primary:disabled { opacity: 0.6; cursor: default; }

  .client-card-actions :global(.icon-btn) {
    width: 36px;
    height: 36px;
    border-radius: 10px;
    background: var(--line-strong);
    color: var(--text);
  }
  .client-card-actions :global(.icon-btn:not(:disabled):hover) {
    background: var(--bg-item-hover);
  }
  .client-card-actions :global(.icon-btn i) { font-size: 15px; }

  /* Asset / tool cards: 16px padding, neutral icon squares on var(--bg-raised). */
  .client-card-cols { gap: 12px; }
  .client-card { padding: 16px; gap: 12px; border-color: var(--line); }
  .client-card .client-card-name { font-size: 14px; font-weight: 600; }
  .client-card .client-card-sub { font-size: 12px; color: var(--text-muted); }
  .jm-tile { width: 38px; height: 38px; padding: 0; border-radius: 10px; }
  .jm-tile--green,
  .jm-tile--orange,
  .jm-tile--accent,
  .jm-tile--red { background: var(--bg-raised); color: var(--text-muted); }
  .client-card { border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); box-shadow: none; }
  /* Dialog design pass: 20px surface, 40px fields on inset, 40px footer buttons. */
  :global(.modal-content), :global(.modal) { border-radius: 20px; background: var(--bg-panel); border: 1px solid var(--line-strong); }
  :global(.lib-dialog) { display: flex; flex-direction: column; gap: 16px; }
  :global(.lib-dialog-text) { font-size: 13px; line-height: 1.5; color: var(--text-muted); }
  :global(.lib-dialog .setting-input), :global(.lib-dialog input[type='text']) { height: 40px; border-radius: 10px; background: var(--bg-inset); border: 1px solid var(--line-strong); }
  :global(.lib-dialog .setting-input:focus) { border-color: color-mix(in srgb, var(--accent) 60%, transparent); }
  :global(.lib-dialog .lib-field > span), :global(.lib-dialog label > span:first-child) { font-size: 12px; font-weight: 500; color: var(--text-dim); }
  :global(.lib-dialog-actions) { display: flex; justify-content: flex-end; gap: 8px; padding-top: 4px; }
  :global(.lib-dialog-actions .btn-sm) { height: 40px; padding: 0 16px; border-radius: 10px; font-weight: 600; }
  :global(.lib-dialog-actions .btn-sm:not(.btn-primary):not(.lib-btn-danger)) { background: transparent; border: 0; color: var(--text-muted); }
  :global(.lib-dialog-actions .btn-primary) { background: var(--accent); color: var(--on-accent); border: 0; }
  :global(.lib-dialog-actions .lib-btn-danger) { background: var(--red); color: #fff; border: 0; }
  /* Browser: search and results on the left, filters on the right. */
  .jm-browse { display: grid; grid-template-columns: minmax(0, 1fr) 290px; grid-template-rows: auto 1fr; grid-template-areas: 'search aside' 'main aside'; gap: 12px 16px; align-content: start; align-items: start; }
  .jm-search-row { grid-area: search; display: flex; gap: 8px; min-width: 0; }
  .jm-search { flex: 1; min-width: 0; height: 44px; display: flex; align-items: center; gap: 10px; padding: 0 14px; border-radius: 10px; background: var(--bg-panel); border: 1px solid var(--line-strong); color: var(--text-dim); }
  .jm-search:focus-within { border-color: var(--accent); }
  .jm-search input { flex: 1; min-width: 0; background: none; border: 0; color: var(--text); font: inherit; font-size: 13px; outline: none; }
  .jm-filters-btn { display: none; height: 44px; }
  .jm-browse-main { grid-area: main; min-width: 0; display: flex; flex-direction: column; gap: 12px; }
  .jm-result-head { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; font-size: 13px; color: var(--text-muted); }
  .jm-result-head strong { color: var(--text); font-weight: 600; }
  .jm-sorted { margin-left: auto; }
  .jm-rows { display: flex; flex-direction: column; gap: 12px; }
  .jm-res { display: flex; align-items: center; gap: 14px; box-sizing: border-box; padding: 14px 16px; border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); }
  .jm-res-icon { width: 48px; height: 48px; flex: none; border-radius: 10px; background: var(--bg-raised); color: var(--text-muted); font-size: 16px; font-weight: 600; display: flex; align-items: center; justify-content: center; overflow: hidden; }
  .jm-res-icon img { width: 100%; height: 100%; object-fit: cover; }
  .jm-res-body { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .jm-res-top { display: flex; align-items: baseline; flex-wrap: wrap; gap: 2px 8px; font-size: 12px; color: var(--text-dim); font-variant-numeric: tabular-nums; }
  .jm-res-top strong { font-size: 14px; font-weight: 600; color: var(--text); overflow-wrap: anywhere; }
  .jm-res-desc { margin: 0; color: var(--text-muted); font-size: 13px; line-height: 1.45; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .jm-res-side { flex: none; display: flex; align-items: center; justify-content: flex-end; flex-wrap: wrap; gap: 6px; }
  .jm-rows.jm-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(240px, 100%), 1fr)); }
  .jm-grid .jm-res { flex-direction: column; align-items: flex-start; }
  .jm-grid .jm-res-body { flex: 1 0 auto; width: 100%; }
  .jm-grid .jm-res-side { width: 100%; }
  .jm-res-btn { height: 36px; padding: 0 14px; display: flex; align-items: center; gap: 8px; border-radius: 10px; border: 1px solid var(--line-strong); background: var(--bg-raised); color: var(--text); font-family: inherit; font-size: 13px; font-weight: 600; cursor: pointer; }
  .jm-res-btn:hover:not(:disabled) { background: var(--bg-item-hover); }
  .jm-res-btn:disabled { color: var(--text-dim); cursor: default; }
  .jm-installed { height: 36px; padding: 0 8px; display: flex; align-items: center; gap: 8px; color: var(--ok-text); font-size: 13px; font-weight: 600; }

  .jm-browse-aside { grid-area: aside; display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .jm-aside-card { border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); padding: 16px; display: flex; flex-direction: column; gap: 16px; }
  .jm-aside-group { display: flex; flex-direction: column; gap: 8px; }
  .jm-aside-label { font-size: 12px; font-weight: 600; color: var(--text-muted); }
  .jm-aside-chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .jm-chip { min-height: 32px; padding: 0 12px; border-radius: 10px; border: 1px solid var(--line-strong); background: transparent; color: var(--text-muted); font-family: inherit; font-size: 12px; font-weight: 600; cursor: pointer; }
  .jm-chip:hover { background: var(--bg-item-hover); color: var(--text); }
  .jm-chip.on { background: var(--accent-bg); border-color: var(--accent); color: var(--text); }
  .jm-more-filters summary { height: 36px; display: flex; align-items: center; justify-content: center; border-radius: 10px; border: 1px solid var(--line-strong); color: var(--text-muted); font-size: 13px; font-weight: 600; cursor: pointer; list-style: none; }
  .jm-more-filters summary:hover { background: var(--bg-item-hover); color: var(--text); }
  .jm-more-body { display: flex; flex-direction: column; gap: 16px; padding-top: 12px; }
  .jm-more-body .setting-input { width: 100%; box-sizing: border-box; }
  .jm-aside-reset { height: 36px; border-radius: 10px; border: 0; background: transparent; color: var(--text-muted); font-family: inherit; font-size: 13px; font-weight: 600; cursor: pointer; }
  .jm-aside-reset:hover { background: var(--bg-item-hover); color: var(--text); }
  .jm-fit { flex-direction: row; align-items: center; gap: 12px; }
  .jm-fit-text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }

  .jm-detail-head { display: flex; align-items: center; gap: 12px; }
  .jm-detail-text { margin: 0; font-size: 13px; line-height: 1.5; color: var(--text-muted); }
  .jm-gallery { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(140px, 100%), 1fr)); gap: 8px; max-height: 240px; overflow: auto; }
  .jm-gallery figure { margin: 0; }
  .jm-gallery img { width: 100%; aspect-ratio: 16 / 9; object-fit: cover; border-radius: 10px; background: var(--bg-raised); }
  .jm-versions { list-style: none; margin: 0; padding: 0; max-height: 240px; overflow: auto; font-size: 12px; color: var(--text-muted); }
  .jm-versions li { display: flex; flex-wrap: wrap; gap: 12px; padding: 8px 0; border-bottom: 1px solid var(--line); }
  .jm-versions strong { color: var(--text); }

  @media (max-width: 900px) {
    .jm-browse { grid-template-columns: minmax(0, 1fr); grid-template-rows: none; grid-template-areas: 'search' 'aside' 'main'; }
    .jm-filters-btn { display: block; }
    .jm-browse-aside:not(.open) .jm-fold { display: none; }
  }
  .jm-inst-head { font-size: 13px; color: var(--text-muted); font-variant-numeric: tabular-nums; margin-left: auto; }
  .jm-for { color: var(--text-dim); font-size: 14px; }
  .jm-for-select { height: 34px; border-radius: 10px; background: var(--bg-panel); border: 1px solid var(--line-strong); font-weight: 600; font-size: 13px; }
  .jm-for-name { font-weight: 600; font-size: 13px; }
</style>
