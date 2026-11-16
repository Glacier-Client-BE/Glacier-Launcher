<script lang="ts">
  /**
   * Mod-loader picker for one Java instance: five tiles (Vanilla, Fabric,
   * Quilt, Forge, NeoForge), each showing whether it exists for the
   * instance's Minecraft version, with a real install behind every tile
   * (`install_loader`) and live progress for the slow Forge/NeoForge
   * installers. Shared by the instance page and the Mods panel so both
   * always agree on what an instance runs.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { onDestroy, onMount, untrack } from 'svelte'
  import type { JavaInstance } from '../settings'
  import { LOADERS, describeInstance, type LoaderId } from '../javaInstances'

  let {
    instance,
    onChanged,
    onToast,
  }: {
    instance: JavaInstance
    /** Called after the instance's loader changed, so the owner can reload it. */
    onChanged?: () => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  const info = $derived(describeInstance(instance))

  /** Loader versions available for this instance's game version. `null`
   *  while loading, `[]` when the loader doesn't support that version. */
  let available = $state<Record<string, string[] | null>>({})
  let installing = $state<LoaderId | ''>('')
  let status = $state('')
  let pickedVersion = $state('')

  async function loadAvailability(mc: string) {
    available = {}
    if (!mc) return
    await Promise.all(
      LOADERS.filter((l) => l.id !== 'vanilla').map(async (l) => {
        let versions: string[] = []
        try {
          versions = await invoke<string[]>('list_loader_versions', { loader: l.id, mcVersion: mc })
        } catch {
          versions = []
        }
        // A slow response for a version the user has since moved off must
        // not overwrite the newer answer.
        if (untrack(() => info.mc) === mc) available = { ...available, [l.id]: versions }
      }),
    )
  }

  $effect(() => {
    const mc = info.mc
    untrack(() => {
      pickedVersion = ''
      void loadAvailability(mc)
    })
  })

  let unlisten: UnlistenFn | undefined
  let disposed = false
  onMount(() => {
    listen<{ instance_id: string; message: string }>('loader-install-progress', (e) => {
      if (e.payload.instance_id === instance.id) status = e.payload.message
    }).then((fn) => {
      if (disposed) fn()
      else unlisten = fn
    })
  })
  onDestroy(() => {
    disposed = true
    unlisten?.()
  })

  async function choose(loader: LoaderId, version: string | null = null) {
    if (installing) return
    if (loader === info.loader && (!version || version === info.loaderVersion)) return
    installing = loader
    status = loader === 'vanilla' ? '' : loader === 'forge' || loader === 'neoforge' ? 'Starting installer…' : 'Installing…'
    try {
      await invoke('install_loader', { instanceId: instance.id, loader, version })
      onToast?.(
        loader === 'vanilla' ? 'Switched to vanilla.' : `${LOADERS.find((l) => l.id === loader)?.label} installed.`,
        'success',
      )
      onChanged?.()
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      installing = ''
      status = ''
    }
  }

  const currentVersions = $derived(info.loader === 'vanilla' ? [] : (available[info.loader] ?? []))
</script>

<div class="loader-picker">
  {#if !info.mc}
    <p class="loader-picker-note">
      <i class="fa-solid fa-circle-info"></i> Pick a Minecraft version first — loaders are built per game version.
    </p>
  {/if}
  <div class="loader-tiles">
    {#each LOADERS as l (l.id)}
      {@const versions = l.id === 'vanilla' ? ['-'] : available[l.id]}
      {@const unsupported = l.id !== 'vanilla' && Array.isArray(versions) && versions.length === 0}
      {@const active = info.loader === l.id}
      <button
        type="button"
        class="loader-tile loader-{l.id}"
        class:active
        class:busy={installing === l.id}
        disabled={!!installing || !info.mc || unsupported || (l.id !== 'vanilla' && versions == null)}
        aria-pressed={active}
        onclick={() => choose(l.id)}
        data-tooltip={unsupported ? `No ${l.label} build for Minecraft ${info.mc}` : l.blurb}
      >
        <span class="loader-tile-icon">
          {#if installing === l.id}
            <i class="fa-solid fa-spinner fa-spin"></i>
          {:else}
            <img src={l.img} alt="" />
          {/if}
        </span>
        <span class="loader-tile-name">{l.label}</span>
        <span class="loader-tile-sub">
          {#if active}
            {l.id === 'vanilla' ? 'In use' : info.loaderVersion || 'In use'}
          {:else if installing === l.id}
            Installing
          {:else if unsupported}
            Not available
          {:else if l.id !== 'vanilla' && versions == null && info.mc}
            Checking…
          {:else}
            {l.id === 'vanilla' ? 'No mods' : 'Install'}
          {/if}
        </span>
      </button>
    {/each}
  </div>

  {#if installing && status}
    <p class="loader-picker-note is-progress"><i class="fa-solid fa-spinner fa-spin"></i> {status}</p>
  {/if}

  {#if info.loader !== 'vanilla' && currentVersions.length > 1 && !installing}
    <label class="loader-version-row">
      <span>{LOADERS.find((l) => l.id === info.loader)?.label} version</span>
      <select
        class="setting-select"
        value={pickedVersion || info.loaderVersion || currentVersions[0]}
        onchange={(e) => {
          pickedVersion = e.currentTarget.value
          void choose(info.loader, pickedVersion)
        }}
      >
        {#if info.loaderVersion && !currentVersions.includes(info.loaderVersion)}
          <option value={info.loaderVersion}>{info.loaderVersion}</option>
        {/if}
        {#each currentVersions.slice(0, 40) as v (v)}
          <option value={v}>{v}</option>
        {/each}
      </select>
    </label>
  {/if}
</div>
