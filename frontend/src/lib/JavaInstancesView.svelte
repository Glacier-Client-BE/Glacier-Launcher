<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * The Java instance library: every instance as a tile you can play
   * straight from, search, sort and organise. Opening a tile goes to its
   * own page (`InstanceDetailView`) where everything about that instance —
   * content, worlds, logs, settings — lives; this view deliberately keeps
   * per-instance *configuration* off the tiles so the library stays
   * scannable.
   */
  import { open, save } from '@tauri-apps/plugin-dialog'
  import { convertFileSrc, invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { onDestroy, onMount } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import Modal from './components/Modal.svelte'
  import ViewModeToggle from './components/ViewModeToggle.svelte'
  import Spinner from './components/Spinner.svelte'
  import { swr, peek, invalidate } from './ui/swr'
  import { once } from './ui/once'
  import { deferDelete } from './ui/undo'
  import { loadViewMode, saveViewMode, type ViewMode } from './viewMode'
  import type { LauncherSettings, JavaInstance } from './settings'
  import {
    describeInstance,
    formatLastPlayed,
    formatPlaytime,
    instanceColor,
    instanceInitials,
    instanceIconUrl,
    instanceSummary,
    loaderMeta,
  } from './javaInstances'

  let {
    settings,
    onChange,
    onBack,
    onNavigate,
    onToast,
    onOpenInstance,
    onPlayInstance,
    onListChanged,
    launchingId = '',
  }: {
    settings: LauncherSettings
    onChange: (next: LauncherSettings) => void
    onBack?: () => void
    onNavigate?: (view: string) => void
    onToast?: (message: string, kind?: string) => void
    /** Open an instance's own page. */
    onOpenInstance?: (id: string) => void
    /** Launch an instance (the shell owns the launch pipeline). */
    onPlayInstance?: (id: string) => void
    /** An instance was created, removed or edited here — the shell refreshes
     *  its own copy (top-bar switcher, home card, selected instance). */
    onListChanged?: () => void | Promise<void>
    /** Id of the instance the shell is currently starting, if any. */
    launchingId?: string
  } = $props()

  function toast(message: string, kind = 'info') {
    onToast?.(message, kind)
  }

  const INSTANCES_KEY = 'java-instances'
  const fetchInstances = () => invoke<JavaInstance[]>('list_java_instances')

  let instances = $state<JavaInstance[]>([])
  let loading = $state(true)
  let runningIds = $state<Set<string>>(new Set())
  let loadError = $state('')

  /** Newest-screenshot cover per instance id; instances without one are absent. */
  let covers = $state<Record<string, string>>({})
  /** Cover path that failed to load, per id: that card falls back to the generated cover. */
  let coverFailed = $state<Record<string, string>>({})

  async function loadCovers() {
    try {
      covers = await invoke<Record<string, string>>('java_instance_covers')
    } catch {
      covers = {}
    }
  }
  function coverUrl(id: string): string {
    const path = covers[id]
    return path && coverFailed[id] !== path ? convertFileSrc(path) : ''
  }
  function markCoverFailed(id: string) {
    const path = covers[id]
    if (path) coverFailed = { ...coverFailed, [id]: path }
  }

  const activeId = $derived(
    (instances.find((i) => i.id === settings.JavaActiveInstanceId) ?? instances[0])?.id ?? '',
  )

  /** Ids whose delete is still inside its Undo window: any refetch must keep them hidden. */
  let pendingDeleteIds = new Set<string>()
  function visible(list: JavaInstance[]): JavaInstance[] {
    return pendingDeleteIds.size ? list.filter((i) => !pendingDeleteIds.has(i.id)) : list
  }

  /** Authoritative refetch (after a mutation / game exit): drops the cache first so nothing stale is shown. */
  async function reload() {
    void loadCovers()
    invalidate(INSTANCES_KEY)
    try {
      instances = visible(await swr<JavaInstance[]>(INSTANCES_KEY, fetchInstances))
      loadError = ''
    } catch (e) {
      loadError = String(e)
      toast(String(e), 'error')
    } finally {
      loading = false
    }
  }

  /** First paint: cached list instantly, always revalidated in the background (other views create/delete instances too). */
  async function initialLoad() {
    void loadCovers()
    const cached = peek<JavaInstance[]>(INSTANCES_KEY)
    if (cached) {
      instances = visible(cached)
      loading = false
    }
    try {
      instances = visible(
        await swr<JavaInstance[]>(INSTANCES_KEY, fetchInstances, {
          ttlMs: 0,
          onUpdate: (fresh) => {
            instances = visible(fresh)
          },
        }),
      )
      loadError = ''
    } catch (e) {
      loadError = String(e)
      toast(String(e), 'error')
    } finally {
      loading = false
    }
  }

  async function refreshRunning() {
    try {
      const list = await invoke<{ instance_id: string }[]>('list_running_instances')
      runningIds = new Set(list.map((p) => p.instance_id))
    } catch {
      runningIds = new Set()
    }
  }

  let unlisten: UnlistenFn | undefined
  let disposed = false
  onMount(() => {
    void initialLoad()
    void refreshRunning()
    // Playtime / last-played are written when the game exits, so the same
    // event that flips the running badge also refreshes the tiles' stats.
    listen('java-process-changed', () => {
      void refreshRunning()
      void reload()
    }).then((fn) => {
      if (disposed) fn()
      else unlisten = fn
    })
  })
  onDestroy(() => {
    disposed = true
    unlisten?.()
  })

  // ------------------------------------------------------------ view state

  type SortKey = 'recent' | 'name' | 'playtime' | 'created'
  const SORTS: { id: SortKey; label: string; icon: string }[] = [
    { id: 'recent', label: 'Last played', icon: 'fa-solid fa-clock-rotate-left' },
    { id: 'name', label: 'Name', icon: 'fa-solid fa-arrow-down-a-z' },
    { id: 'playtime', label: 'Most played', icon: 'fa-solid fa-hourglass-half' },
    { id: 'created', label: 'Newest', icon: 'fa-solid fa-calendar-plus' },
  ]

  function loadPref(key: string, fallback: string): string {
    try {
      return localStorage.getItem(key) ?? fallback
    } catch {
      return fallback
    }
  }
  function savePref(key: string, value: string) {
    try {
      localStorage.setItem(key, value)
    } catch {
      // Storage unavailable: the choice still holds for this session.
    }
  }

  let query = $state('')
  let sortKey = $state<SortKey>(
    (SORTS.find((s) => s.id === loadPref('glacier.javaInstances.sort', 'recent'))?.id ?? 'recent') as SortKey,
  )
  let viewMode = $state<ViewMode>(loadViewMode('javaInstancesV2', 'list'))

  function setSort(k: SortKey) {
    sortKey = k
    savePref('glacier.javaInstances.sort', k)
    closeMenus()
  }

  function compare(a: JavaInstance, b: JavaInstance): number {
    switch (sortKey) {
      case 'name':
        return a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true })
      case 'playtime':
        return (b.playtime_seconds ?? 0) - (a.playtime_seconds ?? 0) || a.name.localeCompare(b.name)
      case 'created':
        return (b.created_at ?? '').localeCompare(a.created_at ?? '') || a.name.localeCompare(b.name)
      default:
        // Never-played instances fall back to creation time so a brand new
        // instance still surfaces near the top instead of sinking.
        return (
          (b.last_played_at ?? b.created_at ?? '').localeCompare(a.last_played_at ?? a.created_at ?? '') ||
          a.name.localeCompare(b.name)
        )
    }
  }

  const filtered = $derived.by(() => {
    const needle = query.trim().toLowerCase()
    const list = needle
      ? instances.filter((i) => {
          const hay = `${i.name} ${instanceSummary(i)} ${i.group ?? ''}`.toLowerCase()
          return hay.includes(needle)
        })
      : instances
    return [...list].sort(compare)
  })

  /** Pinned first, then one section per group in first-seen order, with
   *  ungrouped instances last. A library with no groups and no pins renders
   *  as a single unlabelled section — no "Ungrouped" header for nothing. */
  const sections = $derived.by(() => {
    const out: { key: string; label: string; icon: string; items: JavaInstance[] }[] = []
    const pinned = filtered.filter((i) => i.pinned)
    if (pinned.length) out.push({ key: '\u0000pinned', label: t('label.pinned'), icon: 'fa-solid fa-thumbtack', items: pinned })
    const groups = new Map<string, JavaInstance[]>()
    const loose: JavaInstance[] = []
    for (const inst of filtered) {
      if (inst.pinned) continue
      const g = inst.group?.trim()
      if (!g) {
        loose.push(inst)
        continue
      }
      if (!groups.has(g)) groups.set(g, [])
      groups.get(g)!.push(inst)
    }
    for (const [g, items] of groups) out.push({ key: `g:${g}`, label: g, icon: 'fa-solid fa-folder', items })
    if (loose.length) {
      out.push({
        key: '\u0000loose',
        label: out.length ? 'Other instances' : '',
        icon: 'fa-solid fa-layer-group',
        items: loose,
      })
    }
    return out
  })

  const knownGroups = $derived(
    Array.from(new Set(instances.map((i) => i.group?.trim()).filter((g): g is string => !!g))).sort(),
  )

  // ----------------------------------------------------------------- menus

  /** Opens an instance's page with its Edit modal already up. The detail
   *  view reads this one-shot key on mount (see InstanceDetailView). */
  function openInstanceForEdit(id: string) {
    try {
      sessionStorage.setItem('glacier.editInstanceOnOpen', id)
    } catch {
      /* storage unavailable: the page opens without the modal */
    }
    onOpenInstance?.(id)
  }

  /** One floating menu at a time (sort, import, or a tile's "more"). It is
   *  rendered outside `.panel-body` and positioned from its trigger's rect,
   *  because the body is a scroll container with `contain: paint` and would
   *  otherwise clip a menu opened on the last row. */
  type MenuKind = 'sort' | 'import' | 'card'
  let menu = $state<{ kind: MenuKind; id: string; x: number; y: number; up: boolean; maxH: number } | null>(null)
  let rootEl: HTMLDivElement | undefined = $state()

  function openMenu(kind: MenuKind, e: MouseEvent, id = '') {
    e.stopPropagation()
    if (menu && menu.kind === kind && menu.id === id) {
      menu = null
      return
    }
    const hostEl = rootEl?.offsetParent as HTMLElement | null
    const hostRect = hostEl?.getBoundingClientRect() ?? new DOMRect(0, 0, window.innerWidth, window.innerHeight)
    // The shell scales the UI with CSS `zoom` (the UI-scale setting), and
    // getBoundingClientRect() reports *zoomed* pixels while `left`/`top`
    // are applied before the zoom — so everything measured is converted
    // back to layout pixels first. Without this the menu drifted further
    // from its button the more the UI was scaled.
    const zoom = hostEl && hostEl.offsetWidth > 0 ? hostRect.width / hostEl.offsetWidth : 1
    // A right-click opens the same menu with its corner at the pointer
    // (the convention for context menus) instead of under the "more" button.
    const raw =
      e.type === 'contextmenu'
        ? new DOMRect(e.clientX + 224 * zoom, e.clientY, 0, 0)
        : (e.currentTarget as HTMLElement).getBoundingClientRect()
    const btn = {
      top: (raw.top - hostRect.top) / zoom,
      bottom: (raw.bottom - hostRect.top) / zoom,
      right: (raw.right - hostRect.left) / zoom,
    }
    const hostW = hostRect.width / zoom
    const hostH = hostRect.height / zoom
    // Estimated size (the menu isn't rendered yet): right-align it to its
    // trigger, but keep it inside the panel on both axes — a tile in the
    // first column has no room to its left, one in the last row none below.
    const width = 224
    const height = kind === 'card' ? 392 : kind === 'import' ? 216 : 152
    const x = Math.min(Math.max(8, btn.right - width), Math.max(8, hostW - width - 8))
    const below = hostH - btn.bottom
    const up = below < height + 12 && btn.top > below
    menu = {
      kind,
      id,
      x,
      y: up ? hostH - btn.top + 6 : btn.bottom + 6,
      up,
      maxH: Math.max(140, (up ? btn.top : below) - 14),
    }
  }
  function closeMenus() {
    menu = null
  }
  const menuInstance = $derived(menu?.kind === 'card' ? (instances.find((i) => i.id === menu!.id) ?? null) : null)

  // --------------------------------------------------------------- actions

  function setActive(inst: JavaInstance) {
    closeMenus()
    if (inst.id === activeId) return
    onChange({ ...settings, JavaActiveInstanceId: inst.id })
    toast(`Selected "${inst.name}".`, 'success')
  }

  async function stopInstance(inst: JavaInstance) {
    closeMenus()
    try {
      await invoke('kill_instance', { instanceId: inst.id })
      toast(`Stopped "${inst.name}".`, 'info')
    } catch (e) {
      toast(String(e), 'error')
    }
    void refreshRunning()
  }



  async function togglePinned(inst: JavaInstance) {
    closeMenus()
    await once('java-pin:' + inst.id, async () => {
      const next = !inst.pinned
      // Optimistic: flip immediately, roll back if the backend refuses.
      instances = instances.map((i) => (i.id === inst.id ? { ...i, pinned: next } : i))
      try {
        await invoke('set_instance_pinned', { id: inst.id, pinned: next })
        await reload()
        void onListChanged?.()
      } catch (e) {
        instances = instances.map((i) => (i.id === inst.id ? { ...i, pinned: !next } : i))
        toast(String(e), 'error')
      }
    })
  }

  async function cloneInstance(inst: JavaInstance) {
    closeMenus()
    await once('java-clone:' + inst.id, async () => {
      busyId = inst.id
      try {
        await invoke<JavaInstance>('duplicate_java_instance', { id: inst.id })
        await reload()
        void onListChanged?.()
        toast(`Cloned "${inst.name}".`, 'success')
      } catch (e) {
        toast(String(e), 'error')
      } finally {
        busyId = ''
      }
    })
  }

  let busyId = $state('')

  async function exportInstance(inst: JavaInstance) {
    closeMenus()
    if (busyId) return
    const dest = await save({
      title: `Export '${inst.name}'`,
      defaultPath: `${inst.name}.zip`,
      filters: [{ name: 'Zip archive', extensions: ['zip'] }],
    })
    if (!dest) return
    busyId = inst.id
    try {
      await invoke('export_java_instance', { id: inst.id, destPath: dest })
      toast('Instance exported.', 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      busyId = ''
    }
  }

  function openFolder(inst: JavaInstance) {
    closeMenus()
    invoke('open_folder', { path: inst.directory }).catch((e) => toast(String(e), 'error'))
  }

  // Rename / group / delete go through small dialogs instead of morphing
  // the tile into an input: there is room for a label, a hint and a clear
  // confirm button, and the grid doesn't reflow under the cursor.
  let dialog = $state<{ kind: 'rename' | 'group' | 'delete'; inst: JavaInstance } | null>(null)
  let dialogValue = $state('')
  let dialogGroup = $state('')
  let dialogBusy = $state(false)

  function openDialog(kind: 'rename' | 'group' | 'delete', inst: JavaInstance) {
    closeMenus()
    dialogValue = kind === 'rename' ? inst.name : kind === 'group' ? (inst.group ?? '') : ''
    dialogGroup = inst.group ?? ''
    dialog = { kind, inst }
  }
  function closeDialog() {
    if (!dialogBusy) dialog = null
  }
  function focusOnMount(el: HTMLInputElement) {
    el.focus()
    el.select()
  }

  /** Hide the tile now, delete for real after the Undo window; any failure restores it. */
  function deleteInstanceDeferred(inst: JavaInstance) {
    pendingDeleteIds.add(inst.id)
    deferDelete({
      label: `Deleted "${inst.name}"`,
      hide: () => {
        instances = instances.filter((i) => i.id !== inst.id)
      },
      restore: () => {
        pendingDeleteIds.delete(inst.id)
        if (!instances.some((i) => i.id === inst.id)) instances = [...instances, inst]
        void reload()
      },
      commit: async () => {
        const ok = await invoke<boolean>('delete_java_instance', { id: inst.id })
        pendingDeleteIds.delete(inst.id)
        if (!ok) throw new Error("Can't delete your only instance.")
        await reload()
        void onListChanged?.()
      },
    })
  }

  async function submitDialog() {
    if (!dialog || dialogBusy) return
    const { kind, inst } = dialog
    dialogBusy = true
    try {
      if (kind === 'rename') {
        const name = dialogValue.trim()
        if (!name) return
        if (name !== inst.name) {
          await invoke('rename_java_instance', { id: inst.id, newName: name })
          toast('Instance renamed.', 'success')
        }
        if (dialogGroup.trim() !== (inst.group ?? '')) {
          await invoke('set_instance_group', { id: inst.id, group: dialogGroup.trim() || null })
        }
      } else if (kind === 'group') {
        await invoke('set_instance_group', { id: inst.id, group: dialogValue.trim() || null })
      } else {
        if (instances.length <= 1) {
          toast("Can't delete your only instance.", 'error')
          dialog = null
          return
        }
        dialog = null
        deleteInstanceDeferred(inst)
        return
      }
      dialog = null
      await reload()
      void onListChanged?.()
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      dialogBusy = false
    }
  }

  let importBusy = $state(false)

  async function importInstanceZip() {
    closeMenus()
    if (importBusy) return
    const path = await open({
      multiple: false,
      title: 'Import instance / modpack',
      filters: [{ name: 'Modpacks & instances', extensions: ['zip', 'mrpack'] }],
    })
    if (typeof path !== 'string') return
    importBusy = true
    try {
      // A .mrpack is a Modrinth pack (downloads its files); anything else is a plain instance zip.
      const isMrpack = path.toLowerCase().endsWith('.mrpack')
      const instance = isMrpack
        ? await invoke<JavaInstance>('import_mrpack_file', { zipPath: path })
        : await invoke<JavaInstance>('import_java_instance_zip', { zipPath: path })
      await reload()
      void onListChanged?.()
      toast(`Imported "${instance.name}".`, 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      importBusy = false
    }
  }

  async function importOfficialMinecraft() {
    closeMenus()
    if (importBusy) return
    importBusy = true
    try {
      await invoke<JavaInstance>('import_official_minecraft')
      await reload()
      void onListChanged?.()
      toast('Imported .minecraft into a new instance.', 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      importBusy = false
    }
  }

  const totalPlaytime = $derived(instances.reduce((n, i) => n + (i.playtime_seconds ?? 0), 0))
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape' && menu) closeMenus()
  }}
/>

<PanelHeader title={t('panel.instances')} {onBack} />

<SubTabs strip="versions-instances" active="instances" onNavigate={(k) => onNavigate?.(k)} />

<div class="lib-toolbar" bind:this={rootEl}>
  <label class="lib-search">
    <i class="fa-solid fa-magnifying-glass"></i>
    <input
      bind:value={query}
      placeholder="Search instances"
      aria-label="Search instances"
      onkeydown={(e) => e.stopPropagation()}
    />
    {#if query}
      <button type="button" class="lib-search-clear" aria-label="Clear search" data-tooltip="Clear search" onclick={() => (query = '')}>
        <i class="fa-solid fa-xmark"></i>
      </button>
    {/if}
  </label>

  <button
    type="button"
    class="lib-chip"
    aria-haspopup="menu"
    aria-expanded={menu?.kind === 'sort'}
    onclick={(e) => openMenu('sort', e)}
    data-tooltip="Sort instances"
  >
    <i class={SORTS.find((s) => s.id === sortKey)?.icon}></i>
    <span>{SORTS.find((s) => s.id === sortKey)?.label}</span>
    <i class="fa-solid fa-chevron-down lib-chip-caret"></i>
  </button>

  <ViewModeToggle
    mode={viewMode}
    onChange={(m) => {
      viewMode = m
      saveViewMode('javaInstancesV2', m)
    }}
  />

  <button
    type="button"
    class="lib-chip"
    aria-haspopup="menu"
    aria-expanded={menu?.kind === 'import'}
    disabled={importBusy}
    onclick={(e) => openMenu('import', e)}
  >
    {#if importBusy}<Spinner size={12} />{:else}<i class="fa-solid fa-file-import"></i>{/if}
    <span>{importBusy ? 'Importing…' : 'Import'}</span>
    <i class="fa-solid fa-chevron-down lib-chip-caret"></i>
  </button>

  <button type="button" class="lib-new" onclick={() => onNavigate?.('instance-wizard')}>
    <i class="fa-solid fa-plus"></i>
    <span>New instance</span>
  </button>
</div>

<div class="panel-body lib-body" role="presentation" onscroll={closeMenus}>
  {#if loading && instances.length === 0}
    <div class="lib-grid">
      {#each Array(6) as _, i (i)}
        <div class="lib-card lib-card-skeleton">
          <div class="skeleton-block lib-skel-cover"></div>
          <div class="lib-skel-body">
            <div class="skeleton-block lib-skel-icon"></div>
            <div class="lib-skel-lines">
              <div class="skeleton-block skeleton-line" style="width:{60 + ((i * 11) % 25)}%"></div>
              <div class="skeleton-block skeleton-line skeleton-line-sm" style="width:{35 + ((i * 7) % 20)}%"></div>
            </div>
          </div>
        </div>
      {/each}
    </div>
  {:else if loadError && instances.length === 0}
    <div class="empty-state">
      <i class="fa-solid fa-triangle-exclamation"></i>
      <span>Couldn't load instances.</span>
      <small>{loadError}</small>
      <button type="button" class="btn-sm" onclick={() => reload()}>{t('common.retry')}</button>
    </div>
  {:else if instances.length === 0}
    <div class="empty-state">
      <i class="fa-solid fa-layer-group"></i>
      <span>{t('empty.noInstancesYet')}</span>
      <small>{t('empty.createOneImportModpackOrBring')}</small>
      <button type="button" class="btn-sm btn-primary" onclick={() => onNavigate?.('instance-wizard')}>
        <i class="fa-solid fa-plus"></i> New instance
      </button>
    </div>
  {:else if filtered.length === 0}
    <div class="empty-state">
      <i class="fa-solid fa-magnifying-glass"></i>
      <span>No instance matches "{query}"</span>
      <button type="button" class="btn-sm" onclick={() => (query = '')}>Clear search</button>
    </div>
  {:else}
    <div class="lib-summary">
      <span>{instances.length} {instances.length === 1 ? 'instance' : 'instances'}</span>
      {#if totalPlaytime >= 60}
        <span class="lib-summary-dot"></span>
        <span>{formatPlaytime(totalPlaytime).replace(' played', '')} played in total</span>
      {/if}
      {#if runningIds.size > 0}
        <span class="lib-summary-dot"></span>
        <span class="lib-summary-live"><i class="fa-solid fa-circle"></i> {runningIds.size} running</span>
      {/if}
    </div>

    {#snippet playButton(inst: JavaInstance, running: boolean, starting: boolean)}
      {#if running}
        <button type="button" class="lib-play is-stop" onclick={() => stopInstance(inst)}>
          <i class="fa-solid fa-stop"></i><span>Stop</span>
        </button>
      {:else}
        <button
          type="button"
          class="lib-play"
          disabled={!!launchingId}
          onclick={() => onPlayInstance?.(inst.id)}
        >
          {#if starting}
            <Spinner size={12} /><span>Starting…</span>
          {:else}
            <i class="fa-solid fa-play"></i><span>Play</span>
          {/if}
        </button>
      {/if}
    {/snippet}

    {#snippet moreButton(inst: JavaInstance, extraClass: string)}
      <button
        type="button"
        class="lib-more {extraClass}"
        aria-label={`More actions for ${inst.name}`}
        aria-haspopup="menu"
        aria-expanded={menu?.kind === 'card' && menu.id === inst.id}
        data-tooltip="More actions"
        onclick={(e) => openMenu('card', e, inst.id)}
      >
        <i class="fa-solid fa-ellipsis"></i>
      </button>
    {/snippet}

    {#snippet tile(inst: JavaInstance)}
      {@const info = describeInstance(inst)}
      {@const loader = loaderMeta(info.loader)}
      {@const running = runningIds.has(inst.id)}
      {@const starting = launchingId === inst.id}
      {@const selected = inst.id === activeId}
      {@const busy = busyId === inst.id}
      {@const last = formatLastPlayed(inst.last_played_at)}
      {@const cover = coverUrl(inst.id)}
      <article
        class="lib-card"
        class:is-cover={viewMode !== 'list'}
        class:is-selected={selected}
        class:is-running={running}
        class:is-busy={busy}
        style="--inst: {instanceColor(inst)}"
        oncontextmenu={(e) => {
          e.preventDefault()
          if (menu) menu = null
          openMenu('card', e, inst.id)
        }}
      >
        {#if viewMode === 'list'}
          <button
            type="button"
            class="lib-card-open"
            onclick={() => onOpenInstance?.(inst.id)}
            aria-label={`Open ${inst.name}`}
          >
            <span class="lib-icon" aria-hidden="true">
              {#if instanceIconUrl(inst)}<img class="lib-icon-img" src={instanceIconUrl(inst)} alt="" draggable="false" />{:else}{instanceInitials(inst.name)}{/if}
              <span class="lib-icon-badge"><img src={loader.img} alt="" /></span>
            </span>
            <span class="lib-text">
              <span class="lib-name" title={inst.name}>
                {inst.name}
                {#if inst.pinned}<i class="fa-solid fa-thumbtack lib-pin" aria-label="Pinned"></i>{/if}
              </span>
              <span class="lib-meta">
                <span class="lib-loader loader-{info.loader}">{loader.label}</span>
                <span>{info.mc || 'Default version'}</span>
              </span>
              <span class="lib-sub">
                {#if running}
                  <span class="lib-live"><i class="fa-solid fa-circle"></i> Running</span>
                {:else if busy}
                  <span><Spinner size={12} /> Working…</span>
                {:else}
                  <span>{formatPlaytime(inst.playtime_seconds)}</span>
                  {#if last}<span class="lib-sub-sep">·</span><span>{last.replace('Played ', '')}</span>{/if}
                {/if}
              </span>
            </span>
          </button>

          <div class="lib-card-foot">
            {@render playButton(inst, running, starting)}
            {#if selected}
              <span class="lib-default" data-tooltip="The Launch button on Home starts this instance">
                <i class="fa-solid fa-circle-check"></i> Selected
              </span>
            {/if}
            {@render moreButton(inst, '')}
          </div>
        {:else}
          <button
            type="button"
            class="lib-card-open"
            onclick={() => onOpenInstance?.(inst.id)}
            aria-label={`Open ${inst.name}`}
          >
            <span class="lib-cover" class:is-generated={!cover}>
              {#if cover}
                <img class="lib-cover-img" src={cover} alt="" loading="lazy" decoding="async" onerror={() => markCoverFailed(inst.id)} />
              {:else}
                <img class="lib-cover-mark" src={loader.img} alt="" />
              {/if}
              <span class="lib-cover-shade" aria-hidden="true"></span>
              {#if running || selected}
                <span class="lib-cover-pills">
                  {#if running}<span class="lib-cover-pill is-live"><i class="fa-solid fa-circle"></i> Running</span>{/if}
                  {#if selected}<span class="lib-cover-pill is-selected"><i class="fa-solid fa-circle-check"></i> Selected</span>{/if}
                </span>
              {/if}
            </span>
            <span class="lib-icon" aria-hidden="true">
              {#if instanceIconUrl(inst)}<img class="lib-icon-img" src={instanceIconUrl(inst)} alt="" draggable="false" />{:else}{instanceInitials(inst.name)}{/if}
              <span class="lib-icon-badge"><img src={loader.img} alt="" /></span>
            </span>
            <span class="lib-text">
              <span class="lib-name" title={inst.name}>
                {inst.name}
                {#if inst.pinned}<i class="fa-solid fa-thumbtack lib-pin" aria-label="Pinned"></i>{/if}
              </span>
              <span class="lib-meta">
                <span class="lib-loader loader-{info.loader}">{loader.label}</span>
                <span>{info.mc || 'Default version'}</span>
              </span>
            </span>
          </button>
          {@render moreButton(inst, 'lib-cover-more')}
          <div class="lib-card-foot">
            {@render playButton(inst, running, starting)}
            <span class="lib-card-last">
              {#if busy}
                <Spinner size={12} /> Working…
              {:else}
                {formatPlaytime(inst.playtime_seconds)}{#if last}<span class="lib-sub-sep">·</span>{last.replace('Played ', '')}{/if}
              {/if}
            </span>
          </div>
        {/if}
      </article>
    {/snippet}

    {@const sel = instances.find((i) => i.id === activeId)}
    <div class="lib-split">
    <div class="lib-main">
    {#each sections as section (section.key)}
      {#if section.label}
        <details class="lib-section" open={section.key === '\u0000pinned' || !settings.CollapseInstanceGroups}>
          <summary class="lib-section-head">
            <i class="fa-solid fa-chevron-right lib-section-caret"></i>
            <i class="{section.icon} lib-section-icon"></i>
            <span class="lib-section-label" title={section.label}>{section.label}</span>
            <span class="lib-section-count">{section.items.length}</span>
          </summary>
          <div class="lib-grid" class:is-list={viewMode === 'list'}>
            {#each section.items as inst (inst.id)}
              {@render tile(inst)}
            {/each}
          </div>
        </details>
      {:else}
        <div class="lib-grid" class:is-list={viewMode === 'list'}>
          {#each section.items as inst (inst.id)}
            {@render tile(inst)}
          {/each}
        </div>
      {/if}
    {/each}
    </div>
    {#if sel}
      {@const sInfo = describeInstance(sel)}
      {@const sLoader = loaderMeta(sInfo.loader)}
      {@const sRunning = runningIds.has(sel.id)}
      {@const sLast = formatLastPlayed(sel.last_played_at)}
      <aside class="lib-aside" aria-label="Instance details">
        <div class="lib-aside-card">
          <div class="lib-aside-head">
            <span class="lib-aside-icon" aria-hidden="true"><img src={sLoader.img} alt="" /></span>
            <div class="lib-aside-name"><strong title={sel.name}>{sel.name}</strong><span>{sLoader.label} · {sInfo.mc || 'Default version'}</span></div>
          </div>
          {@render playButton(sel, sRunning, launchingId === sel.id)}
          <button type="button" class="lib-aside-btn" onclick={() => onOpenInstance?.(sel.id)}>Open instance</button>
        </div>
        <div class="lib-aside-card">
          <span class="lib-aside-title">Details</span>
          <div class="lib-aside-row"><span>Mod loader</span><span>{sLoader.label}{sInfo.loaderVersion ? ` ${sInfo.loaderVersion}` : ''}</span></div>
          <div class="lib-aside-row"><span>Minecraft</span><span>{sInfo.mc || 'Default'}</span></div>
          <div class="lib-aside-row"><span>Played</span><span>{formatPlaytime(sel.playtime_seconds)}</span></div>
          {#if sLast}<div class="lib-aside-row"><span>Last played</span><span>{sLast.replace('Played ', '')}</span></div>{/if}
          {#if sel.group}<div class="lib-aside-row"><span>Group</span><span>{sel.group}</span></div>{/if}
        </div>
        <div class="lib-aside-card">
          <span class="lib-aside-title">Manage</span>
          <button type="button" class="lib-aside-btn" onclick={() => openDialog('rename', sel)}>Rename or move to group</button>
          <button type="button" class="lib-aside-btn" onclick={() => cloneInstance(sel)}>Duplicate</button>
          <button type="button" class="lib-aside-btn" onclick={() => exportInstance(sel)}>Export as .zip</button>
          <button type="button" class="lib-aside-btn" onclick={() => openFolder(sel)}>Open folder</button>
          <button type="button" class="lib-aside-btn is-danger" disabled={instances.length <= 1} onclick={() => openDialog('delete', sel)}>Delete instance</button>
        </div>
      </aside>
    {/if}
    </div>
  {/if}
</div>

{#if menu}
  <div class="lib-menu-backdrop" role="presentation" onclick={closeMenus}></div>
  <div
    class="lib-menu"
    role="menu"
    class:is-up={menu.up}
    style="left:{menu.x}px; max-height:{menu.maxH}px; {menu.up ? `bottom:${menu.y}px` : `top:${menu.y}px`}"
  >
    {#if menu.kind === 'sort'}
      {#each SORTS as s (s.id)}
        <button type="button" role="menuitemradio" aria-checked={sortKey === s.id} class="lib-menu-item" class:active={sortKey === s.id} onclick={() => setSort(s.id)}>
          <i class={s.icon}></i><span>{s.label}</span>
          {#if sortKey === s.id}<i class="fa-solid fa-check lib-menu-check"></i>{/if}
        </button>
      {/each}
    {:else if menu.kind === 'import'}
      <button type="button" role="menuitem" class="lib-menu-item" onclick={importInstanceZip}>
        <i class="fa-solid fa-file-zipper"></i><span>Modpack or instance .zip</span>
      </button>
      <button type="button" role="menuitem" class="lib-menu-item" onclick={importOfficialMinecraft}>
        <i class="fa-brands fa-microsoft"></i><span>Official .minecraft folder</span>
      </button>
      <button type="button" role="menuitem" class="lib-menu-item" onclick={() => { closeMenus(); onNavigate?.('import-launcher') }}>
        <i class="fa-solid fa-right-to-bracket"></i><span>From another launcher</span>
      </button>
      <div class="lib-menu-sep"></div>
      <button type="button" role="menuitem" class="lib-menu-item" onclick={() => { closeMenus(); onNavigate?.('modpacks') }}>
        <i class="fa-solid fa-box-open"></i><span>Browse modpacks</span>
      </button>
      <button type="button" role="menuitem" class="lib-menu-item" onclick={() => { closeMenus(); onNavigate?.('modrinth-browse-v2') }}>
        <i class="fa-solid fa-magnifying-glass"></i><span>Browse mods</span>
      </button>
      <button type="button" role="menuitem" class="lib-menu-item" onclick={() => { closeMenus(); onNavigate?.('sync-packs') }}>
        <i class="fa-solid fa-arrows-rotate"></i><span>Sync packs</span>
      </button>
    {:else if menuInstance}
      {@const inst = menuInstance}
      <button type="button" role="menuitem" class="lib-menu-item" onclick={() => { closeMenus(); onOpenInstance?.(inst.id) }}>
        <i class="fa-solid fa-arrow-up-right-from-square"></i><span>Open instance</span>
      </button>
      <button type="button" role="menuitem" class="lib-menu-item" onclick={() => { closeMenus(); openInstanceForEdit(inst.id) }}>
        <i class="fa-solid fa-sliders"></i><span>Edit instance</span>
      </button>
      {#if inst.id !== activeId}
        <button type="button" role="menuitem" class="lib-menu-item" onclick={() => setActive(inst)}>
          <i class="fa-solid fa-circle-check"></i><span>Select for Launch</span>
        </button>
      {/if}
      <button type="button" role="menuitem" class="lib-menu-item" onclick={() => togglePinned(inst)}>
        <i class="fa-solid fa-thumbtack"></i><span>{inst.pinned ? 'Unpin' : 'Pin to top'}</span>
      </button>
      <div class="lib-menu-sep"></div>
      <button type="button" role="menuitem" class="lib-menu-item" onclick={() => openDialog('rename', inst)}>
        <i class="fa-solid fa-pen"></i><span>Rename</span>
      </button>
      <button type="button" role="menuitem" class="lib-menu-item" onclick={() => openDialog('group', inst)}>
        <i class="fa-solid fa-folder"></i><span>Move to group</span>
      </button>
      <button type="button" role="menuitem" class="lib-menu-item" onclick={() => cloneInstance(inst)}>
        <i class="fa-solid fa-copy"></i><span>Duplicate</span>
      </button>
      <button type="button" role="menuitem" class="lib-menu-item" onclick={() => exportInstance(inst)}>
        <i class="fa-solid fa-file-export"></i><span>Export as .zip</span>
      </button>
      <button type="button" role="menuitem" class="lib-menu-item" onclick={() => openFolder(inst)}>
        <i class="fa-solid fa-folder-open"></i><span>Open folder</span>
      </button>
      <div class="lib-menu-sep"></div>
      <button type="button" role="menuitem" class="lib-menu-item is-danger" disabled={instances.length <= 1} onclick={() => openDialog('delete', inst)}>
        <i class="fa-solid fa-trash"></i><span>Delete</span>
      </button>
    {/if}
  </div>
{/if}

<Modal
  open={dialog !== null}
  title={dialog?.kind === 'rename' ? 'Rename instance' : dialog?.kind === 'group' ? 'Move to group' : 'Delete instance'}
  icon={dialog?.kind === 'delete' ? 'fa-solid fa-trash' : dialog?.kind === 'group' ? 'fa-solid fa-folder' : 'fa-solid fa-pen'}
  iconColor={dialog?.kind === 'delete' ? 'var(--red)' : undefined}
  onClose={closeDialog}
>
  {#if dialog}
    <form
      class="lib-dialog"
      onsubmit={(e) => {
        e.preventDefault()
        void submitDialog()
      }}
    >
      {#if dialog.kind === 'rename'}
        <label class="lib-field">
          <span>Name</span>
          <input class="setting-input" bind:value={dialogValue} maxlength="64" use:focusOnMount onkeydown={(e) => e.stopPropagation()} />
        </label>
        <div class="lib-field">
          <span>Move to group</span>
          <input class="setting-input" bind:value={dialogGroup} maxlength="48" placeholder="No group" aria-label="Move to group" onkeydown={(e) => e.stopPropagation()} />
          {#if knownGroups.length > 0}
            <div class="lib-group-picks">
              {#each knownGroups as g (g)}
                <button type="button" class="lib-group-chip" class:active={dialogGroup.trim() === g} aria-pressed={dialogGroup.trim() === g} title={g} onclick={() => (dialogGroup = dialogGroup.trim() === g ? '' : g)}>{g}</button>
              {/each}
            </div>
          {/if}
          <span class="lib-dialog-hint">Leave it empty to take the instance out of its group</span>
        </div>
      {:else if dialog.kind === 'group'}
        <label class="lib-field">
          <span>Group</span>
          <input
            class="setting-input"
            bind:value={dialogValue}
            maxlength="48"
            placeholder="No group"
            use:focusOnMount
            onkeydown={(e) => e.stopPropagation()}
          />
        </label>
        {#if knownGroups.length > 0}
          <div class="lib-group-picks">
            {#each knownGroups as g (g)}
              <button type="button" class="lib-chip" class:active={dialogValue.trim() === g} title={g} onclick={() => (dialogValue = g)}>
                <i class="fa-solid fa-folder"></i><span>{g}</span>
              </button>
            {/each}
          </div>
        {/if}
        <p class="lib-dialog-hint">Leave it empty to take "{dialog.inst.name}" out of its group.</p>
      {:else}
        <p class="lib-dialog-text">
          Delete <strong>{dialog.inst.name}</strong>? Its worlds, mods, resource packs, screenshots and settings are
          removed from disk. This can't be undone.
        </p>
      {/if}
      <div class="lib-dialog-actions">
        <button type="button" class="btn-sm" onclick={closeDialog} disabled={dialogBusy}>{t('common.cancel')}</button>
        <button
          type="submit"
          class="btn-sm {dialog.kind === 'delete' ? 'lib-btn-danger' : 'btn-primary'}"
          disabled={dialogBusy || (dialog.kind === 'rename' && !dialogValue.trim())}
        >
          {#if dialogBusy}<Spinner size={12} />{/if}
          {dialog.kind === 'delete' ? 'Delete instance' : 'Save'}
        </button>
      </div>
    </form>
  {/if}
</Modal>

<style>
  /* Press + keyboard ring on the library's controls; 32px hit height. */
  .btn-sm,
  .lib-chip,
  .lib-new,
  .lib-menu-item {
    min-height: 32px;
    transition-property: background-color, border-color, color, opacity, transform;
  }
  .btn-sm:active:not(:disabled),
  .lib-chip:active,
  .lib-new:active:not(:disabled),
  .lib-play:active:not(:disabled) {
    transform: scale(0.97);
  }
  .btn-sm:focus-visible,
  .lib-chip:focus-visible,
  .lib-new:focus-visible,
  .lib-play:focus-visible,
  .lib-menu-item:focus-visible,
  .lib-search-clear:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .btn-sm:active:not(:disabled),
    .lib-chip:active,
    .lib-new:active:not(:disabled),
    .lib-play:active:not(:disabled) {
      transform: none;
    }
  }
  /* Design pass: flat 16px panel rows, selected row tinted with an accent ring. */
  :global(.lib-card) { background: var(--bg-panel); border: 1px solid var(--line); border-radius: 16px; box-shadow: none; }
  :global(.lib-card.is-selected) { background: var(--bg-raised); border-color: var(--accent); box-shadow: none; }
  :global(.lib-grid.is-list .lib-card) { min-height: 72px; padding: 0 16px; align-items: center; }
  :global(.lib-grid.is-list) { gap: 8px; }
  :global(.lib-grid.is-list .lib-card-open) { padding: 0; gap: 12px; }
  :global(.lib-grid.is-list .lib-icon) { width: 36px; height: 36px; border-radius: 10px; }
  :global(.lib-grid.is-list .lib-text) { display: grid; grid-template-columns: auto auto 1fr; column-gap: 8px; row-gap: 4px; align-items: center; }
  :global(.lib-grid.is-list .lib-name) { grid-column: 1 / -1; flex: none; font-size: 14px; font-weight: 600; }
  :global(.lib-grid.is-list .lib-meta), :global(.lib-grid.is-list .lib-sub) { font-size: 12px; }
  :global(.lib-grid.is-list .lib-card-foot) { padding: 0; gap: 8px; }
  :global(.lib-grid.is-list .lib-play) { padding: 0 16px; font-size: 13px; }
  :global(.lib-play), :global(.lib-new) { height: 36px; border-radius: 10px; font-weight: 600; box-shadow: none; }
  :global(.lib-card.is-selected .lib-play:not(.is-stop)), :global(.lib-new) { background: var(--accent); color: var(--on-accent); border: 0; }
  :global(.lib-card:not(.is-selected) .lib-play:not(.is-stop)) { background: var(--bg-raised); color: var(--text); border: 0; }
  :global(.lib-chip), :global(.lib-more) { border-radius: 10px; background: var(--bg-panel); border: 1px solid var(--line-strong); box-shadow: none; }
  :global(.lib-icon) { background: var(--bg-raised); color: var(--text-muted); box-shadow: none; }
  :global(.lib-meta), :global(.lib-sub), :global(.lib-summary) { color: var(--text-dim); font-variant-numeric: tabular-nums; }
  :global(.lib-section-label), :global(.lib-section-head) { text-transform: none; letter-spacing: 0; font-size: 12px; font-weight: 500; color: var(--text-dim); }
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
  .lib-split { display: grid; grid-template-columns: minmax(0, 1fr) 320px; gap: 16px; align-items: start; }
  .lib-main { min-width: 0; }
  .lib-aside { display: flex; flex-direction: column; gap: 12px; position: sticky; top: 0; }
  .lib-aside-card { border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); padding: 16px; display: flex; flex-direction: column; gap: 8px; }
  .lib-aside-head { display: flex; align-items: center; gap: 12px; margin-bottom: 4px; }
  .lib-aside-icon img { width: 18px; height: 18px; display: block; }
  .lib-aside-name { min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .lib-aside-name strong { font-size: 14px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .lib-aside-name span { font-size: 12px; color: var(--text-dim); }
  .lib-aside-title { font-size: 13px; font-weight: 600; color: var(--text-muted); }
  .lib-aside-row { display: flex; justify-content: space-between; gap: 12px; height: 28px; align-items: center; font-size: 13px; font-variant-numeric: tabular-nums; }
  .lib-aside-row span:first-child { color: var(--text-dim); font-size: 12px; }
  .lib-aside-btn { height: 36px; padding: 0 12px; border-radius: 10px; border: 0; background: transparent; color: var(--text); font: 500 13px var(--font-body); text-align: left; cursor: pointer; }
  .lib-aside-btn:hover:not(:disabled) { background: var(--bg-item-hover); }
  .lib-aside-btn.is-danger { color: var(--red); }
  .lib-aside-btn:disabled { opacity: .5; cursor: default; }
  .lib-group-picks { display: flex; flex-wrap: wrap; gap: 8px; }
  .lib-group-chip { height: 32px; padding: 0 12px; border-radius: 999px; border: 1px solid var(--line-strong); background: transparent; color: var(--text-muted); font: 500 12px var(--font-body); cursor: pointer; }
  .lib-group-chip.active { background: var(--bg-raised); border-color: color-mix(in srgb, var(--text) 20%, transparent); color: var(--text); }
  @media (max-width: 1000px) { .lib-split { grid-template-columns: 1fr; } .lib-aside { display: none; } }
</style>
