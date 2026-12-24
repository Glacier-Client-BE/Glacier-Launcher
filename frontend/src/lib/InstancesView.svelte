<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * 1:1 port of the `bedrockinstances` panel in `Pages/Home.razor` plus its
   * code-behind `Pages/Home.BedrockInstances.cs` (92 lines).
   *
   * Everything here is transcribed from the original, including the
   * `.empty-state` blurb's inline styles, the inline (in-row) rename and
   * delete confirmations, and the fact that the bottom `.panel-tabs` strip
   * highlights `mcversions` rather than this panel.
   *
   * Scoped <style> block at the bottom only adds spacing-token rhythm, the
   * hover/disabled states and truncation. Every other class still lives in
   * app.css, so the scoped rules only touch the properties listed there.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { invokeCached } from './invokeCache'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import type { BedrockInstance } from './settings'

  let {
    onBack,
    onNavigate,
    onToast,
  }: {
    onBack?: () => void
    onNavigate?: (view: string, strip?: string) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  function toast(message: string, kind = 'info') {
    onToast?.(message, kind)
  }

  /** Port of `Models/VanillaVersion.cs`, for the per-instance version picker. */
  type VanillaVersion = {
    version: string
    update_id: string
    package_name: string
    channel: string
    size_bytes: number
    is_downloaded: boolean
  }

  // Legacy Bedrock versions are all "1.x.y.z"; the newer calendar-based
  // scheme (e.g. "26.1") uses a non-1 major, so those get a "v" prefix — a
  // transcription of `VanillaVersion.DisplayName`.
  function displayName(v: VanillaVersion): string {
    const baseName = v.version.startsWith('1.') ? v.version : `v${v.version}`
    return v.channel === 'Preview' ? `${baseName} Preview` : baseName
  }

  // TODO(UI polish feature 38 - drag-and-drop instance reordering): skipped —
  // no drag library (e.g. svelte-dnd-action) is a dependency in package.json,
  // and the spec says only attempt this if one is already present.
  let instances = $state<BedrockInstance[]>([])
  let instancesLoading = $state(true)
  let activeInstanceId = $state('')
  let mcVersionsList = $state<VanillaVersion[]>([])

  // `Home.BedrockInstances.cs` field-for-field.
  let isSwitchingBedrockInstance = $state(false)
  let renamingBedrockInstanceId = $state('')
  let renameBedrockInstanceValue = $state('')
  let confirmDeleteBedrockInstanceId = $state('')

  const downloadedMcVersions = $derived(mcVersionsList.filter((v) => v.is_downloaded))

  async function loadInstances() {
    try {
      instances = await invoke<BedrockInstance[]>('list_bedrock_instances')
      activeInstanceId = (await invoke<string | null>('active_bedrock_instance_id')) ?? ''
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      instancesLoading = false
    }
  }

  /**
   * `OpenBedrockInstances` ends with
   * `if (mcVersionsList.Count == 0) await LoadMcVersionsAsync();` — the
   * version picker below is populated from that same list.
   */
  async function loadMcVersions() {
    if (mcVersionsList.length > 0) return
    try {
      // Windows Update version list rarely changes; a 10-minute cache keeps
      // re-opening the instance picker instant.
      const versions = await invokeCached<Omit<VanillaVersion, 'is_downloaded'>[]>(
        'list_vanilla_bedrock_versions',
        undefined,
        10 * 60 * 1000,
      )
      const downloaded = new Set(await invoke<string[]>('installed_vanilla_bedrock_versions'))
      mcVersionsList = versions.map((v) => ({ ...v, is_downloaded: downloaded.has(v.version) }))
    } catch {
      // The picker degrades to just "Current version" when Windows Update is
      // unreachable; the original surfaces that error in the MC Versions panel.
      mcVersionsList = []
    }
  }

  /** Port of `SwitchBedrockInstance`. */
  async function switchBedrockInstance(id: string) {
    if (isSwitchingBedrockInstance) return
    if (id === activeInstanceId) return
    isSwitchingBedrockInstance = true
    try {
      // `switch_bedrock_instance` returns the original's warning string, not a
      // bool: empty means the data swap AND the game-version switch both
      // succeeded, non-empty means the data swap worked but the version didn't
      // (Home.BedrockInstances.cs:29-34).
      const warning = await invoke<string>('switch_bedrock_instance', { id })
      await loadInstances()
      const name = instances.find((i) => i.id === id)?.name ?? ''
      if (warning) toast(warning, 'warning')
      else toast(`Switched to '${name}'.`, 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      isSwitchingBedrockInstance = false
    }
  }

  /** Port of `NewBedrockInstance`. */
  async function newBedrockInstance() {
    try {
      const instance = await invoke<BedrockInstance>('create_bedrock_instance', {
        name: 'New Instance',
        versionTag: '',
      })
      await loadInstances()
      toast(
        `Created '${instance.name}'. Switch to it to start using its own worlds and packs.`,
        'info',
      )
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  let duplicatingId = $state('')

  async function duplicateBedrockInstance(source: BedrockInstance) {
    if (duplicatingId) return
    duplicatingId = source.id
    try {
      toast(`Duplicating '${source.name}'…`, 'info')
      const copy = await invoke<BedrockInstance>('duplicate_bedrock_instance', {
        id: source.id,
        name: `${source.name} (copy)`,
      })
      await loadInstances()
      toast(`Created '${copy.name}'.`, 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      duplicatingId = ''
    }
  }

  /** Port of `OnBedrockInstanceVersionChanged`. */
  async function onBedrockInstanceVersionChanged(id: string, versionTag: string) {
    try {
      await invoke('set_bedrock_instance_version', { id, versionTag })
      await loadInstances()
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  /** The theme accent as #rrggbb, for a colour input that has no colour saved.
   *  A colour input cannot take `var(--accent)`, and it shows black for an invalid value. */
  function themeAccentHex(): string {
    const probe = document.createElement('span')
    probe.style.color = 'var(--accent)'
    document.body.appendChild(probe)
    const rgb = getComputedStyle(probe).color
    probe.remove()
    const parts = rgb.match(/\d+(\.\d+)?/g)
    if (!parts || parts.length < 3) return '#7289da'
    return '#' + parts.slice(0, 3).map((n) => Math.round(Number(n)).toString(16).padStart(2, '0')).join('')
  }

  /** Feature 40: per-instance accent color, shown as a small dot on the card. */
  async function onBedrockInstanceAccentChanged(id: string, color: string) {
    try {
      await invoke('set_bedrock_instance_accent_color', { id, color: color || null })
      await loadInstances()
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  function beginRenameBedrockInstance(id: string, current: string) {
    renamingBedrockInstanceId = id
    renameBedrockInstanceValue = current
  }

  /** Port of `CommitRenameBedrockInstance`. */
  async function commitRenameBedrockInstance() {
    if (renameBedrockInstanceValue.trim()) {
      try {
        await invoke('rename_bedrock_instance', {
          id: renamingBedrockInstanceId,
          newName: renameBedrockInstanceValue,
        })
        await loadInstances()
      } catch (e) {
        toast(String(e), 'error')
      }
    }
    renamingBedrockInstanceId = ''
  }

  /** Per-card "More" menu — Backup is secondary to Rename/Delete, same
   *  overflow-avoidance reasoning applied to JavaInstancesView's cards. */
  let openCardMenuId = $state('')

  function toggleCardMenu(id: string) {
    openCardMenuId = openCardMenuId === id ? '' : id
  }

  function closeCardMenu() {
    openCardMenuId = ''
  }

  function confirmDeleteBedrockInstance(id: string) {
    confirmDeleteBedrockInstanceId = id
  }

  function cancelDeleteBedrockInstance() {
    confirmDeleteBedrockInstanceId = ''
  }

  /** Port of `DeleteBedrockInstance`. */
  async function deleteBedrockInstance(id: string) {
    try {
      const ok = await invoke<boolean>('delete_bedrock_instance', { id })
      confirmDeleteBedrockInstanceId = ''
      await loadInstances()
      toast(
        ok
          ? 'Instance deleted.'
          : "Can't delete the active instance — switch to another one first.",
        ok ? 'success' : 'error',
      )
    } catch (e) {
      confirmDeleteBedrockInstanceId = ''
      toast(String(e), 'error')
    }
  }

  let makingShortcut = false
  async function makeShortcut(instance: BedrockInstance) {
    if (makingShortcut) return
    makingShortcut = true
    try {
      await invoke('instance_shortcut_create', { edition: 'bedrock', id: instance.id, name: instance.name })
      toast('The shortcut is on your desktop.', 'success')
    } catch (e) {
      toast(String(e), 'error')
    } finally {
      makingShortcut = false
    }
  }

  /** Port of `BackupBedrockInstance`. */
  async function backupBedrockInstance(instance: BedrockInstance) {
    try {
      toast(`Backing up '${instance.name}'…`, 'info')
      await invoke<string>('create_bedrock_backup', {
        // The active instance's data is in the game folders (''), not its own.
        instanceDir: instance.id === activeInstanceId ? '' : instance.directory,
        label: instance.name,
      })
      toast('Instance backed up.', 'success')
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  loadInstances()
  loadMcVersions()
</script>

<svelte:window onclick={closeCardMenu} />

<PanelHeader title={t('panel.instances')} subtitle={instances.length > 0 ? `${instances.length} installed` : undefined} {onBack}>
  {#snippet extraActions()}
    <button
      type="button"
      class="in-new"
      onclick={newBedrockInstance}
      onmousedown={(e) => e.stopPropagation()}
      data-tooltip={t('tt.newInstance')}
      aria-label={t('tt.newInstance')}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>New instance
    </button>
  {/snippet}
</PanelHeader>

<SubTabs strip="versions-instances" active="instances" onNavigate={(k, s) => onNavigate?.(k, s)} />

<div class="panel-body in-body">
  {#if instancesLoading && instances.length === 0}
    <ListSkeleton rows={3} />
  {:else if instances.length === 0}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l9 5-9 5-9-5zM3 13l9 5 9-5"/></svg>
      <span>{t('empty.noInstancesYet')}</span>
      <small>{t('empty.createOneKeepSeparateWorldsPacks')}</small>
    </div>
  {:else}
    <p class="in-hint">
      Each instance keeps its own worlds, packs, and local settings. Switching copies the active
      instance's data out and the new one's data in, so give it a moment on large worlds. Pin a
      downloaded game version per instance in <button
        type="button"
        class="link-button"
        onclick={() => onNavigate?.('versions', 'versions-instances')}
        onmousedown={(e) => e.stopPropagation()}>{t('nav.mcversions')}</button
      >. Switching to that instance registers it too.
    </p>
    <div class="in-grid">
      {#each instances as inst (inst.id)}
        {@const isActive = inst.id === activeInstanceId}
        {@const accent = inst.accent_color || 'var(--accent)'}
        <article
          class="in-card {isActive ? 'is-active' : ''}"
          aria-label={inst.name}
          style="--instance-accent: {accent}"
        >
          <div class="in-top">
            <span class="in-badge" class:is-tinted={!!inst.accent_color && !isActive}>
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l9 5-9 5-9-5zM3 13l9 5 9-5"/></svg>
            </span>
            <div class="in-titles">
              {#if renamingBedrockInstanceId === inst.id}
                <input
                  class="setting-input instance-rename"
                  aria-label={t('tt.rename')}
                  value={renameBedrockInstanceValue}
                  oninput={(e) => (renameBedrockInstanceValue = e.currentTarget.value)}
                  onkeydown={(e) => { e.stopPropagation(); if (e.key === 'Enter') commitRenameBedrockInstance(); if (e.key === 'Escape') renamingBedrockInstanceId = '' }}
                />
              {:else}
                <button
                  type="button"
                  class="in-name-btn"
                  style:cursor={isActive ? 'default' : 'pointer'}
                  aria-label={isActive ? `${inst.name}, active` : `${inst.name}, switch`}
                  disabled={isSwitchingBedrockInstance}
                  onclick={() => switchBedrockInstance(inst.id)}
                  onmousedown={(e) => e.stopPropagation()}
                >
                  {#if isActive}
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="var(--accent)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M8 12l3 3 5-6"/></svg>
                  {:else}
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="var(--text-dim)" stroke-width="2" aria-hidden="true"><circle cx="12" cy="12" r="9"/></svg>
                  {/if}
                  <span class="in-name" title={inst.name}>{inst.name}</span>
                </button>
                <span class="in-sub">{duplicatingId === inst.id ? 'Duplicating…' : isActive ? 'Active instance' : 'Click name to switch'}</span>
              {/if}
            </div>
            {#if renamingBedrockInstanceId === inst.id}
              <button type="button" class="in-switch" onclick={commitRenameBedrockInstance} onmousedown={(e) => e.stopPropagation()}>Save name</button>
            {:else if !isActive}
              <button
                type="button"
                class="in-switch"
                aria-label={`Switch to ${inst.name}`}
                disabled={isSwitchingBedrockInstance}
                onclick={() => switchBedrockInstance(inst.id)}
                onmousedown={(e) => e.stopPropagation()}
              >
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 7h12l-3-3M17 17H5l3 3"/></svg>Switch
              </button>
            {/if}
            <div class="in-more-wrap">
              {#if confirmDeleteBedrockInstanceId === inst.id}
                <div class="in-confirm">
                  <button type="button" class="in-more is-danger" aria-label="Confirm delete" data-tooltip="Confirm delete" onclick={() => deleteBedrockInstance(inst.id)} onmousedown={(e) => e.stopPropagation()}>
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12l5 5 9-10"/></svg>
                  </button>
                  <button type="button" class="in-more" aria-label="Cancel" data-tooltip="Cancel" onclick={cancelDeleteBedrockInstance} onmousedown={(e) => e.stopPropagation()}>
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
                  </button>
                </div>
              {:else}
                <button
                  type="button"
                  class="in-more {openCardMenuId === inst.id ? 'is-open' : ''}"
                  aria-label="More actions"
                  aria-expanded={openCardMenuId === inst.id}
                  onclick={(e) => { e.stopPropagation(); toggleCardMenu(inst.id) }}
                  onmousedown={(e) => e.stopPropagation()}
                >
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="12" cy="5" r="1.75"/><circle cx="12" cy="12" r="1.75"/><circle cx="12" cy="19" r="1.75"/></svg>
                </button>
                {#if openCardMenuId === inst.id}
                  <div class="in-menu" role="menu">
                    <button type="button" role="menuitem" onclick={() => { closeCardMenu(); beginRenameBedrockInstance(inst.id, inst.name) }}>
                      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20h4L19 9l-4-4L4 16z"/></svg>Rename
                    </button>
                    <button type="button" role="menuitem" onclick={() => { closeCardMenu(); backupBedrockInstance(inst) }}>
                      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 8h3l2-3h6l2 3h3v11H4zM12 11a3 3 0 1 0 0 6 3 3 0 1 0 0-6z"/></svg>Back up
                    </button>
                    <button type="button" role="menuitem" onclick={() => { closeCardMenu(); makeShortcut(inst) }}>
                      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 4h18v12H3zM8 20h8M12 16v4"/></svg>Desktop shortcut
                    </button>
                    <button type="button" role="menuitem" disabled={duplicatingId !== ''} onclick={() => { closeCardMenu(); duplicateBedrockInstance(inst) }}>
                      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 9h11v11H9zM5 15H4V4h11v1"/></svg>Duplicate
                    </button>
                    {#if !isActive}
                      <button type="button" role="menuitem" class="is-danger" onclick={() => { closeCardMenu(); confirmDeleteBedrockInstance(inst.id) }}>
                        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/></svg>Delete
                      </button>
                    {/if}
                  </div>
                {/if}
              {/if}
            </div>
          </div>
          <div class="in-field">
            <select
              class="setting-select instance-version-select"
              value={inst.version_tag}
              onchange={(e) => onBedrockInstanceVersionChanged(inst.id, e.currentTarget.value)}
              aria-label={t('tt.gameVersionRegisterWhenSwitchingThis')}
              data-tooltip={t('tt.gameVersionRegisteredWhenYouSwitch')}
            >
              <option value="">{t('x.currentVersion')}</option>
              {#each downloadedMcVersions as v (v.version)}
                <option value={v.version}>{displayName(v)}</option>
              {/each}
            </select>
            <input
              type="color"
              class="instance-accent-input"
              value={inst.accent_color || themeAccentHex()}
              onchange={(e) => onBedrockInstanceAccentChanged(inst.id, e.currentTarget.value)}
              aria-label="Card colour"
              data-tooltip="Card colour"
            />
          </div>
        </article>
      {/each}
    </div>
  {/if}
</div>

<style>
  .in-body { padding: 16px 24px; display: flex; flex-direction: column; gap: 16px; }
  .in-hint { margin: 0; color: var(--text-dim); font-size: 13px; line-height: 1.5; }
  .in-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); align-content: start; gap: 16px; }
  .in-card { position: relative; display: flex; flex-direction: column; gap: 12px; box-sizing: border-box; padding: 16px; border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); }
  .in-card.is-active { background: var(--bg-raised); border-color: var(--accent); }
  .in-top { display: flex; align-items: center; gap: 12px; }
  .in-badge { width: 32px; height: 32px; flex: none; border-radius: 10px; background: var(--bg-raised); color: var(--text-muted); display: flex; align-items: center; justify-content: center; }
  .in-badge.is-tinted { background: color-mix(in srgb, var(--instance-accent) 18%, transparent); }
  .in-card.is-active .in-badge { background: var(--bg-inset); }
  .in-titles { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .in-name-btn { display: flex; align-items: center; gap: 8px; min-width: 0; padding: 0; border: 0; background: none; color: var(--text); font: 600 14px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; text-align: left; }
  .in-name-btn svg { flex: none; }
  .in-name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .in-sub { font-size: 12px; color: var(--text-dim); }
  .in-switch { height: 32px; padding: 0 12px; flex: none; display: flex; align-items: center; gap: 6px; border-radius: 10px; border: 1px solid var(--line-strong); background: transparent; color: var(--text-muted); font: 600 12px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer; }
  .in-switch:hover:not(:disabled) { background: var(--bg-item); color: var(--text); }
  .in-switch:disabled { cursor: default; opacity: .6; }
  .in-more-wrap { position: relative; flex: none; }
  .in-confirm { display: flex; gap: 4px; }
  .in-more { width: 32px; height: 32px; border-radius: 10px; border: 0; background: transparent; color: var(--text-muted); cursor: pointer; display: flex; align-items: center; justify-content: center; }
  .in-more:hover, .in-more.is-open { background: var(--bg-raised); color: var(--text); }
  .in-card.is-active .in-more:hover, .in-card.is-active .in-more.is-open { background: var(--bg-panel); }
  .in-more.is-danger { color: var(--danger-text); }
  .in-menu { position: absolute; right: 0; top: 36px; z-index: 5; width: 180px; padding: 4px; display: flex; flex-direction: column; gap: 2px; border-radius: 12px; background: var(--bg-panel); border: 1px solid var(--line-strong); }
  .in-menu button { height: 36px; padding: 0 8px; display: flex; align-items: center; gap: 8px; border-radius: 8px; border: 0; background: transparent; color: var(--text-muted); font: 500 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; text-align: left; cursor: pointer; }
  .in-menu button:hover { background: var(--bg-raised); color: var(--text); }
  .in-menu button.is-danger { color: var(--danger-text); }
  .in-field { display: flex; align-items: center; gap: 8px; }
  .in-field .instance-version-select { flex: 1; min-width: 0; height: 36px; padding: 0 12px; border-radius: 10px; background: var(--bg-inset); border: 1px solid var(--line-strong); color: var(--text); font: 500 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; }
  .in-field .instance-accent-input { width: 28px; height: 28px; flex: none; padding: 0; border-radius: 50%; border: 1px solid var(--line-strong); background: none; overflow: hidden; cursor: pointer; }
  .in-field .instance-accent-input::-webkit-color-swatch-wrapper { padding: 0; }
  .in-field .instance-accent-input::-webkit-color-swatch { border: 0; border-radius: 50%; }
  .in-field .instance-accent-input::-moz-color-swatch { border: 0; border-radius: 50%; }
  .instance-rename { width: 100%; box-sizing: border-box; height: 32px; }
  .in-new { height: 36px; padding: 0 16px; display: flex; align-items: center; gap: 8px; border-radius: 10px; border: 0; background: var(--accent); color: var(--on-accent); font: 600 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer; }
  .in-new:hover { background: color-mix(in srgb, var(--accent) 88%, white); }
  @media (max-width: 900px) { .in-grid { grid-template-columns: minmax(0, 1fr); } }
</style>
