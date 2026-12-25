<script lang="ts">
  /**
   * One Java instance's own page: a hero (what it is, what it runs, how
   * long you've played it, Play) over five tabs. Content/Worlds/
   * Screenshots/Logs are the real per-instance data; Settings edits every
   * per-instance override the backend supports (version, loader, memory,
   * Java, JVM arguments, window) in place — nothing here is read-only or
   * "coming soon".
   *
   * The shell selects an instance before opening this page, so the
   * embedded Worlds/Screenshots/Logs panels (which act on the selected
   * instance) always show this instance's data.
   */
  import { convertFileSrc, invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { open, save } from '@tauri-apps/plugin-dialog'
  import { onDestroy, onMount, untrack } from 'svelte'
  import { t } from './i18nStore.svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import PanelTabs from './components/PanelTabs.svelte'
  import Modal from './components/Modal.svelte'
  import Toggle from './components/Toggle.svelte'
  import LoaderPicker from './components/LoaderPicker.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import { swr, peek, invalidate } from './ui/swr'
  import { once, isBusy } from './ui/once'
  import { deferDelete } from './ui/undo'
  import JavaScreenshotsView from './JavaScreenshotsView.svelte'
  import JavaBackupsView from './JavaBackupsView.svelte'
  import LogsPanel from './LogsPanel.svelte'
  import type {
    EffectiveLaunchConfig,
    InstanceSettings,
    JavaInstance,
    JavaVersion,
    JvmPreset,
    LauncherSettings,
  } from './settings'
  import {
    INSTANCE_ACCENTS,
    describeInstance,
    formatLastPlayed,
    formatPlaytime,
    instanceColor,
    instanceInitials,
    instanceIconUrl,
    loaderMeta,
  } from './javaInstances'

  let {
    instance,
    settings,
    launchingId = '',
    onBack,
    onToast,
    onPlay,
    onCheckFiles,
    onNavigate,
    onChanged,
    onDeleted,
  }: {
    instance: JavaInstance
    settings: LauncherSettings
    launchingId?: string
    onBack?: () => void
    onToast?: (message: string, kind?: string) => void
    onPlay?: (id: string) => void
    /** Opens the check of this instance's game files. */
    onCheckFiles?: (id: string) => void
    onNavigate?: (view: string) => void
    /** The instance's metadata changed — the shell reloads it. */
    onChanged?: () => void | Promise<void>
    onDeleted?: () => void
  } = $props()

  function toast(message: string, kind = 'info') {
    onToast?.(message, kind)
  }

  const info = $derived(describeInstance(instance))
  const loader = $derived(loaderMeta(info.loader))
  const color = $derived(instanceColor(instance))

  // The hero's background is this instance's newest screenshot, or the
  // generated accent gradient when it has none (or the image fails to load).
  let coverPath = $state('')
  let coverFailedPath = $state('')
  const coverUrl = $derived(coverPath && coverPath !== coverFailedPath ? convertFileSrc(coverPath) : '')

  async function loadCover(id: string) {
    try {
      const map = await invoke<Record<string, string>>('java_instance_covers')
      if (id === instance.id) coverPath = map[id] ?? ''
    } catch {
      if (id === instance.id) coverPath = ''
    }
  }
  $effect(() => {
    const id = instance.id
    untrack(() => {
      coverPath = ''
      void loadCover(id)
    })
  })

  const TABS = [
    { id: 'content', label: 'Content', icon: '' },
    { id: 'worlds', label: 'Worlds', icon: '' },
    { id: 'screenshots', label: 'Screenshots', icon: '' },
    // The shared tab strip pages after four tabs, so the four you reach for
    // sit on the first page and Logs (troubleshooting) on the second.
    { id: 'settings', label: 'Settings', icon: '' },
    { id: 'logs', label: 'Logs', icon: '' },
  ]
  let activeTab = $state('content')

  // ---------------------------------------------------------- running state

  let running = $state(false)
  async function refreshRunning() {
    try {
      const list = await invoke<{ instance_id: string }[]>('list_running_instances')
      running = list.some((p) => p.instance_id === instance.id)
    } catch {
      running = false
    }
  }
  async function stop() {
    try {
      await invoke('kill_instance', { instanceId: instance.id })
      toast(`Stopped "${instance.name}".`, 'info')
    } catch (e) {
      toast(String(e), 'error')
    }
    void refreshRunning()
  }

  let unlisten: UnlistenFn | undefined
  let disposed = false
  onMount(() => {
    void refreshRunning()
    listen('java-process-changed', () => {
      void refreshRunning()
      void loadCover(instance.id)
      void onChanged?.()
    }).then((fn) => {
      if (disposed) fn()
      else unlisten = fn
    })
  })
  onDestroy(() => {
    disposed = true
    unlisten?.()
  })

  // --------------------------------------------------------- modpack update

  type PackUpdate = { instance_id: string; pack_name: string; version_name: string }
  const packKey = (id: string) => `modpack-update:${id}`
  const packBusyKey = (id: string) => `modpack-apply:${id}`
  const PACK_CHECK_MS = 6 * 60 * 60 * 1000
  let packUpdate = $state<PackUpdate | null>(null)
  let confirmPack = $state(false)
  const packBusy = $derived(isBusy(packBusyKey(instance.id)))

  /** At most once per 6 hours per instance; says nothing when offline. */
  async function checkPack(id: string) {
    const show = (found: PackUpdate | null) => {
      if (id === instance.id) packUpdate = found
    }
    try {
      show(
        await swr<PackUpdate | null>(
          packKey(id),
          () =>
            invoke<PackUpdate | null>('check_modpack_updates', {
              instanceId: id,
              curseforgeApiKey: settings.CurseForgeApiKey ?? '',
            }),
          { ttlMs: PACK_CHECK_MS, onUpdate: show },
        ),
      )
    } catch {
      show(null)
    }
  }
  $effect(() => {
    const id = instance.id
    untrack(() => {
      packUpdate = null
      confirmPack = false
      void checkPack(id)
    })
  })

  type PackResult = {
    version_name: string
    minecraft_version: string | null
    saved_files: number
    blocked_files: number
    old_files_unknown: boolean
  }

  async function updatePack() {
    const id = instance.id
    const name = instance.name
    confirmPack = false
    await once(packBusyKey(id), async () => {
      try {
        const r = await invoke<PackResult>('update_modpack', {
          instanceId: id,
          curseforgeApiKey: settings.CurseForgeApiKey ?? '',
        })
        const notes = [`Updated "${name}" to ${r.version_name}.`]
        if (r.minecraft_version) notes.push(`It now runs Minecraft ${r.minecraft_version}.`)
        if (r.saved_files) notes.push(`Files you had changed are in the replaced-by-pack-update folder (${r.saved_files}).`)
        if (r.blocked_files) notes.push(`CurseForge didn't provide ${r.blocked_files} of the pack's mods.`)
        if (r.old_files_unknown) notes.push('The old pack version is gone, so check the mods list for leftovers.')
        toast(notes.join(' '), r.blocked_files || r.old_files_unknown ? 'warning' : 'success')
        if (id === instance.id) packUpdate = null
      } catch (e) {
        toast(String(e), 'error')
      }
      // Also after a failure, so a notice that no longer holds goes away.
      invalidate(packKey(id))
      invalidate('java-instances')
      invalidate(modsKey(id))
      await onChanged?.()
      if (id === instance.id) await Promise.all([loadMods(), checkPack(id)])
    })
  }

  // ------------------------------------------------------------ content tab

  type ModInfo = { file_name: string; mod_id: string; name: string; loader: string; disabled: boolean; made_for?: string | null }
  let mods = $state<ModInfo[]>([])
  let modWarnings = $state<string[]>([])
  let modsLoading = $state(true)
  let modQuery = $state('')
  let modBusy = $state('')
  let confirmDeleteMod = $state('')

  type ModReport = { mods: ModInfo[]; warnings: string[] }
  const modsKey = (id: string) => `java-mods:${id}`
  /** `instanceId\0fileName` of mods whose removal is still inside its Undo window: refetches keep them hidden. */
  const pendingModDeletes = new Set<string>()
  const pendingKey = (id: string, file: string) => `${id}\0${file}`

  function applyModReport(id: string, report: ModReport) {
    if (id !== instance.id) return
    const list = report.mods.filter((m) => !pendingModDeletes.has(pendingKey(id, m.file_name)))
    mods = list
    modWarnings = report.warnings
    selectedMods = selectedMods.filter((f) => list.some((m) => m.file_name === f))
  }

  /** Authoritative reload (after any mutation): drops the cache so nothing stale is shown. */
  async function loadMods() {
    const id = instance.id
    invalidate(modsKey(id))
    try {
      applyModReport(
        id,
        await swr<ModReport>(modsKey(id), () => invoke<ModReport>('list_java_mods', { instanceId: id })),
      )
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      modsLoading = false
    }
  }

  /** First paint from cache, always revalidated in the background (mods can change from the browse view). */
  async function loadModsInitial() {
    const id = instance.id
    const cached = peek<ModReport>(modsKey(id))
    if (cached) {
      applyModReport(id, cached)
      modsLoading = false
    }
    try {
      applyModReport(
        id,
        await swr<ModReport>(modsKey(id), () => invoke<ModReport>('list_java_mods', { instanceId: id }), {
          ttlMs: 0,
          onUpdate: (fresh) => applyModReport(id, fresh),
        }),
      )
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      if (id === instance.id) modsLoading = false
    }
  }

  type ModFilter = 'all' | 'enabled' | 'disabled'
  let modFilter = $state<ModFilter>('all')

  const visibleMods = $derived.by(() => {
    const needle = modQuery.trim().toLowerCase()
    const list = mods.filter(
      (m) =>
        (modFilter === 'all' || (modFilter === 'disabled') === m.disabled) &&
        (!needle || `${m.name} ${m.file_name} ${m.mod_id}`.toLowerCase().includes(needle)),
    )
    return list.sort((a, b) => (a.name || a.file_name).localeCompare(b.name || b.file_name))
  })
  const enabledCount = $derived(mods.filter((m) => !m.disabled).length)

  // Multi-select: tick several mods, then enable / disable / remove them in
  // one go from the bar that appears at the bottom. Escape clears it.
  let selectedMods = $state<string[]>([])
  let bulkBusy = $state(false)
  let confirmBulkDelete = $state(false)
  const allVisibleSelected = $derived(
    visibleMods.length > 0 && visibleMods.every((m) => selectedMods.includes(m.file_name)),
  )

  function toggleModSelected(fileName: string) {
    confirmBulkDelete = false
    selectedMods = selectedMods.includes(fileName)
      ? selectedMods.filter((f) => f !== fileName)
      : [...selectedMods, fileName]
  }

  function toggleSelectAllMods() {
    confirmBulkDelete = false
    selectedMods = allVisibleSelected ? [] : visibleMods.map((m) => m.file_name)
  }

  async function bulkSetEnabled(enabled: boolean) {
    if (bulkBusy) return
    bulkBusy = true
    let changed = 0
    let failed = 0
    for (const fileName of selectedMods) {
      const m = mods.find((x) => x.file_name === fileName)
      if (!m || m.disabled === !enabled) continue
      try {
        await invoke('set_java_mod_enabled', { instanceId: instance.id, fileName, enabled })
        changed++
      } catch {
        failed++
      }
    }
    selectedMods = []
    await loadMods()
    bulkBusy = false
    toast(
      failed
        ? `${changed} changed, ${failed} failed.`
        : changed
          ? `${changed} ${changed === 1 ? 'mod' : 'mods'} ${enabled ? 'enabled' : 'disabled'}.`
          : `Already ${enabled ? 'enabled' : 'disabled'}.`,
      failed ? 'error' : 'info',
    )
  }

  async function bulkDelete() {
    if (bulkBusy) return
    if (!confirmBulkDelete) {
      confirmBulkDelete = true
      return
    }
    confirmBulkDelete = false
    const id = instance.id
    const files = [...selectedMods]
    if (files.length === 0) return
    const keys = files.map((f) => pendingKey(id, f))
    for (const k of keys) pendingModDeletes.add(k)
    selectedMods = []
    deferDelete({
      label: `${files.length} ${files.length === 1 ? 'mod' : 'mods'} removed`,
      hide: () => {
        mods = mods.filter((m) => !files.includes(m.file_name))
      },
      restore: () => {
        for (const k of keys) pendingModDeletes.delete(k)
        void loadMods()
      },
      commit: async () => {
        let failed = 0
        for (const fileName of files) {
          try {
            await invoke('delete_java_mod', { instanceId: id, fileName })
          } catch {
            failed++
          }
          pendingModDeletes.delete(pendingKey(id, fileName))
        }
        await loadMods()
        if (failed) toast(`${failed} of ${files.length} could not be removed.`, 'error')
      },
    })
  }

  function onModsKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && selectedMods.length > 0 && activeTab === 'content') {
      e.stopPropagation()
      selectedMods = []
      confirmBulkDelete = false
    }
  }

  async function openConsole() {
    try {
      await invoke('open_game_console')
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  async function setModEnabled(m: ModInfo, enabled: boolean) {
    if (modBusy) return
    modBusy = m.file_name
    const id = instance.id
    // Optimistic flip; the backend renames the file (.jar <-> .jar.disabled), so the
    // file_name changes on success and the authoritative reload below replaces this row.
    mods = mods.map((x) => (x.file_name === m.file_name ? { ...x, disabled: !enabled } : x))
    try {
      await invoke('set_java_mod_enabled', { instanceId: id, fileName: m.file_name, enabled })
      await loadMods()
    } catch (e) {
      if (id === instance.id) mods = mods.map((x) => (x.file_name === m.file_name ? { ...x, disabled: m.disabled } : x))
      toast(String(e), 'error')
    } finally {
      modBusy = ''
    }
  }

  async function deleteMod(m: ModInfo) {
    if (confirmDeleteMod !== m.file_name) {
      confirmDeleteMod = m.file_name
      return
    }
    confirmDeleteMod = ''
    const id = instance.id
    const key = pendingKey(id, m.file_name)
    pendingModDeletes.add(key)
    deferDelete({
      label: `Removed ${m.name || m.file_name}`,
      hide: () => {
        mods = mods.filter((x) => x.file_name !== m.file_name)
        selectedMods = selectedMods.filter((f) => f !== m.file_name)
      },
      restore: () => {
        pendingModDeletes.delete(key)
        void loadMods()
      },
      commit: async () => {
        try {
          await invoke('delete_java_mod', { instanceId: id, fileName: m.file_name })
        } finally {
          pendingModDeletes.delete(key)
        }
        await loadMods()
      },
    })
  }

  async function addModFiles() {
    await once('inst-addmods:' + instance.id, doAddModFiles)
  }
  async function doAddModFiles() {
    const picked = await open({
      multiple: true,
      title: 'Add mods',
      filters: [{ name: 'Mod jars', extensions: ['jar'] }],
    })
    const paths = Array.isArray(picked) ? picked : typeof picked === 'string' ? [picked] : []
    if (paths.length === 0) return
    let added = 0
    for (const sourcePath of paths) {
      try {
        await invoke('install_local_mod_jar', { instanceId: instance.id, sourcePath })
        added++
      } catch (e) {
        toast(String(e), 'error')
      }
    }
    if (added) toast(`Added ${added} mod${added === 1 ? '' : 's'}.`, 'success')
    await loadMods()
  }

  function openModsFolder() {
    invoke('open_java_mods_folder', { instanceId: instance.id }).catch((e) => toast(String(e), 'error'))
  }

  // ----------------------------------------------------------- settings tab

  let instSettings = $state<InstanceSettings | null>(null)
  let effective = $state<EffectiveLaunchConfig | null>(null)
  let editOpen = $state(false)
  // A list row's "Edit instance" opens this page with the modal already up.
  // The handoff is a one-shot sessionStorage key written just before opening.
  $effect(() => {
    const id = instance.id
    try {
      if (sessionStorage.getItem('glacier.editInstanceOnOpen') === id) {
        sessionStorage.removeItem('glacier.editInstanceOnOpen')
        editOpen = true
      }
    } catch {
      /* storage unavailable: the page simply opens without the modal */
    }
  })
  let versions = $state<JavaVersion[]>([])
  let jvmPresets = $state<JvmPreset[]>([])
  let settingsLoaded = $state(false)
  let saving = $state('')

  async function loadSettings() {
    try {
      const [s, e] = await Promise.all([
        invoke<InstanceSettings>('get_instance_settings', { id: instance.id }),
        invoke<EffectiveLaunchConfig>('get_effective_launch_config', { id: instance.id }),
      ])
      instSettings = s
      effective = e
      ramDraft = e.max_ram_mb
      jvmDraft = s.custom_jvm_args ?? ''
      javaDraft = s.java_path ?? ''
      resW = s.resolution?.[0] ?? e.window_width
      resH = s.resolution?.[1] ?? e.window_height
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      settingsLoaded = true
    }
  }

  async function loadVersionsAndPresets() {
    try {
      versions = await invoke<JavaVersion[]>('list_java_versions')
    } catch {
      versions = []
    }
    try {
      jvmPresets = await invoke<JvmPreset[]>('list_jvm_presets')
    } catch {
      jvmPresets = []
    }
  }

  // Each tab loads its data the first time it is shown, and again whenever
  // the page is reused for a different instance.
  let loadedFor = { content: '', settings: '' }
  $effect(() => {
    const id = instance.id
    const tab = activeTab
    untrack(() => {
      if (tab === 'content' && loadedFor.content !== id) {
        loadedFor.content = id
        modsLoading = !peek<ModReport>(modsKey(id))
        void loadModsInitial()
      }
      if (tab === 'settings' && loadedFor.settings !== id) {
        loadedFor.settings = id
        settingsLoaded = false
        nameDraft = instance.name
        groupDraft = instance.group ?? ''
        void loadSettings()
        if (versions.length === 0) void loadVersionsAndPresets()
      }
    })
  })

  /** Read-modify-write of the per-instance overrides, then refresh what the
   *  launch would actually use. */
  async function patchSettings(key: string, mutate: (s: InstanceSettings) => void) {
    saving = key
    try {
      const s = await invoke<InstanceSettings>('get_instance_settings', { id: instance.id })
      mutate(s)
      await invoke('set_instance_settings', { id: instance.id, settings: s })
      await loadSettings()
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      saving = ''
    }
  }

  async function run(key: string, fn: () => Promise<unknown>, ok?: string) {
    saving = key
    try {
      await fn()
      invalidate('java-instances')
      await onChanged?.()
      if (ok) toast(ok, 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      saving = ''
    }
  }

  // General
  let nameDraft = $state('')
  let groupDraft = $state('')

  function commitName() {
    const name = nameDraft.trim()
    if (!name) {
      nameDraft = instance.name
      return
    }
    if (name === instance.name) return
    void run('name', () => invoke('rename_java_instance', { id: instance.id, newName: name }), 'Renamed.')
  }
  function commitGroup() {
    const group = groupDraft.trim()
    if (group === (instance.group ?? '')) return
    void run('group', () => invoke('set_instance_group', { id: instance.id, group: group || null }))
  }
  const iconUrl = $derived(instanceIconUrl(instance))
  async function changeIcon() {
    // WebView2 has no File.path, so the host-side dialog does the pick.
    const picked = await open({
      multiple: false,
      directory: false,
      title: 'Choose an instance icon',
      filters: [{ name: 'Image', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif'] }],
    })
    if (!picked || typeof picked !== 'string') return
    void run('icon', () => invoke('set_instance_icon', { id: instance.id, sourcePath: picked }), 'Icon updated.')
  }
  function clearIcon() {
    void run('icon', () => invoke('clear_instance_icon', { id: instance.id }), 'Icon removed.')
  }
  function setAccent(c: string | null) {
    void run('accent', () => invoke('set_java_instance_accent_color', { id: instance.id, color: c }))
  }

  // Game version
  const versionOptions = $derived.by(() => {
    const releases = versions.filter((v) => v.type === 'release' || v.id === info.mc)
    return releases.length ? releases : versions
  })

  async function changeVersion(next: string) {
    if (!next || next === info.mc) return
    const previousLoader = info.loader
    saving = 'version'
    try {
      await invoke('set_java_instance_version', { id: instance.id, versionId: next })
      // A loader build is tied to one game version, so the backend clears
      // it; put the same loader back for the new version when it exists.
      if (previousLoader !== 'vanilla') {
        try {
          await invoke('install_loader', { instanceId: instance.id, loader: previousLoader, version: null })
        } catch (e) {
          toast(`${loaderMeta(previousLoader).label} isn't available for ${next} — the instance is vanilla for now. (${e})`, 'warning')
        }
      }
      invalidate('java-instances')
      await onChanged?.()
      toast(`Now on Minecraft ${next}.`, 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      saving = ''
    }
  }

  // Memory
  let ramDraft = $state(4096)
  const memoryOverridden = $derived(!!instSettings?.memory || instance.max_ram_mb > 0)

  function setMemoryOverride(on: boolean) {
    if (on) {
      const max = Math.max(1024, effective?.max_ram_mb ?? settings.JavaMaxRamMb ?? 4096)
      void patchSettings('memory', (s) => {
        s.memory = [Math.min(effective?.min_ram_mb ?? 512, max), max]
      })
    } else {
      void (async () => {
        saving = 'memory'
        try {
          await invoke('reset_instance_setting', { id: instance.id, field: 'memory' })
          await invoke('set_java_instance_ram', { id: instance.id, minMb: 0, maxMb: 0 })
          await onChanged?.()
          await loadSettings()
        } catch (e) {
          toast(String(e), 'error')
        } finally {
          saving = ''
        }
      })()
    }
  }
  function commitRam() {
    const max = Math.min(16384, Math.max(1024, Math.round(ramDraft / 256) * 256))
    ramDraft = max
    void patchSettings('memory', (s) => {
      s.memory = [Math.min(s.memory?.[0] ?? effective?.min_ram_mb ?? 512, max), max]
    })
  }
  // What this PC and the number of mods suggest. Only offered, never set by itself.
  type MemoryAdvice = { max_mb: number; min_mb: number; reason: string }
  let advice = $state<MemoryAdvice | null>(null)
  $effect(() => {
    if (activeTab !== 'settings') return
    const id = instance.id
    invoke<MemoryAdvice>('recommended_java_memory', { id })
      .then((a) => { if (id === instance.id) advice = a })
      .catch(() => (advice = null))
  })
  function useAdvice() {
    if (!advice) return
    const { min_mb, max_mb } = advice
    ramDraft = max_mb
    void patchSettings('memory', (s) => {
      s.memory = [min_mb, max_mb]
    })
  }
  const fmtGb = (mb: number) => `${(mb / 1024).toFixed(mb % 1024 === 0 ? 0 : 1)} GB`

  // Java & arguments
  let javaDraft = $state('')
  let jvmDraft = $state('')

  function commitJavaPath(value: string) {
    const v = value.trim()
    javaDraft = v
    if (v === (instSettings?.java_path ?? '')) return
    void patchSettings('java', (s) => {
      s.java_path = v || null
    })
  }
  async function browseJava() {
    const picked = await open({
      multiple: false,
      title: 'Choose javaw.exe',
      filters: [{ name: 'Java runtime', extensions: ['exe'] }],
    })
    if (typeof picked === 'string') commitJavaPath(picked)
  }
  function commitJvmArgs() {
    const v = jvmDraft.trim()
    if (v === (instSettings?.custom_jvm_args ?? '')) return
    void patchSettings('jvm', (s) => {
      s.custom_jvm_args = v || null
    })
  }
  function setPreset(preset: string) {
    void run('preset', () => invoke('set_instance_jvm_preset', { id: instance.id, preset }), 'Performance preset applied.')
  }

  // Window
  let resW = $state(854)
  let resH = $state(480)
  const fullscreenMode = $derived(
    instSettings?.fullscreen == null ? 'default' : instSettings.fullscreen ? 'on' : 'off',
  )
  const customResolution = $derived(instSettings?.use_custom_resolution === true)

  function setFullscreen(mode: string) {
    void patchSettings('window', (s) => {
      s.fullscreen = mode === 'default' ? null : mode === 'on'
    })
  }
  function setCustomResolution(on: boolean) {
    void patchSettings('window', (s) => {
      if (on) {
        s.use_custom_resolution = true
        s.resolution = [clampDim(resW, 854), clampDim(resH, 480)]
      } else {
        s.use_custom_resolution = null
        s.resolution = null
      }
    })
  }
  function clampDim(v: number, fallback: number) {
    return Number.isFinite(v) && v >= 320 ? Math.min(7680, Math.round(v)) : fallback
  }
  function commitResolution() {
    resW = clampDim(resW, 854)
    resH = clampDim(resH, 480)
    void patchSettings('window', (s) => {
      s.use_custom_resolution = true
      s.resolution = [resW, resH]
    })
  }

  // Manage
  let exporting = $state(false)
  let confirmDelete = $state(false)
  let deleting = $state(false)

  async function exportZip() {
    if (exporting) return
    const dest = await save({
      title: `Export '${instance.name}'`,
      defaultPath: `${instance.name}.zip`,
      filters: [{ name: 'Zip archive', extensions: ['zip'] }],
    })
    if (!dest) return
    exporting = true
    try {
      await invoke('export_java_instance', { id: instance.id, destPath: dest })
      toast('Instance exported.', 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      exporting = false
    }
  }
  // The last change a crash fix made, so it can be taken back here.
  type FixUndo = { id: string; at: number; label: string }
  let lastFix = $state<FixUndo | null>(null)
  let undoing = $state(false)
  async function loadLastFix() {
    const list = await invoke<FixUndo[]>('list_crash_undo', { instanceId: instance.id }).catch(() => [])
    lastFix = list[0] ?? null
  }
  $effect(() => {
    // Again after the game stopped: a fix may have been applied since.
    void instance.id
    void running
    void loadLastFix()
  })
  async function undoFix() {
    if (!lastFix || undoing) return
    undoing = true
    try {
      toast(await invoke<string>('undo_crash_fix', { instanceId: instance.id, undoId: lastFix.id }), 'success')
      invalidate(modsKey(instance.id))
      await Promise.all([loadLastFix(), loadMods(), onChanged?.()])
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      undoing = false
    }
  }

  let makingShortcut = $state(false)
  async function makeShortcut() {
    if (makingShortcut) return
    makingShortcut = true
    try {
      await invoke('instance_shortcut_create', { edition: 'java', id: instance.id, name: instance.name })
      toast('The shortcut is on your desktop.', 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      makingShortcut = false
    }
  }
  function openFolder() {
    invoke('open_folder', { path: instance.directory }).catch((e) => toast(String(e), 'error'))
  }
  function duplicate() {
    void once('inst-dup:' + instance.id, () =>
      run('duplicate', () => invoke('duplicate_java_instance', { id: instance.id }), `Duplicated "${instance.name}".`),
    ).then(() => invalidate('java-instances'))
  }
  async function deleteInstance() {
    if (deleting) return
    deleting = true
    try {
      const ok = await invoke<boolean>('delete_java_instance', { id: instance.id })
      if (!ok) {
        toast("Can't delete your only instance.", 'error')
        return
      }
      invalidate('java-instances')
      invalidate(modsKey(instance.id))
      confirmDelete = false
      toast(`Deleted "${instance.name}".`, 'info')
      onDeleted?.()
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      deleting = false
    }
  }
</script>

<PanelHeader title="Instance" {onBack}>
  {#snippet extraActions()}
    <PanelTabs header tabs={TABS} active={activeTab} onSelect={(id) => (activeTab = id)} />
  {/snippet}
</PanelHeader>

<div class="inst-hero" class:is-generated={!coverUrl} style="--inst: {color}">
  {#if coverUrl}
    <div class="inst-hero-art" aria-hidden="true">
      <img class="inst-hero-cover" src={coverUrl} alt="" loading="lazy" decoding="async" onerror={() => (coverFailedPath = coverPath)} />
    </div>
  {/if}
  <div class="inst-hero-icon" aria-hidden="true">
    {#if iconUrl}<img class="lib-icon-img" src={iconUrl} alt="" draggable="false" />{:else}{instanceInitials(instance.name)}{/if}
    <span class="lib-icon-badge"><img src={loader.img} alt="" /></span>
  </div>
  <div class="inst-hero-text">
    <span class="inst-hero-name" title={instance.name}><img class="inst-hero-mark" src="/images/mc-java-logo.png" alt="" aria-hidden="true" />{instance.name}</span>
    <div class="inst-hero-chips">
      <span class="lib-loader loader-{info.loader}">{loader.label}{info.loaderVersion ? ` ${info.loaderVersion}` : ''}</span>
      <span class="inst-chip"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3z"/><path d="M12 12l8-4.5M12 12v9M12 12L4 7.5"/></svg> {info.mc || 'Default version'}</span>
      <span class="inst-chip"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 3h12M6 21h12M7 3c0 5 10 5 10 9s-10 4-10 9"/></svg> {formatPlaytime(instance.playtime_seconds)}</span>
      {#if formatLastPlayed(instance.last_played_at)}
        <span class="inst-chip"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5M12 7v5l3 2"/></svg> {formatLastPlayed(instance.last_played_at)}</span>
      {/if}
      {#if instance.group}
        <span class="inst-chip" title={instance.group}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/></svg> {instance.group}</span>
      {/if}
    </div>
  </div>
  <div class="inst-hero-actions">
    <button type="button" class="lib-more" onclick={openFolder} data-tooltip="Open instance folder" aria-label="Open instance folder">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/></svg>
    </button>
    {#if running || launchingId === instance.id}
      <button type="button" class="lib-more" onclick={openConsole} data-tooltip="Open the game console" aria-label="Open the game console">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 6l5 6-5 6M12 18h8"/></svg>
      </button>
    {/if}
    <button type="button" class="lib-more" onclick={() => (editOpen = true)} data-tooltip="Edit instance" aria-label="Edit instance">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20h4L19 9l-4-4L4 16zM13 7l4 4"/></svg>
    </button>
    {#if running}
      <button type="button" class="inst-hero-play is-stop" onclick={stop}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="6" y="6" width="12" height="12" rx="1.5"/></svg><span>Stop</span>
      </button>
    {:else}
      <button type="button" class="inst-hero-play" disabled={!!launchingId} onclick={() => onPlay?.(instance.id)}>
        {#if launchingId === instance.id}
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 1 0 9 9"/></svg><span>Starting…</span>
        {:else}
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 5v14l12-7z"/></svg><span>Play</span>
        {/if}
      </button>
    {/if}
  </div>
</div>

<svelte:window onkeydown={onModsKey} />

<div class="panel-body inst-body">
  {#if activeTab === 'content'}
  <div class="inst-split">
  <div class="inst-main">
    {#if info.loader === 'vanilla'}
      <div class="inst-note">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8v.5"/></svg>
        <span>This instance is vanilla, so mods won't load. Add a mod loader to use them.</span>
        <button type="button" class="btn-sm" onclick={() => (activeTab = 'settings')}>Choose a loader</button>
      </div>
    {/if}

    {#if packBusy || packUpdate?.instance_id === instance.id}
      <div class="inst-note" role="status">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 19V5M6 11l6-6 6 6"/></svg>
        <span>{packBusy ? 'Updating the modpack…' : `A new version of ${packUpdate?.pack_name} is available: ${packUpdate?.version_name}`}</span>
        <button type="button" class="btn-sm" disabled={packBusy || running || launchingId === instance.id} onclick={() => (confirmPack = true)}>Update</button>
      </div>
    {/if}

    {#if lastFix}
      <div class="inst-note">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 7H4V2M4 7a9 9 0 1 1-1 8"/></svg>
        <span>{lastFix.label} to fix a crash.</span>
        <button type="button" class="btn-sm" disabled={undoing || running} onclick={undoFix}>Undo</button>
      </div>
    {/if}

    <div class="inst-toolbar">
      <label class="lib-search">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>
        <input bind:value={modQuery} placeholder="Search installed mods" aria-label="Search installed mods" onkeydown={(e) => e.stopPropagation()} />
        {#if modQuery}
          <button type="button" class="lib-search-clear" aria-label="Clear search" onclick={() => (modQuery = '')}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
          </button>
        {/if}
      </label>
      <div class="inst-seg" role="group" aria-label="Filter mods">
        {#each [['all', 'All'], ['enabled', 'On'], ['disabled', 'Off']] as [id, label] (id)}
          <button type="button" class:active={modFilter === id} aria-pressed={modFilter === id} onclick={() => (modFilter = id as ModFilter)}>{label}</button>
        {/each}
      </div>
      <button type="button" class="lib-chip" onclick={openModsFolder} data-tooltip="Open mods folder" aria-label="Open mods folder">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/></svg>
      </button>
      <button type="button" class="lib-chip" onclick={addModFiles}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5M12 11v6M9 14h6"/></svg><span>Add file</span>
      </button>
      <button type="button" class="lib-new" onclick={() => onNavigate?.('java-mods')}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5M11 8v6M8 11h6"/></svg><span>Browse mods</span>
      </button>
    </div>

    {#each modWarnings as w, i (i)}
      <div class="inst-note is-warn"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3L2 20h20L12 3z"/><path d="M12 10v4M12 17v.5"/></svg><span>{w}</span></div>
    {/each}

    {#if modsLoading}
      <ListSkeleton rows={5} />
    {:else if mods.length === 0}
      <div class="empty-state">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 4h4v2a2 2 0 1 1 4 0v2h3v4h-2a2 2 0 1 0 0 4h2v4h-4v-2a2 2 0 1 0-4 0v2H5v-4h2a2 2 0 1 0 0-4H5V6h4V4z"/></svg>
        <span>No mods installed</span>
        <small>Browse Modrinth and CurseForge, or add .jar files you already have.</small>
        <button type="button" class="btn-sm btn-primary" onclick={() => onNavigate?.('java-mods')}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5M11 8v6M8 11h6"/></svg> Browse mods
        </button>
      </div>
    {:else}
      <div class="inst-mod-head">
        <label class="inst-check" data-tooltip={allVisibleSelected ? 'Clear selection' : 'Select all shown'}>
          <input type="checkbox" checked={allVisibleSelected} onchange={toggleSelectAllMods} disabled={visibleMods.length === 0} aria-label="Select all shown mods" />
          <span aria-hidden="true"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg></span>
        </label>
        <span class="panel-section-label">Mods · {enabledCount} of {mods.length} enabled</span>
      </div>
      {#if visibleMods.length === 0}
        <div class="empty-state">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>
          <span>{modQuery ? `No mod matches "${modQuery}"` : modFilter === 'disabled' ? 'No mods are turned off' : 'No mods are turned on'}</span>
          <button type="button" class="btn-sm" onclick={() => { modQuery = ''; modFilter = 'all' }}>Show all mods</button>
        </div>
      {/if}
      <div class="inst-mod-list">
        {#each visibleMods as m (m.file_name)}
          <div class="inst-mod" class:is-off={m.disabled} class:is-picked={selectedMods.includes(m.file_name)}>
            <label class="inst-check">
              <input type="checkbox" checked={selectedMods.includes(m.file_name)} onchange={() => toggleModSelected(m.file_name)} aria-label={`Select ${m.name || m.file_name}`} />
              <span aria-hidden="true"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg></span>
            </label>
            <span class="inst-mod-icon"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 4h4v2a2 2 0 1 1 4 0v2h3v4h-2a2 2 0 1 0 0 4h2v4h-4v-2a2 2 0 1 0-4 0v2H5v-4h2a2 2 0 1 0 0-4H5V6h4V4z"/></svg></span>
            <span class="inst-mod-text">
              <span class="inst-mod-name" title={m.name || m.file_name}>{m.name || m.file_name}</span>
              {#if m.made_for && !m.disabled}
                <span class="inst-mod-file is-misfit">Made for Minecraft {m.made_for}</span>
              {:else}
                <span class="inst-mod-file" title={m.file_name}>{m.file_name}</span>
              {/if}
            </span>
            {#if m.loader}
              <span class="lib-loader loader-{m.loader.toLowerCase()}">{m.loader}</span>
            {/if}
            <Toggle on={!m.disabled} onChanged={(v) => setModEnabled(m, v)} />
            <button
              type="button"
              class="lib-more"
              class:is-danger={confirmDeleteMod === m.file_name}
              disabled={modBusy === m.file_name}
              onclick={() => deleteMod(m)}
              onblur={() => { if (confirmDeleteMod === m.file_name) confirmDeleteMod = '' }}
              data-tooltip={confirmDeleteMod === m.file_name ? 'Click again to remove' : 'Remove mod'}
              aria-label={confirmDeleteMod === m.file_name ? 'Confirm remove' : 'Remove mod'}
            >
              {#if modBusy === m.file_name}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 1 0 9 9"/></svg>{:else if confirmDeleteMod === m.file_name}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg>{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/></svg>{/if}
            </button>
          </div>
        {/each}
      </div>
    {/if}
    {#if selectedMods.length > 0}
      <div class="inst-bulk" role="toolbar" aria-label="Selected mods">
        <span class="inst-bulk-count">{selectedMods.length} selected</span>
        <button type="button" class="btn-sm" disabled={bulkBusy} onclick={() => bulkSetEnabled(true)}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="7" width="20" height="10" rx="5"/><circle cx="16" cy="12" r="3"/></svg> Enable
        </button>
        <button type="button" class="btn-sm" disabled={bulkBusy} onclick={() => bulkSetEnabled(false)}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="7" width="20" height="10" rx="5"/><circle cx="8" cy="12" r="3"/></svg> Disable
        </button>
        <button type="button" class="btn-sm lib-btn-danger" disabled={bulkBusy} onclick={bulkDelete} onblur={() => (confirmBulkDelete = false)}>
          {#if bulkBusy}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 1 0 9 9"/></svg>{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/></svg>{/if}
          {confirmBulkDelete ? `Remove ${selectedMods.length}?` : 'Remove'}
        </button>
        <button type="button" class="lib-more" onclick={() => { selectedMods = []; confirmBulkDelete = false }} data-tooltip="Clear selection (Esc)" data-tooltip-pos="top" aria-label="Clear selection">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
        </button>
      </div>
    {/if}
  </div>
  <aside class="inst-aside" aria-label="Instance details">
    <div class="inst-aside-card">
      <span class="inst-aside-title">About this instance</span>
      <div class="inst-aside-row"><span>Minecraft</span><span>{info.mc || 'Default'}</span></div>
      <div class="inst-aside-row"><span>Mod loader</span><span>{loader.label}{info.loaderVersion ? ` ${info.loaderVersion}` : ''}</span></div>
      <div class="inst-aside-row"><span>Memory</span><span>{memoryOverridden ? `${fmtGb(ramDraft)}, custom` : fmtGb(effective?.max_ram_mb ?? settings.JavaMaxRamMb)}</span></div>
      <div class="inst-aside-row"><span>Played</span><span>{formatPlaytime(instance.playtime_seconds)}</span></div>
      {#if formatLastPlayed(instance.last_played_at)}<div class="inst-aside-row"><span>Last played</span><span>{formatLastPlayed(instance.last_played_at)}</span></div>{/if}
    </div>
    <div class="inst-aside-card">
      <span class="inst-aside-title">Manage</span>
      <button type="button" class="inst-aside-btn" onclick={() => (editOpen = true)}>Edit instance</button>
      <button type="button" class="inst-aside-btn" onclick={duplicate} disabled={saving === 'duplicate'}>Duplicate</button>
      <button type="button" class="inst-aside-btn" onclick={exportZip} disabled={exporting}>Export as .zip</button>
      <button type="button" class="inst-aside-btn" onclick={() => onCheckFiles?.(instance.id)} disabled={running}>Check files</button>
      <button type="button" class="inst-aside-btn" onclick={makeShortcut} disabled={makingShortcut}>Desktop shortcut</button>
      <button type="button" class="inst-aside-btn" onclick={() => onNavigate?.('sync-packs')}>Sync packs</button>
      <button type="button" class="inst-aside-btn is-danger" onclick={() => (confirmDelete = true)} disabled={running}>Delete instance</button>
    </div>
    <span class="inst-aside-path" title={instance.directory}>{instance.directory}</span>
  </aside>
  </div>
  {:else if activeTab === 'worlds'}
    <JavaBackupsView instanceName={instance.name} embedded onToast={toast} />
  {:else if activeTab === 'screenshots'}
    <JavaScreenshotsView embedded instanceId={instance.id} />
  {:else if activeTab === 'logs'}
    <LogsPanel instanceDir={instance.directory} instanceId={instance.id} embedded />
  {:else if activeTab === 'settings'}
    {#if !settingsLoaded}
      <ListSkeleton rows={5} />
    {:else}
      <section class="inst-section">
        <h3 class="inst-section-title"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="5" width="18" height="14" rx="2"/><circle cx="9" cy="11" r="2"/><path d="M6 16c.5-1.5 1.5-2 3-2s2.5.5 3 2M15 10h3M15 14h3"/></svg> General</h3>
        <div class="inst-field-grid">
          <label class="lib-field">
            <span>Name</span>
            <input
              class="setting-input"
              bind:value={nameDraft}
              maxlength="64"
              onblur={commitName}
              onkeydown={(e) => { e.stopPropagation(); if (e.key === 'Enter') e.currentTarget.blur() }}
            />
          </label>
          <label class="lib-field">
            <span>Group</span>
            <input
              class="setting-input"
              bind:value={groupDraft}
              maxlength="48"
              placeholder="No group"
              onblur={commitGroup}
              onkeydown={(e) => { e.stopPropagation(); if (e.key === 'Enter') e.currentTarget.blur() }}
            />
          </label>
        </div>
        <div class="lib-field">
          <span>Colour</span>
          <div class="inst-swatches">
            {#each INSTANCE_ACCENTS as c (c)}
              <button
                type="button"
                class="inst-swatch"
                class:active={(instance.accent_color ?? '').toLowerCase() === c}
                style="--c:{c}"
                aria-label={`Colour ${c}`}
                aria-pressed={(instance.accent_color ?? '').toLowerCase() === c}
                onclick={() => setAccent(c)}
              ></button>
            {/each}
            {#if instance.accent_color}
              <button type="button" class="btn-sm" onclick={() => setAccent(null)}>Automatic</button>
            {/if}
          </div>
        </div>
      </section>

      <section class="inst-section">
        <h3 class="inst-section-title"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3z"/><path d="M12 12l8-4.5M12 12v9M12 12L4 7.5"/></svg> Game</h3>
        <label class="inst-row">
          <span class="inst-row-text">
            <span class="inst-row-label">Minecraft version</span>
            <span class="inst-row-hint">Missing game files download automatically the next time you press Play.</span>
          </span>
          <select
            class="setting-select"
            value={info.mc}
            disabled={saving === 'version' || running}
            onchange={(e) => changeVersion(e.currentTarget.value)}
          >
            {#if !info.mc}<option value="">Default version</option>{/if}
            {#if info.mc && !versionOptions.some((v) => v.id === info.mc)}<option value={info.mc}>{info.mc}</option>{/if}
            {#each versionOptions as v (v.id)}
              <option value={v.id}>{v.id}{v.is_installed ? ' · installed' : ''}</option>
            {/each}
          </select>
        </label>
        <div class="lib-field">
          <span>Mod loader</span>
          <LoaderPicker {instance} onChanged={() => void onChanged?.()} onToast={toast} />
        </div>
      </section>

      <section class="inst-section">
        <h3 class="inst-section-title"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="5" y="5" width="14" height="14" rx="2"/><path d="M9 9h6v6H9zM9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3"/></svg> Memory</h3>
        <div class="inst-row">
          <span class="inst-row-text">
            <span class="inst-row-label">Custom memory for this instance</span>
            <span class="inst-row-hint">
              {memoryOverridden
                ? 'Overrides the launcher default.'
                : `Using the launcher default (${fmtGb(effective?.max_ram_mb ?? settings.JavaMaxRamMb)}).`}
            </span>
          </span>
          <Toggle on={memoryOverridden} onChanged={setMemoryOverride} />
        </div>
        {#if memoryOverridden}
          <div class="inst-range-row">
            <input
              type="range"
              class="inst-range"
              min="1024"
              max="16384"
              step="256"
              bind:value={ramDraft}
              onchange={commitRam}
              aria-label="Maximum memory"
              style="--fill:{((ramDraft - 1024) / (16384 - 1024)) * 100}%"
            />
            <span class="inst-range-value">{fmtGb(ramDraft)}</span>
          </div>
        {/if}
        {#if advice && advice.max_mb !== (memoryOverridden ? ramDraft : effective?.max_ram_mb)}
          <div class="inst-row">
            <span class="inst-row-text"><span class="inst-row-hint">{advice.reason}</span></span>
            <button type="button" class="btn-sm" onclick={useAdvice} disabled={saving === 'memory'}>Use {fmtGb(advice.max_mb)}</button>
          </div>
        {/if}
      </section>

      <section class="inst-section">
        <h3 class="inst-section-title"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 4c0 2 3 2 3 4s-3 2-3 4 3 2 3 4M14 4c0 2 3 2 3 4s-3 2-3 4 3 2 3 4"/></svg> Java &amp; arguments</h3>
        <div class="lib-field">
          <span>Java runtime</span>
          <div class="inst-input-row">
            <input
              class="setting-input"
              bind:value={javaDraft}
              placeholder="Automatic (matched to the game version)"
              onblur={() => commitJavaPath(javaDraft)}
              onkeydown={(e) => { e.stopPropagation(); if (e.key === 'Enter') e.currentTarget.blur() }}
            />
            <button type="button" class="btn-sm" onclick={browseJava}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/></svg> Browse</button>
            {#if instSettings?.java_path}
              <button type="button" class="btn-sm" onclick={() => commitJavaPath('')}>Reset</button>
            {/if}
          </div>
        </div>
        <label class="inst-row">
          <span class="inst-row-text">
            <span class="inst-row-label">Performance preset</span>
            <span class="inst-row-hint">
              {jvmPresets.find((p) => p.id === instance.jvm_args_preset)?.description ?? 'A tuned set of JVM flags for this instance.'}
            </span>
          </span>
          <select
            class="setting-select"
            value={instance.jvm_args_preset ?? ''}
            disabled={saving === 'preset'}
            onchange={(e) => setPreset(e.currentTarget.value)}
          >
            {#if !instance.jvm_args_preset}<option value="" disabled>None</option>{/if}
            {#each jvmPresets as p (p.id)}
              <option value={p.id}>{p.label}</option>
            {/each}
          </select>
        </label>
        <label class="lib-field">
          <span>Extra JVM arguments</span>
          <input
            class="setting-input inst-mono"
            bind:value={jvmDraft}
            placeholder="-XX:+UseZGC"
            spellcheck="false"
            onblur={commitJvmArgs}
            onkeydown={(e) => { e.stopPropagation(); if (e.key === 'Enter') e.currentTarget.blur() }}
          />
        </label>
      </section>

      <section class="inst-section">
        <h3 class="inst-section-title"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M9 20h6M12 16v4"/></svg> Window</h3>
        <label class="inst-row">
          <span class="inst-row-text">
            <span class="inst-row-label">{t('label.fullscreen')}</span>
            <span class="inst-row-hint">Launcher default is {settings.JavaFullscreen ? 'on' : 'off'}.</span>
          </span>
          <select class="setting-select" value={fullscreenMode} onchange={(e) => setFullscreen(e.currentTarget.value)}>
            <option value="default">Launcher default</option>
            <option value="on">Always on</option>
            <option value="off">Always off</option>
          </select>
        </label>
        <div class="inst-row">
          <span class="inst-row-text">
            <span class="inst-row-label">Custom window size</span>
            <span class="inst-row-hint">
              {customResolution ? 'The game opens at this size.' : 'Using the launcher default.'}
            </span>
          </span>
          <Toggle on={customResolution} onChanged={setCustomResolution} />
        </div>
        {#if customResolution}
          <div class="inst-input-row">
            <input class="setting-input inst-num" type="number" min="320" max="7680" bind:value={resW} onchange={commitResolution} aria-label="Width" onkeydown={(e) => e.stopPropagation()} />
            <span class="inst-times"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></span>
            <input class="setting-input inst-num" type="number" min="240" max="4320" bind:value={resH} onchange={commitResolution} aria-label="Height" onkeydown={(e) => e.stopPropagation()} />
          </div>
        {/if}
      </section>

      <section class="inst-section">
        <h3 class="inst-section-title"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="5" rx="1"/><path d="M5 9v10h14V9M10 13h4"/></svg> Manage</h3>
        <div class="inst-manage">
          <button type="button" class="btn-sm" onclick={duplicate} disabled={saving === 'duplicate'}>
            {#if saving === 'duplicate'}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 1 0 9 9"/></svg>{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/></svg>{/if} Duplicate
          </button>
          <button type="button" class="btn-sm" onclick={exportZip} disabled={exporting}>
            {#if exporting}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 1 0 9 9"/></svg>{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M12 17v-7M9 13l3-3 3 3"/></svg>{/if} {exporting ? 'Exporting…' : 'Export as .zip'}
          </button>
          <button type="button" class="btn-sm" onclick={openFolder}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/></svg> Open folder</button>
          <button type="button" class="btn-sm" onclick={() => onNavigate?.('sync-packs')}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 0 0-14-4L4 9M4 4v5h5M4 13a8 8 0 0 0 14 4l2-2M20 20v-5h-5"/></svg> Sync packs</button>
          <button type="button" class="btn-sm" onclick={() => onCheckFiles?.(instance.id)} disabled={running}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.500-1-8-4-8-9V6z"/><path d="M8.500 12l2.500 2.500 4.500-5"/></svg> Check files
          </button>
          <button type="button" class="btn-sm" onclick={makeShortcut} disabled={makingShortcut}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="13" rx="2"/><path d="M9 21h6M12 17v4M10 13l4-4M11 9h3v3"/></svg> Desktop shortcut
          </button>
          <button type="button" class="btn-sm lib-btn-danger" onclick={() => (confirmDelete = true)} disabled={running}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/></svg> Delete instance
          </button>
        </div>
        <span class="inst-path" title={instance.directory}>{instance.directory}</span>
      </section>
    {/if}
  {/if}
</div>

<Modal open={editOpen} title="Edit instance" icon="fa-solid fa-pen" onClose={() => (editOpen = false)}>
  <div class="lib-dialog inst-edit">
    <div class="inst-edit-top">
      <div class="inst-edit-icon">
        <span class="inst-edit-badge" aria-hidden="true">{#if iconUrl}<img src={iconUrl} alt="" draggable="false" />{:else}{instanceInitials(nameDraft || instance.name)}{/if}</span>
        <button type="button" class="btn-sm inst-edit-icon-btn" disabled={saving === 'icon'} onclick={changeIcon}>Change icon</button>
        {#if instance.icon}<button type="button" class="inst-edit-icon-clear" disabled={saving === 'icon'} onclick={clearIcon}>Remove</button>{/if}
      </div>
      <div class="inst-edit-fields">
        <label class="lib-field">
          <span>Name</span>
          <input class="setting-input" bind:value={nameDraft} maxlength="64" onblur={commitName} onkeydown={(e) => { e.stopPropagation(); if (e.key === 'Enter') e.currentTarget.blur() }} />
        </label>
        <label class="lib-field">
          <span>Game version</span>
          <select class="setting-select" value={info.mc} disabled={saving === 'version' || running} onchange={(e) => changeVersion(e.currentTarget.value)}>
            {#if !info.mc}<option value="">Default version</option>{/if}
            {#if info.mc && !versionOptions.some((v) => v.id === info.mc)}<option value={info.mc}>{info.mc}</option>{/if}
            {#each versionOptions as v (v.id)}
              <option value={v.id}>{v.id}{v.is_installed ? ' (downloaded)' : ''}</option>
            {/each}
          </select>
        </label>
      </div>
    </div>
    <div class="lib-field">
      <span>Mod loader</span>
      <LoaderPicker {instance} onChanged={() => void onChanged?.()} onToast={toast} />
    </div>
    <div class="lib-field">
      <div class="inst-edit-mem"><span>Memory</span><span>{fmtGb(memoryOverridden ? ramDraft : (effective?.max_ram_mb ?? settings.JavaMaxRamMb))}</span></div>
      <input type="range" class="inst-range" min="1024" max="16384" step="256" bind:value={ramDraft}
        oninput={() => { if (!memoryOverridden) setMemoryOverride(true) }} onchange={commitRam} aria-label="Maximum memory"
        style="--fill:{((ramDraft - 1024) / (16384 - 1024)) * 100}%" />
      <span class="lib-dialog-hint">{memoryOverridden ? 'Overrides the launcher default.' : `Using the launcher default (${fmtGb(effective?.max_ram_mb ?? settings.JavaMaxRamMb)}).`}</span>
    </div>
    <label class="lib-field">
      <span>Java arguments</span>
      <input class="setting-input inst-mono" bind:value={jvmDraft} placeholder="-XX:+UseZGC" spellcheck="false" onblur={commitJvmArgs} onkeydown={(e) => { e.stopPropagation(); if (e.key === 'Enter') e.currentTarget.blur() }} />
    </label>
    <div class="lib-dialog-actions">
      <button type="button" class="btn-sm btn-primary" onclick={() => (editOpen = false)}>Done</button>
    </div>
  </div>
</Modal>

<Modal open={confirmPack} title="Update modpack" onClose={() => (confirmPack = false)}>
  <div class="lib-dialog">
    <p class="lib-dialog-text">
      Update <strong>{instance.name}</strong> to {packUpdate?.version_name}? The pack's mods and settings are
      replaced. Mods you added and your worlds stay. If the new version needs another Minecraft version or mod
      loader, that changes too.
    </p>
    <div class="lib-dialog-actions">
      <button type="button" class="btn-sm" onclick={() => (confirmPack = false)}>{t('common.cancel')}</button>
      <button type="button" class="btn-sm btn-primary" disabled={running} onclick={updatePack}>Update</button>
    </div>
  </div>
</Modal>

<Modal open={confirmDelete} title="Delete instance" onClose={() => { if (!deleting) confirmDelete = false }}>
  <div class="lib-dialog">
    <p class="lib-dialog-text">
      Delete <strong>{instance.name}</strong>? Its worlds, mods, resource packs, screenshots and settings go to
      the Recycle Bin.
    </p>
    <div class="lib-dialog-actions">
      <button type="button" class="btn-sm" onclick={() => (confirmDelete = false)} disabled={deleting}>{t('common.cancel')}</button>
      <button type="button" class="btn-sm lib-btn-danger" onclick={deleteInstance} disabled={deleting}>
        {#if deleting}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 1 0 9 9"/></svg>{/if} Delete instance
      </button>
    </div>
  </div>
</Modal>

<style>
  /* Press + keyboard ring on the detail view's controls; 32px hit height. */
  .btn-sm,
  .lib-chip,
  .lib-more {
    min-height: 32px;
    transition-property: background-color, border-color, color, opacity, transform;
  }
  .btn-sm:active:not(:disabled),
  .lib-chip:active,
  .lib-more:active,
  .inst-hero-play:active:not(:disabled) {
    transform: scale(0.97);
  }
  .btn-sm:focus-visible,
  .lib-chip:focus-visible,
  .lib-more:focus-visible,
  .lib-search-clear:focus-visible,
  .inst-hero-play:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  /* Unslop pass: flat panel hero, one accent Play, no glow or gradient. */
  :global(.inst-hero.inst-hero) {
    background: var(--bg-panel);
    border: 1px solid var(--line);
    border-radius: 16px;
    box-shadow: none;
    padding: 16px;
    margin: 16px 16px 0;
  }
  :global(.inst-hero.inst-hero::before),
  :global(.inst-hero.inst-hero::after) {
    display: none;
    content: none;
  }
  :global(.inst-hero-name.inst-hero-name) {
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  :global(img.inst-hero-mark) {
    width: 18px;
    height: 18px;
    flex: none;
  }
  :global(.inst-hero-play.inst-hero-play) {
    background: var(--accent);
    color: var(--on-accent);
    border: 0;
    border-radius: 10px;
    box-shadow: none;
    font-weight: 600;
  }
  :global(.inst-hero-play.inst-hero-play.is-stop) {
    background: transparent;
    color: var(--text);
    border: 1px solid var(--line-strong);
  }
  :global(.inst-section-title.inst-section-title) {
    text-transform: none;
    letter-spacing: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-dim);
  }
  :global(.inst-mod.inst-mod) {
    height: 56px;
    box-sizing: border-box;
    border-radius: 12px;
    background: var(--bg-panel);
    box-shadow: none;
  }
  :global(.inst-mod.inst-mod.is-picked) {
    background: var(--bg-item-hover);
  }
  :global(.inst-hero *),
  :global(.inst-section-title),
  :global(.inst-mod-name) {
    font-weight: 600;
  }
  :global(.inst-mod-name) {
    font-weight: 500;
  }
  :global(.inst-mod-file),
  :global(.inst-bulk-count) {
    color: var(--text-dim);
  }
  :global(.inst-bulk.inst-bulk) {
    border: 1px solid var(--line-strong);
    background: var(--bg-panel);
    box-shadow: none;
    border-radius: 12px;
  }
  /* Numbers that change (RAM draft, playtime, counts) do not jiggle. */
  .inst-hero,
  .lib-chip {
    font-variant-numeric: tabular-nums;
  }
  /* RAM slider: no tween of the fill while it is dragged. */
  input[type='range'],
  input[type='range']:active {
    transition: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .btn-sm:active:not(:disabled),
    .lib-chip:active,
    .lib-more:active,
    .inst-hero-play:active:not(:disabled) {
      transform: none;
    }
  }
  :global(.inst-body:has(.inst-split)) { overflow-y: auto; }
  .inst-split { display: grid; grid-template-columns: minmax(0, 1fr) 288px; gap: 20px; align-items: start; }
  .inst-main { min-width: 0; display: flex; flex-direction: column; gap: 12px; }
  .inst-aside { display: flex; flex-direction: column; gap: 12px; position: sticky; top: 0; }
  .inst-aside-card { border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); padding: 16px; display: flex; flex-direction: column; }
  .inst-aside-title { font-size: 13px; font-weight: 600; color: var(--text-muted); margin-bottom: 8px; }
  .inst-aside-row { display: flex; justify-content: space-between; align-items: center; gap: 12px; height: 32px; border-bottom: 1px solid var(--line-strong); font-size: 13px; font-variant-numeric: tabular-nums; }
  .inst-aside-row:last-child { border-bottom: 0; }
  .inst-aside-row span:first-child { color: var(--text-dim); font-size: 12px; }
  .inst-aside-btn { height: 36px; padding: 0 12px; border-radius: 10px; border: 0; background: transparent; color: var(--text); font: 500 13px var(--font-body); text-align: left; cursor: pointer; }
  .inst-aside-btn:hover:not(:disabled) { background: var(--bg-item-hover); }
  .inst-aside-btn:disabled { opacity: .5; cursor: default; }
  .inst-aside-btn.is-danger { color: var(--danger-text); }
  .inst-aside-path { font-size: 11px; color: var(--text-dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; padding: 0 4px; }
  :global(.inst-hero.inst-hero) { margin: 16px 16px 0; min-height: 152px; }
  :global(.inst-mod.inst-mod.is-picked) { background: color-mix(in srgb, var(--accent) 8%, transparent); border-color: color-mix(in srgb, var(--accent) 35%, transparent); }
  :global(.inst-bulk.inst-bulk) { background: var(--bg-raised); border-color: color-mix(in srgb, var(--accent) 35%, transparent); }
  @media (max-width: 900px) { .inst-split { grid-template-columns: 1fr; } .inst-aside { position: static; } }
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
  .inst-edit-top { display: flex; gap: 16px; align-items: flex-start; }
  .inst-edit-icon { display: flex; flex-direction: column; gap: 8px; align-items: center; width: 96px; flex: none; }
  .inst-edit-badge { width: 96px; height: 96px; flex: none; border-radius: 16px; background: var(--bg-raised); color: var(--text); display: flex; align-items: center; justify-content: center; font: 600 28px var(--font-body); overflow: hidden; }
  .inst-edit-badge img { width: 100%; height: 100%; object-fit: cover; }
  .inst-edit-icon-btn { width: 100%; height: 32px; border-radius: 10px; border: 1px solid var(--line-strong); background: transparent; color: var(--text-muted); font-size: 12px; font-weight: 500; cursor: pointer; }
  .inst-edit-icon-clear { background: none; border: 0; padding: 0; color: var(--text-dim); font-size: 12px; cursor: pointer; }
  .inst-edit-icon-clear:hover { color: var(--text); }
  .inst-edit-fields { flex: 1; min-width: 0; display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .inst-edit-mem { display: flex; justify-content: space-between; font-variant-numeric: tabular-nums; }
  .inst-edit-mem span:last-child { color: var(--text); font-size: 13px; }
</style>
