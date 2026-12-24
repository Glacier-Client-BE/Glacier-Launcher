<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { onMount, onDestroy } from 'svelte'
  import { convertFileSrc, invoke } from '@tauri-apps/api/core'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { open as openDialog } from '@tauri-apps/plugin-dialog'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import Toggle from './components/Toggle.svelte'
  import Spinner from './components/Spinner.svelte'
  import Modal from './components/Modal.svelte'
  import HorizonModsBrowser from './horizon/HorizonModsBrowser.svelte'
  import { dropZone, routeHorizonDrops } from './horizon/dropRoute'
  import { createHorizonRunState } from './horizon/runState.svelte'
  import './horizon/horizon.css'

  /**
   * Horizon's Mods panel, laid out like Java's Mods & Addons: a rail on the
   * left, the chosen section on the right. "Installed" lists the packs in
   * Horizon's game folder: content mods (`horizon-mods/`, switched on in
   * `horizon-mods.txt`), native mods (`horizon-native-mods/`) and shader
   * packs (`shaderpacks/`). The other entries browse Horizon's registry,
   * Modrinth and CurseForge.
   */
  let {
    onBack,
    onNavigate,
    onToast = () => {},
  }: {
    onBack?: () => void
    onNavigate?: (view: string) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  const run = createHorizonRunState()

  type BrowseKind = 'mod' | 'modpack' | 'resourcepack' | 'shader' | 'datapack'
  type Section = 'installed' | BrowseKind

  const BROWSE: { id: BrowseKind; label: string; icon: string }[] = [
    { id: 'mod', label: 'Mods', icon: '<path d="M10 3h4v3a2 2 0 1 0 4 0V3h3v7h-3a2 2 0 1 0 0 4h3v7h-7v-3a2 2 0 1 0-4 0v3H3v-7h3a2 2 0 1 0 0-4H3V3z" />' },
    { id: 'modpack', label: 'Modpacks', icon: '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9zM12 12l8-4.5M12 12v9M12 12L4 7.5" />' },
    { id: 'resourcepack', label: 'Resource packs', icon: '<rect x="3" y="4" width="18" height="16" rx="2" /><path d="M3 16l5-5 4 4 3-3 6 6" /><circle cx="9" cy="9" r="1.5" />' },
    { id: 'shader', label: 'Shaders', icon: '<circle cx="12" cy="12" r="4" /><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />' },
    { id: 'datapack', label: 'Data packs', icon: '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9zM12 12l8-4.5M12 12v9M12 12L4 7.5" />' },
  ]

  let section = $state<Section>('installed')

  type ContentKey = 'mod' | 'native' | 'resource' | 'shader'
  type ContentEntry = {
    id: string
    file_name: string
    path: string
    enabled: boolean | null
    title: string
    version: string
    page: string
    icon: string
  }

  const KIND_ICON: Record<ContentKey, string> = {
    mod: '<path d="M12 3l9 5v8l-9 5-9-5V8zM3 8l9 5 9-5M12 13v8" />',
    native: '<rect x="6" y="6" width="12" height="12" rx="1" /><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4" />',
    resource: '<rect x="3" y="4" width="18" height="16" rx="2" /><path d="M3 16l5-5 4 4 3-3 6 6" /><circle cx="9" cy="9" r="1.5" />',
    shader: '<circle cx="12" cy="12" r="4" /><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />',
  }
  /** Icons that failed to load fall back to the kind's symbol. */
  let brokenIcons = $state<Record<string, true>>({})

  function iconSrc(icon: string): string {
    return /^https:\/\//.test(icon) ? icon : convertFileSrc(icon)
  }

  const CONTENT_SECTIONS: { key: ContentKey; title: string; hint: string; extensions: string[] }[] = [
    {
      key: 'mod',
      title: 'Content mods',
      hint: 'Blocks, items, recipes and textures with no code. A switch applies when the game restarts or reloads.',
      extensions: ['hmod'],
    },
    {
      key: 'native',
      title: 'Native mods',
      hint: 'Rust mods compiled into the game. A switch applies when the game restarts.',
      extensions: ['hnmod'],
    },
    {
      key: 'resource',
      title: 'Resource packs',
      hint: 'Textures and sounds. The last one turned on wins where packs overlap.',
      extensions: ['zip'],
    },
    {
      key: 'shader',
      title: 'Shader packs',
      hint: 'Pick one in the game under Video Settings > Shaders.',
      extensions: ['hshader'],
    },
  ]

  let content = $state<Record<ContentKey, ContentEntry[]>>({ mod: [], native: [], resource: [], shader: [] })
  let contentError = $state<Record<ContentKey, string>>({ mod: '', native: '', resource: '', shader: '' })
  let contentBusy = $state<ContentKey | null>(null)
  const installedCount = $derived(content.mod.length + content.native.length + content.resource.length + content.shader.length)
  let filter = $state('')
  let removing = $state('')

  /** The rows of one section that match the search box. */
  function shown(key: ContentKey): ContentEntry[] {
    const q = filter.trim().toLowerCase()
    if (!q) return content[key]
    return content[key].filter((e) => `${e.title} ${e.id} ${e.file_name}`.toLowerCase().includes(q))
  }

  async function removeEntry(key: ContentKey, entry: ContentEntry) {
    if (removing !== entry.path) {
      // First click arms the button; the second removes.
      removing = entry.path
      setTimeout(() => {
        if (removing === entry.path) removing = ''
      }, 3000)
      return
    }
    removing = ''
    try {
      await invoke('horizon_content_remove', { kind: key, path: entry.path })
      onToast(`Removed ${entry.title}`, 'success')
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      await loadContent(key)
      if (key === 'native') void loadNative()
    }
  }

  type JavaModCheck = {
    name: string
    id: string
    verdict: 'works' | 'replaced' | 'no' | 'unknown'
    reason: string
    replacement: { id: string; name: string } | null
  }
  const VERDICT_TITLE: Record<JavaModCheck['verdict'], string> = {
    works: 'Works on Horizon',
    replaced: 'Has a Horizon port',
    no: "Doesn't load on Horizon by itself",
    unknown: 'Not sure',
  }
  let javaCheck = $state<JavaModCheck | null>(null)
  let checkingJava = $state(false)

  async function checkJavaMod() {
    if (checkingJava) return
    checkingJava = true
    try {
      const picked = await openDialog({
        title: 'Choose a Java mod',
        multiple: false,
        directory: false,
        filters: [{ name: 'Java mods', extensions: ['jar', 'disabled'] }],
      })
      if (typeof picked === 'string' && picked) {
        javaCheck = await invoke<JavaModCheck>('horizon_check_java_mod', { path: picked })
      }
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      checkingJava = false
    }
  }

  function openPage(url: string) {
    invoke('open_url', { url }).catch((e) => onToast(String(e), 'error'))
  }

  async function loadContent(key: ContentKey) {
    try {
      content[key] = await invoke<ContentEntry[]>('horizon_content_list', { kind: key })
      contentError[key] = ''
    } catch (e) {
      contentError[key] = String(e)
    }
  }

  function loadAllContent() {
    for (const s of CONTENT_SECTIONS) void loadContent(s.key)
    void loadNative()
  }

  async function importFiles(sectionDef: (typeof CONTENT_SECTIONS)[number], sources: string[]) {
    if (contentBusy || sources.length === 0) return
    contentBusy = sectionDef.key
    try {
      for (const source of sources) {
        const name = await invoke<string>('horizon_content_import', { kind: sectionDef.key, source })
        onToast(`Added ${name}`, 'success')
      }
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      contentBusy = null
      await loadContent(sectionDef.key)
      if (sectionDef.key === 'native') void loadNative()
    }
  }

  async function pickContent(sectionDef: (typeof CONTENT_SECTIONS)[number]) {
    const picked = await openDialog({
      title: `Add ${sectionDef.title.toLowerCase()}`,
      multiple: false,
      directory: false,
      filters: [{ name: sectionDef.title, extensions: sectionDef.extensions }],
    })
    if (typeof picked === 'string' && picked) await importFiles(sectionDef, [picked])
  }

  /** Dropped files go to a section when their type fits (a folder is passed on for the backend to check). */
  function dropFiles(sectionDef: (typeof CONTENT_SECTIONS)[number], paths: string[]) {
    const fits = paths.filter(
      (p) => sectionDef.extensions.some((ext) => p.toLowerCase().endsWith(`.${ext}`)) || !/\.[^\\/.]+$/.test(p),
    )
    if (fits.length === 0) {
      onToast(`Drop ${sectionDef.extensions.map((e) => `.${e}`).join(' or ')} files onto ${sectionDef.title.toLowerCase()}.`, 'error')
      return
    }
    void importFiles(sectionDef, fits)
  }

  async function setModSwitch(key: ContentKey, entry: ContentEntry, enabled: boolean) {
    if (!entry.id || contentBusy) return
    contentBusy = key
    const prev = entry.enabled
    // Optimistic: flip the switch now, put it back if the write fails.
    const setLocal = (v: boolean | null) => {
      content[key] = content[key].map((x) => (x.id === entry.id ? { ...x, enabled: v } : x))
    }
    setLocal(enabled)
    try {
      if (key === 'resource') await invoke('horizon_set_pack_switch', { name: entry.file_name, enabled })
      else await invoke('horizon_set_mod_switch', { id: entry.id, enabled })
      await loadContent(key)
    } catch (e) {
      setLocal(prev)
      onToast(String(e), 'error')
    } finally {
      contentBusy = null
    }
  }

  /** The native build the Horizon instance plays, and whether it matches the installed native mods. */
  type NativeStatus = {
    plays: string | null
    base: string | null
    builtMods: string[]
    installedMods: string[]
    state: 'none' | 'not-built' | 'needs-rebuild' | 'up-to-date'
    toolReady: boolean
  }
  let native = $state<NativeStatus | null>(null)
  let nativeBuilding = $state(false)
  let nativeConfirm = $state(false)
  let nativeLine = $state('')
  let nativeError = $state('')

  const NATIVE_BADGE: Record<NativeStatus['state'], string> = {
    none: '',
    'not-built': 'horizon.notBuilt',
    'needs-rebuild': 'horizon.needsRebuild',
    'up-to-date': 'horizon.upToDate',
  }

  async function loadNative() {
    try {
      native = await invoke<NativeStatus>('horizon_native_status')
    } catch (e) {
      nativeError = String(e)
    }
  }

  async function buildNative(allowMismatch = false) {
    if (nativeBuilding) return
    nativeConfirm = false
    nativeBuilding = true
    nativeError = ''
    nativeLine = 'Starting the native build'
    try {
      native = await invoke<NativeStatus>('horizon_native_build', { update: false, allowVersionMismatch: allowMismatch })
      onToast('Native mods built. Horizon plays the new build.', 'success')
    } catch (e) {
      nativeError = String(e)
      onToast(String(e), 'error')
    } finally {
      nativeBuilding = false
    }
  }

  async function openContentFolder(key: ContentKey) {
    try {
      const path = await invoke<string>('horizon_content_folder', { kind: key })
      await invoke('open_path', { path })
    } catch (e) {
      onToast(String(e), 'error')
    }
  }

  const unlisten: UnlistenFn[] = []
  onMount(() => {
    void run.start()
    void loadNative()
    listen<{ line: string }>('horizon-native-progress', (e) => {
      nativeLine = e.payload.line
    }).then((fn) => unlisten.push(fn))
    // Files dropped on the panel go to the section under the cursor (see
    // horizon/dropRoute.ts). Anything dropped elsewhere says where it can go.
    routeHorizonDrops((paths) => {
      if (paths.length > 0) onToast('Open Installed and drop files onto Content mods, Native mods, Resource packs or Shader packs.', 'info')
    })
      .then((fn) => unlisten.push(fn))
      .catch((e) => onToast(String(e), 'error'))
  })
  onDestroy(() => {
    run.destroy()
    unlisten.forEach((fn) => fn())
  })

  loadAllContent()
</script>

{#snippet headerActions()}
  <button
    type="button"
    class="panel-icon-btn"
    onclick={loadAllContent}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip={t('tt.refresh')}
    aria-label={t('tt.refresh')}
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" /></svg>
  </button>
{/snippet}

<PanelHeader subtitle="Horizon" title="Mods" {onBack} extraActions={headerActions} />

<SubTabs strip="horizon-content" active="mods" onNavigate={(k) => onNavigate?.(k)} />

<div class="settings-layout">
  <nav class="settings-nav-rail" aria-label="Horizon mod sections">
    <button
      type="button"
      class="settings-nav-btn {section === 'installed' ? 'active' : ''}"
      onclick={() => (section = 'installed')}
      onmousedown={(e) => e.stopPropagation()}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 14h18v5H3zM6 17h.01M3 14l3-8h12l3 8" /></svg> Installed
      <span class="settings-nav-btn-count">{installedCount}</span>
    </button>
    {#each BROWSE as entry (entry.id)}
      <button
        type="button"
        class="settings-nav-btn {section === entry.id ? 'active' : ''}"
        onclick={() => (section = entry.id)}
        onmousedown={(e) => e.stopPropagation()}
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html entry.icon}</svg> {entry.label}
      </button>
    {/each}
  </nav>

  <div class="settings-content">
    <div class="panel-body horizon-view">
      {#if section === 'installed'}
        <div class="hm-top">
        <div class="hm-search">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
          <input
            type="text"
            placeholder="Search {installedCount} installed"
            aria-label="Search installed packs"
            bind:value={filter}
            onkeydown={(e) => e.stopPropagation()}
          />
          {#if filter}
            <button type="button" class="hm-clear" aria-label="Clear search" onclick={() => (filter = '')}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
            </button>
          {/if}
        </div>
          <button type="button" class="btn-sm hm-check" onclick={checkJavaMod}>
            {checkingJava ? 'Checking…' : 'Check a Java mod'}
          </button>
        </div>
        {#if filter.trim() && CONTENT_SECTIONS.every((d) => shown(d.key).length === 0)}
          <div class="empty-state">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
            <span>Nothing installed matches "{filter.trim()}"</span>
          </div>
        {/if}
        {#each CONTENT_SECTIONS as def (def.key)}
          {#if !filter.trim() || shown(def.key).length > 0}
          <div class="settings-section" data-drop="content:{def.key}" use:dropZone={(paths) => dropFiles(def, paths)}>
            <span class="panel-section-label">{def.title} ({filter.trim() ? `${shown(def.key).length} of ${content[def.key].length}` : content[def.key].length})</span>
            {#if !filter.trim()}
            <div class="setting-row">
              <div class="setting-meta">
                <span class="setting-label">Add {def.title.toLowerCase()}</span>
                <span class="setting-hint">{def.hint} Drop .{def.extensions.join(', .')} files here to add them.</span>
              </div>
              <div class="setting-actions">
                <button type="button" class="btn-sm" disabled={contentBusy !== null} onclick={() => pickContent(def)}>
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg> Add…
                </button>
                <button type="button" class="btn-sm" onclick={() => openContentFolder(def.key)}>
                  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v1H3zM3 10h18l-2 9H5z" /></svg> {t('horizon.openFolder')}
                </button>
              </div>
            </div>
            {/if}
            {#if def.key === 'native' && native && native.state !== 'none' && !filter.trim()}
              <div class="setting-row">
                <div class="setting-meta">
                  <span class="setting-label">
                    {t('horizon.nativeBuild')}
                    <span class="hm-badge hm-badge-{native.state}">{t(NATIVE_BADGE[native.state])}</span>
                  </span>
                  <span class="setting-hint truncate" title={nativeBuilding ? nativeLine : (native.plays ?? '')}>
                    {#if nativeBuilding}
                      {nativeLine}
                    {:else if native.plays?.startsWith('native-')}
                      Plays {native.plays}{native.base ? `, built on ${native.base}` : ''}
                    {:else}
                      Native mods only work once they are built into the game.
                    {/if}
                  </span>
                </div>
                <div class="setting-actions">
                  {#if nativeBuilding}
                    <Spinner size={14} />
                  {:else if native.state !== 'up-to-date'}
                    <button type="button" class="btn-sm" disabled={run.running} onclick={() => (nativeConfirm = !nativeConfirm)}>
                      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 4l6 6-3 3-6-6zM11 7l-7 7 3 3 7-7" /></svg> {native.state === 'not-built' ? t('horizon.build') : t('horizon.rebuild')}
                    </button>
                  {:else}
                    <button type="button" class="btn-sm" disabled={run.running} onclick={() => (nativeConfirm = !nativeConfirm)}>
                      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" /></svg> {t('horizon.rebuild')}
                    </button>
                  {/if}
                </div>
              </div>
              {#if nativeConfirm}
                <div class="setting-row hm-warn">
                  <div class="setting-meta">
                    <span class="setting-label">Native mods run with full access to this PC</span>
                    <span class="setting-hint">
                      They aren't sandboxed. Build only mods you trust: {native.installedMods.join(', ')}.
                      {native.toolReady ? '' : "Glacier downloads Horizon's build tool first."} The first build downloads Rust and can take 20 to 30 minutes.
                    </span>
                  </div>
                  <div class="setting-actions">
                    <button type="button" class="btn-sm" onclick={() => (nativeConfirm = false)}>Cancel</button>
                    <button type="button" class="btn-sm hm-danger" onclick={() => buildNative()}>{t('horizon.trustBuild')}</button>
                  </div>
                </div>
              {/if}
              {#if nativeError}
                <div class="setting-row">
                  <span class="setting-hint is-error"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v5M12 18v.01" /></svg> {nativeError}</span>
                  {#if /other versions|different Horizon|mismatch/i.test(nativeError)}
                    <div class="setting-actions">
                      <button type="button" class="btn-sm" onclick={() => buildNative(true)}>{t('horizon.buildAnyway')}</button>
                    </div>
                  {/if}
                </div>
              {/if}
            {/if}
            {#each shown(def.key) as entry (entry.path)}
              <div class="setting-row hm-row">
                <div class="hm-icon">
                  {#if entry.icon && !brokenIcons[entry.icon]}
                    <img
                      src={iconSrc(entry.icon)}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      onerror={() => (brokenIcons[entry.icon] = true)}
                    />
                  {:else}
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html KIND_ICON[def.key]}</svg>
                  {/if}
                </div>
                <div class="setting-meta">
                  <span class="setting-label">
                    {entry.title}
                    {#if entry.version}<span class="hm-version">{entry.version}</span>{/if}
                  </span>
                  <span class="setting-hint truncate" title={entry.path}>{entry.file_name}</span>
                </div>
                <div class="hm-row-actions">
                  {#if entry.page}
                    <details class="cv-more" onmousedown={(e) => e.stopPropagation()} onclick={(e) => e.stopPropagation()}>
                      <summary aria-label="More actions" title="More actions"><svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.75" /><circle cx="12" cy="12" r="1.75" /><circle cx="19" cy="12" r="1.75" /></svg></summary>
                      <div class="cv-menu">
                        <button type="button" onclick={() => openPage(entry.page)}>Store page</button>
                      </div>
                    </details>
                  {/if}
                  <button
                    type="button"
                    class="panel-icon-btn {removing === entry.path ? 'hm-armed' : ''}"
                    disabled={run.running}
                    data-tooltip={removing === entry.path ? 'Click again to remove' : t('horizon.remove')}
                    aria-label={t('horizon.remove')}
                    onclick={() => removeEntry(def.key, entry)}
                  >
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html removing === entry.path ? '<path d="M5 12l5 5 9-10" />' : '<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" />'}</svg>
                  </button>
                </div>
                {#if def.key !== 'shader' && entry.id}
                  <span
                    role="presentation"
                    data-tooltip={run.running ? 'Close Horizon to change its mods' : undefined}
                    class:is-locked={run.running || contentBusy !== null}
                  >
                    <Toggle
                      on={!!entry.enabled}
                      onChanged={(v) => {
                        if (!run.running && contentBusy === null) void setModSwitch(def.key, entry, v)
                      }}
                    />
                  </span>
                {/if}
              </div>
            {/each}
            {#if contentError[def.key]}
              <span class="setting-hint is-error"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l10 18H2zM12 10v5M12 18v.01" /></svg> {contentError[def.key]}</span>
            {/if}
          </div>
          {/if}
        {/each}
      {:else}
        <HorizonModsBrowser kind={section} />
      {/if}
    </div>
  </div>
</div>

<Modal open={javaCheck !== null} title={javaCheck ? VERDICT_TITLE[javaCheck.verdict] : ''} onClose={() => (javaCheck = null)}>
  {#if javaCheck}
    <p class="hm-check-name">{javaCheck.name}{javaCheck.id ? ` (${javaCheck.id})` : ''}</p>
    <p class="hm-check-reason">{javaCheck.reason}</p>
    {#if javaCheck.replacement}
      <p class="hm-check-name">Port: {javaCheck.replacement.name} ({javaCheck.replacement.id})</p>
    {/if}
  {/if}
</Modal>

<style>
  .hm-top {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 16px;
  }
  .hm-top .hm-search {
    flex: 1;
    min-width: 0;
  }
  .horizon-view .hm-top .hm-search {
    margin-bottom: 0;
  }
  .hm-check {
    flex-shrink: 0;
    height: 36px;
  }
  .hm-check-name {
    margin: 0 0 8px;
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .hm-check-reason {
    margin: 0 0 12px;
    font-size: 13px;
    color: var(--text-muted);
  }
  .settings-layout { gap: 20px; padding: 16px 24px; }
  .settings-nav-rail { flex: 0 0 200px; gap: 4px; padding: 0; border: 0; align-self: flex-start; }
  .settings-nav-rail .settings-nav-btn { height: 40px; padding: 0 12px; gap: 8px; border-radius: 10px; font-size: 13px; font-weight: 500; color: var(--text-dim); background: transparent; align-items: center; }
  .settings-nav-rail .settings-nav-btn.active { background: var(--bg-raised); color: var(--text); font-weight: 600; }
  .settings-nav-rail .settings-nav-btn-count { margin-left: auto; font-size: 12px; color: var(--text-dim); background: transparent; padding: 0; font-variant-numeric: tabular-nums; }
  .horizon-view { padding: 0; display: flex; flex-direction: column; gap: 12px; }
  .horizon-view .settings-section + .settings-section { margin-top: 0; }
  .hm-icon {
    width: 40px;
    height: 40px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    border-radius: var(--r-sm, 8px);
    overflow: hidden;
    background: var(--bg-item);
    color: var(--text-dim, rgba(255, 255, 255, 0.5));
    font-size: 16px;
  }
  .hm-icon img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    /* Pack icons are pixel art: keep their pixels sharp. */
    image-rendering: pixelated;
  }
  .hm-search {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 14px;
    height: 40px;
    margin-bottom: 14px;
    border-radius: var(--r-md, 10px);
    background: var(--bg-item);
    border: 1px solid var(--line);
    color: var(--text-dim, rgba(255, 255, 255, 0.6));
  }
  .hm-search input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: none;
    color: var(--text);
    font: inherit;
  }
  .hm-clear {
    background: none;
    border: 0;
    color: inherit;
    cursor: pointer;
    padding: 4px;
  }
  .hm-version {
    margin-left: 8px;
    font-size: 11px;
    font-weight: 500;
    color: var(--text-dim, rgba(255, 255, 255, 0.55));
  }
  .hm-row-actions {
    display: flex;
    gap: 6px;
    opacity: 0;

  }
  .hm-row:hover .hm-row-actions,
  .hm-row:focus-within .hm-row-actions {
    opacity: 1;
  }
  .hm-armed {
    color: #f87171;
  }
  .hm-badge {
    display: inline-block;
    margin-left: 8px;
    padding: 1px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    background: var(--line-strong);
    color: var(--text-dim, rgba(255, 255, 255, 0.7));
  }
  .hm-badge-up-to-date {
    background: rgba(74, 222, 128, 0.14);
    color: #4ade80;
  }
  .hm-badge-not-built,
  .hm-badge-needs-rebuild {
    background: rgba(251, 191, 36, 0.14);
    color: #fbbf24;
  }
  .hm-warn .setting-label {
    color: #f87171;
  }
  .hm-danger {
    background: rgba(248, 113, 113, 0.16);
    color: #f87171;
  }
  .is-locked {
    opacity: 0.5;
    pointer-events: none;
  }

  /* Board: flat dark surfaces, sentence-case section labels, one list row height. */
  .horizon-view .panel-section-label {
    padding: 12px 16px 8px;
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0;
    text-transform: none;
    color: var(--text-dim);
  }
  .horizon-view .settings-section {
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .horizon-view .hm-row {
    height: 56px;
    box-sizing: border-box;
    padding: 0 16px;
    border-top: 1px solid var(--line);
  }
  .horizon-view .hm-row .setting-label {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }
  .horizon-view .hm-row .setting-hint {
    padding: 0;
    font-size: 12px;
    color: var(--text-dim);
  }
  .horizon-view .hm-row-actions {
    transition: none;
    opacity: 1;
    gap: 8px;
  }
  .horizon-view .hm-icon {
    width: 32px;
    height: 32px;
    border-radius: 10px;
    background: var(--bg-raised);
    color: var(--text-muted);
  }
  .horizon-view .hm-version,
  .horizon-view .hm-badge {
    font-variant-numeric: tabular-nums;
  }
  .horizon-view .hm-search {
    padding: 0 12px;
    background: var(--bg-panel);
    border-color: var(--line-strong);
    border-radius: 10px;
    margin-bottom: 16px;
  }
  .horizon-view .settings-section .setting-row {
    padding: 12px 16px;
  }
  .horizon-view .settings-section .setting-row:not(.hm-row) {
    border-top: 1px solid var(--line);
  }
  .horizon-view .hm-warn {
    background: var(--bg-raised);
  }
  .horizon-view .hm-badge {
    padding: 0 6px;
    font-size: 11px;
  }
  .horizon-view .hm-badge-up-to-date {
    background: transparent;
    color: var(--text-dim);
    padding: 0;
  }
  .horizon-view .hm-badge-not-built,
  .horizon-view .hm-badge-needs-rebuild {
    background: transparent;
    color: var(--warn-text);
    padding: 0;
  }
  .horizon-view .hm-danger {
    background: var(--bg-raised);
    color: var(--text);
  }
  .horizon-view .hm-armed {
    color: var(--danger-text);
  }

  .cv-more {
    position: relative;
    margin-left: auto;
  }
  .cv-more summary {
    list-style: none;
    width: 36px;
    height: 36px;
    border-radius: 10px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    cursor: pointer;
  }
  .cv-more summary::-webkit-details-marker {
    display: none;
  }
  .cv-more summary:hover {
    background: var(--bg-raised);
  }
  .cv-menu {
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
  .cv-menu button {
    height: 32px;
    padding: 0 12px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
    font: 400 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif;
    text-align: left;
    cursor: pointer;
  }
  .cv-menu button:hover:not(:disabled) {
    background: var(--bg-panel);
    color: var(--text);
  }
  .cv-menu button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
