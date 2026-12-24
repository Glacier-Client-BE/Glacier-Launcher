<script lang="ts">
  /** Settings > Discord: what others see, with a preview from the backend. */
  import { onMount } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import Toggle from './components/Toggle.svelte'
  import type { LauncherSettings } from './settings'

  type Mode = 'all' | 'game' | 'playing'
  // Until settings.ts has these keys.
  type Settings = LauncherSettings & {
    DiscordPresenceMode?: Mode
    DiscordShowVersion?: boolean
    DiscordShowServer?: boolean
    DiscordShowTime?: boolean
    DiscordShowButton?: boolean
    DiscordCustomText?: string
  }
  type Tab = 'launcher' | 'bedrock' | 'java' | 'horizon' | 'glacier'
  type Preview = {
    name: string
    details: string
    state: string
    image: string
    image_text: string
    shows_time: boolean
    button: string | null
  }
  type FlagKey = 'DiscordShowVersion' | 'DiscordShowServer' | 'DiscordShowTime' | 'DiscordShowButton'

  let { settings, onChange }: { settings: LauncherSettings; onChange: (s: LauncherSettings) => void } = $props()

  const s = $derived(settings as Settings)
  const mode = $derived<Mode>(s.DiscordPresenceMode ?? 'all')

  // The preview is made from the saved settings, so ask again once a save is done.
  let saved = $state(0)

  function update<K extends keyof Settings>(key: K, value: Settings[K]) {
    // The app's save returns a promise, although the prop type says void.
    const done: unknown = onChange({ ...s, [key]: value } as LauncherSettings)
    Promise.resolve(done).finally(() => saved++)
  }

  const MODES: { id: Mode; label: string; hint: string }[] = [
    { id: 'all', label: 'Everything I turn on below', hint: 'Game, version, client and server' },
    { id: 'game', label: 'Only the game', hint: '"Playing Minecraft", nothing else' },
    { id: 'playing', label: 'Only while I play', hint: 'Nothing while the launcher is just open' },
  ]
  const DETAILS: { key: FlagKey; label: string; hint: string; fallback: boolean }[] = [
    { key: 'DiscordShowVersion', label: 'Version and client', hint: 'Which version and client you play', fallback: true },
    { key: 'DiscordShowServer', label: 'Server or world name', hint: 'Others can read the server address', fallback: false },
    { key: 'DiscordShowTime', label: 'Time played', hint: 'Counts from the start of the game', fallback: true },
    { key: 'DiscordShowButton', label: '"Get Glacier" button', hint: 'A link under your status', fallback: true },
  ]
  const TABS: { id: Tab; label: string }[] = [
    { id: 'launcher', label: 'Launcher' },
    { id: 'bedrock', label: 'Bedrock' },
    { id: 'java', label: 'Java' },
    { id: 'horizon', label: 'Horizon' },
    { id: 'glacier', label: 'Glacier Games' },
  ]

  /** Toggle has no label prop, so name its switch from here. */
  function named(node: HTMLElement, label: string) {
    node.querySelector('[role="switch"]')?.setAttribute('aria-label', label)
  }

  // --- preview ---------------------------------------------------------
  let tab = $state<Tab>('java')
  let preview = $state<Preview | null>(null)
  let previewState = $state<'loading' | 'ready' | 'failed'>('loading')
  let previewRequest = 0

  const previewKey = $derived(
    JSON.stringify([
      s.DiscordRichPresence,
      mode,
      s.DiscordShowVersion,
      s.DiscordShowServer,
      s.DiscordShowTime,
      s.DiscordShowButton,
      s.DiscordCustomText,
    ]),
  )

  $effect(() => {
    void previewKey
    void saved
    const edition = tab
    const mine = ++previewRequest
    const timer = setTimeout(async () => {
      try {
        const result = await invoke<Preview | null>('discord_preview', { edition })
        if (mine !== previewRequest) return
        preview = result
        previewState = 'ready'
      } catch {
        if (mine !== previewRequest) return
        preview = null
        previewState = 'failed'
      }
    }, 150)
    return () => clearTimeout(timer)
  })

  function picture(p: Preview): string {
    const key = p.image.toLowerCase()
    if (key.includes('horizon') || (tab === 'horizon' && !key.includes('glacier'))) return '/images/clients/horizon.svg'
    if (key.includes('glacier')) return '/images/icon.png'
    if (key.includes('java')) return '/images/mc-java-logo.png'
    return '/images/mc-logo.png'
  }

  // --- connection ------------------------------------------------------
  let connected = $state<boolean | null>(null)

  async function refreshStatus() {
    try {
      connected = (await invoke<{ connected: boolean }>('discord_status')).connected
    } catch {
      connected = null
    }
  }

  onMount(() => {
    let timer: ReturnType<typeof setInterval> | undefined
    function watch() {
      clearInterval(timer)
      if (document.visibilityState !== 'visible') return
      refreshStatus()
      timer = setInterval(refreshStatus, 5000)
    }
    watch()
    document.addEventListener('visibilitychange', watch)
    return () => {
      clearInterval(timer)
      document.removeEventListener('visibilitychange', watch)
    }
  })

  const caption = $derived(
    !s.DiscordRichPresence
      ? 'Off. Nothing is sent to Discord.'
      : connected === null
        ? 'Looking for Discord...'
        : connected
          ? 'Connected to the Discord app on this PC'
          : 'Discord is not open. It connects by itself when you start it.',
  )

  // --- account ---------------------------------------------------------
  let accountBusy = $state(false)
  let accountError = $state('')

  async function toggleAccount() {
    if (accountBusy) return
    accountBusy = true
    accountError = ''
    const signedIn = s.DiscordLoggedIn
    try {
      if (signedIn) {
        await invoke('logout_discord')
        onChange({ ...settings, DiscordLoggedIn: false, DiscordUsername: '', DiscordAvatar: '' })
      } else {
        const profile = await invoke<{ username: string; avatar: string }>('login_discord')
        onChange({ ...settings, DiscordLoggedIn: true, DiscordUsername: profile.username, DiscordAvatar: profile.avatar })
      }
    } catch (e) {
      accountError = `Couldn't ${signedIn ? 'sign out' : 'sign in'}: ${e}`
    } finally {
      accountBusy = false
    }
  }
</script>

<div class="dc-root">
  <div class="dc-grid">
    <div class="col">
      <section class="card row">
        <div class="meta">
          <span class="title">Show what I play on Discord</span>
          <span class="hint" role="status">{caption}</span>
        </div>
        <span use:named={'Show what I play on Discord'}>
          <Toggle on={s.DiscordRichPresence} onChanged={(v) => update('DiscordRichPresence', v)} />
        </span>
      </section>

      <section class="card">
        <h3 class="title" id="dc-mode">How much others see</h3>
        <div class="choices" role="radiogroup" aria-labelledby="dc-mode">
          {#each MODES as m (m.id)}
            <label class="choice" class:selected={mode === m.id}>
              <input type="radio" name="gl-discord-mode" checked={mode === m.id} onchange={() => update('DiscordPresenceMode', m.id)} />
              <span class="meta">
                <span class="title">{m.label}</span>
                <span class="hint">{m.hint}</span>
              </span>
            </label>
          {/each}
        </div>
      </section>

      <section class="card">
        <h3 class="title">Details</h3>
        {#if mode === 'game'}
          <p class="hint">"Only the game" is chosen, so no details are shown. Choose another option above to use them.</p>
        {/if}
        {#each DETAILS as d (d.key)}
          {@const on = s[d.key] ?? d.fallback}
          <div class="row line">
            <div class="meta">
              <span class="title">{d.label}</span>
              <span class="hint">{d.hint}</span>
            </div>
            <span class="switch" class:off={mode === 'game'} inert={mode === 'game'} use:named={d.label}>
              <Toggle {on} onChanged={(v) => update(d.key, v)} />
            </span>
          </div>
        {/each}
        <div class="row line wrap">
          <div class="meta">
            <label class="title" for="dc-text">Own text</label>
            <span class="hint" id="dc-text-hint">
              {mode === 'playing' ? 'Not used: nothing is shown while you are in the launcher' : 'Shown while you are in the launcher'}
            </span>
          </div>
          <input
            id="dc-text"
            class="field"
            type="text"
            maxlength="60"
            aria-describedby="dc-text-hint"
            disabled={mode !== 'all'}
            value={s.DiscordCustomText ?? ''}
            oninput={(e) => update('DiscordCustomText', e.currentTarget.value)}
          />
        </div>
      </section>
    </div>

    <div class="col">
      <section class="card">
        <div class="head">
          <h3 class="title">Preview</h3>
          <span class="hint">What friends see</span>
        </div>
        <div class="activity" id="dc-preview" role="tabpanel" aria-label="Preview">
          {#if preview}
            <span class="hint">Playing</span>
            <div class="game">
              <img src={picture(preview)} alt={preview.image_text} width="64" height="64" />
              <div class="lines">
                <span class="title">{preview.name}</span>
                {#if preview.details}<span>{preview.details}</span>{/if}
                {#if preview.state}<span>{preview.state}</span>{/if}
                {#if preview.shows_time}<span class="time">0:42:10</span>{/if}
              </div>
            </div>
            {#if preview.button}<span class="fake-button">{preview.button}</span>{/if}
          {:else}
            <span class="hint">
              {previewState === 'loading' ? 'Loading...' : previewState === 'failed' ? "Couldn't load the preview." : 'Nothing is shown'}
            </span>
          {/if}
        </div>
        <div class="tabs" role="tablist" aria-label="Preview for">
          {#each TABS as item, i (item.id)}
            <button
              type="button"
              role="tab"
              id="dc-tab-{item.id}"
              aria-selected={tab === item.id}
              aria-controls="dc-preview"
              tabindex={tab === item.id ? 0 : -1}
              class:active={tab === item.id}
              onclick={() => (tab = item.id)}
              onkeydown={(e) => {
                const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0
                if (!step) return
                e.preventDefault()
                tab = TABS[(i + step + TABS.length) % TABS.length].id
                document.getElementById(`dc-tab-${tab}`)?.focus()
              }}>{item.label}</button
            >
          {/each}
        </div>
        <p class="hint">You do not see your own buttons in Discord. Friends do.</p>
      </section>

      <section class="card">
        <h3 class="title">Account</h3>
        <div class="row">
          <div class="meta">
            <span class="title">{s.DiscordLoggedIn ? s.DiscordUsername : 'Not signed in'}</span>
            <span class="hint">{s.DiscordLoggedIn ? 'Signed in with Discord' : 'Only needed to show your Discord name in Glacier'}</span>
          </div>
          <button type="button" class="btn btn-secondary" disabled={accountBusy} onclick={toggleAccount}>
            {accountBusy ? 'Working...' : s.DiscordLoggedIn ? 'Sign out' : 'Sign in'}
          </button>
        </div>
        {#if accountError}<p class="error" role="alert">{accountError}</p>{/if}
      </section>
    </div>
  </div>
</div>

<style>
  .dc-root {
    container-type: inline-size;
    width: 100%;
    min-width: 0;
  }
  .dc-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 330px;
    gap: 16px;
    align-items: start;
  }
  @container (max-width: 700px) {
    .dc-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  h3,
  p {
    margin: 0;
  }
  .title {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .hint {
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-dim);
  }
  .row {
    display: flex;
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .line {
    border-top: 1px solid var(--line);
    padding-top: 12px;
  }
  .wrap {
    flex-wrap: wrap;
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .meta {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .switch.off {
    opacity: 0.45;
  }
  .choices {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .choice {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 14px;
    border-radius: 12px;
    background: var(--bg-inset);
    border: 1px solid var(--line);
    cursor: pointer;
  }
  .choice.selected {
    background: var(--accent-bg);
    border-color: var(--accent);
  }
  .choice input {
    margin: 2px 0 0;
    accent-color: var(--accent);
    flex: none;
  }
  .field {
    flex: 1 1 200px;
    max-width: 260px;
    min-width: 0;
    height: 36px;
    padding: 0 12px;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: var(--bg-inset);
    color: var(--text);
    font: 13px var(--font-body);
  }
  .field:disabled {
    color: var(--text-dim);
    cursor: default;
  }
  .activity {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px;
    border-radius: 12px;
    background: var(--bg-inset);
  }
  .game {
    display: flex;
    gap: 12px;
  }
  .game img {
    width: 64px;
    height: 64px;
    flex: none;
    object-fit: contain;
    border-radius: 10px;
    background: var(--bg-raised);
  }
  .lines {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    font-size: 13px;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .time {
    color: var(--ok-text);
  }
  .fake-button {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 34px;
    border-radius: 8px;
    background: var(--bg-raised);
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 4px;
    border-radius: 12px;
    background: var(--bg-inset);
  }
  .tabs button {
    flex: 1;
    height: 32px;
    padding: 0 8px;
    border: 0;
    border-radius: 9px;
    background: transparent;
    color: var(--text-muted);
    font: 600 13px var(--font-body);
    cursor: pointer;
  }
  .tabs button.active {
    background: var(--accent);
    color: var(--on-accent);
  }
  .error {
    font-size: 12px;
    color: var(--red);
    overflow-wrap: anywhere;
  }
</style>
