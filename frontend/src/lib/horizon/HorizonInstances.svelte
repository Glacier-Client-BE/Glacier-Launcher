<script lang="ts">
  import { onMount } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { listen } from '@tauri-apps/api/event'
  import { dropZone } from './dropRoute'
  import { horizonSelection } from './selection.svelte'
  import Spinner from '../components/Spinner.svelte'
  import { open as openDialog, save, confirm as askConfirm } from '@tauri-apps/plugin-dialog'

  /**
   * Horizon instances: named game folders (`instances/<name>/`) beside the
   * Horizon folder, shown the way the Java Instances panel shows its own:
   * a toolbar and a grid of cards. Create, play, remove, export as `.mrpack`
   * or `.zip`, and import by dropping a file on the panel.
   */
  type Instance = {
    id: string
    name: string
    group: string
    icon: string
    playSeconds: number
    lastPlayedMs: number | null
    isDefault: boolean
    exists: boolean
    path: string
  }
  type ImportOutcome = { kind: string; name: string; message: string }

  let {
    onToast = () => {},
  }: {
    onToast?: (message: string, kind?: string) => void
  } = $props()

  let instances = $state<Instance[]>([])
  let defaultId = $state('horizon')
  let loaded = $state(false)
  let busy = $state(false)
  let importBusy = $state(false)
  let launchingId = $state('')
  let query = $state('')
  let creating = $state(false)
  let newName = $state('')
  let newGroup = $state('')
  let copyFrom = $state('')
  /** The card whose more-actions menu is open. */
  let menuId = $state('')

  /** The instance the Launch button starts; the default one when nothing is chosen. */
  const selectedId = $derived(horizonSelection.id || defaultId)
  const visible = $derived(
    instances.filter((i) => {
      const q = query.trim().toLowerCase()
      return !q || i.name.toLowerCase().includes(q) || i.group.toLowerCase().includes(q)
    }),
  )

  function playTime(seconds: number): string {
    if (seconds < 60) return '0 min'
    const h = Math.floor(seconds / 3600)
    const m = Math.floor((seconds % 3600) / 60)
    return h > 0 ? `${h} h ${m} min` : `${m} min`
  }

  function lastPlayed(ms: number | null): string {
    return ms ? new Date(ms).toLocaleDateString() : 'Never played'
  }

  async function refresh() {
    try {
      const res = await invoke<{ instances: Instance[]; defaultId: string }>('horizon_instances_list', { args: {} })
      instances = res.instances
      defaultId = res.defaultId
      if (horizonSelection.id && !instances.some((i) => i.id === horizonSelection.id)) {
        horizonSelection.id = res.defaultId
      }
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      loaded = true
    }
  }

  async function create() {
    const name = newName.trim()
    if (!name || busy) return
    busy = true
    try {
      const made = await invoke<Instance>('horizon_instance_create', {
        args: { name, group: newGroup.trim(), icon: '', copyFrom: copyFrom || null },
      })
      newName = ''
      newGroup = ''
      copyFrom = ''
      creating = false
      horizonSelection.id = made.id
      onToast(`Created instance ${made.name}`, 'success')
      await refresh()
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      busy = false
    }
  }

  async function remove(inst: Instance) {
    if (inst.isDefault || busy) return
    const ok = await askConfirm(
      `Remove the instance "${inst.name}"? Its folder is moved to instances/_deleted, not erased.`,
      { title: 'Remove instance', kind: 'warning' },
    )
    if (!ok) return
    busy = true
    try {
      await invoke('horizon_instance_delete', { args: { id: inst.id } })
      onToast(`Removed instance ${inst.name}`, 'success')
      await refresh()
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      busy = false
    }
  }

  async function exportInstance(inst: Instance, format: 'mrpack' | 'zip') {
    if (busy) return
    const dest = await save({
      defaultPath: `${inst.name}.${format}`,
      filters: [
        format === 'mrpack'
          ? { name: 'Modrinth modpack', extensions: ['mrpack'] }
          : { name: 'Zip archive', extensions: ['zip'] },
      ],
    })
    if (!dest) return
    busy = true
    try {
      const res = await invoke<{ path: string; files: number }>('horizon_instance_export', {
        args: { instance: inst.id, format, dest, worlds: [] },
      })
      onToast(`Exported ${res.files} files to ${res.path}`, 'success')
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      busy = false
    }
  }

  // Play can first fetch missing game files; say what it is doing.
  let launchStage = $state('')
  onMount(() => {
    const stop = listen<{ stage: string }>('horizon-progress', (e) => (launchStage = e.payload.stage))
    return () => void stop.then((off) => off())
  })

  async function play(inst: Instance) {
    if (launchingId) return
    horizonSelection.id = inst.id
    launchingId = inst.id
    launchStage = ''
    try {
      await invoke<number>('horizon_launch', { instance: inst.id })
      onToast(`${inst.name} is starting…`, 'success')
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      launchingId = ''
    }
  }

  async function importPath(path: string) {
    importBusy = true
    try {
      const out = await invoke<ImportOutcome>('horizon_import_path', {
        args: { path, instance: selectedId },
      })
      onToast(out.message, out.kind === 'unsupported' ? 'error' : 'success')
      if (out.kind === 'instance') await refresh()
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      importBusy = false
    }
  }

  async function pickImport() {
    const picked = await openDialog({
      title: 'Import an instance',
      multiple: false,
      directory: false,
      filters: [{ name: 'Modpack or game folder', extensions: ['mrpack', 'zip'] }],
    })
    if (typeof picked === 'string' && picked) await importPath(picked)
  }

  /** Files dropped on the panel: each one is imported or added to the selected instance. */
  function dropPaths(paths: string[]) {
    for (const path of paths) void importPath(path)
  }

  onMount(() => {
    void refresh()
  })
</script>

<div class="horizon-instances" data-drop="instances" use:dropZone={dropPaths}>
  <div class="hi-layout">
  <div class="hi-main">
  <div class="lib-toolbar">
    <label class="lib-search">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
      <input
        bind:value={query}
        placeholder="Search instances"
        aria-label="Search instances"
        onkeydown={(e) => e.stopPropagation()}
      />
      {#if query}
        <button type="button" class="lib-search-clear" aria-label="Clear search" data-tooltip="Clear search" onclick={() => (query = '')}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
        </button>
      {/if}
    </label>

    {#if loaded}
      <span class="hi-count">{visible.length} {visible.length === 1 ? 'instance' : 'instances'}</span>
    {/if}

    <button type="button" class="lib-chip" disabled={importBusy} onclick={pickImport}>
      {#if importBusy}<Spinner size={12} />{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m-5-5l5 5 5-5M4 20h16" /></svg>{/if}
      <span>{importBusy ? 'Importing…' : 'Import'}</span>
    </button>

  </div>

  <div class="panel-body lib-body">

    {#if !loaded}
      <p class="lib-summary">Loading instances…</p>
    {:else}
      <div class="lib-grid">
        {#each visible as inst (inst.id)}
          {@const selected = inst.id === selectedId}
          <article class="lib-card horizon-card" class:is-selected={selected}>
            <button
              type="button"
              class="horizon-card-open"
              onclick={() => (horizonSelection.id = inst.id)}
              aria-label={`Select ${inst.name}`}
              aria-pressed={selected}
            >
              <span class="horizon-title">
                <img class="horizon-edition" src="/images/clients/horizon.svg" alt="" />
                <span class="lib-name" title={inst.name}>{inst.name}</span>
              </span>
              <span class="horizon-meta">{inst.isDefault ? 'Default' : inst.group || 'No group'}{inst.exists ? '' : ' · Folder missing'}</span>
              <span class="horizon-meta horizon-time">{playTime(inst.playSeconds)} · {lastPlayed(inst.lastPlayedMs)}</span>
            </button>
            <div class="horizon-card-foot">
              <button
                type="button"
                class="horizon-play"
                class:is-primary={selected && inst.exists}
                disabled={!!launchingId || !inst.exists}
                onclick={() => play(inst)}
              >
                {#if launchingId === inst.id}
                  <Spinner size={12} /><span>Starting…</span>
                {:else}
                  <span>{inst.exists ? 'Play' : 'Unavailable'}</span>
                {/if}
              </button>
              <div class="horizon-more">
                <button
                  type="button"
                  class="horizon-more-btn"
                  aria-label="More actions"
                  title="More actions"
                  aria-expanded={menuId === inst.id}
                  onclick={() => (menuId = menuId === inst.id ? '' : inst.id)}
                >
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.75" /><circle cx="12" cy="12" r="1.75" /><circle cx="19" cy="12" r="1.75" /></svg>
                </button>
                {#if menuId === inst.id}
                  <div class="horizon-menu" role="menu">
                    <button type="button" role="menuitem" disabled={busy} onclick={() => { menuId = ''; void exportInstance(inst, 'mrpack') }}>Export as modpack</button>
                    <button type="button" role="menuitem" disabled={busy} onclick={() => { menuId = ''; void exportInstance(inst, 'zip') }}>Export as zip</button>
                    {#if !inst.isDefault}
                      <button type="button" role="menuitem" class="is-danger" disabled={busy} onclick={() => { menuId = ''; void remove(inst) }}>Remove</button>
                    {/if}
                  </div>
                {/if}
              </div>
            </div>
          </article>
        {/each}
      </div>
    {/if}
  </div>
  </div>
  <aside class="hi-aside">
    <section class="hi-new" aria-label="New instance">
      <strong>New instance</strong>
      <form
        class="horizon-create"
        onsubmit={(e) => {
          e.preventDefault()
          void create()
        }}
      >
        <input class="setting-input" placeholder="Instance name" aria-label="Instance name" bind:value={newName} maxlength="64" />
        <input class="setting-input" placeholder="Group (optional)" aria-label="Group" bind:value={newGroup} />
        <select class="setting-select" bind:value={copyFrom} aria-label="Start from">
          <option value="">Empty (options only)</option>
          {#each instances as inst (inst.id)}
            <option value={inst.id}>Copy of {inst.name}</option>
          {/each}
        </select>
        <button type="submit" class="vcs-btn" disabled={busy || !newName.trim()}>Create instance</button>
      </form>
    </section>
    <section class="hi-drop" aria-label="Add an instance">
      <strong>Add a shared instance</strong>
      <span>Drop a .mrpack or a game folder .zip here. A resource or shader pack goes into the selected instance.</span>
    </section>
    {#if launchingId && launchStage}
      <p class="horizon-hint" role="status">{launchStage}</p>
    {/if}
    <p class="horizon-hint">Each instance has its own worlds, options and packs.</p>
  </aside>
  </div>
</div>

<style>
  .hi-layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 304px;
    gap: 20px;
    padding: 20px 24px;
    align-items: start;
  }
  .hi-main {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .hi-aside {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .hi-new,
  .hi-drop {
    border-radius: 16px;
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .hi-new {
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  .hi-new strong {
    font-size: 15px;
  }
  .hi-drop {
    border: 1px dashed color-mix(in srgb, var(--text) 12%, transparent);
    gap: 4px;
  }
  .hi-drop strong {
    font-size: 13px;
  }
  .hi-drop span {
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-dim);
  }
  @media (max-width: 900px) {
    .hi-layout {
      grid-template-columns: minmax(0, 1fr);
    }
    .horizon-instances .lib-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .horizon-create {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .horizon-create .setting-input,
  .horizon-create .setting-select {
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
    height: 40px;
    border-radius: 10px;
    background: var(--bg-inset);
    border: 1px solid var(--line-strong);
  }
  .horizon-create .vcs-btn {
    /* .vcs-btn is `flex: 1 1 0`, which in this column squashes it flat. */
    flex: none;
    width: 100%;
    height: 36px;
    border-radius: 10px;
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font: 600 13px var(--font-body);
  }
  .horizon-instances .lib-toolbar {
    gap: 12px;
    align-items: center;
  }
  .horizon-instances .lib-search {
    flex: 1;
    height: 40px;
    padding: 0 12px;
    gap: 10px;
    border-radius: 10px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    box-sizing: border-box;
  }
  .hi-count {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .horizon-instances .lib-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  .horizon-card {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    font-weight: 400;
  }
  .horizon-card.is-selected {
    border-color: var(--accent);
  }
  .horizon-card-open {
    all: unset;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .horizon-title {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .horizon-edition {
    width: 18px;
    height: 18px;
    flex: none;
  }
  .horizon-card .lib-name {
    font-size: 15px;
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .horizon-meta {
    font-size: 12px;
    color: var(--text-dim);
  }
  .horizon-time {
    font-variant-numeric: tabular-nums;
  }
  .horizon-card-foot {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .horizon-play {
    height: 36px;
    padding: 0 16px;
    border-radius: 10px;
    border: 0;
    background: var(--bg-raised);
    color: var(--text);
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
  }
  .horizon-play.is-primary {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .horizon-play:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .horizon-more {
    position: relative;
    margin-left: auto;
  }
  .horizon-more-btn {
    width: 36px;
    height: 36px;
    border-radius: 10px;
    border: 0;
    background: transparent;
    color: var(--text-muted);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .horizon-menu {
    position: absolute;
    right: 0;
    bottom: calc(100% + 4px);
    z-index: 5;
    min-width: 180px;
    padding: 4px;
    display: flex;
    flex-direction: column;
    border-radius: 10px;
    background: var(--bg-raised);
    border: 1px solid var(--line-strong);
  }
  .horizon-menu button {
    height: 32px;
    padding: 0 12px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    font-size: 13px;
    font-weight: 400;
    text-align: left;
    cursor: pointer;
  }
  .horizon-menu button:hover {
    background: var(--bg-panel);
    color: var(--text);
  }
  .horizon-menu .is-danger {
    color: var(--danger-text);
  }
  .horizon-hint {
    font-size: 12px;
    line-height: 1.5;
    max-width: 70ch;
    color: var(--text-dim);
    margin: auto 0 0;
  }
</style>
