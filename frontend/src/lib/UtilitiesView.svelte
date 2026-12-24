<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * 1:1 port of the "utilities" panel — Home.razor lines 3267-3714 plus
   * Home.Utilities.cs (428 lines).
   *
   * Structure mirrors the original exactly: panel header (refresh + back),
   * the six-entry `UtilitiesTabs` strip (options / shaders / clients /
   * system switch an internal tab; backups / photos navigate away to the
   * separate panels), the `.panel-body` with the active sub-tab's content,
   * the options save bar, and `BedrockTabs("utilities")` at the bottom.
   *
   * Gaps against the original, all left visibly disabled rather than faked
   * (no Tauri command exists for them):
   *   - "Enable Developer Mode"      → needs `enable_developer_mode`
   *   - per-client "Check for updates now" → needs `update_custom_client`
   *   - "Open folder" with no instance selected → needs a command that
   *     returns/opens the live per-account `minecraftpe` folder.
   * Data the backend does not expose (documented in
   * src-tauri/src/commands/utilities.rs): live CPU%/uptime sampling, GPU /
   * motherboard / BIOS / local-IP (all WMI in C#), shader apply/restore
   * progress, and `AppliedShader.HadStock`.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { patchSettings } from './settingsStore'
  import { untrack } from 'svelte'
  import { open } from '@tauri-apps/plugin-dialog'
  import PanelHeader from './components/PanelHeader.svelte'
  import Spinner from './components/Spinner.svelte'
  import Toggle from './components/Toggle.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import UtilitySections from './components/UtilitySections.svelte'
  import Modal from './components/Modal.svelte'
  import { loadFilterPref, saveFilterPref } from './filterMemory'
  import type { LauncherSettings } from './settings'
  import { once, isBusy } from './ui/once'
  import { deferDelete } from './ui/undo'

  let {
    instanceDir,
    initialTab = 'options',
    onBack,
    onNavigate,
    onToast,
  }: {
    instanceDir: string
    initialTab?: string
    onBack?: () => void
    onNavigate?: (view: string, strip?: string) => void
    onToast?: (message: string, kind?: 'info' | 'success' | 'error' | 'warning') => void
  } = $props()

  type Tab = 'options' | 'shaders' | 'clients' | 'system'
  const INTERNAL: Tab[] = ['options', 'shaders', 'clients', 'system']

  // QOL: remembers the last internal sub-tab across restarts. `initialTab`
  // is `'options'` both as its literal default *and* whenever App.svelte's
  // own default fires (i.e. "just open Utilities", not a deep-link from the
  // Backups/Photos rail) - in that ambiguous case, prefer whatever tab was
  // last open instead of always resetting to Options. An explicit non-
  // default `initialTab` (a real deep-link) always wins.
  const requestedTab = untrack(() => initialTab)
  const effectiveInitialTab =
    requestedTab !== 'options' && (INTERNAL as string[]).includes(requestedTab)
      ? requestedTab
      : loadFilterPref('utilities.tab', 'options')
  let utilTab = $state<Tab>(
    (INTERNAL as string[]).includes(effectiveInitialTab) ? (effectiveInitialTab as Tab) : 'options',
  )

  /// Labels for the breadcrumb's trailing segment — the sub-tab is internal
  /// state here (not a top-level `View` in App.svelte), so it can't come
  /// from the shared navHistory and is spelled out locally instead.
  const UTIL_TAB_LABELS: Record<Tab, string> = {
    options: 'Options',
    shaders: 'Shaders',
    clients: 'Clients',
    system: 'System Info',
  }

  function toast(message: string, kind: 'info' | 'success' | 'error' | 'warning' = 'info') {
    if (onToast) onToast(message, kind)
    else console[kind === 'error' ? 'error' : 'log'](`[utilities] ${message}`)
  }

  // ---- shared formatting (Home.razor.cs:677-700, LauncherUtilityService:114) ----
  function formatSize(bytes: number): string {
    if (!bytes || bytes <= 0) return '0 B'
    const units = ['B', 'KB', 'MB', 'GB']
    let v = bytes
    let i = 0
    while (v >= 1024 && i < units.length - 1) {
      v /= 1024
      i++
    }
    return `${Math.round(v * 100) / 100} ${units[i]}`
  }

  function formatBytes(bytes: number): string {
    if (!bytes || bytes <= 0) return '0 B'
    const units = ['B', 'KB', 'MB', 'GB', 'TB']
    let v = bytes
    let i = 0
    while (v >= 1024 && i < units.length - 1) {
      v /= 1024
      i++
    }
    return `${Math.round(v * 100) / 100} ${units[i]}`
  }

  const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
  function formatRelativeTime(iso: string): string {
    if (!iso) return ''
    const dt = new Date(iso)
    if (isNaN(dt.getTime())) return ''
    const diffMs = Date.now() - dt.getTime()
    const minutes = diffMs / 60000
    if (minutes < 2) return 'just now'
    const hours = minutes / 60
    if (hours < 1) return `${Math.floor(minutes)}m ago`
    const days = hours / 24
    if (days < 1) return `${Math.floor(hours)}h ago`
    if (days < 7) return `${Math.floor(days)}d ago`
    return `${MONTHS[dt.getMonth()]} ${dt.getDate()}`
  }

  // =====================================================================
  // options  (Home.Utilities.cs:47-177)
  // =====================================================================
  type OptionKind = 'toggle' | 'integer' | 'decimal' | 'text'
  type OptionEntry = {
    key: string
    value: string
    kind: OptionKind
    label: string
    group: string
    hint: string
    known: boolean
  }

  const VSYNC_KEY = 'gfx_vsync'

  let options = $state<OptionEntry[]>([])
  let optionEdits = $state<Map<string, string>>(new Map())
  let optionsFilter = $state('')
  let optionsShowAll = $state(false)
  let optionsError = $state('')
  let optionsSaving = $state(false)
  let hasBackup = $state(false)
  /** Two-step guard: restoring the backup overwrites the current options.txt. */
  let confirmRestoreOptions = $state(false)

  // BedrockOptionsService.GroupRank order.
  const GROUP_ORDER = ['Video', 'Interface', 'Controls', 'Audio', 'Gameplay', 'Advanced', 'Other']
  function groupRank(g: string) {
    const i = GROUP_ORDER.indexOf(g)
    return i < 0 ? GROUP_ORDER.length : i
  }

  async function loadGameOptions() {
    optionsError = ''
    optionEdits = new Map()
    try {
      // An empty instanceDir means "the live install"; the backend resolves
      // the real per-account com.mojang path itself.
      options = await invoke<OptionEntry[]>('get_bedrock_options', { instanceDir })
      hasBackup = await invoke<boolean>('bedrock_options_has_backup', { instanceDir })
      if (options.length === 0 && !(await invoke<boolean>('bedrock_options_exist', { instanceDir })))
        optionsError = "Minecraft hasn't written its settings yet. Launch the game once, then come back."
    } catch (e) {
      options = []
      optionsError = String(e)
    }
  }

  function optionValue(o: OptionEntry) {
    return optionEdits.get(o.key) ?? o.value
  }
  function optionIsOn(o: OptionEntry) {
    const v = optionValue(o)
    return v === '1' || v === 'true' || v === 'True'
  }
  function setOptionValue(o: OptionEntry, value: string) {
    const next = new Map(optionEdits)
    if (value === o.value) next.delete(o.key)
    else next.set(o.key, value)
    optionEdits = next
  }
  function toggleOption(o: OptionEntry) {
    setOptionValue(o, optionIsOn(o) ? '0' : '1')
  }

  /** Entries rendered so far across all groups; grows by 100 per "Show more". */
  let optionsLimit = $state(100)

  const visibleOptionGroups = $derived.by(() => {
    let list = optionsShowAll ? options : options.filter((o) => o.known)
    const f = optionsFilter.trim().toLowerCase()
    if (f) list = list.filter((o) => o.label.toLowerCase().includes(f) || o.key.toLowerCase().includes(f))
    // V-Sync has its own card above; its row only shows when searched for or under "All keys".
    else if (!optionsShowAll) list = list.filter((o) => o.key.toLowerCase() !== VSYNC_KEY)
    const groups = new Map<string, OptionEntry[]>()
    for (const o of list) {
      if (!groups.has(o.group)) groups.set(o.group, [])
      groups.get(o.group)!.push(o)
    }
    return Array.from(groups.entries()).sort(
      (a, b) => groupRank(a[0]) - groupRank(b[0]) || a[0].localeCompare(b[0], undefined, { sensitivity: 'accent' }),
    )
  })

  const optionsTotalVisible = $derived(visibleOptionGroups.reduce((n, [, entries]) => n + entries.length, 0))

  /** `visibleOptionGroups` trimmed so no more than `optionsLimit` rows render. */
  const cappedOptionGroups = $derived.by(() => {
    let budget = optionsLimit
    const out: [string, OptionEntry[]][] = []
    for (const [group, entries] of visibleOptionGroups) {
      if (budget <= 0) break
      const take = entries.slice(0, budget)
      budget -= take.length
      out.push([group, take])
    }
    return out
  })

  const optionsPendingCount = $derived(optionEdits.size)

  function discardOptionEdits() {
    optionEdits = new Map()
  }

  async function saveGameOptions() {
    if (optionEdits.size === 0 || optionsSaving) return
    await once('util-save-options', saveGameOptionsInner)
  }
  async function saveGameOptionsInner() {
    if (optionEdits.size === 0 || optionsSaving) return
    optionsSaving = true
    try {
      const count = optionEdits.size
      const changes: Record<string, string> = {}
      for (const [k, v] of optionEdits) changes[k] = v
      await invoke('save_bedrock_options', { instanceDir, changes })
      await loadGameOptions()
      toast(`Saved ${count} setting${count === 1 ? '' : 's'} to options.txt`, 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      optionsSaving = false
    }
  }

  const vsyncEntry = $derived(options.find((o) => o.key.toLowerCase() === VSYNC_KEY))
  const vsyncKeyPresent = $derived(!!vsyncEntry)
  const vsyncCurrentlyOn = $derived(!!vsyncEntry && optionIsOn(vsyncEntry))

  async function quickToggleVSync() {
    await once('util-vsync', async () => {
      const entry = vsyncEntry
      const next = !vsyncCurrentlyOn
      // Optimistic: flip the displayed value at once, restore it if the write fails.
      const prevValue = entry?.value
      const hadEdit = entry ? optionEdits.has(entry.key) : false
      if (entry) {
        entry.value = next ? '1' : '0'
        if (hadEdit) setOptionValue(entry, next ? '1' : '0')
      }
      try {
        await invoke('save_bedrock_options', { instanceDir, changes: { [VSYNC_KEY]: next ? '1' : '0' } })
        await loadGameOptions()
        toast(next ? 'V-Sync enabled' : 'V-Sync disabled', 'success')
      } catch (e) {
        if (entry && prevValue !== undefined) entry.value = prevValue
        toast(String(e), 'error')
      }
    })
  }

  // One-click video presets. Only settings already in options.txt are changed.
  type Preset = { name: string; vsync: boolean; fps: number; chunks: number }
  const PRESETS: Preset[] = [
    { name: 'Smooth', vsync: false, fps: 60, chunks: 8 },
    { name: 'Balanced', vsync: false, fps: 120, chunks: 12 },
    { name: 'Pretty', vsync: true, fps: 0, chunks: 16 },
  ]
  let presetAsk = $state<Preset | null>(null)

  const onOff = (v: boolean) => (v ? 'On' : 'Off')
  const fpsText = (n: number) => (n === 0 ? 'Unlimited' : `${n} FPS`)

  function presetChanges(p: Preset) {
    const out: { arg: 'vsync' | 'fpsCap' | 'renderDistance'; key: string; value: boolean | number; label: string; from: string; to: string }[] = []
    const find = (key: string) => options.find((o) => o.key.toLowerCase() === key)
    const vsync = find(VSYNC_KEY)
    if (vsync) {
      const on = vsync.value === '1' || vsync.value === 'true'
      if (on !== p.vsync)
        out.push({ arg: 'vsync', key: vsync.key, value: p.vsync, label: 'V-Sync', from: onOff(on), to: onOff(p.vsync) })
    }
    const fps = find('gfx_max_framerate')
    if (fps && Number(fps.value) !== p.fps)
      out.push({ arg: 'fpsCap', key: fps.key, value: p.fps, label: 'FPS limit', from: fpsText(Number(fps.value)), to: fpsText(p.fps) })
    // options.txt counts the render distance in blocks, 16 to a chunk.
    const distance = find('gfx_viewdistance')
    if (distance && Number(distance.value) !== p.chunks * 16)
      out.push({ arg: 'renderDistance', key: distance.key, value: p.chunks, label: 'Render distance', from: `${Number(distance.value) / 16} chunks`, to: `${p.chunks} chunks` })
    return out
  }

  /** Unsaved edits of preset settings would undo the preset on the next save. */
  function dropPresetEdits(edits: Map<string, string>) {
    for (const key of [...edits.keys()])
      if ([VSYNC_KEY, 'gfx_max_framerate', 'gfx_viewdistance'].includes(key.toLowerCase())) edits.delete(key)
  }

  function closePreset() {
    if (presetAsk && presetChanges(presetAsk).length === 0) {
      const kept = new Map(optionEdits)
      dropPresetEdits(kept)
      optionEdits = kept
    }
    presetAsk = null
  }

  async function applyPreset() {
    const preset = presetAsk
    if (!preset) return
    presetAsk = null
    await once('util-preset', async () => {
      const changes = presetChanges(preset)
      // Reloading drops unsaved edits, so keep the ones the preset leaves alone.
      const kept = new Map(optionEdits)
      dropPresetEdits(kept)
      try {
        await invoke('set_bedrock_quick_settings', {
          instanceDir,
          vsync: null,
          fpsCap: null,
          renderDistance: null,
          guiScale: null,
          ...Object.fromEntries(changes.map((c) => [c.arg, c.value])),
        })
        await loadGameOptions()
        optionEdits = kept
        toast(`${preset.name} preset saved`, 'success')
      } catch (e) {
        toast(String(e), 'error')
      }
    })
  }

  async function restoreOptionsBackup() {
    confirmRestoreOptions = false
    await once('util-restore-options', restoreOptionsBackupInner)
  }
  async function restoreOptionsBackupInner() {
    try {
      const restored = await invoke<boolean>('restore_bedrock_options_backup', { instanceDir })
      toast(restored ? 'Restored the options.txt Glacier backed up' : 'No backup to restore', 'info')
      await loadGameOptions()
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  // No command exposes the live per-account `minecraftpe` folder, so this is
  // only wired when an explicit instance directory is available.
  const canOpenOptionsFolder = $derived(!!instanceDir)
  function openOptionsFolder() {
    if (!instanceDir) return
    invoke('open_folder', { path: `${instanceDir}\\minecraftpe` }).catch((e) => toast(String(e), 'error'))
  }

  // =====================================================================
  // shaders  (Home.Utilities.cs:179-235, 411-427)
  // =====================================================================
  type AppliedShader = { file_name: string; source_name: string; applied_iso: string; size_bytes: number }

  let shaderBlockReason = $state<string | null>(null)
  let appliedShaders = $state<AppliedShader[]>([])
  let shaderBusy = $state(false)
  let stockMaterialCount = $state(0)

  async function loadShaderState() {
    try {
      shaderBlockReason = await invoke<string | null>('shaders_unavailable_reason')
      appliedShaders = await invoke<AppliedShader[]>('list_applied_shaders')
    } catch (e) {
      toast(String(e), 'error')
      return
    }
    if (shaderBlockReason) {
      stockMaterialCount = 0
      return
    }
    try {
      stockMaterialCount = (await invoke<string[]>('list_stock_shader_materials')).length
    } catch {
      stockMaterialCount = 0
    }
  }

  async function applyShaders() {
    if (shaderBusy) return
    await once('util-apply-shaders', applyShadersInner)
  }
  async function applyShadersInner() {
    if (shaderBusy) return
    const picked = await open({
      multiple: true,
      title: 'Select shader files',
      filters: [
        { name: 'Shader files', extensions: ['bin', 'zip', 'mcpack'] },
        { name: 'All files', extensions: ['*'] },
      ],
    })
    if (!picked) return
    const list = Array.isArray(picked) ? picked : [picked]
    if (list.length === 0) return

    shaderBusy = true
    try {
      const applied = await invoke<string[]>('apply_shaders', { sourcePaths: list })
      await loadShaderState()
      toast(`Applied ${applied.length} material${applied.length === 1 ? '' : 's'}`, 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      shaderBusy = false
    }
  }

  async function restoreShaders() {
    if (shaderBusy) return
    await once('util-restore-shaders', restoreShadersInner)
  }
  async function restoreShadersInner() {
    if (shaderBusy) return
    shaderBusy = true
    try {
      const n = await invoke<number>('restore_shaders')
      await loadShaderState()
      toast(
        n > 0 ? `Restored ${n} stock material${n === 1 ? '' : 's'}` : 'Nothing to restore',
        n > 0 ? 'success' : 'info',
      )
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      shaderBusy = false
    }
  }

  function openMaterialsFolder() {
    invoke('open_shaders_materials_folder').catch((e) => toast(String(e), 'error'))
  }

  // =====================================================================
  // clients — the user's own DLL/EXE library  (Home.Utilities.cs:237-354)
  // =====================================================================
  type CustomClientEntry = {
    id: string
    name: string
    file_name: string
    kind: string
    source_url: string
    sha256: string
    size_bytes: number
    added_iso: string
    updated_iso: string
    auto_update: boolean
  }

  let clientLib = $state<CustomClientEntry[]>([])
  let clientUrlInput = $state('')
  let clientBusy = $state(false)
  let clientRenamingId = $state<string | null>(null)
  let clientRenameValue = $state('')
  let clientConfirmDeleteId = $state<string | null>(null)
  let defaultClientId = $state('')

  /** "More" menu per card — check-updates/auto-update are secondary to
   *  default/rename/delete, same overflow-avoidance pattern used on the
   *  Instances cards. */
  let openClientMenuId = $state<string | null>(null)
  function toggleClientMenu(id: string) {
    openClientMenuId = openClientMenuId === id ? null : id
  }
  function closeClientMenu() {
    openClientMenuId = null
  }

  let clientError = $state('')
  async function loadClientLibrary() {
    try {
      clientLib = (await invoke<CustomClientEntry[]>('list_custom_clients')).filter((x) => !pendingClientDeletes.has(x.id))
      defaultClientId = (await invoke<LauncherSettings>('get_settings')).DefaultCustomClientId ?? ''
      clientError = ''
    } catch (e) {
      clientError = String(e)
      toast(String(e), 'error')
    }
  }

  function isDefaultClient(c: CustomClientEntry) {
    return !!defaultClientId && defaultClientId === c.id
  }

  async function setDefaultClient(c: CustomClientEntry) {
    await once('util-default-client', () => setDefaultClientInner(c))
  }
  async function setDefaultClientInner(c: CustomClientEntry) {
    const makeDefault = !isDefaultClient(c)
    try {
      const saved = await patchSettings({
        DefaultCustomClientId: makeDefault ? c.id : '',
        ...(makeDefault ? { SelectedClient: 'Custom DLL' } : {}),
      })
      defaultClientId = saved.DefaultCustomClientId
      toast(makeDefault ? `${c.name} is now the default client` : 'Default client cleared', 'info')
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  async function addClientFromFile() {
    if (clientBusy) return
    await once('util-add-client', addClientFromFileInner)
  }
  async function addClientFromFileInner() {
    if (clientBusy) return
    const path = await open({
      multiple: false,
      title: 'Select a client DLL or EXE',
      filters: [
        { name: 'Clients', extensions: ['dll', 'exe'] },
        { name: 'All files', extensions: ['*'] },
      ],
    })
    if (!path || typeof path !== 'string') return
    try {
      const entry = await invoke<CustomClientEntry>('add_custom_client_from_file', { path })
      await loadClientLibrary()
      toast(`Added ${entry.name} to your library`, 'success')
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  async function addClientFromUrl() {
    if (clientBusy || !clientUrlInput.trim()) return
    await once('util-add-client', addClientFromUrlInner)
  }
  async function addClientFromUrlInner() {
    if (clientBusy || !clientUrlInput.trim()) return
    clientBusy = true
    try {
      const entry = await invoke<CustomClientEntry>('add_custom_client_from_url', { url: clientUrlInput.trim() })
      clientUrlInput = ''
      await loadClientLibrary()
      toast(`Downloaded ${entry.name}. It will auto-update before each launch`, 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      clientBusy = false
    }
  }

  async function toggleClientAutoUpdate(c: CustomClientEntry) {
    await once('util-auto-update:' + c.id, async () => {
      const prev = c.auto_update
      const setFlag = (v: boolean) => {
        clientLib = clientLib.map((x) => (x.id === c.id ? { ...x, auto_update: v } : x))
      }
      setFlag(!prev) // optimistic
      try {
        await invoke('toggle_custom_client_auto_update', { id: c.id })
        await loadClientLibrary()
      } catch (e) {
        setFlag(prev)
        toast(String(e), 'error')
      }
    })
  }

  function startRenameClient(c: CustomClientEntry) {
    clientRenamingId = c.id
    clientRenameValue = c.name
  }
  async function commitRenameClient(c: CustomClientEntry) {
    try {
      await invoke('rename_custom_client', { id: c.id, newName: clientRenameValue })
    } catch (e) {
      toast(String(e), 'error')
    }
    clientRenamingId = null
    await loadClientLibrary()
  }
  function cancelRenameClient() {
    clientRenamingId = null
  }
  function onClientRenameKey(c: CustomClientEntry, e: KeyboardEvent) {
    if (e.key === 'Enter') commitRenameClient(c)
    else if (e.key === 'Escape') cancelRenameClient()
  }

  function confirmDeleteClient(id: string) {
    clientConfirmDeleteId = id
  }
  function cancelDeleteClient() {
    clientConfirmDeleteId = null
  }
  /** Clients inside their Undo window stay hidden even if the library reloads meanwhile. */
  const pendingClientDeletes = new Set<string>()
  function deleteClient(c: CustomClientEntry) {
    clientConfirmDeleteId = null
    if (pendingClientDeletes.has(c.id)) return
    const idx = clientLib.findIndex((x) => x.id === c.id)
    pendingClientDeletes.add(c.id)
    deferDelete({
      label: `Removed ${c.name}`,
      hide: () => {
        clientLib = clientLib.filter((x) => x.id !== c.id)
      },
      restore: () => {
        pendingClientDeletes.delete(c.id)
        if (!clientLib.some((x) => x.id === c.id)) {
          const next = [...clientLib]
          next.splice(Math.min(Math.max(idx, 0), next.length), 0, c)
          clientLib = next
        }
      },
      commit: async () => {
        try {
          await invoke('delete_custom_client', { id: c.id })
        } finally {
          pendingClientDeletes.delete(c.id)
        }
      },
      onError: () => {
        void loadClientLibrary()
      },
    })
  }

  function openClientLibraryFolder() {
    invoke('open_custom_client_library_folder').catch((e) => toast(String(e), 'error'))
  }

  // =====================================================================
  // system  (Home.Utilities.cs:356-409)
  // =====================================================================
  type SystemSnapshot = {
    cpu_name: string
    cpu_cores: number
    gpus: { name: string; vram_bytes: number; driver_version: string }[]
    total_ram_bytes: number
    used_ram_bytes: number
    os: string
    arch: string
    disks: { name: string; total_bytes: number; free_bytes: number }[]
  }
  let sysInfo = $state<SystemSnapshot | null>(null)

  const ramPercent = $derived(
    sysInfo && sysInfo.total_ram_bytes ? (sysInfo.used_ram_bytes / sysInfo.total_ram_bytes) * 100 : 0,
  )

  async function loadSystemInfo() {
    try {
      sysInfo = await invoke<SystemSnapshot>('get_system_snapshot')
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  async function copySystemReport() {
    let s: SystemSnapshot
    try {
      s = sysInfo ?? (await invoke<SystemSnapshot>('get_system_snapshot'))
    } catch (e) {
      toast(String(e), 'error')
      return
    }
    const lines = [
      `CPU:        ${s.cpu_name} (${s.cpu_cores} logical cores)`,
      `Memory:     ${formatBytes(s.total_ram_bytes)}`,
      `OS:         ${s.os} (${s.arch})`,
    ]
    for (const g of s.gpus) lines.push(`GPU:        ${g.name} (driver ${g.driver_version || 'unknown'})`)
    for (const d of s.disks)
      lines.push(`Disk ${d.name.padEnd(3)}    ${formatBytes(d.free_bytes)} free of ${formatBytes(d.total_bytes)}`)
    try {
      await navigator.clipboard.writeText(lines.join('\n'))
      toast('System report copied', 'success')
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  // =====================================================================
  // tab switching  (Home.Utilities.cs:22-45)
  // =====================================================================
  // Drives the ListSkeleton for whichever sub-tab is loading.
  let tabLoading = $state(false)
  async function loadUtilTab() {
    tabLoading = true
    try {
      if (utilTab === 'options') await loadGameOptions()
      else if (utilTab === 'shaders') await loadShaderState()
      else if (utilTab === 'clients') await loadClientLibrary()
      else if (utilTab === 'system') await loadSystemInfo()
    } finally {
      tabLoading = false
    }
  }

  function handleSubTab(key: string) {
    if (key === 'backups' || key === 'photos') {
      // Navigating away to the separate panels — the parent (App.svelte's
      // navigateFromPanel) resolves `backups`/`photos` + the `utilities`
      // strip to the Bedrock backups/screenshots panels via
      // EDITION_VIEW_MAP. Passing the already-resolved view name here
      // instead of the original key meant navigateFromPanel's lookup always
      // missed and silently did nothing — these buttons never worked.
      onNavigate?.(key, 'utilities')
      return
    }
    if (key === 'system-check') {
      onNavigate?.('system-check')
      return
    }
    if (!(INTERNAL as string[]).includes(key)) return
    if (utilTab === key) return
    utilTab = key as Tab
    saveFilterPref('utilities.tab', utilTab)
    loadUtilTab()
  }

  loadUtilTab()
</script>

{#snippet ic(name: string)}
  <svg width="16" height="16" viewBox="0 0 24 24" fill={name === 'star' || name === 'ellipsis-vertical' ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    {#if name === 'rotate'}<path d="M21 12a9 9 0 1 1-2.64-6.36L21 8M21 3v5h-5"/>
    {:else if name === 'display'}<path d="M3 4h18v12H3zM8 20h8M12 16v4"/>
    {:else if name === 'folder-open'}<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>
    {:else if name === 'check'}<path d="M5 12l5 5L20 7"/>
    {:else if name === 'xmark'}<path d="M6 6l12 12M18 6L6 18"/>
    {:else if name === 'clock-rotate-left'}<path d="M3 12a9 9 0 1 0 3-6.7M3 4v5h5M12 7v5l3 2"/>
    {:else if name === 'triangle-exclamation'}<path d="M12 3l10 18H2zM12 10v4M12 17h.01"/>
    {:else if name === 'list'}<path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01"/>
    {:else if name === 'magnifying-glass'}<path d="M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM20 20l-4-4"/>
    {:else if name === 'lock'}<path d="M6 11h12v9H6zM8 11V7a4 4 0 0 1 8 0v4"/>
    {:else if name === 'shield-halved'}<path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z"/>
    {:else if name === 'file-import'}<path d="M6 3h8l4 4v14H6zM12 11v6M9 14l3 3 3-3"/>
    {:else if name === 'rotate-left'}<path d="M3 12a9 9 0 1 0 3-6.7M3 4v5h5"/>
    {:else if name === 'droplet'}<path d="M12 3s6 6.5 6 11a6 6 0 0 1-12 0c0-4.5 6-11 6-11z"/>
    {:else if name === 'cloud-arrow-down'}<path d="M7 18a5 5 0 1 1 1-9.9A6 6 0 0 1 19 11a4 4 0 0 1 0 7H7zM12 10v6M9 13l3 3 3-3"/>
    {:else if name === 'file-code'}<path d="M6 3h8l4 4v14H6zM10 13l-2 2 2 2M14 13l2 2-2 2"/>
    {:else if name === 'box-open'}<path d="M3 8l9-4 9 4v9l-9 4-9-4zM3 8l9 4 9-4M12 12v9"/>
    {:else if name === 'star' || name === 'star-outline'}<path d="M12 3l2.8 5.7 6.2.9-4.5 4.4 1 6.2L12 17.3 6.5 20.2l1-6.2-4.5-4.4 6.2-.9z"/>
    {:else if name === 'pen'}<path d="M4 20h4L19 9l-4-4L4 16zM14 6l4 4"/>
    {:else if name === 'trash'}<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>
    {:else if name === 'ellipsis-vertical'}<circle cx="12" cy="5" r="1.6"/><circle cx="12" cy="12" r="1.6"/><circle cx="12" cy="19" r="1.6"/>
    {:else if name === 'clipboard'}<path d="M9 4h6v3H9zM8 5H6v16h12V5h-2"/>
    {:else if name === 'floppy-disk'}<path d="M5 3h11l3 3v13H5zM8 3v5h7V3M8 21v-7h8v7"/>
    {:else if name === 'square-arrow-up-right'}<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>
    {:else if name === 'sliders'}<path d="M4 7h10M18 7h2M4 17h2M10 17h10M14 5v4M8 15v4"/>
    {:else if name === 'sun'}<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M2 12h2M20 12h2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>
    {:else if name === 'image'}<path d="M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4"/>
    {:else}<circle cx="12" cy="12" r="8"/>
    {/if}
  </svg>
{/snippet}

{#snippet headerActions()}
  <button
    type="button"
    class="panel-icon-btn"
    data-tooltip={t('tt.refresh')}
    aria-label={t('tt.refresh')}
    onclick={loadUtilTab}
    onmousedown={(e) => e.stopPropagation()}
  >
    {@render ic('rotate')}
  </button>
{/snippet}
<PanelHeader title={t('panel.utilities')} {onBack} breadcrumb={['Home', 'Utilities', UTIL_TAB_LABELS[utilTab]]} extraActions={headerActions} />

<div class="settings-layout">
  <UtilitySections active={utilTab} onSelect={handleSubTab} />

  <div class="settings-content">
<div class="panel-body">
  {#if utilTab === 'options'}
    <div class="util-quick-row">
      <div class="util-quick-card">
        <span class="util-quick-chip">{@render ic('display')}</span>
        <div class="util-quick-text">
          <span class="util-quick-title">{t('x.vSync')}</span>
          <span class="setting-hint">
            {vsyncKeyPresent
              ? vsyncCurrentlyOn
                ? 'On. Framerate is capped to your refresh rate.'
                : 'Off. Uncapped, with lower input lag.'
              : 'Not set in options.txt yet. Toggling writes the key for you.'}
          </span>
        </div>
        <Toggle on={vsyncCurrentlyOn} onChanged={quickToggleVSync} />
      </div>
      <div class="util-quick-actions">
        <button
          class="btn-sm"
          disabled={!canOpenOptionsFolder}
          data-tooltip={canOpenOptionsFolder
            ? undefined
            : "No instance selected — opening the live install's settings folder needs a backend command that doesn't exist yet."}
          onclick={openOptionsFolder}
          onmousedown={(e) => e.stopPropagation()}
        >
          {@render ic('folder-open')} Open folder
        </button>
        {#if hasBackup}
          {#if confirmRestoreOptions}
            <button
              class="btn-sm btn-danger"
              onclick={restoreOptionsBackup}
              onmousedown={(e) => e.stopPropagation()}
            >
              {@render ic('check')} Confirm restore
            </button>
            <button
              class="btn-sm"
              onclick={() => (confirmRestoreOptions = false)}
              onmousedown={(e) => e.stopPropagation()}
            >
              {@render ic('xmark')} Cancel
            </button>
          {:else}
            <button
              class="btn-sm"
              data-tooltip={t('tt.restoreOptionsTxtGlacierSavedBefore')}
              onclick={() => (confirmRestoreOptions = true)}
              onmousedown={(e) => e.stopPropagation()}
            >
              {@render ic('clock-rotate-left')} Restore backup
            </button>
          {/if}
        {/if}
      </div>
    </div>

    {#if tabLoading && options.length === 0 && !optionsError}
      <ListSkeleton rows={5} />
    {:else if optionsError}
      <div class="empty-state">
        {@render ic('triangle-exclamation')}
        <span>{t('empty.optionsTxtIsnTAvailable')}</span>
        <small>{optionsError}</small>
        <button type="button" class="btn-sm gap-top" onclick={loadGameOptions} onmousedown={(e) => e.stopPropagation()}>
          {@render ic('rotate')} {t('common.retry')}
        </button>
      </div>
    {:else}
      {#if options.length > 0}
        <div class="util-preset-row">
          <span class="setting-label">Video presets</span>
          {#each PRESETS as p (p.name)}
            <button type="button" class="btn-sm util-preset-btn" onclick={() => (presetAsk = p)} onmousedown={(e) => e.stopPropagation()}>{p.name}</button>
          {/each}
        </div>
      {/if}
      <div class="util-filter-row">
        <span class="util-filter-box"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg><input
          class="panel-search-input"
          aria-label={t('ph.filterSettingsEllipsis')}
          placeholder={t('ph.filterSettingsEllipsis')}
          bind:value={optionsFilter}
          onmousedown={(e) => e.stopPropagation()}
        /></span>
        <button
          class="vcs-btn {optionsShowAll ? 'active' : ''}"
          data-tooltip={t('tt.showEveryKeyOptionsTxt')}
          onclick={() => (optionsShowAll = !optionsShowAll)}
          onmousedown={(e) => e.stopPropagation()}
        >
          {@render ic('list')} All keys ({options.length})
        </button>
      </div>

      {#each cappedOptionGroups as [group, entries] (group)}
        <span class="panel-section-label">{group}</span>
        {#each entries as o (o.key)}
          <div class="setting-row">
            <div class="setting-meta">
              <span class="setting-label">{o.label}</span>
              <span class="setting-hint">{o.hint ? o.hint : o.key}</span>
            </div>
            {#if o.kind === 'toggle'}
              <Toggle on={optionIsOn(o)} onChanged={() => toggleOption(o)} />
            {:else}
              <input
                class="util-option-input {optionEdits.has(o.key) ? 'edited' : ''}"
                aria-label={o.label}
                type={o.kind === 'text' ? 'text' : 'number'}
                step={o.kind === 'decimal' ? '0.01' : '1'}
                value={optionValue(o)}
                oninput={(e) => setOptionValue(o, (e.currentTarget as HTMLInputElement).value)}
                onmousedown={(e) => e.stopPropagation()}
              />
            {/if}
          </div>
        {/each}
      {/each}

      {#if optionsTotalVisible > optionsLimit}
        <div class="util-more">
          <button class="btn-sm" onclick={() => (optionsLimit += 100)} onmousedown={(e) => e.stopPropagation()}>
            Show more ({optionsTotalVisible - optionsLimit} left)
          </button>
        </div>
      {/if}

      {#if visibleOptionGroups.length === 0}
        <div class="empty-state">
          {@render ic('magnifying-glass')}
          <span>{t('empty.nothingMatches')}</span>
          <small>{t('empty.tryAllKeysSeeEverythingMinecraft')}</small>
        </div>
      {/if}
    {/if}
  {:else if utilTab === 'shaders'}
    <p class="setting-hint intro">
      RenderDragon shaders replace compiled <code>.material.bin</code> files inside Minecraft. Glacier backs up every
      stock file it overwrites, so "Restore stock" always puts the game back exactly as it was.
    </p>

    {#if shaderBlockReason}
      <div class="empty-state">
        {@render ic('lock')}
        <span>{t('empty.shadersUnavailable')}</span>
        <small>{shaderBlockReason}</small>
        <button class="btn-sm gap-top" onclick={() => invoke('open_developer_settings').catch((e) => toast(String(e), 'error'))} onmousedown={(e) => e.stopPropagation()}>
          {@render ic('shield-halved')}<span>{t('empty.enableDeveloperMode')}</span>
        </button>
      </div>
    {:else}
      <div class="util-quick-actions toolbar-mb">
        <button class="btn-sm" disabled={shaderBusy || isBusy('util-apply-shaders')} onclick={applyShaders} onmousedown={(e) => e.stopPropagation()}>
          {@render ic('file-import')} Apply shader…
        </button>
        <button
          class="btn-sm"
          disabled={shaderBusy || isBusy('util-restore-shaders') || appliedShaders.length === 0}
          onclick={restoreShaders}
          onmousedown={(e) => e.stopPropagation()}
        >
          {@render ic('rotate-left')} Restore stock
        </button>
        <button class="btn-sm" onclick={openMaterialsFolder} onmousedown={(e) => e.stopPropagation()}>
          {@render ic('folder-open')} Materials folder
        </button>
        <span class="setting-hint self-center">{stockMaterialCount} materials in this build</span>
      </div>

      <!-- The original shows a progress bar here; `apply_shaders` reports no
           progress events, so there is nothing to drive it. -->

      {#if tabLoading && appliedShaders.length === 0}
        <ListSkeleton rows={3} />
      {:else if appliedShaders.length === 0}
        <div class="empty-state">
          {@render ic('droplet')}
          <span>{t('empty.noShadersApplied')}</span>
          <small>{t('empty.pickShaderSMaterialBinFiles')}</small>
        </div>
      {:else}
        <div class="client-card-cols">
        {#each appliedShaders as sh (sh.file_name)}
          <div class="client-card">
            <div class="client-card-header">
              <div class="client-card-icon client-icon-accent">
                {@render ic('droplet')}
              </div>
              <div class="client-card-meta">
                <span class="client-card-name truncate" title={sh.file_name}>{sh.file_name}</span>
                <!-- The original appends " · added (no stock file)" from
                     AppliedShader.HadStock, which the Rust view doesn't carry. -->
                <span class="client-card-sub truncate" title={sh.source_name}>from {sh.source_name} · {formatSize(sh.size_bytes)}</span>
              </div>
            </div>
            <p class="client-card-desc">Applied {formatRelativeTime(sh.applied_iso)}</p>
          </div>
        {/each}
        </div>
      {/if}
    {/if}
  {:else if utilTab === 'clients'}
    <p class="setting-hint intro">
      Your own DLL and EXE clients. Set one as default and pick <b>{t('x.customDll')}</b> as the active client to launch it.
      Entries added from a URL re-check their hash before every launch and refresh themselves when the build changes.
    </p>

    <div class="util-quick-actions toolbar-mb-8">
      <button class="btn-sm" disabled={clientBusy || isBusy('util-add-client')} onclick={addClientFromFile} onmousedown={(e) => e.stopPropagation()}>
        {@render ic('folder-open')} Add from file
      </button>
      <button class="btn-sm" onclick={openClientLibraryFolder} onmousedown={(e) => e.stopPropagation()}>
        {@render ic('box-open')} Library folder
      </button>
    </div>

    <div class="util-filter-row toolbar-mb">
      <input
        class="panel-search-input"
        placeholder="https://…/client.dll"
        bind:value={clientUrlInput}
        onmousedown={(e) => e.stopPropagation()}
      />
      <button
        class="btn-sm"
        disabled={clientBusy || isBusy('util-add-client') || !clientUrlInput.trim()}
        onclick={addClientFromUrl}
        onmousedown={(e) => e.stopPropagation()}
      >
        {#if clientBusy}<Spinner />{:else}{@render ic('cloud-arrow-down')}{/if}
        <span>{t('x.addFromUrl')}</span>
      </button>
    </div>

    {#if clientError && clientLib.length === 0}
      <div class="empty-state">
        {@render ic('triangle-exclamation')}
        <span>Could not load your library</span>
        <small>{clientError}</small>
        <button type="button" class="btn-sm gap-top" onclick={loadClientLibrary} onmousedown={(e) => e.stopPropagation()}>
          {@render ic('rotate')} {t('common.retry')}
        </button>
      </div>
    {:else if tabLoading && clientLib.length === 0}
      <ListSkeleton rows={3} />
    {:else if clientLib.length === 0}
      <div class="empty-state">
        {@render ic('file-code')}
        <span>{t('empty.yourLibraryIsEmpty')}</span>
        <small>{t('empty.addClientFromDiskOrPaste')}</small>
      </div>
    {:else}
      <div class="client-card-cols">
      {#each clientLib as c (c.id)}
        <div class="client-card {isDefaultClient(c) ? 'client-active' : ''}">
          <div class="client-card-header">
          <div class="client-card-icon client-icon-accent">
            {@render ic(c.kind === 'exe' ? 'square-arrow-up-right' : 'file-code')}
          </div>
          <div class="client-card-meta">
            {#if clientRenamingId === c.id}
              <input
                class="util-option-input util-option-full"
                aria-label={t('tt.rename')}
                bind:value={clientRenameValue}
                onkeydown={(e) => onClientRenameKey(c, e)}
                onmousedown={(e) => e.stopPropagation()}
              />
            {:else}
              <span class="client-card-name truncate" title={c.name}>
                {c.name}
                {#if isDefaultClient(c)}<span class="tweaks-version-pill default-pill">{t('label.default')}</span>{/if}
              </span>
            {/if}
            <span class="client-card-sub">
              {c.kind.toUpperCase()} · {formatSize(c.size_bytes)}
              {#if c.source_url}
                · web{#if c.auto_update} · auto-update on{/if}
              {:else}
                · local
              {/if}
              {#if c.updated_iso}
                · {formatRelativeTime(c.updated_iso)}
              {/if}
            </span>
          </div>
          <div class="client-card-actions">
            {#if clientRenamingId === c.id}
              <button
                class="lib-more"
                data-tooltip={t('tt.saveName')}
                aria-label={t('tt.saveName')}
                onclick={() => commitRenameClient(c)}
                onmousedown={(e) => e.stopPropagation()}
              >
                {@render ic('check')}
              </button>
              <button
                class="lib-more"
                data-tooltip={t('tt.cancel')}
                aria-label={t('tt.cancel')}
                onclick={cancelRenameClient}
                onmousedown={(e) => e.stopPropagation()}
              >
                {@render ic('xmark')}
              </button>
            {:else if clientConfirmDeleteId === c.id}
              <button
                class="lib-more is-danger"
                data-tooltip={t('tt.confirmDelete')}
                aria-label={t('tt.confirmDelete')}
                onclick={() => deleteClient(c)}
                onmousedown={(e) => e.stopPropagation()}
              >
                {@render ic('check')}
              </button>
              <button
                class="lib-more"
                data-tooltip={t('tt.cancel')}
                aria-label={t('tt.cancel')}
                onclick={cancelDeleteClient}
                onmousedown={(e) => e.stopPropagation()}
              >
                {@render ic('xmark')}
              </button>
            {:else}
              <button
                class="lib-more {isDefaultClient(c) ? 'is-on' : ''}"
                data-tooltip={isDefaultClient(c) ? 'Clear default' : 'Set as default'}
                aria-label={isDefaultClient(c) ? 'Clear default' : 'Set as default'}
                onclick={() => setDefaultClient(c)}
                onmousedown={(e) => e.stopPropagation()}
              >
                {@render ic(isDefaultClient(c) ? 'star' : 'star-outline')}
              </button>
              <div class="menu-anchor" onmousedown={(e) => e.stopPropagation()}>
                <button
                  class="lib-more"
                  data-tooltip={t('tt.more')}
                  aria-label="More actions"
                  onclick={() => toggleClientMenu(c.id)}
                >
                  {@render ic('ellipsis-vertical')}
                </button>
                {#if openClientMenuId === c.id}
                  <div class="tw-dropdown-menu">
                    {#if c.source_url}
                      <!-- "Check for updates now" needs an `update_custom_client`
                           command (C# ClientLib.UpdateIfChangedAsync); disabled. -->
                      <button
                        type="button"
                        class="tw-dropdown-item"
                        disabled
                        data-tooltip={t('tt.notWiredYetNeedsUpdateCustom')}
                        onclick={closeClientMenu}
                      >
                        <span>{@render ic('cloud-arrow-down')} Check for updates now</span>
                      </button>
                      <button
                        type="button"
                        class="tw-dropdown-item"
                        onclick={() => { closeClientMenu(); toggleClientAutoUpdate(c) }}
                      >
                        <span>{@render ic(c.auto_update ? 'rotate' : 'rotate-left')} Auto-update {c.auto_update ? 'on' : 'off'}</span>
                      </button>
                    {/if}
                    <button
                      type="button"
                      class="tw-dropdown-item"
                      onclick={() => { closeClientMenu(); startRenameClient(c) }}
                    >
                      <span>{@render ic('pen')} {t('tt.rename')}</span>
                    </button>
                    <button
                      type="button"
                      class="tw-dropdown-item is-danger"
                      onclick={() => { closeClientMenu(); confirmDeleteClient(c.id) }}
                    >
                      <span>{@render ic('trash')} {t('tt.remove')}</span>
                    </button>
                  </div>
                {/if}
              </div>
            {/if}
          </div>
          </div>
        </div>
      {/each}
      </div>
    {/if}
  {:else if utilTab === 'system'}
    {#if !sysInfo}
      <ListSkeleton rows={4} />
    {:else}
      <div class="util-quick-actions toolbar-mb">
        <button class="btn-sm" onclick={copySystemReport} onmousedown={(e) => e.stopPropagation()}>
          {@render ic('clipboard')} Copy report
        </button>
        <!-- The original also shows "Up {uptime}" from HardwareMonitorService's
             live sample; there is no live-sample command here. -->
      </div>

      <!-- The original's CPU% gauge comes from the same live sample; only the
           memory gauge can be driven from `get_system_snapshot`. -->
      <div class="util-gauge-row">
        <div class="util-gauge">
          <div class="util-gauge-head">
            <span>{t('label.memory')}</span>
            <span>{formatBytes(sysInfo.used_ram_bytes)} / {formatBytes(sysInfo.total_ram_bytes)}</span>
          </div>
          <div class="progress-bar-wrap">
            <div class="progress-bar-fill" style="width:{ramPercent.toFixed(0)}%"></div>
          </div>
        </div>
      </div>

      <span class="panel-section-label">{t('x.processor')}</span>
      <div class="setting-row">
        <div class="setting-meta">
          <span class="setting-label">{sysInfo.cpu_name}</span>
          <span class="setting-hint">{sysInfo.cpu_cores} logical cores</span>
        </div>
      </div>

      {#if sysInfo.gpus.length > 0}
        <span class="panel-section-label">{t('x.graphics')}</span>
        {#each sysInfo.gpus as gpu, i (i)}
          <div class="setting-row">
            <div class="setting-meta">
              <span class="setting-label">{gpu.name}</span>
              <span class="setting-hint">{[gpu.vram_bytes ? `${formatBytes(gpu.vram_bytes)} memory` : '', gpu.driver_version ? `Driver ${gpu.driver_version}` : ''].filter(Boolean).join(' · ')}</span>
            </div>
          </div>
        {/each}
      {/if}

      <span class="panel-section-label">{t('x.system')}</span>
      <div class="setting-row">
        <div class="setting-meta">
          <span class="setting-label">{sysInfo.os}</span>
          <span class="setting-hint">{sysInfo.arch}</span>
        </div>
      </div>
      <!-- Motherboard / BIOS / local IP rows need the same missing WMI data. -->

      <span class="panel-section-label">{t('x.storage')}</span>
      {#each sysInfo.disks as disk (disk.name)}
        {@const usedPercent = disk.total_bytes ? ((disk.total_bytes - disk.free_bytes) / disk.total_bytes) * 100 : 0}
        <div class="setting-row">
          <div class="setting-meta">
            <span class="setting-label">Drive {disk.name}</span>
            <span class="setting-hint">
              {formatBytes(disk.free_bytes)} free of {formatBytes(disk.total_bytes)}
            </span>
          </div>
          <div class="util-disk-bar">
            <div class="progress-bar-wrap"><div class="progress-bar-fill" style="width:{usedPercent.toFixed(0)}%"></div></div>
          </div>
        </div>
      {/each}

      <p class="setting-hint intro-top">
        Temperatures and fan speeds need a kernel-level driver and administrator rights, which Glacier deliberately
        doesn't ship — everything above is read without either.
      </p>
    {/if}
  {/if}
</div>
  </div>
</div>

{#if utilTab === 'options' && optionsPendingCount > 0}
  <div class="util-save-bar">
    <span>{optionsPendingCount} unsaved change{optionsPendingCount === 1 ? '' : 's'}</span>
    <button class="btn-sm" onclick={discardOptionEdits} onmousedown={(e) => e.stopPropagation()}>{t('x.discard')}</button>
    <button
      class="btn-sm btn-primary"
      disabled={optionsSaving}
      onclick={saveGameOptions}
      onmousedown={(e) => e.stopPropagation()}
    >
      {#if optionsSaving}<Spinner /><span>Saving…</span>{:else}{@render ic('floppy-disk')}<span
          >{t('x.saveToOptionsTxt')}</span
        >{/if}
    </button>
  </div>
{/if}

<Modal open={!!presetAsk} title={presetAsk ? `${presetAsk.name} preset` : ''} onClose={closePreset}>
  {#if presetAsk}
    {@const changes = presetChanges(presetAsk)}
    {#if changes.length === 0}
      <p class="util-preset-text">Your settings already match this preset.</p>
    {:else}
      <p class="util-preset-text">This will change:</p>
      <ul class="util-preset-list">
        {#each changes as c (c.key)}
          <li>{c.label}: {c.from} → {c.to}</li>
        {/each}
      </ul>
    {/if}
    <div class="util-preset-actions">
      <button type="button" class="btn-sm util-preset-btn" onclick={changes.length ? () => (presetAsk = null) : closePreset}>{changes.length ? 'Cancel' : 'Close'}</button>
      {#if changes.length}
        <button type="button" class="btn-sm btn-primary util-preset-btn" onclick={applyPreset}>Save changes</button>
      {/if}
    </div>
  {/if}
</Modal>

<style>
  .util-preset-row { display: flex; align-items: center; flex-wrap: wrap; gap: 12px; margin-bottom: 12px; }
  .util-preset-btn { height: 36px; padding: 0 14px; border-radius: 10px; font-size: 13px; font-weight: 600; }
  .util-preset-text { margin: 0 0 8px; font-size: 13px; color: var(--text-muted); }
  .util-preset-list { margin: 0 0 16px; padding-left: 18px; font-size: 13px; line-height: 1.8; color: var(--text); }
  .util-preset-actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 12px; }
  /* Utility cards and rows reuse the shared client-card / setting-row surfaces
     from app.css. This block only sets the spacing and small text roles the
     markup needs; colours come from tokens. */
  .setting-row {
    min-height: 48px;
    box-sizing: border-box;
  }
  .setting-row + .setting-row {
    border-top: 1px solid color-mix(in srgb, var(--text) 7%, transparent);
  }
  .intro {
    margin: 0 0 12px;
    max-width: 65ch;
    line-height: 1.5;
    text-wrap: pretty;
  }
  .setting-hint {
    line-height: 1.5;
    text-wrap: pretty;
    font-variant-numeric: tabular-nums;
  }
  .setting-row :global(.btn-sm),
  .setting-row :global(button) {
    min-height: 32px;
  }
  .intro-top {
    margin-top: 12px;
  }
  .self-center {
    align-self: center;
  }
  .gap-top {
    margin-top: 12px;
  }
  .toolbar-mb {
    margin-bottom: 12px;
  }
  .toolbar-mb-8 {
    margin-bottom: 8px;
  }
  .client-icon-accent {
    background: var(--bg-item-hover);
    color: var(--text-dim);
  }
  .default-pill {
    margin-left: 8px;
  }
  .menu-anchor {
    position: relative;
  }
  .util-option-full {
    width: 100%;
  }
  .truncate {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .setting-meta {
    min-width: 0;
  }
  .util-filter-box { position: relative; flex: 1; min-width: 0; display: flex; align-items: center; }
  .util-filter-box > svg { position: absolute; left: 14px; color: var(--text-dim); pointer-events: none; }
  .util-filter-box .panel-search-input { width: 100%; padding-left: 42px; }
  .util-more {
    display: flex;
    justify-content: center;
    padding: 12px 0;
  }
  .util-quick-row {
    display: grid;
    grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr);
    gap: 12px;
  }
  .util-quick-card {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    min-width: 0;
  }
  .util-quick-chip {
    width: 36px;
    height: 36px;
    flex: none;
    border-radius: 10px;
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    color: var(--accent);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .util-quick-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .util-quick-title {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .util-quick-actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    min-width: 0;
  }
  .lib-more {
    width: 32px;
    height: 32px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 10px;
    background: transparent;
    border: 0;
    color: var(--text-dim);
    cursor: pointer;
    flex: none;
  }
  .lib-more:hover {
    color: var(--text);
    background: var(--bg-item-hover);
  }
  .lib-more.is-on {
    color: var(--text);
  }
  .lib-more:focus-visible,
  .vcs-btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .vcs-btn {
    height: 36px;
    padding: 0 12px;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: transparent;
    color: var(--text);
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
    font-variant-numeric: tabular-nums;
  }
  .vcs-btn.active {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
    color: var(--text);
    font-weight: 600;
  }
  .tw-dropdown-item.is-danger {
    color: var(--danger-text);
  }
  .util-save-bar {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 64px;
    padding: 0 28px;
    border-top: 1px solid var(--line);
    background: var(--bg-inset);
    color: var(--text-muted);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  .util-save-bar > span:first-child {
    flex: 1;
  }
</style>
