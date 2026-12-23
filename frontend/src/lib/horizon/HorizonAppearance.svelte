<script lang="ts" module>
  /** Fired on `window` after Horizon's look changes, so the app applies it at once. */
  export const HORIZON_LOOK_EVENT = 'horizon-look-changed'
</script>

<script lang="ts">
  /**
   * Horizon Settings > Look and shortcut, drawn as setting rows like the
   * launcher's own Settings. The accent and Home background apply while the
   * Horizon edition is selected (App.svelte reads them); the shortcut plays
   * the instance picked in Instances.
   */
  import { onMount } from 'svelte'
  import { convertFileSrc, invoke } from '@tauri-apps/api/core'
  import { open } from '@tauri-apps/plugin-dialog'
  import { dropZone } from './dropRoute'

  interface AccentPreset {
    name: string
    hex: string
  }

  interface AppearanceSettings {
    accent: string
    accentPresets: AccentPreset[]
    background: string | null
    language: string
    languages: string[]
  }

  interface ShortcutResult {
    path: string
    name: string
  }

  let {
    instance = null,
    onToast = () => {},
  }: {
    /** The instance a desktop shortcut plays. */
    instance?: { id: string; name: string } | null
    onToast?: (message: string, kind?: string) => void
  } = $props()

  const HEX_PATTERN = /^#?[0-9a-f]{6}$/i

  let settings = $state<AppearanceSettings | null>(null)
  let loadError = $state('')
  let hexDraft = $state('')
  let hexError = $state('')
  let busy = $state(false)
  let pictureStamp = $state(0)

  const backgroundName = $derived(settings?.background ? settings.background.split(/[\\/]/).pop() ?? '' : '')

  async function refresh() {
    try {
      settings = await invoke<AppearanceSettings>('horizon_settings_get')
      loadError = ''
    } catch (e) {
      loadError = String(e)
    }
  }

  /** Saves the given fields; the returned settings replace the shown ones and the app applies them. */
  async function update(args: Record<string, string>, done: string): Promise<boolean> {
    busy = true
    try {
      settings = await invoke<AppearanceSettings>('horizon_settings_set', { args })
      pictureStamp += 1
      window.dispatchEvent(new CustomEvent(HORIZON_LOOK_EVENT))
      onToast(done, 'success')
      return true
    } catch (e) {
      onToast(String(e), 'error')
      return false
    } finally {
      busy = false
    }
  }

  function applyHex() {
    const text = hexDraft.trim()
    if (!HEX_PATTERN.test(text)) {
      hexError = 'Type a colour as #rrggbb, such as #6b4bff.'
      return
    }
    hexError = ''
    const hex = (text.startsWith('#') ? text : `#${text}`).toLowerCase()
    void update({ accent: hex }, 'Accent saved').then((ok) => {
      if (ok) hexDraft = ''
    })
  }

  async function pickBackground() {
    const picked = await open({
      multiple: false,
      directory: false,
      title: 'Choose a Home background',
      filters: [{ name: 'Pictures', extensions: ['png', 'jpg', 'jpeg', 'webp'] }],
    })
    if (typeof picked === 'string') void update({ background: picked }, 'Home background saved')
  }

  /** A picture dropped on the Home background row becomes the background. */
  function dropBackground(paths: string[]) {
    const picture = paths.find((p) => /\.(png|jpe?g|webp)$/i.test(p))
    if (picture) void update({ background: picture }, 'Home background saved')
  }

  async function makeShortcut() {
    if (!instance || busy) return
    busy = true
    try {
      const result = await invoke<ShortcutResult>('horizon_shortcut_create', { args: { id: instance.id, name: instance.name } })
      onToast(`Shortcut added to the desktop: ${result.name}`, 'success')
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      busy = false
    }
  }

  async function removeShortcut() {
    if (!instance || busy) return
    busy = true
    try {
      const result = await invoke<{ removed: number }>('horizon_shortcut_remove', { args: { id: instance.id } })
      onToast(
        result.removed > 0
          ? `Removed ${result.removed} desktop shortcut${result.removed === 1 ? '' : 's'}`
          : 'No desktop shortcut plays this instance',
        'info',
      )
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      busy = false
    }
  }

  onMount(() => {
    void refresh()
  })
</script>

{#if loadError}
  <span class="ha-hint ha-error"><i class="fa-solid fa-triangle-exclamation"></i> {loadError}</span>
{/if}

{#if settings}
  <section class="ha-section" aria-label="Horizon look">
    <h2 class="ha-h2">Horizon look</h2>
    <div class="ha-card">
      <div class="ha-row ha-bordered">
        <div class="ha-meta">
          <strong class="ha-label">Accent colour</strong>
          <span class="ha-hint">Used across the launcher while Horizon is selected</span>
        </div>
        <div class="ha-swatches" role="group" aria-label="Accent colour">
          {#each settings.accentPresets as preset (preset.name)}
            <button
              type="button"
              class="ha-swatch"
              class:is-selected={settings.accent === preset.hex}
              style="--swatch: {preset.hex};"
              aria-label={preset.name}
              aria-pressed={settings.accent === preset.hex}
              data-tooltip={preset.name}
              disabled={busy}
              onclick={() => update({ accent: preset.hex }, 'Accent saved')}
            ></button>
          {/each}
        </div>
      </div>
      <div class="ha-row ha-bordered">
        <div class="ha-meta">
          <strong class="ha-label">Custom colour</strong>
          <span class="ha-hint" class:ha-error={!!hexError}>{hexError || `Now ${settings.accent}. Type another as #rrggbb.`}</span>
        </div>
        <label class="ha-field">
          <input
            class="ha-hex"
            type="text"
            placeholder="#6b4bff"
            maxlength="7"
            aria-label="Accent colour as hex"
            bind:value={hexDraft}
            onkeydown={(e) => {
              e.stopPropagation()
              if (e.key === 'Enter') applyHex()
            }}
          />
        </label>
        <button type="button" class="ha-btn" disabled={busy || !hexDraft.trim()} onclick={applyHex}>Use</button>
      </div>
      <div class="ha-row" data-drop="background" use:dropZone={dropBackground}>
        {#key pictureStamp}
          {#if settings.background}
            <img class="ha-thumb" src={convertFileSrc(settings.background)} alt="" />
          {:else}
            <img class="ha-thumb" src="/images/bg.jpg" alt="" />
          {/if}
        {/key}
        <div class="ha-meta">
          <strong class="ha-label">Home background</strong>
          <span class="ha-hint ha-truncate" title={settings.background ?? ''}>
            {settings.background ? backgroundName : 'Landscape (the launcher default)'} · drop a picture here to use it
          </span>
        </div>
        <div class="ha-actions">
          <button type="button" class="ha-btn" disabled={busy} onclick={pickBackground}>
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="2"/><path d="M21 16l-5-5-8 9"/></svg>Choose
          </button>
          {#if settings.background}
            <button type="button" class="ha-btn" disabled={busy} onclick={() => update({ background: 'default' }, 'Home background is Landscape again')}>
              Reset
            </button>
          {/if}
        </div>
      </div>
    </div>
  </section>

  <section class="ha-section" aria-label="Desktop shortcut">
    <h2 class="ha-h2">Desktop shortcut</h2>
    <div class="ha-card ha-row">
      <div class="ha-meta">
        <strong class="ha-label">{instance ? `Play ${instance.name} from the desktop` : 'Desktop shortcut'}</strong>
        <span class="ha-hint">
          {instance ? 'Starts Horizon without opening the launcher first' : 'Pick an instance in Instances to make a shortcut for it'}
        </span>
      </div>
      <div class="ha-actions">
        <button type="button" class="ha-btn" disabled={busy || !instance} onclick={removeShortcut}>Remove</button>
        <button type="button" class="ha-btn ha-primary" disabled={busy || !instance} onclick={makeShortcut}>
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/></svg>Add
        </button>
      </div>
    </div>
  </section>
{/if}

<style>
  .ha-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ha-h2 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-dim);
  }
  .ha-card {
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .ha-row {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 16px;
  }
  .ha-bordered {
    border-bottom: 1px solid var(--line-strong);
  }
  .ha-meta {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .ha-label {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .ha-hint {
    color: var(--text-dim);
    font-size: 12px;
  }
  .ha-hint.ha-error {
    color: var(--danger-text);
  }
  .ha-truncate {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ha-actions {
    display: flex;
    gap: 8px;
  }
  .ha-field {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .ha-swatches {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .ha-swatch {
    width: 24px;
    height: 24px;
    box-sizing: border-box;
    border-radius: 999px;
    border: 2px solid transparent;
    background: var(--swatch);
    cursor: pointer;
    padding: 0;
  }
  .ha-swatch.is-selected {
    border-color: var(--text);
  }
  .ha-hex {
    width: 110px;
    height: 32px;
    box-sizing: border-box;
    padding: 0 10px;
    border-radius: 10px;
    background: var(--bg-inset);
    border: 1px solid var(--line-strong);
    color: var(--text);
    font: inherit;
    outline: none;
  }
  .ha-hex:focus-visible {
    border-color: var(--accent, var(--accent));
  }
  .ha-btn {
    height: 32px;
    padding: 0 12px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border-radius: 10px;
    background: transparent;
    border: 1px solid var(--line-strong);
    color: var(--text-muted);
    font-family: inherit;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }
  .ha-btn:hover:not(:disabled) {
    background: var(--bg-item);
    color: var(--text);
  }
  .ha-btn:focus-visible {
    outline: 2px solid var(--accent, var(--accent));
    outline-offset: 2px;
  }
  .ha-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .ha-btn.ha-primary {
    background: var(--accent, var(--accent));
    border: 0;
    color: var(--on-accent);
    font-weight: 600;
  }
  .ha-btn.ha-primary:hover:not(:disabled) {
    background: var(--accent, var(--accent));
    color: var(--on-accent);
    opacity: 0.9;
  }
  .ha-thumb {
    width: 64px;
    height: 36px;
    object-fit: cover;
    border-radius: 8px;
    flex-shrink: 0;
    border: 1px solid var(--line-strong);
  }
</style>
