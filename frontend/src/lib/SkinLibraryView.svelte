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
  import SkinFront from './components/SkinFront.svelte'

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
  type SavedSkin = { name: string; path: string; slim: boolean; changed: number }

  let skins = $state<SavedSkin[]>([])
  let username = $state('')
  let busy = $state(false)
  let loaded = $state(false)
  let loadError = $state('')
  /** The grid renders 100 skins at a time; "Show more" adds 100. */
  let skinLimit = $state(100)
  const skinsShown = $derived(skins.slice(0, skinLimit))

  /**
   * A library entry is a local file and WebView2 blocks `file://`, so it goes
   * through `convertFileSrc`. `changed` busts the cache when the file changes.
   */
  function previewSrc(s: SavedSkin): string {
    return s.path ? `${convertFileSrc(s.path)}?t=${s.changed ?? 0}` : ''
  }

  /** File stems of slim skins end in ".slim"; that is not part of the name. */
  function displayName(s: SavedSkin): string {
    return s.name.replace(/\.slim$/i, '') || s.name
  }

  // A PNG dropped on the window is added by the shell, which gets its path.
  $effect(() => {
    const onChange = () => void reload()
    window.addEventListener('skin-library-changed', onChange)
    return () => window.removeEventListener('skin-library-changed', onChange)
  })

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
      onToast?.(t('toast.appliedNameAsVariant', { name: displayName(s), variant: slim ? t('x.slim') : t('x.classic') }), 'success')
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
    if (!window.confirm(`Remove "${displayName(s)}" from your skin library? Its PNG file is deleted.`)) return
    const idx = skins.findIndex((x) => x.path === s.path)
    // The PNG is only deleted after the Undo window closes; until then the card is just hidden.
    busyKeys.add('skin-del:' + s.path)
    const release = () => busyKeys.delete('skin-del:' + s.path)
    deferDelete({
      label: `Removed "${displayName(s)}" from your skin library`,
      hide: () => {
        skins = skins.filter((x) => x.path !== s.path)
        slimPick = null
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

<PanelHeader title={t('panel.skinLibrary')} subtitle="Java and Bedrock each keep their own skin" {onBack}>
  {#snippet extraActions()}
    <button class="sk-btn" onclick={saveCurrent} disabled={busy || isBusy('skin-save-current')} onmousedown={(e) => e.stopPropagation()} data-tooltip={t('tt.saveYourAccountSCurrentSkin')}>
      {@render ico('M5 3h11l3 3v13a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM8 3v5h7V3M7 21v-7h10v7')} Save my current skin
    </button>
  {/snippet}
</PanelHeader>

<div class="panel-body">
  {#if !loaded}
    <div class="sk-layout">
      <section class="sk-preview"></section>
      <div class="sk-aside"><section class="sk-card"><div class="sk-grid">{#each Array(6) as _, i (i)}<div class="sk-tile is-skeleton"><div class="sk-thumb"></div></div>{/each}</div></section></div>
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
          <div class="sk-preview-head">
            <div class="sk-who" data-tooltip={displayName(sel)}>
              <strong>{displayName(sel)}</strong>
              <span>{selSlim ? 'Slim arms' : 'Classic arms'}</span>
            </div>
            <div class="sk-switch" role="radiogroup" aria-label="View">
              <button type="button" role="radio" aria-checked={selectedMode === '3d'} class:on={selectedMode === '3d'} onclick={() => (selectedMode = '3d')} onmousedown={(e) => e.stopPropagation()}>Turn</button>
              <button type="button" role="radio" aria-checked={selectedMode === '2d'} class:on={selectedMode === '2d'} onclick={() => (selectedMode = '2d')} onmousedown={(e) => e.stopPropagation()}>Flat</button>
            </div>
          </div>
          <div class="sk-stage">
            <SkinViewer
              username={displayName(sel)}
              localSkinUrl={previewSrc(sel)}
              slim={selSlim}
              settings={settings ?? {} as LauncherSettings}
              onChange={() => {}}
              hidePills
              mode={selectedMode}
              onModeChange={setSelectedMode}
            />
          </div>
          <div class="sk-bar">
            <div class="sk-arms">
              <span>Arms</span>
              <div class="sk-switch" role="radiogroup" aria-label="Arms">
                <button type="button" role="radio" aria-checked={!selSlim} class:on={!selSlim} onclick={() => (slimPick = false)} onmousedown={(e) => e.stopPropagation()}>Classic</button>
                <button type="button" role="radio" aria-checked={selSlim} class:on={selSlim} onclick={() => (slimPick = true)} onmousedown={(e) => e.stopPropagation()}>Slim</button>
              </div>
            </div>
            <div class="sk-actions">
              <button
                type="button"
                class="sk-btn is-primary"
                onclick={() => apply(sel, selSlim)}
                disabled={busy || isBusy('skin-apply')}
                onmousedown={(e) => e.stopPropagation()}
                data-tooltip="Your account skin"
                data-tooltip-pos="top"
              >Wear in Java</button>
              <button
                type="button"
                class="sk-btn"
                onclick={() => applyBedrock(sel, selSlim)}
                disabled={busy || isBusy('skin-apply-be')}
                onmousedown={(e) => e.stopPropagation()}
                data-tooltip="Adds a skin pack. Pick it in the Dressing Room"
                data-tooltip-pos="top"
              >Wear in Bedrock</button>
              <button type="button" class="sk-btn sk-icon" onclick={() => remove(sel)} onmousedown={(e) => e.stopPropagation()} aria-label={t('tt.removeFromLibrary')} data-tooltip="Remove" data-tooltip-pos="top">
                {@render ico('M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13')}
              </button>
            </div>
          </div>
        {:else}
          <div class="sk-empty">
            {@render ico('M8 3l-5 3 2 4 2-1v11h10V9l2 1 2-4-5-3a3 3 0 0 1-6 0z')}
            <span>{t('empty.noSavedSkinsYetAddPng')}</span>
            <small class="sk-hint">Save your current skin, copy a player's skin, or upload a file to start.</small>
          </div>
        {/if}
      </section>

      <div class="sk-aside">
        <section class="sk-card">
          <div class="sk-card-head"><h2>My skins · {skins.length}</h2></div>
          <div class="sk-add">
            <label class="sk-field">
              {@render ico('M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0')}
              <input
                aria-label="Copy the skin of a player"
                placeholder="Copy the skin of a player"
                bind:value={username}
                onkeydown={(e) => {
                  e.stopPropagation()
                  if (e.key === 'Enter') addFromUsername()
                }}
                onmousedown={(e) => e.stopPropagation()}
              />
            </label>
            <button type="button" class="sk-btn" onclick={addFromUsername} disabled={busy || isBusy('skin-add-user')} onmousedown={(e) => e.stopPropagation()}>Add</button>
          </div>
          <div class="sk-grid">
            {#each skinsShown as s (s.path)}
              {@const on = sel?.path === s.path}
              <button type="button" class="sk-tile" class:on aria-pressed={on} onclick={() => pickSkin(s)} onmousedown={(e) => e.stopPropagation()} data-tooltip={displayName(s)}>
                <span class="sk-thumb"><SkinFront src={previewSrc(s)} slim={s.slim} /></span>
                <span class="sk-tile-name">{displayName(s)}</span>
              </button>
            {/each}
            <button type="button" class="sk-tile sk-upload" onclick={addFromFile} disabled={isBusy('skin-add-file')} onmousedown={(e) => e.stopPropagation()}>
              {@render ico('M12 5v14M5 12h14')}
              Upload a file
            </button>
          </div>
          {#if skins.length > skinsShown.length}
            <button type="button" class="sk-btn sk-wide" onclick={() => (skinLimit += 100)}>Show more ({skins.length - skinsShown.length} left)</button>
          {/if}
        </section>

        <section class="sk-card">
          <div class="sk-card-head"><h2>Capes</h2><span>From your Java account</span></div>
          {#if !hasJavaToken}
            <small class="sk-hint">Sign in with Microsoft (Java) to choose a cape.</small>
          {:else if capeError}
            <small class="sk-hint">Couldn't load capes. {capeError}</small>
          {:else}
            <div class="sk-grid is-capes">
              <button type="button" class="sk-tile" class:on={!activeCape} aria-pressed={!activeCape} disabled={!activeCape} onclick={hideCape} onmousedown={(e) => e.stopPropagation()}>
                <span class="sk-thumb"><span class="sk-cape-none"></span></span>
                <span class="sk-tile-name">No cape</span>
              </button>
              {#each capes as c (c.id)}
                <button type="button" class="sk-tile" class:on={c.active} aria-pressed={c.active} disabled={c.active} onclick={() => setCape(c)} onmousedown={(e) => e.stopPropagation()} data-tooltip={c.alias}>
                  <span class="sk-thumb"><CapePreview capeUrl={c.url} /></span>
                  <span class="sk-tile-name">{c.alias}</span>
                </button>
              {/each}
            </div>
            {#if capes.length === 0}
              <small class="sk-hint">Your account has no capes yet.</small>
            {/if}
          {/if}
        </section>
      </div>
    </div>
  {/if}
</div>

<style>
  /* The panel body scrolls; nothing in here may shrink to fit it. */
  .sk-layout { display: grid; grid-template-columns: minmax(0, 400px) minmax(0, 1fr); gap: 16px; align-items: start; flex: 1 0 auto; }
  @media (max-width: 860px) { .sk-layout { grid-template-columns: minmax(0, 320px) minmax(0, 1fr); gap: 12px; } }
  .sk-preview { position: sticky; top: 0; z-index: 1; display: flex; flex-direction: column; height: clamp(440px, calc(100vh - 100px), 720px); min-width: 0; border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); }
  .sk-preview-head { display: flex; align-items: center; gap: 12px; padding: 16px; }
  .sk-who { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .sk-who strong { font-size: 14px; font-weight: 600; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sk-who span { font-size: 12px; color: var(--text-dim); }
  .sk-stage { flex: 1; min-height: 0; display: flex; padding: 0 16px 16px; }
  .sk-stage :global(.skin-viewer) { flex: 1; min-width: 0; min-height: 0; padding: 0; }
  .sk-stage :global(.skin-stage) { flex: 1; width: 100%; height: auto; min-height: 0; border: 0; background: var(--bg-inset); border-radius: 12px; }
  .sk-stage :global(.skin-canvas) { position: absolute; inset: 0; }
  .sk-empty { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; padding: 24px; text-align: center; font-size: 13px; color: var(--text-muted); }

  .sk-hint { font-size: 12px; color: var(--text-dim); }
  .sk-bar { display: flex; flex-direction: column; gap: 12px; padding: 16px; border-top: 1px solid var(--line); }
  .sk-arms { display: flex; align-items: center; justify-content: space-between; gap: 8px; font-size: 13px; color: var(--text-muted); }
  .sk-actions { display: flex; flex-wrap: wrap; gap: 8px; }
  .sk-actions .sk-btn:not(.sk-icon) { flex: 1 1 auto; padding: 0 8px; }
  .sk-switch { display: flex; padding: 3px; gap: 2px; border-radius: 12px; background: var(--bg-inset); border: 1px solid var(--line); }
  .sk-switch button { height: 32px; padding: 0 14px; border: 0; border-radius: 9px; background: transparent; color: var(--text-muted); font: 600 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer; }
  .sk-switch button.on { background: var(--accent); color: var(--on-accent); }
  .sk-btn { height: 36px; flex: none; padding: 0 14px; display: inline-flex; align-items: center; justify-content: center; gap: 8px; white-space: nowrap; border-radius: 10px; background: var(--bg-item); border: 1px solid var(--line-strong); color: var(--text); font: 600 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; cursor: pointer; }
  .sk-btn:hover:not(:disabled) { background: var(--bg-item-hover); }
  .sk-btn.sk-icon { width: 36px; padding: 0; }
  .sk-btn.is-primary { border-color: transparent; background: var(--accent); color: var(--on-accent); }
  .sk-btn.is-primary:hover:not(:disabled) { background: var(--accent-hover); }
  .sk-btn:disabled { background: var(--bg-inset); border-color: var(--line); color: var(--text-dim); cursor: default; }
  .sk-wide { width: 100%; }
  .sk-aside { display: flex; flex-direction: column; gap: 16px; min-width: 0; }
  .sk-card { display: flex; flex-direction: column; gap: 12px; padding: 16px; border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); }
  .sk-card-head { display: flex; align-items: baseline; flex-wrap: wrap; gap: 8px; }
  .sk-card-head h2 { margin: 0; font-size: 14px; font-weight: 600; }
  .sk-card-head span { color: var(--text-dim); font-size: 12px; }
  .sk-add { display: flex; gap: 8px; }
  .sk-field { flex: 1; min-width: 0; height: 36px; display: flex; align-items: center; gap: 8px; padding: 0 12px; border-radius: 10px; background: var(--bg-inset); border: 1px solid var(--line-strong); color: var(--text-dim); }
  .sk-field:focus-within { border-color: var(--accent); }
  .sk-field :global(svg) { flex: none; }
  .sk-field input { flex: 1; min-width: 0; height: 100%; padding: 0; border: 0; background: transparent; color: var(--text); font: 500 13px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; outline: none; }
  .sk-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(120px, 1fr)); gap: 12px; }
  .sk-grid.is-capes { grid-template-columns: repeat(auto-fill, minmax(96px, 1fr)); }
  .sk-tile { display: flex; flex-direction: column; gap: 8px; width: 100%; min-width: 0; padding: 12px 8px; border-radius: 12px; background: var(--bg-inset); border: 1px solid var(--line); color: var(--text); font: 600 12px 'Plus Jakarta Sans', 'Segoe UI', sans-serif; text-align: center; cursor: pointer; }
  .sk-tile:hover:not(:disabled) { border-color: var(--line-strong); }
  .sk-tile.on, .sk-tile.on:hover { background: var(--bg-raised); border-color: var(--accent); }
  .sk-tile:disabled { cursor: default; }
  .sk-thumb { display: flex; align-items: center; justify-content: center; height: 112px; min-height: 0; }
  .is-capes .sk-thumb { height: 64px; }
  .sk-tile-name { display: block; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sk-upload { min-height: 160px; align-items: center; justify-content: center; background: transparent; border: 1px dashed var(--line-strong); color: var(--text-muted); }
  .sk-tile.is-skeleton { height: 160px; }
  .sk-tile.is-skeleton .sk-thumb { border-radius: 10px; background: var(--bg-item); }
  .sk-cape-none { width: 40px; height: 64px; border-radius: 4px; border: 1px dashed var(--line-strong); }
</style>
