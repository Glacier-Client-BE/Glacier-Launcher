<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'
  import { open as openDialog } from '@tauri-apps/plugin-dialog'
  import { dropZone } from './dropRoute'

  /**
   * The data packs of one Horizon world, drawn as setting rows like the rest
   * of the launcher's lists: add a .zip or a folder, remove one (it moves to
   * the world's datapacks/.trash), or drop packs onto the section.
   */
  type DataPack = {
    name: string
    path: string
    isFolder: boolean
    isDisabled: boolean
    sizeBytes: number
    modifiedAt: string
  }

  let {
    world,
    onToast = () => {},
  }: {
    /** The world whose data packs are shown; nothing is shown without one. */
    world: { name: string; path: string } | null
    onToast?: (message: string, kind?: string) => void
  } = $props()

  let packs = $state<DataPack[]>([])
  let packsError = $state('')
  let loaded = $state(false)
  let busy = $state('')

  function formatSize(bytes: number): string {
    if (bytes >= 1073741824) return `${(bytes / 1073741824).toFixed(1)} GB`
    if (bytes >= 1048576) return `${(bytes / 1048576).toFixed(1)} MB`
    return `${Math.max(1, Math.round(bytes / 1024))} KB`
  }

  async function loadPacks(path: string) {
    loaded = false
    try {
      packs = await invoke<DataPack[]>('horizon_datapacks_list', { world: path })
      packsError = ''
    } catch (e) {
      packs = []
      packsError = String(e)
    } finally {
      loaded = true
    }
  }

  $effect(() => {
    const path = world?.path
    if (path) void loadPacks(path)
    else packs = []
  })

  async function add(sources: string[]) {
    if (!world || busy || sources.length === 0) return
    busy = 'add'
    const added: string[] = []
    try {
      for (const source of sources) {
        added.push(await invoke<string>('horizon_datapack_add', { world: world.path, source }))
      }
      onToast(`Added ${added.join(', ')}. The game turns them on when ${world.name} opens.`, 'success')
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      busy = ''
      await loadPacks(world.path)
    }
  }

  async function pick(folder: boolean) {
    const picked = await openDialog(
      folder
        ? { title: 'Add data pack folder', multiple: false, directory: true }
        : { title: 'Add data pack', multiple: false, directory: false, filters: [{ name: 'Data pack', extensions: ['zip'] }] },
    )
    if (typeof picked === 'string' && picked) await add([picked])
  }

  async function remove(pack: DataPack) {
    if (!world || busy) return
    if (!window.confirm(`Remove ${pack.name} from ${world.name}? It moves to the world's datapacks/.trash folder.`)) return
    busy = pack.path
    try {
      await invoke<string>('horizon_datapack_remove', { world: world.path, name: pack.name })
      onToast(`Removed ${pack.name}`, 'info')
      await loadPacks(world.path)
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      busy = ''
    }
  }
</script>

{#if world}
  <div class="settings-section" data-drop="datapacks" use:dropZone={(paths) => void add(paths)}>
    <div class="dp-head">
      <div class="dp-title">
        <span class="panel-section-label">Data packs · {world.name}</span>
        <span class="setting-hint">A .zip or a folder. The game turns it on when this world opens. You can also drop packs here.</span>
      </div>
      <div class="setting-actions">
        <button type="button" class="btn-sm" disabled={busy !== ''} onclick={() => pick(false)}>
          <i class="fa-solid fa-file-zipper"></i> Zip…
        </button>
        <button type="button" class="btn-sm" disabled={busy !== ''} onclick={() => pick(true)}>
          <i class="fa-solid fa-folder-plus"></i> Folder…
        </button>
      </div>
    </div>
    {#each packs as pack (pack.path)}
      <div class="setting-row">
        <div class="setting-meta">
          <span class="setting-label">{pack.name}</span>
          <span class="setting-hint">
            {pack.isFolder ? 'Folder' : 'Zip'} · {formatSize(pack.sizeBytes)}{pack.isDisabled ? ' · turned off in the game' : ''}
          </span>
        </div>
        <button type="button" class="btn-sm" disabled={busy !== ''} onclick={() => remove(pack)} aria-label="Remove {pack.name}">
          <i class="fa-solid fa-trash"></i> Remove
        </button>
      </div>
    {/each}
    {#if packsError}
      <span class="setting-hint is-error"><i class="fa-solid fa-triangle-exclamation"></i> {packsError}</span>
    {:else if loaded && packs.length === 0}
      <span class="setting-hint">No data packs in this world yet.</span>
    {/if}
  </div>
{/if}

<style>
  .dp-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 16px 20px 14px; }
  .dp-title { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .dp-head .setting-actions { display: flex; gap: 8px; flex: none; }
  .settings-section .dp-title .panel-section-label { padding: 0; }
  .settings-section .dp-title .setting-hint { margin: 0; }
  .settings-section { border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); overflow: hidden; }
  .settings-section .panel-section-label { padding: 16px 20px 0; font-size: 14px; font-weight: 600; letter-spacing: 0; text-transform: none; color: var(--text); }
  .settings-section .setting-row { min-height: 56px; box-sizing: border-box; padding: 0 20px; gap: 12px; border: 0; border-top: 1px solid var(--line); border-radius: 0; background: transparent; }
  .settings-section .setting-label { font-size: 13px; font-weight: 600; color: var(--text); }
  .settings-section .setting-hint { font-size: 12px; color: var(--text-dim); margin-top: 2px; }
  .settings-section > .setting-hint { display: block; padding: 12px 20px; }
</style>
