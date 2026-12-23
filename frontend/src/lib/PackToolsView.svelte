<script lang="ts">
  /**
   * Quick Actions > Pack tools: the tools PacksMC offers on its website, run on
   * a pack zip on this PC. Check finds what stops a pack loading, Shrink makes
   * it smaller without changing a pixel, Recolor turns every texture's hue, and
   * Compare shows one texture from up to five packs side by side.
   */
  import { convertFileSrc, invoke } from '@tauri-apps/api/core'
  import { open as openDialog } from '@tauri-apps/plugin-dialog'
  import PanelHeader from './components/PanelHeader.svelte'
  import Spinner from './components/Spinner.svelte'
  import { dropZone } from './horizon/dropRoute'
  import './horizon/horizon.css'

  let {
    onBack,
    onToast = () => {},
  }: {
    onBack?: () => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  type Section = 'check' | 'shrink' | 'recolor' | 'compare' | 'convert'
  type Convert = {
    path: string
    target: 'bedrock' | 'java'
    report: { converted: number; skipped: { what: string; count: number }[]; notes: string[] }
  }
  type Level = 'error' | 'warning' | 'info'
  type Report = {
    kind: 'java' | 'bedrock' | 'unknown'
    pack_format: number | null
    description: string
    icon_size: [number, number] | null
    textures: number
    files: number
    junk_files: number
    file_size: number
    issues: { level: Level; message: string }[]
  }
  type ToolOutput = { path: string; shrink: { before: number; after: number; files_dropped: number; pngs_smaller: number } | null; changed: number | null }

  const SECTIONS: { id: Section; label: string; icon: string }[] = [
    { id: 'check', label: 'Check', icon: 'fa-solid fa-circle-check' },
    { id: 'shrink', label: 'Shrink', icon: 'fa-solid fa-compress' },
    { id: 'recolor', label: 'Recolor', icon: 'fa-solid fa-palette' },
    { id: 'compare', label: 'Compare', icon: 'fa-solid fa-table-cells' },
    { id: 'convert', label: 'Convert', icon: 'fa-solid fa-right-left' },
  ]
  const MAX_COMPARE = 5

  let section = $state<Section>('check')
  let pack = $state('')
  let report = $state<Report | null>(null)
  let busy = $state('')
  let error = $state('')
  let shrunk = $state<ToolOutput | null>(null)
  let recolored = $state<ToolOutput | null>(null)
  let degrees = $state(120)
  let javaFormat = $state(97)
  let convertResult = $state<Convert | null>(null)

  // Compare
  let comparePacks = $state<string[]>([])
  let textures = $state<string[]>([])
  let textureFilter = $state('')
  let texture = $state('')
  let thumbs = $state<Record<string, string>>({})
  let loadingTextures = $state(false)

  const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p
  const packName = (p: string) => fileName(p).replace(/\.zip$/i, '')
  const parentOf = (p: string) => p.replace(/[\\/][^\\/]*$/, '')

  function formatSize(bytes: number): string {
    if (!bytes) return '0 B'
    const units = ['B', 'KB', 'MB', 'GB']
    let v = bytes
    let i = 0
    while (v >= 1024 && i < units.length - 1) {
      v /= 1024
      i++
    }
    return `${Math.round(v * 10) / 10} ${units[i]}`
  }

  const KIND_LABEL = { java: 'Java pack', bedrock: 'Bedrock pack', unknown: 'Unknown' } as const

  /** Problems first, then the good news. Shown in the same order the backend sorts them. */
  const LEVEL_ICON: Record<Level, string> = {
    error: 'fa-solid fa-circle-xmark',
    warning: 'fa-solid fa-triangle-exclamation',
    info: 'fa-solid fa-circle-info',
  }

  async function choosePack(paths: string[] | null = null) {
    let next = paths?.find((p) => /\.(zip|mcpack)$/i.test(p)) ?? null
    if (!next) {
      const picked = await openDialog({ multiple: false, directory: false, title: 'Choose a pack', filters: [{ name: 'Pack', extensions: ['zip', 'mcpack'] }] })
      if (typeof picked !== 'string') return
      next = picked
    }
    pack = next
    report = null
    shrunk = null
    recolored = null
    error = ''
    if (section === 'check') void runCheck()
  }

  async function runCheck() {
    if (!pack || busy) return
    busy = 'check'
    error = ''
    try {
      report = await invoke<Report>('pack_tools_check', { path: pack })
    } catch (e) {
      error = String(e)
      report = null
    } finally {
      busy = ''
    }
  }

  async function runShrink() {
    if (!pack || busy) return
    busy = 'shrink'
    error = ''
    try {
      shrunk = await invoke<ToolOutput>('pack_tools_shrink', { path: pack })
      onToast(`Shrunk to ${formatSize(shrunk.shrink?.after ?? 0)}`, 'success')
    } catch (e) {
      error = String(e)
    } finally {
      busy = ''
    }
  }

  async function runRecolor() {
    if (!pack || busy) return
    busy = 'recolor'
    error = ''
    try {
      recolored = await invoke<ToolOutput>('pack_tools_recolor', { path: pack, degrees: Number(degrees) })
      onToast(`Recoloured ${recolored.changed ?? 0} textures`, 'success')
    } catch (e) {
      error = String(e)
    } finally {
      busy = ''
    }
  }

  async function runConvert(target: 'bedrock' | 'java') {
    if (!pack || busy) return
    busy = `convert-${target}`
    error = ''
    convertResult = null
    try {
      const out = await invoke<{ path: string; report: Convert['report'] }>('pack_tools_convert', {
        path: pack,
        target,
        packFormat: target === 'java' ? Math.round(Number(javaFormat)) : null,
      })
      convertResult = { ...out, target }
      onToast(`Converted ${out.report.converted} files`, 'success')
    } catch (e) {
      error = String(e)
    } finally {
      busy = ''
    }
  }

  function showInFolder(path: string) {
    invoke('open_folder', { path: parentOf(path) }).catch((e) => onToast(String(e), 'error'))
  }

  async function addComparePack(paths: string[] | null = null) {
    if (comparePacks.length >= MAX_COMPARE) {
      onToast(`Compare up to ${MAX_COMPARE} packs at once.`, 'info')
      return
    }
    let next = paths?.find((p) => /\.zip$/i.test(p)) ?? null
    if (!next) {
      const picked = await openDialog({ multiple: false, directory: false, title: 'Add a pack to compare', filters: [{ name: 'Pack', extensions: ['zip'] }] })
      if (typeof picked !== 'string') return
      next = picked
    }
    if (comparePacks.includes(next)) return
    comparePacks = [...comparePacks, next]
    if (comparePacks.length === 1) await loadTextures(next)
  }

  function removeComparePack(p: string) {
    comparePacks = comparePacks.filter((x) => x !== p)
    if (comparePacks.length === 0) {
      textures = []
      texture = ''
    }
  }

  /** The textures of the first pack are what Compare lists; the others are looked up by name. */
  async function loadTextures(p: string) {
    loadingTextures = true
    try {
      textures = await invoke<string[]>('pack_tools_textures', { path: p })
      if (!textures.includes(texture)) texture = textures[0] ?? ''
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      loadingTextures = false
    }
  }

  /** Extracts the chosen texture from each compare pack into a picture file. */
  async function loadThumbs() {
    if (!texture) return
    const next: Record<string, string> = {}
    for (const p of comparePacks) {
      const key = `${p}::${texture}`
      try {
        const file = await invoke<string>('pack_tools_texture', { path: p, texture })
        next[key] = convertFileSrc(file)
      } catch {
        next[key] = ''
      }
    }
    thumbs = { ...thumbs, ...next }
  }

  function pickTexture(name: string) {
    texture = name
  }

  const shownTextures = $derived(
    textureFilter.trim()
      ? textures.filter((t) => t.toLowerCase().includes(textureFilter.trim().toLowerCase())).slice(0, 300)
      : textures.slice(0, 300),
  )

  // Changing the texture or the pack list refreshes the comparison.
  $effect(() => {
    void texture
    void comparePacks.length
    if (texture && comparePacks.length) void loadThumbs()
  })
</script>

{#snippet ico(name: string)}
<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  {#if name.includes('circle-check')}<circle cx="12" cy="12" r="9"/><path d="M9 12l2 2 4-4"/>
  {:else if name.includes('compress')}<path d="M4 14h6v6M20 10h-6V4M14 10l7-7M3 21l7-7"/>
  {:else if name.includes('palette')}<path d="M12 3a9 9 0 0 0 0 18c1.5 0 2-1 2-2s-.5-2 1-2h2a3 3 0 0 0 3-3c0-5-4-11-8-11z"/>
  {:else if name.includes('table-cells')}<path d="M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z"/>
  {:else if name.includes('right-left')}<path d="M4 8h13l-3-3M20 16H7l3 3"/>
  {:else if name.includes('circle-xmark')}<circle cx="12" cy="12" r="9"/><path d="M9 9l6 6M15 9l-6 6"/>
  {:else if name.includes('triangle-exclamation')}<path d="M12 4l9 16H3zM12 10v4M12 17h.01"/>
  {:else if name.includes('circle-info')}<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>
  {/if}
</svg>
{/snippet}


{#snippet headerActions()}
  <button type="button" class="pt-choose-btn" onclick={() => choosePack()} onmousedown={(e) => e.stopPropagation()} aria-label="Choose a pack">
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
    Choose a pack
  </button>
{/snippet}

<PanelHeader title="Pack tools" subtitle="Run on a pack zip on this PC" {onBack} extraActions={headerActions} />

<div class="settings-layout">
  <nav class="settings-nav-rail" aria-label="Pack tools">
    {#each SECTIONS as s (s.id)}
      <button
        type="button"
        class="settings-nav-btn {section === s.id ? 'active' : ''}"
        onclick={() => {
          section = s.id
          if (s.id === 'check' && pack && !report) void runCheck()
        }}
        onmousedown={(e) => e.stopPropagation()}
      >
        {@render ico(s.icon)} {s.label}
      </button>
    {/each}
  </nav>

  <div class="settings-content">
  <div class="panel-body horizon-view pt-body">
    {#if section !== 'compare'}
      <div class="pt-drop" data-drop="pack" use:dropZone={(paths) => choosePack(paths)}>
        {#if pack}
          <div class="pt-pack">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 3h8l4 4v14H6zM14 3v4h4"/></svg>
            <span class="pt-pack-name" title={pack}>{packName(pack)}</span>
            {#if report}<span class="pt-kind">{KIND_LABEL[report.kind]}</span>{/if}
            <button type="button" class="btn-sm" disabled={!!busy} onclick={() => choosePack()}>Change…</button>
          </div>
        {:else}
          <div class="empty-state pt-empty">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 3h8l4 4v14H6zM14 3v4h4"/></svg>
            <span>Drop a pack .zip here, or choose one</span>
            <button type="button" class="btn-sm" onclick={() => choosePack()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg> Choose a pack…</button>
          </div>
        {/if}
      </div>
    {/if}

    {#if error}
      <div class="cache-notice"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4l9 16H3zM12 10v4M12 17h.01"/></svg><span>{error}</span></div>
    {/if}

    {#if section === 'check'}
      {#if busy === 'check'}
        <div class="pt-loading"><Spinner size={18} /> Checking the pack…</div>
      {:else if report}
        <div class="pt-summary">
          <div class="pt-stat"><span class="pt-stat-k">Type</span><span class="pt-stat-v">{KIND_LABEL[report.kind]}</span></div>
          <div class="pt-stat"><span class="pt-stat-k">Format</span><span class="pt-stat-v">{report.pack_format ?? '—'}</span></div>
          <div class="pt-stat"><span class="pt-stat-k">Textures</span><span class="pt-stat-v">{report.textures}</span></div>
          <div class="pt-stat"><span class="pt-stat-k">Size</span><span class="pt-stat-v">{formatSize(report.file_size)}</span></div>
        </div>
        {#if report.description}<p class="pt-desc">{report.description}</p>{/if}

        <div class="pt-find-head">
          <span class="panel-section-label">Findings ({report.issues.length})</span>
          <div class="pt-rule"></div>
          <button type="button" class="btn-sm btn-primary" disabled={!!busy} onclick={() => runCheck()}>Run check again</button>
        </div>
        <div class="settings-section">
          {#each report.issues as issue, i (i)}
            <div class="setting-row pt-issue pt-{issue.level}">
              {@render ico(LEVEL_ICON[issue.level])}
              <span class="setting-label">{issue.message}</span>
              <span class="pt-tag">{issue.level}</span>
            </div>
          {/each}
        </div>
      {:else if !pack}
        <p class="pt-hint">Check tells you whether the game can load a pack, and what would make it heavy or broken.</p>
      {/if}
    {:else if section === 'shrink'}
      <div class="settings-section">
        <span class="panel-section-label">Shrink</span>
        <div class="setting-row">
          <div class="setting-meta">
            <span class="setting-label">Make the zip smaller</span>
            <span class="setting-hint">Drops junk files and re-compresses PNGs at the best level. No pixel changes, and a picture is only re-saved when that makes it smaller. Saved next to the pack as "(shrunk)".</span>
          </div>
          <div class="setting-actions">
            <button type="button" class="btn-sm" disabled={!pack || !!busy} onclick={runShrink}>
              {#if busy === 'shrink'}<Spinner size={12} />{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 14h6v6M20 10h-6V4M14 10l7-7M3 21l7-7"/></svg>{/if} Shrink
            </button>
          </div>
        </div>
        {#if shrunk?.shrink}
          {@const s = shrunk.shrink}
          {@const saved = s.before > 0 ? Math.round((1 - s.after / s.before) * 100) : 0}
          <div class="setting-row pt-result">
            <div class="setting-meta">
              <span class="setting-label">{formatSize(s.before)} → {formatSize(s.after)} <span class="pt-saved">−{saved}%</span></span>
              <span class="setting-hint truncate" title={shrunk.path}>{fileName(shrunk.path)} · {s.files_dropped} junk file(s) dropped · {s.pngs_smaller} picture(s) re-saved</span>
            </div>
            <div class="setting-actions">
              <button type="button" class="btn-sm" onclick={() => showInFolder(shrunk!.path)}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg> Show</button>
            </div>
          </div>
        {/if}
      </div>
    {:else if section === 'recolor'}
      <div class="settings-section">
        <span class="panel-section-label">Recolor</span>
        <div class="setting-row">
          <div class="setting-meta">
            <span class="setting-label">Hue turn: {degrees}°</span>
            <span class="setting-hint">Turns the colour of every texture around the colour wheel (alpha is kept). The pack's own picture is left alone. Saved next to the pack as "(recolored)".</span>
          </div>
          <div class="setting-actions">
            <input class="pt-range" type="range" min="-180" max="180" step="1" bind:value={degrees} aria-label="Hue turn in degrees" />
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-meta">
            <span class="setting-label">Make the recoloured copy</span>
            <span class="setting-hint">{pack ? packName(pack) : 'Choose a pack first.'}</span>
          </div>
          <div class="setting-actions">
            <button type="button" class="btn-sm" disabled={!pack || !!busy} onclick={runRecolor}>
              {#if busy === 'recolor'}<Spinner size={12} />{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 0 0 0 18c1.5 0 2-1 2-2s-.5-2 1-2h2a3 3 0 0 0 3-3c0-5-4-11-8-11z"/></svg>{/if} Recolor
            </button>
          </div>
        </div>
        {#if recolored}
          <div class="setting-row pt-result">
            <div class="setting-meta">
              <span class="setting-label">{recolored.changed ?? 0} textures turned {degrees}°</span>
              <span class="setting-hint truncate" title={recolored.path}>{fileName(recolored.path)}</span>
            </div>
            <div class="setting-actions">
              <button type="button" class="btn-sm" onclick={() => showInFolder(recolored!.path)}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg> Show</button>
            </div>
          </div>
        {/if}
      </div>
    {:else if section === 'convert'}
      <div class="settings-section">
        <span class="panel-section-label">Convert</span>
        <div class="setting-row">
          <div class="setting-meta">
            <span class="setting-label">Java to Bedrock</span>
            <span class="setting-hint">Makes a .mcpack with the textures, the picture and the block and item lists Bedrock needs. Saved next to the pack.</span>
          </div>
          <div class="setting-actions">
            <button type="button" class="btn-sm" disabled={!pack || !!busy} onclick={() => runConvert('bedrock')}>
              {#if busy === 'convert-bedrock'}<Spinner size={12} />{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 8h13l-3-3M20 16H7l3 3"/></svg>{/if} To Bedrock
            </button>
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-meta">
            <span class="setting-label">Bedrock to Java</span>
            <span class="setting-hint">Makes a .zip with the textures and the picture. The pack format is the Java version the pack targets: 97 is the newest on current packs.</span>
          </div>
          <div class="setting-actions">
            <label class="pt-format">
              <span>Format</span>
              <input class="pt-num" type="number" min="1" max="200" step="1" bind:value={javaFormat} aria-label="Java pack format" />
            </label>
            <button type="button" class="btn-sm" disabled={!pack || !!busy} onclick={() => runConvert('java')}>
              {#if busy === 'convert-java'}<Spinner size={12} />{:else}<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 8h13l-3-3M20 16H7l3 3"/></svg>{/if} To Java
            </button>
          </div>
        </div>
        {#if !pack}
          <div class="setting-row"><span class="setting-hint">Choose a pack first. Java packs are .zip files, Bedrock packs .mcpack.</span></div>
        {/if}
      </div>

      {#if convertResult}
        {@const r = convertResult.report}
        <div class="settings-section">
          <span class="panel-section-label">Result: {convertResult.target === 'bedrock' ? 'Bedrock pack' : 'Java pack'}</span>
          <div class="setting-row pt-result">
            <div class="setting-meta">
              <span class="setting-label">{r.converted} files converted</span>
              <span class="setting-hint truncate" title={convertResult.path}>{fileName(convertResult.path)}</span>
            </div>
            <div class="setting-actions">
              <button type="button" class="btn-sm" onclick={() => showInFolder(convertResult!.path)}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg> Show</button>
            </div>
          </div>
          {#each r.notes as note, i (i)}
            <div class="setting-row pt-issue pt-info"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/></svg><span class="setting-label">{note}</span></div>
          {/each}
          {#if r.skipped.length > 0}
            <span class="panel-section-label">Not converted</span>
            {#each r.skipped as s (s.what)}
              <div class="setting-row pt-issue pt-warning">
                <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4l9 16H3zM12 10v4M12 17h.01"/></svg>
                <span class="setting-label">{s.what}</span>
                <span class="pt-count">{s.count}</span>
              </div>
            {/each}
          {/if}
        </div>
      {/if}
    {:else}
      <div class="settings-section">
        <span class="panel-section-label">Packs to compare ({comparePacks.length}/{MAX_COMPARE})</span>
        <div class="pt-packs">
          {#each comparePacks as p (p)}
            <span class="pt-chip" title={p}>
              {packName(p)}
              <button type="button" class="pt-chip-x" aria-label="Remove {packName(p)}" onclick={() => removeComparePack(p)}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button>
            </span>
          {/each}
          {#if comparePacks.length < MAX_COMPARE}
            <button type="button" class="btn-sm" onclick={() => addComparePack()}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg> Add pack</button>
          {/if}
        </div>
      </div>

      {#if comparePacks.length === 0}
        <div class="empty-state pt-empty">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z"/></svg>
          <span>Add up to five packs to see the same texture from each</span>
          <small>Textures are listed from the first pack; the others are matched by name.</small>
        </div>
      {:else}
        <div class="pt-tex-head">
          <input class="pt-search" type="search" placeholder="Find a texture ({textures.length})" aria-label="Find a texture" bind:value={textureFilter} onkeydown={(e) => e.stopPropagation()} />
          {#if loadingTextures}<Spinner size={14} />{/if}
        </div>
        <div class="pt-tex-list" role="listbox" aria-label="Textures">
          {#each shownTextures as t (t)}
            <button type="button" class="pt-tex {texture === t ? 'active' : ''}" role="option" aria-selected={texture === t} onclick={() => pickTexture(t)} title={t}>
              {t.split('/').pop()?.replace(/\.png$/i, '')}
            </button>
          {/each}
        </div>
        {#if texture}
          <span class="panel-section-label">{texture.split('/').pop()}</span>
          <div class="pt-grid" style="--cols: {Math.min(comparePacks.length, MAX_COMPARE)}">
            {#each comparePacks as p (p)}
              {@const url = thumbs[`${p}::${texture}`]}
              <figure class="pt-cell">
                <div class="pt-img">
                  {#if url}
                    <img src={url} alt="" />
                  {:else if url === ''}
                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" role="img" aria-label="This pack has no such texture"><title>This pack has no such texture</title><circle cx="12" cy="12" r="9"/><path d="M5.6 5.6l12.8 12.8"/></svg>
                  {:else}
                    <Spinner size={16} />
                  {/if}
                </div>
                <figcaption title={p}>{packName(p)}</figcaption>
              </figure>
            {/each}
          </div>
        {/if}
      {/if}
    {/if}
  </div>
  </div>
</div>

<style>
  .pt-body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .pt-drop {
    border-radius: var(--r-md, 10px);
  }
  .pt-pack {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 60px;
    padding: 0 16px;
    box-sizing: border-box;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
  }
  .pt-pack > i {
    color: var(--text-dim);
  }
  .pt-body .pt-drop, .pt-body .pt-empty {
    border-radius: 16px;
  }
  .pt-stat {
    border-radius: 10px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  .pt-stat-v { font-variant-numeric: tabular-nums; color: var(--text); }
  .pt-stat-k, .pt-desc, .pt-hint, .pt-loading, .pt-format, .pt-tex, .pt-cell figcaption { color: var(--text-dim); }
  .pt-saved { color: #4ade80; }
  .pt-issue > i { color: var(--text-dim); }
  .pt-error > i { color: var(--danger-text); }
  .pt-warning > i { color: var(--warn-text); }
  .pt-info > i { color: var(--text-dim); }
  .pt-count { background: var(--bg-raised); color: var(--text-muted); font-variant-numeric: tabular-nums; }
  .pt-tex { background: var(--bg-raised); }
  .pt-tex:hover { color: var(--text); background: var(--bg-panel); }
  .pt-cell { min-width: 0; }
  .pt-img { border-radius: 10px; }
  .pt-pack-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .pt-empty {
    padding: 22px 14px;
    border-radius: var(--r-md, 10px);
    border: 1px dashed color-mix(in srgb, var(--text) 12%, transparent);
  }
  .pt-loading {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text-dim);
    font-size: 13px;
  }
  .pt-hint {
    color: var(--text-dim);
    font-size: 13px;
  }
  .pt-summary {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
  }
  .pt-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px 12px;
    border-radius: var(--r-sm, 8px);
    background: var(--bg-item);
  }
  .pt-stat-k {
    font-size: 11px;
    color: var(--text-dim);
  }
  .pt-stat-v {
    font-size: 15px;
    font-weight: 600;
  }
  .pt-desc {
    font-size: 13px;
    color: var(--text-dim);
    margin: 0;
  }
  .pt-issue {
    align-items: center;
  }
  .pt-issue > i {
    width: 16px;
    text-align: center;
    flex-shrink: 0;
  }
  .pt-error > i {
    color: #f87171;
  }
  .pt-warning > i {
    color: #fbbf24;
  }
  .pt-info > i {
    color: #60a5fa;
  }
  .pt-format {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .pt-num {
    width: 70px;
    height: 30px;
    padding: 0 8px;
    border-radius: var(--r-sm, 8px);
    border: 1px solid var(--line-strong);
    background: var(--bg-item);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
  .pt-count {
    margin-left: auto;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-dim);
    background: var(--line);
    border-radius: 8px;
    padding: 2px 8px;
  }
  .pt-result {
    border-top: 1px solid var(--line);
  }
  .pt-saved {
    color: #4ade80;
    font-weight: 600;
  }
  .pt-range {
    width: 220px;
    accent-color: var(--accent);
  }
  .pt-packs {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
    padding: 4px 0 2px;
  }
  .pt-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 4px 0 10px;
    border-radius: 999px;
    background: var(--bg-raised);
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 500;
    max-width: 220px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .pt-chip-x {
    width: 20px;
    height: 20px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: inherit;
    cursor: pointer;
    display: grid;
    place-items: center;
  }
  .pt-chip-x:hover {
    background: var(--bg-item-hover);
  }
  .pt-tex-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .pt-search {
    flex: 1;
    min-width: 0;
    height: 34px;
    padding: 0 12px;
    border-radius: var(--r-sm, 8px);
    border: 1px solid var(--line-strong);
    background: var(--bg-item);
    color: var(--text);
    font: inherit;
    font-size: 13px;
  }
  .pt-tex-list {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    max-height: 150px;
    overflow-y: auto;
    padding: 2px;
  }
  .pt-tex {
    height: 26px;
    padding: 0 9px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-item);
    color: var(--text-dim);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
    max-width: 180px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .pt-tex:hover {
    color: var(--text);
    background: var(--bg-item-hover);
  }
  .pt-tex.active {
    background: var(--accent-bg);
    color: var(--accent);
  }
  .pt-grid {
    display: grid;
    grid-template-columns: repeat(var(--cols, 1), minmax(0, 1fr));
    gap: 10px;
  }
  .pt-cell {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .pt-img {
    aspect-ratio: 1;
    display: grid;
    place-items: center;
    border-radius: var(--r-sm, 8px);
    background: var(--bg-raised);
    color: var(--text-dim);
    font-size: 18px;
  }
  .pt-img img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    /* Textures are pixel art: scale them up with hard edges. */
    image-rendering: pixelated;
  }
  .pt-cell figcaption {
    font-size: 12px;
    color: var(--text-dim);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .settings-layout { gap: 0; padding-block: 0; padding-right: 0; }
  .settings-nav-rail { width: 230px; flex: none; padding: 20px 12px; gap: 2px; border-right: 1px solid var(--line-strong); }
  .settings-nav-btn { height: 40px; gap: 12px; padding: 0 12px; border-radius: 10px; font-size: 14px; font-weight: 500; color: var(--text-dim); background: transparent; }
  .settings-nav-btn.active { background: color-mix(in srgb, var(--accent) 12%, var(--bg-panel)); color: var(--text); font-weight: 600; }
  .pt-body { padding: 20px 28px; gap: 16px; }
  .pt-choose-btn {
    height: 36px;
    padding: 0 16px;
    display: flex;
    align-items: center;
    gap: 8px;
    border-radius: 10px;
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
  }
  .pt-choose-btn:disabled { opacity: 0.5; cursor: default; }
  .pt-kind { flex: none; font-size: 12px; color: var(--text-dim); }
  .pt-pack { border-color: var(--line-strong); }
  .pt-summary { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 8px; }
  .pt-stat { display: flex; flex-direction: column; gap: 3px; padding: 12px 16px; border-radius: 10px; background: var(--bg-panel); border: 1px solid var(--line); }
  .pt-stat-v { font-size: 16px; font-weight: 600; }
  .pt-body .pt-issue .setting-label { font-size: 13px; line-height: 1.45; color: var(--text); }
  .pt-tag { text-transform: capitalize; }
  .pt-info .pt-tag { color: #b3c0ef; }
  .pt-info > :global(svg) { color: #b3c0ef; }
  .pt-stat-k { font-size: 11px; }
  .pt-desc { margin: 0; font-size: 13px; line-height: 1.5; }
  .pt-body .settings-section { border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); overflow: hidden; gap: 0; }
  .pt-body .settings-section > .setting-row { border: 0; border-bottom: 1px solid var(--line-strong); border-radius: 0; background: transparent; box-shadow: none; padding: 12px 16px; }
  .pt-body .settings-section > .panel-section-label { padding: 12px 16px 4px; }
  .pt-body .btn-sm { height: 32px; padding: 0 12px; border-radius: 9px; font-weight: 600; }
  .pt-body .panel-section-label { font-size: 11px; color: var(--text-dim); text-transform: none; letter-spacing: 0; }
  .pt-body .pt-pack .btn-sm { background: transparent; border: 1px solid var(--line-strong); color: var(--text-muted); }
  .pt-find-head { display: flex; align-items: center; gap: 12px; }
  .pt-rule { flex: 1; height: 1px; background: var(--line); }
  .pt-find-head .btn-primary { background: var(--accent); color: var(--on-accent); border: 0; }
  .pt-tag { flex: none; font-size: 11px; font-weight: 600; text-transform: none; color: var(--text-dim); }
  .pt-error .pt-tag { color: var(--danger-text); }
  .pt-warning .pt-tag { color: var(--warn-text); }
  .pt-issue > :global(svg) { width: 28px; height: 28px; flex: none; padding: 6px; box-sizing: border-box; border-radius: 9px; background: var(--bg-raised); }
  .pt-error > :global(svg) { color: var(--danger-text); }
  .pt-warning > :global(svg) { color: var(--warn-text); }
  .pt-pack > :global(svg) { width: 34px; height: 36px; padding: 10px; box-sizing: border-box; border-radius: 10px; background: color-mix(in srgb, var(--accent) 18%, transparent); color: var(--accent); }
</style>
