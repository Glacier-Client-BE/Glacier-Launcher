<script lang="ts">
  import { convertFileSrc, invoke } from '@tauri-apps/api/core'
  import { onDestroy } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import { asset, gameMods, gamePacks, gameSaves, versionName, when, type GameMod, type GamePack, type GameSaves } from './games/api'
  import { gameState } from './games/state.svelte'
  import { look, saveLook, turns } from './games/look.svelte'

  /** The page of one game: Play in front of its panorama, and what is in use. */
  let {
    launching,
    onBack,
    onNavigate,
    onPlay,
    onToast = () => {},
  }: {
    launching: boolean
    onBack: () => void
    onNavigate: (view: string) => void
    onPlay: (noMods?: boolean) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  const game = $derived(gameState.game)
  const status = $derived(gameState.status)

  let saves = $state<GameSaves | null>(null)
  let packs = $state<GamePack[]>([])
  let mods = $state<GameMod[]>([])
  let menuOpen = $state(false)
  let stopping = $state(false)

  // Read again when the game starts or ends: it writes its save itself.
  $effect(() => {
    const id = game?.id
    void status?.running
    if (!id) return
    let live = true
    gameSaves(id)
      .then((s) => live && (saves = s))
      .catch(() => live && (saves = null))
    gamePacks(id)
      .then((p) => {
        if (live) packs = p.active.map((a) => p.packs.find((x) => x.uuid === a.uuid)).filter((x): x is GamePack => !!x)
      })
      .catch(() => live && (packs = []))
    gameMods(id)
      .then((m) => live && (mods = m.mods.filter((x) => x.on)))
      .catch(() => live && (mods = []))
    return () => {
      live = false
    }
  })

  function playtime(seconds: number): string {
    const minutes = Math.round(seconds / 60)
    if (minutes < 1) return ''
    return minutes < 60 ? `${minutes} min in all` : `${Math.floor(minutes / 60)} h ${minutes % 60} min in all`
  }

  const line = $derived.by(() => {
    if (!status) return gameState.error
    if (!status.installed) return status.hasSource ? 'Not installed on this PC' : 'Not out yet. You can add it from a file.'
    const parts = [versionName(status.installed.version)]
    if (status.lastPlayed) parts.push(`last played ${when(status.lastPlayed).replace(/^[TY]/, (c) => c.toLowerCase())}`)
    const all = playtime(status.playtimeSeconds)
    if (all) parts.push(all)
    return parts.join(', ')
  })

  const label = $derived(
    !status || launching
      ? launching
        ? 'Starting'
        : 'Play'
      : status.running
        ? 'Running'
        : status.installed
          ? 'Play'
          : status.hasSource
            ? 'Install'
            : 'Add the game',
  )

  const news = $derived(status?.updateAvailable && status.latest ? status.latest : (status?.installed ?? status?.latest ?? null))
  const run = $derived(saves?.files.find((f) => f.file === 'save.txt'))
  const others = (count: number) => (count > 1 ? `, ${count - 1} more` : '')

  async function stop() {
    if (!game || stopping) return
    stopping = true
    try {
      await invoke('game_stop', { game: game.id })
    } catch (e) {
      onToast(String(e), 'error')
    } finally {
      stopping = false
    }
  }

  async function openFolder() {
    menuOpen = false
    if (!status) return
    try {
      await invoke('open_folder', { path: status.dataDir })
    } catch {
      onToast('The folder is made when the game runs for the first time.', 'info')
    }
  }

  const MOODS: Record<string, string> = { night: 'Night', dusk: 'Dusk', day: 'Day' }

  // The title music, only when asked for, and never over the running game.
  let music: HTMLAudioElement | null = null
  $effect(() => {
    const wanted = look.music && !!game && !status?.running && !launching
    if (!wanted) {
      music?.pause()
      return
    }
    music ??= new Audio(asset(game!.id, 'title.m4a'))
    music.loop = true
    music.volume = 0.4
    const follow = () => {
      if (document.hidden) music?.pause()
      else void music?.play().catch(() => {})
    }
    follow()
    document.addEventListener('visibilitychange', follow)
    return () => document.removeEventListener('visibilitychange', follow)
  })
  onDestroy(() => {
    music?.pause()
    music = null
  })
</script>

<svelte:window
  onkeydowncapture={(e) => {
    if (menuOpen && e.key === 'Escape') {
      e.stopImmediatePropagation()
      menuOpen = false
    }
  }}
/>

{#if game}
  <PanelHeader title={game.name} {onBack} />
  <div class="game">
    <div class="lead">
      <img class="word" src={asset(game.id, 'wordmark.webp')} alt={game.name} />
      <div class="play">
        <button
          type="button"
          class="go"
          disabled={!status || launching || status.running || status.busy}
          onclick={() => (status?.installed ? onPlay() : onNavigate('games-versions'))}
        >
          {#if launching}
            <span class="spinner"></span>
          {:else if status?.installed}
            <svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 4v16l13-8z" /></svg>
          {/if}
          {label}
        </button>
        {#if status?.running}
          <button type="button" class="more" onclick={stop} disabled={stopping} aria-label="Stop the game" data-tooltip="Stop the game">
            <i class="fa-solid fa-stop"></i>
          </button>
        {/if}
        <div class="holder">
          <button
            type="button"
            class="more"
            aria-label="More"
            data-tooltip="More"
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            onclick={() => (menuOpen = !menuOpen)}
          >
            <i class="fa-solid fa-ellipsis"></i>
          </button>
          {#if menuOpen}
            <div class="notif-backdrop" role="presentation" onclick={() => (menuOpen = false)}></div>
            <div class="home-more-menu game-menu" role="menu" tabindex="-1">
              <button type="button" role="menuitem" onclick={() => onNavigate('games-versions')}>Versions</button>
              <button type="button" role="menuitem" onclick={() => onNavigate('games-saves')}>Saves and settings</button>
              <button type="button" role="menuitem" onclick={openFolder}>Open folder</button>
              {#if status?.installed && status.supportsNoMods && mods.length}
                <button type="button" role="menuitem" disabled={status.running || launching} onclick={() => { menuOpen = false; onPlay(true) }}>Play without mods</button>
              {/if}
              <button type="button" role="menuitemcheckbox" aria-checked={look.music} onclick={() => saveLook({ music: !look.music })}>
                <i class="fa-solid {look.music ? 'fa-check' : 'fa-music'}"></i>Title music
              </button>
              <button type="button" role="menuitemcheckbox" aria-checked={turns()} onclick={() => saveLook({ turn: !turns() })}>
                <i class="fa-solid {turns() ? 'fa-check' : 'fa-panorama'}"></i>Turn the view
              </button>
              <label class="mood">
                Time of day
                <select class="setting-select" value={look.mood || game.background.default} onchange={(e) => saveLook({ mood: e.currentTarget.value })}>
                  {#each game.background.moods as m (m)}<option value={m}>{MOODS[m] ?? m}</option>{/each}
                  <option value="auto">Follow the clock</option>
                </select>
              </label>
            </div>
          {/if}
        </div>
      </div>
      {#if gameState.progress}
        <button type="button" class="progress" onclick={() => onNavigate('games-versions')}>
          <span>{gameState.progress.stage}</span>
          <span class="bar"><span style="transform: scaleX({gameState.progress.percent / 100})"></span></span>
        </button>
      {:else}
        <p class="line">{line}</p>
      {/if}
      {#if status?.lastExit?.crashed && !status.running}
        <button type="button" class="notice" onclick={() => onNavigate('games-versions')}>
          <i class="fa-solid fa-triangle-exclamation" aria-hidden="true"></i>The game closed with an error. See what happened
        </button>
      {:else if status?.updateAvailable && status.latest}
        <button type="button" class="notice" onclick={() => onNavigate('games-versions')}>
          <i class="fa-solid fa-arrow-up" aria-hidden="true"></i>Version {status.latest.version} is ready
        </button>
      {/if}
    </div>

    <div class="cards">
      <section>
        <h2>
          {news?.notes.length ? `New in ${news.version}` : 'The game'}
          {#if game.teaser}<button type="button" class="link" onclick={() => invoke('open_url', { url: game.teaser })}>Watch the teaser</button>{/if}
        </h2>
        {#if news?.notes.length}
          <ul>
            {#each news.notes.slice(0, 3) as note (note)}<li>{note}</li>{/each}
          </ul>
        {:else}
          <p>{game.description}</p>
        {/if}
      </section>
      <section>
        <h2>Your run</h2>
        <button type="button" class="row" onclick={() => onNavigate('games-saves')}>
          <span><strong>Saved run</strong><small>{run?.exists && run.modified ? when(run.modified) : 'None yet'}</small></span>
          <i class="fa-solid fa-chevron-right" aria-hidden="true"></i>
        </button>
        <button type="button" class="row" onclick={() => onNavigate('games-saves')}>
          <span><strong>Achievements</strong><small>{saves ? `${saves.achievements.unlocked} of ${saves.achievements.total} found` : ''}</small></span>
          <i class="fa-solid fa-chevron-right" aria-hidden="true"></i>
        </button>
      </section>
      <section>
        <h2>In use</h2>
        <button type="button" class="row" onclick={() => onNavigate('games-packs')}>
          {#if packs[0]?.icon}<img src={convertFileSrc(packs[0].icon)} alt="" />{/if}
          <span><strong>Texture packs</strong><small>{packs.length ? packs[0].name + others(packs.length) : 'The look of the game'}</small></span>
          <i class="fa-solid fa-chevron-right" aria-hidden="true"></i>
        </button>
        <button type="button" class="row" onclick={() => onNavigate('games-mods')}>
          <span><strong>Mods</strong><small>{mods.length ? mods[mods.length - 1].name + others(mods.length) : 'None'}</small></span>
          <i class="fa-solid fa-chevron-right" aria-hidden="true"></i>
        </button>
      </section>
    </div>
  </div>
{:else if gameState.error}
  <PanelHeader title="Glacier Games" {onBack} />
  <div class="empty-state"><span>{gameState.error}</span></div>
{/if}

<style>
  /* Stands on a dark picture in every theme, so its colours are the game's own. */
  .game {
    --chalk: #ede3cf;
    --chalk-2: #c9ba9e;
    height: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding: 8px 24px 24px;
    overflow-y: auto;
    color: var(--chalk);
  }
  .lead {
    margin: auto 0;
    width: min(430px, 100%);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
  }
  .word {
    width: min(380px, 80%);
    margin-bottom: 12px;
  }
  .play {
    width: 100%;
    display: flex;
    gap: 10px;
  }
  .go {
    flex: 1;
    height: 56px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    border: 0;
    border-radius: 12px;
    background: var(--accent);
    color: var(--on-accent);
    font: 600 16px var(--font-body);
    cursor: pointer;
    transition: background-color 150ms ease-out;
  }
  .go:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .go:disabled {
    background: #3a332a;
    color: var(--chalk-2);
    cursor: default;
  }
  .more {
    width: 56px;
    height: 56px;
    border-radius: 12px;
    border: 1px solid rgba(237, 227, 207, 0.18);
    background: rgba(13, 17, 21, 0.82);
    color: var(--chalk);
    font-size: 16px;
    cursor: pointer;
  }
  .more:hover:not(:disabled) {
    background: #242019;
  }
  .holder {
    position: relative;
  }
  .game-menu {
    top: 62px;
    left: auto;
    right: 0;
  }
  .game-menu button:disabled {
    color: var(--text-dim);
    cursor: default;
  }
  .mood {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 4px 4px 4px 8px;
    font: 600 12px var(--font-body);
    color: var(--text-muted);
  }
  .line {
    margin: 0;
    font-size: 13px;
    color: var(--chalk);
    min-height: 20px;
  }
  .notice,
  .link {
    border: 0;
    padding: 0;
    background: none;
    color: #f0c27a;
    font: 600 13px var(--font-body);
    cursor: pointer;
  }
  .notice {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .link {
    margin-left: auto;
    font-size: 12px;
  }
  .notice:hover,
  .link:hover {
    text-decoration: underline;
  }
  .progress {
    width: 100%;
    border: 0;
    padding: 0;
    background: none;
    color: var(--chalk);
    font: 500 13px var(--font-body);
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 8px;
    cursor: pointer;
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    overflow: hidden;
    background: rgba(237, 227, 207, 0.2);
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform 200ms ease-out;
  }
  .cards {
    display: grid;
    grid-template-columns: 1.5fr 1fr 1fr;
    gap: 12px;
  }
  section {
    min-width: 0;
    padding: 14px 16px;
    border-radius: 16px;
    border: 1px solid rgba(237, 227, 207, 0.1);
    background: rgba(13, 17, 21, 0.86);
  }
  h2 {
    margin: 0 0 8px;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 14px;
    font-weight: 600;
  }
  section ul,
  section p {
    margin: 0;
    padding: 0;
    font-size: 13px;
    line-height: 1.6;
    color: var(--chalk-2);
  }
  section ul {
    padding-left: 18px;
  }
  .row {
    width: 100%;
    min-height: 48px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .row + .row {
    border-top: 1px solid rgba(237, 227, 207, 0.1);
  }
  .row img {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    object-fit: cover;
  }
  .row span {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .row strong {
    font-size: 13px;
    font-weight: 600;
  }
  .row small {
    font-size: 12px;
    color: var(--chalk-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row i {
    font-size: 11px;
    color: var(--chalk-2);
  }
  .row:hover i {
    color: var(--accent);
  }
  .game button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
