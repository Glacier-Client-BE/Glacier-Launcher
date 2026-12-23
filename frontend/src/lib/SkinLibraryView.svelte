<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * Port of `Components/SkinLibraryPanel.razor` (172 lines) — the "Skin
   * Library" panel, reached from `currentView == "skinlibrary"`
   * (Home.razor:1003).
   *
   * This panel had **no counterpart at all** in the rewrite: no view, no
   * route, and no commands — even though `gl_integrations::skin_library` and
   * `::skins` were both fully ported. Those are now exposed as
   * `list_saved_skins` / `add_skin_from_file` / `add_skin_from_username` /
   * `delete_saved_skin` / `apply_skin`.
   */
  import { invoke, convertFileSrc } from '@tauri-apps/api/core'
  import { open } from '@tauri-apps/plugin-dialog'
  import PanelHeader from './components/PanelHeader.svelte'
  import type { LauncherSettings } from './settings'
  import { once, isBusy, busyKeys } from './ui/once'
  import { deferDelete } from './ui/undo'
  import CapePreview from './components/CapePreview.svelte'
  import SkinViewer from './components/SkinViewer.svelte'

  let {
    settings,
    onBack,
    onSaveSettings,
    onToast,
  }: {
    settings: LauncherSettings | null
    onBack?: () => void
    onSaveSettings?: (next: LauncherSettings) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  /** Port of `SkinLibraryService.SavedSkin`. */
  type SavedSkin = { name: string; path: string; url: string; slim: boolean }

  let skins = $state<SavedSkin[]>([])
  let username = $state('')
  let busy = $state(false)
  let loaded = $state(false)
  let loadError = $state('')
  /** The grid renders 100 skins at a time; "Show more" adds 100. */
  let skinLimit = $state(100)
  const skinsShown = $derived(skins.slice(0, skinLimit))

  /**
   * The crate fills `SavedSkin.url` for the remote case, but a library entry
   * is a local file. WebView2 blocks `file://`, so local previews go through
   * `convertFileSrc` — the same approach `BedrockScreenshotsView` uses.
   */
  function previewSrc(s: SavedSkin): string {
    if (s.url && /^https?:/i.test(s.url)) return s.url
    return s.path ? convertFileSrc(s.path) : ''
  }

  /** Stable generated cover colour from a name: one of 8 hues. */
  function coverTint(name: string): string {
    let h = 0
    for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0
    return `hsl(${(h % 8) * 45} 55% 55%)`
  }

  /** Port of `Reload`. */
  async function reload() {
    try {
      skins = await invoke<SavedSkin[]>('list_saved_skins')
      loadError = ''
    } catch (e) {
      loadError = String(e)
      onToast?.(String(e), 'error')
    } finally {
      loaded = true
    }
  }

  /**
   * Port of `AddFromFile`. The original calls
   * `LauncherUtilityService.PickFileAsync("Choose a skin PNG", …)`; the host
   * has to own the pick because WebView2 exposes no real path for a file
   * chosen inside the page.
   */
  async function addFromFile() {
    await once('skin-add-file', addFromFileInner)
  }
  async function addFromFileInner() {
    const path = await open({
      title: 'Choose a skin PNG',
      multiple: false,
      directory: false,
      filters: [
        { name: 'Minecraft skin (PNG)', extensions: ['png'] },
        { name: 'All files', extensions: ['*'] },
      ],
    })
    if (!path || typeof path !== 'string') return
    try {
      await invoke('add_skin_from_file', { sourcePath: path, slim: false })
      await reload()
      onToast?.(t('toast.skinAddedLibrary'), 'success')
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  }

  /** Port of `SaveCurrent`. */
  async function saveCurrent() {
    await once('skin-save-current', saveCurrentInner)
  }
  async function saveCurrentInner() {
    const name = settings?.JavaUsername ?? ''
    if (!name.trim()) {
      onToast?.(t('toast.signWithMicrosoftJavaFirstSave'), 'error')
      return
    }
    busy = true
    try {
      await invoke('add_skin_from_username', { username: name })
      await reload()
      onToast?.(t('toast.yourCurrentSkinWasSavedLibrary'), 'success')
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      busy = false
    }
  }

  /** Port of `AddFromUsername`. */
  async function addFromUsername() {
    await once('skin-add-user', addFromUsernameInner)
  }
  async function addFromUsernameInner() {
    if (!username.trim()) return
    busy = true
    try {
      await invoke('add_skin_from_username', { username })
      username = ''
      await reload()
      onToast?.(t('toast.skinSavedLibrary'), 'success')
    } catch (e) {
      onToast?.(String(e), 'error')
    } finally {
      busy = false
    }
  }

  /**
   * Port of `Apply`. The original optimistically writes
   * `LastAppliedSkinPath` / `SkinChangedTicks` before uploading (so the footer
   * re-renders immediately) and rolls both back if the upload fails; that
   * rollback is preserved here.
   *
   * The access token is NOT passed from here — `apply_skin` reads it from
   * settings in the backend, so it never reaches page script.
   */
  async function apply(s: SavedSkin, slim: boolean) {
    await once('skin-apply', () => applyInner(s, slim))
  }
  async function applyInner(s: SavedSkin, slim: boolean) {
    if (!settings?.JavaAccessToken) {
      onToast?.(t('toast.signWithMicrosoftJavaFirstApply'), 'error')
      return
    }
    busy = true
    const prevPath = settings.LastAppliedSkinPath
    const prevTicks = settings.SkinChangedTicks
    onSaveSettings?.({
      ...settings,
      LastAppliedSkinPath: s.path,
      // .NET ticks: 100ns units since 0001-01-01, which is 621355968000000000
      // ticks before the Unix epoch. Matching the original's `DateTime.UtcNow.Ticks`
      // keeps the value comparable with anything written by the old app.
      SkinChangedTicks: Date.now() * 10000 + 621355968000000000,
    })
    onToast?.(t('toast.applyingSkin'), 'info')

    try {
      await invoke('apply_skin', { path: s.path, slim })
      onToast?.(t('toast.appliedNameAsVariant', { name: s.name, variant: slim ? t('x.slim') : t('x.classic') }), 'success')
    } catch (e) {
      onSaveSettings?.({
        ...settings,
        LastAppliedSkinPath: prevPath,
        SkinChangedTicks: prevTicks,
      })
      onToast?.(String(e), 'error')
    } finally {
      busy = false
    }
  }

  /** Bedrock has no skin API: this writes a local skin pack the user then selects in the game. */
  async function applyBedrock(s: SavedSkin, slim: boolean) {
    await once('skin-apply-be', async () => {
      busy = true
      try {
        await invoke('apply_bedrock_skin', { pngPath: s.path, slim })
        onToast?.(`Skin pack installed. Open Minecraft Bedrock, go to Dressing Room and pick "Glacier Skin" (restart the game if it doesn't show).`, 'success')
      } catch (e) {
        onToast?.(String(e), 'error')
      } finally {
        busy = false
      }
    })
  }

  /** Port of `Delete`. Removing a library entry deletes its PNG, so confirm first. */
  function remove(s: SavedSkin) {
    if (isBusy('skin-del:' + s.path)) return
    if (!window.confirm(`Remove "${s.name}" from your skin library? Its PNG file is deleted.`)) return
    const idx = skins.findIndex((x) => x.path === s.path)
    // The PNG is only deleted after the Undo window closes; until then the card is just hidden.
    busyKeys.add('skin-del:' + s.path)
    const release = () => busyKeys.delete('skin-del:' + s.path)
    deferDelete({
      label: `Removed "${s.name}" from your skin library`,
      hide: () => {
        skins = skins.filter((x) => x.path !== s.path)
      },
      restore: () => {
        release()
        if (!skins.some((x) => x.path === s.path)) {
          const next = [...skins]
          next.splice(Math.min(Math.max(idx, 0), next.length), 0, s)
          skins = next
        }
      },
      commit: async () => {
        try {
          await invoke('delete_saved_skin', { path: s.path })
        } finally {
          release()
        }
      },
      onError: () => {
        void reload()
      },
    })
  }

  /** Port of `gl_integrations::models::CapeInfo`. `active` is the cape worn now. */
  type CapeInfo = { id: string; alias: string; url: string; active: boolean }
  let capes = $state<CapeInfo[]>([])
  let capeError = $state('')
  const activeCape = $derived(capes.find((c) => c.active) ?? null)
  const capeHint = $derived(activeCape ? `Wearing ${activeCape.alias}` : 'No cape')
  const hasJavaToken = $derived(!!settings?.JavaAccessToken)

  /** The backend returns an empty list (not an error) when there is no token or profile. */
  async function loadCapes() {
    try {
      capes = await invoke<CapeInfo[]>('get_capes')
      capeError = ''
    } catch (e) {
      capeError = String(e)
    }
  }

  async function setCape(c: CapeInfo) {
    await once('cape-set', async () => {
      try {
        await invoke('set_cape', { capeId: c.id })
        await loadCapes()
        onToast?.(`Cape set to ${c.alias}`, 'success')
      } catch (e) {
        onToast?.(String(e), 'error')
      }
    })
  }

  async function hideCape() {
    await once('cape-hide', async () => {
      try {
        await invoke('hide_cape')
        await loadCapes()
        onToast?.('Cape hidden', 'success')
      } catch (e) {
        onToast?.(String(e), 'error')
      }
    })
  }

  $effect(() => {
    if (hasJavaToken) void loadCapes()
  })

  let selPath = $state('')
  let slimPick = $state<boolean | null>(null)
  let selectedMode = $state<'2d' | '3d'>('2d')
  const sel = $derived(skins.find((x) => x.path === selPath) ?? skins[0] ?? null)
  const selSlim = $derived(slimPick ?? sel?.slim ?? false)
  function pickSkin(s: SavedSkin) {
    selPath = s.path
    slimPick = null
  }
  function setSelectedMode(m: string) {
    selectedMode = m as '2d' | '3d'
  }

  reload()
</script>

{#snippet ico(d: string)}
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={d} /></svg>
{/snippet}

<PanelHeader title={t('panel.skinLibrary')} subtitle="Java and Bedrock share one skin" {onBack}>
  {#snippet extraActions()}
    <button class="sk-btn" onclick={saveCurrent} disabled={busy || isBusy('skin-save-current')} onmousedown={(e) => e.stopPropagation()} data-tooltip={t('tt.saveYourAccountSCurrentSkin')}>
      {@render ico('M5 3h11l3 3v13a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM8 3v5h7V3M7 21v-7h10v7')} Save current
    </button>
  {/snippet}
</PanelHeader>

<div class="panel-body">
  {#if !loaded}
    <div class="sk-layout">
      <section class="sk-preview"><div class="sk-stage"></div></section>
      <aside class="sk-aside"><section class="sk-card"><div class="sk-grid">{#each Array(6) as _, i (i)}<div class="sk-tile is-skeleton"><div class="sk-thumb"></div></div>{/each}</div></section></aside>
    </div>
  {:else if loadError && skins.length === 0}
    <div class="empty-state">
      {@render ico('M12 4l9 16H3zM12 10v4M12 17.5v.5')}
      <span>Couldn't load your skin library.</span>
      <small>{loadError}</small>
      <button type="button" class="btn-sm" onclick={reload}>{t('common.retry')}</button>
    </div>
  {:else}
    <div class="sk-layout">
      <section class="sk-preview" aria-label="Skin preview">
        {#if sel}
          <div class="sk-stage">
            <span class="sk-name">{sel.name}</span>
            <SkinViewer
              username={sel.name}
              localSkinUrl={previewSrc(sel)}
              settings={settings ?? {} as LauncherSettings}
              onChange={() => {}}
              hidePills
              mode={selectedMode}
              onModeChange={setSelectedMode}
            />
            <span class="sk-caption">{sel.name} · {selSlim ? 'Slim' : 'Classic'}</span>
          </div>
          <div class="sk-bar">
            <div class="sk-model" role="radiogroup" aria-label="Render mode">
              <button type="button" role="radio" aria-checked={selectedMode === '2d'} class:on={selectedMode === '2d'} onclick={() => { slimPick = false; selectedMode = '2d' }}>2D</button>
              <button type="button" role="radio" aria-checked={selectedMode === '3d'} class:on={selectedMode === '3d'} onclick={() => { slimPick = false; selectedMode = '3d' }}>3D</button>
            </div>
            <div style="flex:1"></div>
            <div class="sk-model" role="radiogroup" aria-label="Model">
              <button type="button" role="radio" aria-checked={!selSlim} class:on={!selSlim} onclick={() => (slimPick = false)} onmousedown={(e) => e.stopPropagation()}>Classic</button>
              <button type="button" role="radio" aria-checked={selSlim} class:on={selSlim} onclick={() => (slimPick = true)} onmousedown={(e) => e.stopPropagation()}>Slim</button>
            </div>
            <div style="flex:1"></div>
            <button type="button" class="sk-btn" onclick={() => remove(sel)} onmousedown={(e) => e.stopPropagation()} aria-label={t('tt.removeFromLibrary')}>
              {@render ico('M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13')} Remove
            </button>
            <button
              type="button"
              class="sk-btn"
              onclick={() => applyBedrock(sel, selSlim)}
              disabled={busy || isBusy('skin-apply-be')}
              onmousedown={(e) => e.stopPropagation()}
              data-tooltip="Install as a Bedrock skin pack, then pick it in the game's Dressing Room"
            >Apply to Bedrock</button>
            <button
              type="button"
              class="sk-btn is-primary"
              onclick={() => apply(sel, selSlim)}
              disabled={busy || isBusy('skin-apply')}
              onmousedown={(e) => e.stopPropagation()}
              data-tooltip="Apply to your account as {selSlim ? 'slim (Alex)' : 'classic (Steve)'}"
            >Apply to Java</button>
          </div>
        {:else}
          <div class="sk-stage">
            {@render ico('M8 3l-5 3 2 4 2-1v11h10V9l2 1 2-4-5-3a3 3 0 0 1-6 0z')}
            <span class="sk-caption">{t('empty.noSavedSkinsYetAddPng')}</span>
            <small class="sk-hint">Save your current skin, add a username, or pick a PNG to start.</small>
          </div>
          <div class="sk-bar">
            <div class="sk-model" role="radiogroup" aria-label="Model">
              <button type="button" role="radio" aria-checked="true" class="on" disabled>Classic</button>
              <button type="button" role="radio" aria-checked="false" disabled>Slim</button>
            </div>
            <div style="flex:1"></div>
            <button type="button" class="sk-btn" disabled>Apply to Bedrock</button>
            <button type="button" class="sk-btn is-primary" disabled>Apply to Java</button>
          </div>
        {/if}
      </section>

      <aside class="sk-aside">
        <section class="sk-card">
          <div class="sk-card-head"><div class="sk-library-pill"><h2>Library</h2><span>{skins.length} saved skin{skins.length === 1 ? '' : 's'}</span></div></div>
          <div class="sk-add">
            <input
              class="sk-input"
              aria-label={t('ph.addByUsername')}
              placeholder={t('ph.addByUsername')}
              bind:value={username}
              onkeydown={(e) => {
                e.stopPropagation()
                if (e.key === 'Enter') addFromUsername()
              }}
              onmousedown={(e) => e.stopPropagation()}
            />
            <button class="sk-btn" onclick={addFromUsername} disabled={busy || isBusy('skin-add-user')} onmousedown={(e) => e.stopPropagation()} aria-label={t('tt.addByUsername')}>
              {@render ico('M15 19a6 6 0 0 0-12 0M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM19 8v6M22 11h-6')}
            </button>
          </div>
          <div class="sk-grid">
            {#each skinsShown as s (s.path)}
              {@const on = sel?.path === s.path}
              <button type="button" class="sk-tile" class:on aria-pressed={on} onclick={() => pickSkin(s)} onmousedown={(e) => e.stopPropagation()}>
                <span class="sk-thumb"><img src={previewSrc(s)} loading="lazy" decoding="async" alt="" /></span>
                <span class="sk-tile-name" title={s.name}>{s.name}</span>
              </button>
            {/each}
            <button type="button" class="sk-tile sk-upload" aria-label="Upload skin" onclick={addFromFile} disabled={isBusy('skin-add-file')} onmousedown={(e) => e.stopPropagation()}>
              {@render ico('M12 5v14M5 12h14')}
              Upload skin
            </button>
          </div>
          {#if skins.length > skinsShown.length}
            <button type="button" class="sk-btn sk-wide" onclick={() => (skinLimit += 100)}>Show more ({skins.length - skinsShown.length} left)</button>
          {/if}
        </section>

        <section class="sk-card">
          <div class="sk-card-head"><h2>Capes</h2><span>{capeHint}</span></div>
          {#if !hasJavaToken}
            <small class="sk-hint">Sign in with Microsoft (Java) to choose a cape.</small>
          {:else if capeError}
            <small class="sk-hint">Couldn't load capes. {capeError}</small>
          {:else}
            <div class="sk-grid">
              <button type="button" class="sk-tile" class:on={!activeCape} aria-pressed={!activeCape} disabled={!activeCape} onclick={hideCape} onmousedown={(e) => e.stopPropagation()}>
                <span class="sk-thumb sk-cape-none">None</span>
                <span class="sk-tile-name">No cape</span>
              </button>
              {#each capes as c (c.id)}
                <button type="button" class="sk-tile" class:on={c.active} aria-pressed={c.active} disabled={c.active} onclick={() => setCape(c)} onmousedown={(e) => e.stopPropagation()}>
                  <span class="sk-thumb"><CapePreview capeUrl={c.url} /></span>
                  <span class="sk-tile-name" title={c.alias}>{c.alias}</span>
                </button>
              {/each}
            </div>
            {#if capes.length === 0}
              <small class="sk-hint">Your account has no capes yet.</small>
            {/if}
          {/if}
        </section>
      </aside>
    </div>
  {/if}
</div>

<style>
  .sk-layout { display: grid; grid-template-columns: minmax(0, 1fr) 360px; gap: 20px; align-items: stretch; flex: 1; min-height: 0; }
  @media (max-width: 860px) { .sk-layout { grid-template-columns: minmax(0, 1fr); } }
  .sk-preview { display: flex; flex-direction: column; min-height: 420px; border-radius: 16px; overflow: hidden; background: var(--bg-inset, var(--bg-inset)); border: 1px solid var(--line-strong); }
  .sk-stage { flex: 1; min-height: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 16px; padding: 16px; color: var(--text-dim); }
  .sk-name { height: 32px; padding: 0 12px; display: flex; align-items: center; border-radius: 10px; background: var(--bg-raised); border: 1px solid var(--line-strong); font-size: 13px; font-weight: 600; color: var(--text); }
  .sk-caption { font-size: 12px; font-weight: 600; color: var(--text-muted); }

  /* skin-canvas fills 100% of its containing block */
  :global(.skin-canvas) {
    width: 100%;
    height: 100%;
    max-width: 256px;
    max-height: 256px;
    object-fit: contain;
    display: block;
  }

  .sk-hint { font-size: 12px; }
  .sk-bar { display: flex; align-items: center; gap: 8px; padding: 16px; background: var(--bg-panel); border-top: 1px solid var(--line-strong); flex-wrap: wrap; }
  .sk-model { display: flex; padding: 4px; gap: 2px; border-radius: 14px; background: var(--bg-inset, var(--bg-inset)); border: 1px solid var(--line-strong); }
  .sk-model button { height: 36px; padding: 0 14px; border: 0; border-radius: 10px; background: transparent; color: var(--text-muted); font: 600 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer; }
  .sk-model button.on { background: var(--accent); color: var(--on-accent); }
  .sk-btn { height: 36px; padding: 0 14px; display: inline-flex; align-items: center; justify-content: center; gap: 8px; border-radius: 10px; background: var(--bg-item); border: 1px solid color-mix(in srgb, var(--text) 10%, transparent); color: var(--text); font: 600 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer; }
  .sk-bar .sk-btn { height: 44px; padding: 0 16px; }
  .sk-bar .sk-btn.is-primary { padding: 0 16px; }
  .sk-btn:hover:not(:disabled) { background: var(--bg-raised); }
  .sk-btn:disabled { opacity: 0.5; cursor: default; }
  .sk-model button:disabled { cursor: default; }
  .sk-btn.is-primary { height: 44px; padding: 0 20px; border: 0; background: var(--accent); color: var(--on-accent); font-size: 14px; }
  .sk-btn.is-primary:hover:not(:disabled) { background: var(--accent-hover); }
  .sk-wide { width: 100%; }
  .sk-aside { display: flex; flex-direction: column; gap: 16px; min-width: 0; min-height: 0; }
  .sk-aside > .sk-card:first-child { flex: 1; min-height: 0; }
  .sk-card { display: flex; flex-direction: column; gap: 12px; padding: 16px; border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line-strong); }
  .sk-card-head { display: flex; align-items: baseline; gap: 8px; }
  .sk-library-pill { display: inline-flex; align-items: baseline; gap: 8px; padding: 4px 12px; border-radius: 999px; background: var(--bg-raised); border: 1px solid var(--line-strong); }
  .sk-library-pill h2 { margin: 0; font-size: 14px; font-weight: 600; }
  .sk-library-pill span { color: var(--text-dim); font-size: 12px; }
  .sk-card-head h2 { margin: 0; font-size: 16px; font-weight: 600; }
  .sk-card-head span { color: var(--text-dim); font-size: 12px; }
  .sk-add { display: flex; gap: 8px; }
  .sk-input { flex: 1; min-width: 0; height: 36px; padding: 0 12px; border-radius: 10px; background: var(--bg-inset, var(--bg-inset)); border: 1px solid var(--line-strong); color: var(--text); font: 500 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; outline: none; }
  .sk-input:focus { border-color: var(--accent); }
  .sk-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; justify-content: center; }
  .sk-tile { display: flex; flex-direction: column; gap: 8px; padding: 8px; border-radius: 12px; background: var(--bg-inset, var(--bg-inset)); border: 1px solid var(--line-strong); color: var(--text); font: 600 12px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; text-align: left; cursor: pointer; justify-self: center; }
  .sk-tile.on { background: var(--bg-raised); border-color: var(--accent); }
  .sk-thumb { height: 100px; border-radius: 10px; background: var(--bg-inset); display: flex; align-items: center; justify-content: center; overflow: hidden; }
  .sk-thumb img { width: 100%; height: 100%; object-fit: contain; image-rendering: pixelated; }
  .sk-tile-name { padding: 0 4px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sk-upload { min-height: 120px; align-items: center; justify-content: center; background: transparent; border: 1px dashed rgba(179, 192, 239, 0.35); color: var(--text-muted); }
  .sk-tile.is-skeleton .sk-thumb { background: var(--bg-item); }
  .sk-tile:disabled { cursor: default; }
  .sk-cape-none { font: 600 12px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; color: var(--text-dim); }
</style>
