<script lang="ts">
  import { t } from './i18nStore.svelte'
/**
 * Theme Studio - 1:1 port of `Components/ThemeStudioPanel.razor` (539 lines).
 *
 * This panel had NO counterpart in the rewrite at all, which is why the
 * Settings panel's two Theme Studio entry points navigated nowhere.
 *
 * Applying a theme stays on the frontend, exactly as the original's
 * `ThemeService.ApplyAsync` did over JS interop: `setTheme`, `setThemeVars`,
 * `setFont`, `setBlurIntensity`, `setAnimationSpeed`, `setCustomCss`,
 * `setBackgroundFit`, `setCustomBackground`. Persistence and the CSS
 * variable computation live in Rust (`gl_settings::themes`) so a live
 * preview and a saved theme can never disagree.
 *
 * Target hardware is a Celeron N5100, so the live preview only ever swaps
 * CSS custom properties - no animated box-shadow or filter work.
 */
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import ColorPicker from './components/ColorPicker.svelte'
import PanelHeader from './components/PanelHeader.svelte'
import type { LauncherSettings } from './settings'
import { once, isBusy } from './ui/once'
import { deferDelete } from './ui/undo'

let {
  settings,
  onChange,
  onBack,
  onToast,
  breadcrumb = [],
  embedded = false,
}: {
  settings: LauncherSettings
  onChange: (next: LauncherSettings) => void
  onBack?: () => void
  onToast?: (message: string, kind: 'info' | 'success' | 'error') => void
  breadcrumb?: string[]
  /** Renders inline inside Settings' Looks category instead of as its own
   *  panel — no PanelHeader/back button, just a section label + toolbar. */
  embedded?: boolean
} = $props()

/** Mirrors the Rust `ThemeDefinition` (PascalCase over the IPC boundary). */
type ThemeDefinition = {
  SchemaVersion: number
  Id: string
  Name: string
  BasePreset: string
  Accent: string
  Bg: string
  BgPanel: string
  Text: string
  TextDim: string
  Red: string
  Green: string
  Orange: string
  RadiusSm: number
  RadiusMd: number
  Blur: number
  OverlayStrength: number
  FontFamily: string
  AnimationSpeed: number
  BackgroundImage: string
  BackgroundFit: string
  BackgroundOpacity: number
  CustomCss: string
}

let themes = $state<ThemeDefinition[]>([])
let sel = $state<ThemeDefinition | null>(null)
let presets = $state<[string, string][]>([])
let appliedPreview = false
let saveTimer: ReturnType<typeof setTimeout> | null = null

const isActive = (t: ThemeDefinition) => settings.ActiveThemeId === t.Id

/** Matches the Rust `SYSTEM_PRESET`: a theme that follows Windows light/dark. */
const SYSTEM_PRESET = 'system'
const lightQuery: MediaQueryList | null =
  typeof window !== 'undefined' && window.matchMedia
    ? window.matchMedia('(prefers-color-scheme: light)')
    : null
const prefersLight = (): boolean => lightQuery?.matches ?? false

/** The concrete preset a theme shows: `system` resolves to light or dark. */
function effectivePreset(preset: string): string {
  if (preset !== SYSTEM_PRESET) return preset
  return prefersLight() ? 'light' : 'dark'
}

// Re-apply a `system` theme as soon as the OS light/dark setting changes.
$effect(() => {
  const onSchemeChange = () => {
    if (sel?.BasePreset === SYSTEM_PRESET) preview()
  }
  lightQuery?.addEventListener('change', onSchemeChange)
  return () => lightQuery?.removeEventListener('change', onSchemeChange)
})

async function load() {
  try {
    presets = await invoke<[string, string][]>('theme_presets')
    themes = await invoke<ThemeDefinition[]>('list_themes')
    sel = themes.find((t) => t.Id === settings.ActiveThemeId) ?? themes[0] ?? null
    if (sel) await preview()
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}
load()

/** Port of `ThemeService.ApplyAsync`. */
async function preview() {
  if (!sel) return
  appliedPreview = true
  try {
    const vars = await invoke<Record<string, string>>('theme_css_vars', {
      theme: sel,
      light: prefersLight(),
    })
    window.setTheme?.(effectivePreset(sel.BasePreset))
    window.setThemeVars?.(vars)
    window.setFont?.(sel.FontFamily)
    window.setBlurIntensity?.(sel.Blur)
    window.setAnimationSpeed?.(sel.AnimationSpeed)
    window.setCustomCss?.(sel.CustomCss)
    window.setBackgroundFit?.(sel.BackgroundFit, sel.BackgroundOpacity)
    if (sel.BackgroundImage) window.setCustomBackground?.(sel.BackgroundImage)
  } catch {
    /* the original swallows apply failures too - a bad theme must not brick the UI */
  }
}

/** Port of `RestoreNonThemeLookAsync`. */
async function restoreNonThemeLook() {
  try {
    window.clearThemeVars?.()
    window.setFont?.('')
    window.setCustomCss?.('')
    window.setBackgroundFit?.('cover', 1.0)
    window.setTheme?.(settings.ThemePreset)
    window.setAccentColor?.(settings.AccentColor)
    window.setBlurIntensity?.(settings.BlurIntensity)
    window.setAnimationSpeed?.(settings.AnimationSpeed)
    window.setCustomBackground?.(settings.CustomBackgroundPath ?? '')
    window.setFont?.(settings.FontFamily ?? '')
    window.setBackgroundFit?.(settings.BackgroundFit ?? 'cover', 1.0)
  } catch {
    /* ignore */
  }
}

/** Drives each slider's filled-track gradient — see `input[type=range]` in app.css. */
function pct(value: number, min: number, max: number): string {
  return `${max > min ? Math.round(((value - min) / (max - min)) * 100) : 0}%`
}

/**
 * Port of `MarkDirty`: debounce the write by 700ms so dragging a slider
 * doesn't hammer the disk, optionally re-applying the live preview.
 */
function markDirty(applyLive = true) {
  if (saveTimer) clearTimeout(saveTimer)
  saveTimer = setTimeout(() => {
    if (sel) invoke('update_theme', { theme: sel }).catch(() => {})
  }, 700)
  if (applyLive) preview()
}

async function markDirtyAsync() {
  markDirty(false)
  await preview()
}

async function selectTheme(t: ThemeDefinition) {
  sel = t
  await preview()
}

async function newTheme() {
  await once('theme-new', newThemeInner)
}
async function newThemeInner() {
  try {
    const created = await invoke<ThemeDefinition>('create_theme', {
      preset: settings.ThemePreset,
      accent: settings.AccentColor,
    })
    // The original seeds blur and animation speed from current settings.
    created.Blur = settings.BlurIntensity
    created.AnimationSpeed = settings.AnimationSpeed
    await invoke('update_theme', { theme: created })
    themes = await invoke<ThemeDefinition[]>('list_themes')
    sel = themes.find((t) => t.Id === created.Id) ?? created
    await preview()
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

async function duplicateTheme() {
  await once('theme-dup', duplicateThemeInner)
}
async function duplicateThemeInner() {
  if (!sel) return
  try {
    const copy = await invoke<ThemeDefinition | null>('duplicate_theme', { id: sel.Id })
    if (!copy) return
    themes = await invoke<ThemeDefinition[]>('list_themes')
    sel = copy
    await preview()
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

/** Ids inside their Undo window: kept out of the list even if a reload races in. */
const pendingThemeDeletes = new Set<string>()

async function deleteTheme() {
  if (!sel) return
  const target = sel
  if (pendingThemeDeletes.has(target.Id)) return
  if (!window.confirm(`Delete the theme "${target.Name}"? This cannot be undone.`)) return
  const wasActive = isActive(target)
  const idx = themes.findIndex((x) => x.Id === target.Id)
  // Cancel any queued autosave so it can't resurrect the file after the delete commits.
  if (saveTimer) {
    clearTimeout(saveTimer)
    saveTimer = null
  }
  pendingThemeDeletes.add(target.Id)
  deferDelete({
    label: `Deleted theme "${target.Name}"`,
    hide: () => {
      themes = themes.filter((x) => x.Id !== target.Id)
      sel = themes[0] ?? null
      if (wasActive) {
        onChange({ ...settings, ActiveThemeId: '' })
        void restoreNonThemeLook().then(() => (sel ? preview() : undefined))
      } else if (sel) {
        void preview()
      }
    },
    restore: () => {
      pendingThemeDeletes.delete(target.Id)
      if (!themes.some((x) => x.Id === target.Id)) {
        const next = [...themes]
        next.splice(Math.min(Math.max(idx, 0), next.length), 0, target)
        themes = next
      }
      sel = target
      if (wasActive) onChange({ ...settings, ActiveThemeId: target.Id })
      void preview()
    },
    commit: async () => {
      try {
        await invoke('delete_theme', { id: target.Id })
      } finally {
        pendingThemeDeletes.delete(target.Id)
      }
    },
    onError: async () => {
      try {
        themes = (await invoke<ThemeDefinition[]>('list_themes')).filter((x) => !pendingThemeDeletes.has(x.Id))
      } catch {
        /* keep the restored list */
      }
    },
  })
}

async function activateTheme() {
  await once('theme-activate', activateThemeInner)
}
async function activateThemeInner() {
  if (!sel) return
  try {
    await invoke('update_theme', { theme: sel })
    onChange({ ...settings, ActiveThemeId: sel.Id })
    await preview()
    onToast?.(t('toast.themeNameActive', { name: sel.Name }), 'success')
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

async function deactivateTheme() {
  onChange({ ...settings, ActiveThemeId: '' })
  await restoreNonThemeLook()
  onToast?.(t('toast.backStandardPreset'), 'info')
}

async function exportTheme() {
  await once('theme-export', exportThemeInner)
}
async function exportThemeInner() {
  if (!sel) return
  try {
    await invoke('update_theme', { theme: sel })
    const path = await invoke<string>('export_theme', { id: sel.Id })
    const name = path.split(/[\\/]/).pop() ?? path
    onToast?.(t('toast.exportedName', { name }), 'success')
    // The original opens the exports folder afterwards.
    const dir = path.slice(0, path.length - name.length - 1)
    await invoke('open_folder', { path: dir }).catch(() => {})
  } catch (e) {
    onToast?.(t('toast.exportFailed', { error: String(e) }), 'error')
  }
}

async function importTheme() {
  await once('theme-import', importThemeInner)
}
async function importThemeInner() {
  // File pickers must originate in the native host - a webview has no
  // File.path - so this uses the dialog plugin rather than an <input type=file>.
  const picked = await open({
    title: 'Import a theme',
    multiple: false,
    filters: [
      { name: 'Glacier theme', extensions: ['json', 'glaciertheme'] },
      { name: 'All files', extensions: ['*'] },
    ],
  })
  if (typeof picked !== 'string' || !picked) return
  try {
    const imported = await invoke<ThemeDefinition | null>('import_theme', { filePath: picked })
    if (!imported) {
      onToast?.(t('toast.thatFileIsnTValidGlacier'), 'error')
      return
    }
    themes = await invoke<ThemeDefinition[]>('list_themes')
    sel = imported
    await preview()
    onToast?.(t('toast.importedQuotedName', { name: imported.Name }), 'success')
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

async function pickBackground() {
  if (!sel) return
  const picked = await open({
    title: 'Choose a background',
    multiple: false,
    filters: [
      { name: 'Image files', extensions: ['png', 'jpg', 'jpeg', 'bmp', 'gif', 'webp'] },
      { name: 'All files', extensions: ['*'] },
    ],
  })
  if (typeof picked !== 'string' || !picked) return
  try {
    const stored = await invoke<string | null>('stash_theme_background', {
      sourcePath: picked,
      themeId: sel.Id,
    })
    if (!stored) {
      onToast?.(t('toast.couldnTUseThatImageMissing'), 'error')
      return
    }
    sel.BackgroundImage = stored
    markDirty(false)
    await preview()
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

async function clearBackground() {
  if (!sel) return
  sel.BackgroundImage = ''
  markDirty(false)
  window.setCustomBackground?.('')
  await preview()
}

/** Port of `ReseedFromPreset`: reset only the four palette colours. */
async function reseedFromPreset() {
  if (!sel) return
  try {
    const seed = await invoke<ThemeDefinition>('create_theme', {
      preset: effectivePreset(sel.BasePreset),
      accent: sel.Accent,
    })
    sel.Bg = seed.Bg
    sel.BgPanel = seed.BgPanel
    sel.Text = seed.Text
    sel.TextDim = seed.TextDim
    // create_theme persisted a throwaway seed; drop it again.
    await invoke('delete_theme', { id: seed.Id }).catch(() => {})
    themes = await invoke<ThemeDefinition[]>('list_themes')
    await markDirtyAsync()
  } catch (e) {
    onToast?.(String(e), 'error')
  }
}

async function applyCustomCss() {
  await markDirtyAsync()
}

async function resetCustomCss() {
  if (!sel) return
  sel.CustomCss = ''
  await markDirtyAsync()
}

/** Port of `ClosePanel`: save, then restore whatever should actually be showing. */
async function closePanel() {
  if (saveTimer) clearTimeout(saveTimer)
  if (sel) await invoke('update_theme', { theme: sel }).catch(() => {})
  const active = themes.find((t) => t.Id === settings.ActiveThemeId) ?? null
  if (active) {
    if (sel?.Id !== active.Id) {
      sel = active
      await preview()
    }
  } else if (appliedPreview) {
    await restoreNonThemeLook()
  }
  onBack?.()
}

// ---- colour swatch editor (port of ColorSwatch / OpenColorEditor) ----
type ColorKey = 'accent' | 'bg' | 'panels' | 'text' | 'textdim' | 'red' | 'green' | 'orange'
const SWATCHES: { label: string; key: ColorKey; field: keyof ThemeDefinition }[] = [
  { label: 'Accent', key: 'accent', field: 'Accent' },
  { label: 'Background', key: 'bg', field: 'Bg' },
  { label: 'Panels', key: 'panels', field: 'BgPanel' },
  { label: 'Text', key: 'text', field: 'Text' },
  { label: 'Muted text', key: 'textdim', field: 'TextDim' },
  { label: 'Error', key: 'red', field: 'Red' },
  { label: 'Success', key: 'green', field: 'Green' },
  { label: 'Warning', key: 'orange', field: 'Orange' },
]

let editKey = $state<ColorKey | null>(null)
let editLabel = $state('')
let editField = $state<keyof ThemeDefinition | null>(null)

// ---- tabbed editor sections (split view: rail + tabs on the left, live preview pinned on the right) ----
type TabKey = 'identity' | 'colors' | 'shape' | 'background' | 'typography' | 'css'
const TABS: { key: TabKey; label: string; icon: string }[] = [
  { key: 'identity', label: 'Identity', icon: 'fa-id-badge' },
  { key: 'colors', label: 'Colors', icon: 'fa-palette' },
  { key: 'shape', label: 'Shape & effects', icon: 'fa-shapes' },
  { key: 'background', label: 'Background', icon: 'fa-image' },
  { key: 'typography', label: 'Typography', icon: 'fa-font' },
  { key: 'css', label: 'Custom CSS', icon: 'fa-code' },
]
let activeTab = $state<TabKey>('identity')

function openColorEditor(label: string, key: ColorKey, field: keyof ThemeDefinition) {
  // Clicking the active swatch again closes it, as in the original.
  if (editKey === key) {
    closeColorEditor()
    return
  }
  editKey = key
  editLabel = label
  editField = field
}

function closeColorEditor() {
  editKey = null
  editField = null
}

async function onColorChanged(hex: string) {
  if (!sel || !editField) return
  ;(sel as unknown as Record<string, string>)[editField as string] = hex
  await markDirtyAsync()
}

const editValue = $derived(
  sel && editField ? ((sel as unknown as Record<string, string>)[editField as string] ?? '#000000') : '#000000',
)

const FONT_SUGGESTIONS = [
  'Segoe UI', 'Inter', 'Roboto', 'Arial', 'Verdana', 'Tahoma',
  'Trebuchet MS', 'Georgia', 'Cascadia Code', 'Consolas', 'JetBrains Mono', 'Comic Sans MS',
]

function fileName(p: string): string {
  return p.split(/[\\/]/).pop() ?? p
}
</script>

{#snippet tabIcon(k: string)}
  {#if k === 'identity'}<svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="4" width="16" height="16" rx="2"/><circle cx="12" cy="10" r="2.5"/><path d="M8 17c1-2 7-2 8 0"/></svg>
  {:else if k === 'colors'}<svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 1 0 0 18c1.2 0 2-.8 2-2s-.8-2 0-3h2a4 4 0 0 0 4-4c0-4.4-4-9-8-9z"/><circle cx="7.5" cy="11" r="1"/><circle cx="12" cy="7.5" r="1"/><circle cx="16.5" cy="11" r="1"/></svg>
  {:else if k === 'shape'}<svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="8" cy="8" r="4"/><rect x="13" y="13" width="7" height="7" rx="1"/></svg>
  {:else if k === 'background'}<svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4"/></svg>
  {:else if k === 'typography'}<svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 19L10 5l5 14M7 14h6M16 19l2-5 2 5"/></svg>
  {:else}<svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 8l-4 4 4 4M16 8l4 4-4 4M14 5l-4 14"/></svg>
  {/if}
{/snippet}


<!-- `.panel-overlay` and `.panel-handle` are supplied once by App.svelte
   around whichever panel is active, so this panel must not emit its own
   or the two nest and render a panel inside a panel. -->
{#if !embedded}
  <PanelHeader title={t('panel.themeStudio')} onBack={closePanel} {breadcrumb} />
{/if}

<div class="panel-body" style={embedded ? 'padding:0;' : ''}>
  {#if themes.length === 0}
    <div class="empty-state">
      <svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 1 0 0 18c1.2 0 2-.8 2-2s-.8-2 0-3h2a4 4 0 0 0 4-4c0-4.4-4-9-8-9z"/><circle cx="7.5" cy="11" r="1"/><circle cx="12" cy="7.5" r="1"/><circle cx="16.5" cy="11" r="1"/></svg>
      <span>{t('empty.noCustomThemesYet')}</span>
      <small>{t('empty.startFromCurrentPresetMakeIt')}</small>
      <div style="display:flex; gap:8px; margin-top:8px;">
        <button class="btn-sm btn-accent" onclick={newTheme} disabled={isBusy('theme-new')}>
          <svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg> Create your first theme
        </button>
        <button class="btn-sm" onclick={importTheme} disabled={isBusy('theme-import')}>
          <svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 3H6v18h12V7zM14 3v4h4M12 17v-6m-3 3 3-3 3 3"/></svg> {t('common.import')}
        </button>
      </div>
    </div>
  {:else}
    <!--
      Split view: a rail carries the theme picker plus a tab bar that swaps
      in exactly one editor section at a time, so the panel never has to lay
      out six cards' worth of controls at once. The live preview and the
      destructive/activation actions sit alongside it, in sync via the same
      CSS vars `preview()` writes to :root no matter which tab is open.
      Plain flex-wrap (see .ts-shell in app.css) lets the two reflow to
      whatever width this panel actually has instead of relying on a
      breakpoint that can't see it, since it's frequently embedded in a
      narrower Settings sub-column.
    -->
    <div class="ts-shell">
      <div class="ts-rail">
        <div class="ts-picker-row">
          <div class="ts-picker-chips">
            {#each themes as theme (theme.Id)}
              <button
                type="button"
                class="ts-chip {sel?.Id === theme.Id ? 'selected' : ''} {isActive(theme) ? 'active' : ''}"
                onclick={() => selectTheme(theme)}
                onmousedown={(e) => e.stopPropagation()}
                title={theme.Name}
              >
                <span class="ts-chip-swatch" style="background:{theme.Accent}"></span>
                {theme.Name}
                {#if isActive(theme)}
                  <svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M8 12l3 3 5-6"/></svg>
                {/if}
              </button>
            {/each}
          </div>
          <div class="ts-picker-actions">
            <button class="btn-sm" onclick={newTheme} disabled={isBusy('theme-new')} onmousedown={(e) => e.stopPropagation()} data-tooltip={t('tt.newTheme')} aria-label={t('tt.newTheme')}>
              <svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>
            </button>
            <button class="btn-sm" onclick={importTheme} disabled={isBusy('theme-import')} onmousedown={(e) => e.stopPropagation()} data-tooltip={t('tt.importThemeFile')} aria-label={t('tt.importTheme')}>
              <svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 3H6v18h12V7zM14 3v4h4M12 17v-6m-3 3 3-3 3 3"/></svg>
            </button>
          </div>
        </div>

        {#if sel}
          <div class="ts-tabbar">
            {#each TABS as tab (tab.key)}
              <button
                type="button"
                class="ts-tab {activeTab === tab.key ? 'selected' : ''}"
                onclick={() => (activeTab = tab.key)}
                onmousedown={(e) => e.stopPropagation()}
              >
                {@render tabIcon(tab.key)}
                {tab.label}
              </button>
            {/each}
          </div>

          <div class="ts-tab-panel">
            {#if activeTab === 'identity'}
              <div class="setting-row">
                <div class="setting-meta">
                  <span class="setting-label">{t('label.name')}</span>
                  <span class="setting-hint">{t('x.shownInTheThemeListAndExportFileName')}</span>
                </div>
                <input
                  class="setting-input"
                  aria-label={t('label.name')}
                  value={sel.Name}
                  maxlength="40"
                  oninput={(e) => { if (sel) { sel.Name = e.currentTarget.value; markDirty(false) } }}
                  onkeydown={(e) => e.stopPropagation()}
                />
              </div>

              <div class="setting-row">
                <div class="setting-meta">
                  <span class="setting-label">{t('x.basePreset')}</span>
                  <span class="setting-hint">Inherits component styling — pick Light for light themes</span>
                </div>
                <div style="display:flex; align-items:center; gap:8px;">
                  <select
                    class="setting-select"
                    value={sel.BasePreset}
                    onchange={async (e) => { if (sel) { sel.BasePreset = e.currentTarget.value; await markDirtyAsync() } }}
                  >
                    {#each presets as [preset, label] (preset)}
                      <option value={preset}>{label}</option>
                    {/each}
                  </select>
                  <button class="btn-sm" title="Reset colors to this preset's defaults" aria-label="Reset colors to this preset's defaults" onclick={reseedFromPreset}>
                    <svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12a8 8 0 1 0 2.3-5.6M4 4v4h4"/></svg>
                  </button>
                </div>
              </div>
            {:else if activeTab === 'colors'}
              <div class="ts-color-grid">
                {#each SWATCHES as sw (sw.key)}
                  <button
                    type="button"
                    class="ts-color-cell{editKey === sw.key ? ' ts-color-active' : ''}"
                    onclick={() => openColorEditor(sw.label, sw.key, sw.field)}
                  >
                    <span
                      class="ts-color-dot"
                      style="--dot-color:{(sel as unknown as Record<string, string>)[sw.field as string]};"
                    ></span>
                    <span>{sw.label}</span>
                  </button>
                {/each}
              </div>

              {#if editField}
                <div class="ts-color-editor">
                  <div class="ts-color-editor-head">
                    <span class="ts-color-editor-title">{editLabel}</span>
                  </div>
                  <ColorPicker value={editValue} onChange={onColorChanged} onClose={closeColorEditor} />
                </div>
              {/if}
            {:else if activeTab === 'shape'}
              <div class="setting-row">
                <div class="setting-meta">
                  <span class="setting-label">{t('x.cornerRadius')}</span>
                  <span class="setting-hint">{t('x.smallControlsLargeCards')}</span>
                </div>
                <div style="display:flex; align-items:center; gap:8px;">
                  <input
                    type="range" min="0" max="24" step="1" value={sel.RadiusSm} aria-label={t('tt.smallRadius')}
                    style="--pct:{pct(sel.RadiusSm, 0, 24)}"
                    oninput={async (e) => { if (sel) { sel.RadiusSm = Math.min(24, Math.max(0, +e.currentTarget.value)); await markDirtyAsync() } }}
                  />
                  <span class="ts-slider-val">{sel.RadiusSm}px</span>
                  <input
                    type="range" min="0" max="32" step="1" value={sel.RadiusMd} aria-label={t('tt.largeRadius')}
                    style="--pct:{pct(sel.RadiusMd, 0, 32)}"
                    oninput={async (e) => { if (sel) { sel.RadiusMd = Math.min(32, Math.max(0, +e.currentTarget.value)); await markDirtyAsync() } }}
                  />
                  <span class="ts-slider-val">{sel.RadiusMd}px</span>
                </div>
              </div>

              <div class="setting-row">
                <div class="setting-meta">
                  <span class="setting-label">{t('x.panelBlur')}</span>
                  <span class="setting-hint">{t('x.backdropBlurBehindPanels')}</span>
                </div>
                <div style="display:flex; align-items:center; gap:8px;">
                  <input
                    type="range" min="0" max="30" step="2" value={sel.Blur} aria-label={t('tt.panelBlur')}
                    style="--pct:{pct(sel.Blur, 0, 30)}"
                    oninput={async (e) => { if (sel) { sel.Blur = Math.min(30, Math.max(0, +e.currentTarget.value)); await markDirtyAsync() } }}
                  />
                  <span class="ts-slider-val">{sel.Blur}px</span>
                </div>
              </div>

              <div class="setting-row">
                <div class="setting-meta">
                  <span class="setting-label">{t('x.overlayStrength')}</span>
                  <span class="setting-hint">{t('x.howMuchTheWallpaperIsDimmedTowardTheBack')}</span>
                </div>
                <div style="display:flex; align-items:center; gap:8px;">
                  <input
                    type="range" min="0" max="100" step="5" value={Math.round(sel.OverlayStrength * 100)} aria-label={t('tt.overlayStrength')}
                    style="--pct:{pct(Math.round(sel.OverlayStrength * 100), 0, 100)}"
                    oninput={async (e) => { if (sel) { sel.OverlayStrength = Math.min(100, Math.max(0, +e.currentTarget.value)) / 100; await markDirtyAsync() } }}
                  />
                  <span class="ts-slider-val">{Math.round(sel.OverlayStrength * 100)}%</span>
                </div>
              </div>
            {:else if activeTab === 'background'}
              <div class="setting-row">
                <div class="setting-meta">
                  <span class="setting-label">{t('x.wallpaper')}</span>
                  <span class="setting-hint">
                    {sel.BackgroundImage ? fileName(sel.BackgroundImage) : 'Default background'}
                  </span>
                </div>
                <div style="display:flex; align-items:center; gap:8px;">
                  <button class="btn-sm" onclick={pickBackground}><svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4"/></svg> Choose</button>
                  {#if sel.BackgroundImage}
                    <button class="btn-sm" onclick={clearBackground} aria-label={t('tt.clearWallpaper')}>
                      <svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>
                    </button>
                  {/if}
                </div>
              </div>

              <div class="setting-row">
                <div class="setting-meta">
                  <span class="setting-label">{t('x.wallpaperFit')}</span>
                  <span class="setting-hint">{t('x.howTheImageFillsTheWindow')}</span>
                </div>
                <div class="seg-control">
                  {#each [['cover', 'Fill'], ['contain', 'Fit'], ['tile', 'Tile'], ['center', 'Center']] as [v, label] (v)}
                    <button
                      type="button"
                      class="seg-btn {sel.BackgroundFit === v ? 'active' : ''}"
                      onclick={async () => { if (sel) { sel.BackgroundFit = v; await markDirtyAsync() } }}
                    >
                      {label}
                    </button>
                  {/each}
                </div>
              </div>

              <div class="setting-row">
                <div class="setting-meta">
                  <span class="setting-label">{t('x.wallpaperOpacity')}</span>
                  <span class="setting-hint">{t('x.fadeTheImageItself')}</span>
                </div>
                <div style="display:flex; align-items:center; gap:8px;">
                  <input
                    type="range" min="10" max="100" step="5" value={Math.round(sel.BackgroundOpacity * 100)} aria-label={t('tt.wallpaperOpacity')}
                    style="--pct:{pct(Math.round(sel.BackgroundOpacity * 100), 10, 100)}"
                    oninput={async (e) => { if (sel) { sel.BackgroundOpacity = Math.min(100, Math.max(10, +e.currentTarget.value)) / 100; await markDirtyAsync() } }}
                  />
                  <span class="ts-slider-val">{Math.round(sel.BackgroundOpacity * 100)}%</span>
                </div>
              </div>
            {:else if activeTab === 'typography'}
              <div class="setting-row">
                <div class="setting-meta">
                  <span class="setting-label">{t('x.fontFamily')}</span>
                  <span class="setting-hint">Any installed font — empty uses Segoe UI</span>
                </div>
                <input
                  class="setting-input"
                  list="ts-font-suggestions"
                  placeholder="Segoe UI"
                  value={sel.FontFamily}
                  onchange={async (e) => { if (sel) { sel.FontFamily = e.currentTarget.value; await markDirtyAsync() } }}
                  onkeydown={(e) => e.stopPropagation()}
                />
                <datalist id="ts-font-suggestions">
                  {#each FONT_SUGGESTIONS as f (f)}
                    <option value={f}></option>
                  {/each}
                </datalist>
              </div>

              <div class="setting-row">
                <div class="setting-meta">
                  <span class="setting-label">{t('x.animationSpeed')}</span>
                  <span class="setting-hint">Bundled with the theme — 1× is default</span>
                </div>
                <div style="display:flex; align-items:center; gap:8px;">
                  <input
                    type="range" min="0.25" max="2" step="0.25" value={sel.AnimationSpeed} aria-label={t('tt.animationSpeed')}
                    style="--pct:{pct(sel.AnimationSpeed, 0.25, 2)}"
                    oninput={async (e) => { if (sel) { sel.AnimationSpeed = Math.min(2, Math.max(0.25, +e.currentTarget.value)); await markDirtyAsync() } }}
                  />
                  <span class="ts-slider-val">{sel.AnimationSpeed}×</span>
                </div>
              </div>
            {:else if activeTab === 'css'}
              <div class="ts-css-editor">
                <textarea
                  class="setting-input ts-css-textarea"
                  spellcheck="false"
                  rows="10"
                  placeholder=".action-btn &lbrace; border: 1px solid var(--accent); &rbrace;"
                  value={sel.CustomCss}
                  onchange={(e) => { if (sel) sel.CustomCss = e.currentTarget.value }}
                  onkeydown={(e) => e.stopPropagation()}
                ></textarea>
                <div class="ts-css-actions">
                  <button class="btn-sm" onclick={applyCustomCss}><svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 5l12 7-12 7z"/></svg> Apply</button>
                  <button class="btn-sm" onclick={resetCustomCss}><svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12a8 8 0 1 0 2.3-5.6M4 4v4h4"/></svg> {t('common.reset')}</button>
                  <span class="setting-hint">Injected last, so it wins over everything. Reset removes it instantly if something breaks.</span>
                </div>
              </div>
            {/if}
          </div>
        {/if}
      </div>

      {#if sel}
        <div class="ts-preview-pane">
          <div class="ts-preview-card">
            <div class="ts-preview-topbar">
              <img class="ts-preview-logo" src="/images/icon.svg" alt="" />
              <span class="ts-preview-title">Glacier Launcher</span>
              <span class="ts-preview-pill">{isActive(sel) ? 'Active' : 'Preview'}</span>
            </div>
            <div class="ts-preview-body">
              <button class="ts-preview-launch" type="button" tabindex="-1">
                <svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 5l12 7-12 7z"/></svg> {t('common.launch')}
              </button>
              <div class="ts-preview-icons">
                <span><svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM12 2v3M12 19v3M4.2 4.2l2.1 2.1M17.7 17.7l2.1 2.1M2 12h3M19 12h3M4.2 19.8l2.1-2.1M17.7 6.3l2.1-2.1"/></svg></span>
                <span><svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 4h4a2 2 0 1 1 4 0h3v4a2 2 0 1 1 0 4v4h-4a2 2 0 1 0-4 0H5v-4a2 2 0 1 0 0-4V4z"/></svg></span>
                <span><svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/></svg></span>
                <span><svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20s-7-4.5-7-10a4 4 0 0 1 7-2.5A4 4 0 0 1 19 10c0 5.5-7 10-7 10z"/></svg></span>
              </div>
            </div>
          </div>

          <div class="ts-actions">
            {#if isActive(sel)}
              <button class="btn-sm ts-active-btn" onclick={deactivateTheme}>
                <svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M8 12l3 3 5-6"/></svg> Active — click to stop using
              </button>
            {:else}
              <button class="btn-sm btn-accent" onclick={activateTheme} disabled={isBusy('theme-activate')}>
                <svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a9 9 0 1 0 0 18c1.2 0 2-.8 2-2s-.8-2 0-3h2a4 4 0 0 0 4-4c0-4.4-4-9-8-9z"/><circle cx="7.5" cy="11" r="1"/><circle cx="12" cy="7.5" r="1"/><circle cx="16.5" cy="11" r="1"/></svg> Use this theme
              </button>
            {/if}
            <button class="btn-sm" onclick={duplicateTheme} disabled={isBusy('theme-dup')}><svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/></svg> Duplicate</button>
            <button class="btn-sm" onclick={exportTheme} disabled={isBusy('theme-export')}><svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 3H6v18h12V7zM14 3v4h4M12 11v6m-3-3 3 3 3-3"/></svg> {t('common.export')}</button>
            <button class="btn-sm btn-danger" onclick={deleteTheme}><svg class="ts-ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/></svg> {t('common.delete')}</button>
          </div>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  /* Press + keyboard ring on the studio's own controls; 32px hit height. */
  .btn-sm,
  .ts-chip,
  .ts-preview-launch {
    min-height: 32px;
    transition-property: background-color, border-color, color, opacity, transform;
  }
  .btn-sm:active:not(:disabled),
  .ts-chip:active,
  .ts-preview-launch:active:not(:disabled) {
    transform: scale(0.97);
  }
  .btn-sm:focus-visible,
  .ts-chip:focus-visible,
  .ts-preview-launch:focus-visible,
  input[type='range']:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  /* Never tween the slider while it is being dragged. */
  input[type='range'],
  input[type='range']:active {
    transition: none;
  }
  /* Numeric readouts stay put as values change. */
  input[type='range'] ~ span {
    font-variant-numeric: tabular-nums;
  }
  .ts-chip-swatch {
    flex-shrink: 0;
    aspect-ratio: 1;
  }
  @media (prefers-reduced-motion: reduce) {
    .btn-sm:active:not(:disabled),
    .ts-chip:active,
    .ts-preview-launch:active:not(:disabled) {
      transform: none;
    }
  }

  /* Board: flat neutral surfaces, one accent action (Use this theme), sentence case, no motion. */
  .ts-shell {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
    gap: 16px;
    padding: 16px 24px;
    align-items: start;
  }
  .btn-sm,
  .ts-chip,
  .ts-preview-launch,
  .ts-tab,
  .ts-color-cell,
  .seg-btn {
    transition: none;
    transform: none;
    box-shadow: none;
  }
  .ts-chip {
    height: 36px;
    border-radius: 12px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
  }
  .ts-chip.selected {
    background: var(--bg-raised);
    border: 1.5px solid var(--accent);
  }
  .ts-tabbar {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 4px;
    border-radius: 12px;
    background: var(--bg-inset);
    border: 1px solid var(--line);
    align-self: flex-start;
  }
  .ts-tab {
    height: 32px;
    padding: 0 12px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    color: var(--text-muted);
    font-size: 13px;
    font-weight: 600;
  }
  .ts-tab.selected {
    background: var(--bg-raised);
    color: var(--text);
  }
  .ts-tab-panel {
    display: flex;
    flex-direction: column;
    gap: 0;
    padding: 18px 20px;
    gap: 14px;
    border-radius: 18px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  .ts-tab-panel > .setting-row {
    padding: 0 0 14px;
    border-bottom: 1px solid var(--line-strong);
  }
  .ts-tab-panel > .setting-row:last-child {
    border-bottom: 0;
  }
  .ts-color-cell {
    background: var(--bg-inset);
    border: 1px solid var(--line);
    border-radius: 12px;
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
  }
  .ts-color-active {
    border-color: var(--accent);
  }
  .ts-color-dot {
    background: var(--dot-color);
    border: 1px solid color-mix(in srgb, var(--text) 12%, transparent);
    border-radius: 8px;
  }
  .ts-preview-card {
    border-radius: 16px;
    background: var(--bg-inset);
    border: 1px solid var(--line);
    overflow: hidden;
    box-shadow: none;
  }
  .ts-preview-pill {
    text-transform: none;
    letter-spacing: 0;
    font-weight: 600;
    background: var(--bg-raised);
    color: var(--text-muted);
  }
  .ts-actions {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ts-actions .btn-sm {
    height: 36px;
    justify-content: center;
    background: var(--bg-raised);
    color: var(--text);
    border: 0;
  }
  .ts-actions .btn-accent {
    background: var(--accent);
    color: var(--on-accent);
  }
  .ts-actions .ts-active-btn {
    background: transparent;
    color: var(--text-dim);
    border: 1px solid var(--line-strong);
  }
  .ts-actions .btn-danger {
    background: transparent;
    color: var(--danger-text);
    border: 1px solid rgba(240, 71, 71, 0.45);
  }
  .ts-slider-val {
    min-width: 40px;
    font-size: 12px;
    color: var(--text-muted);
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  /* Inline stroke icons (replaces the icon font), colored by the text role. */
  .ts-ico {
    flex: none;
    display: inline-block;
    vertical-align: -3px;
    color: currentColor;
  }
</style>
