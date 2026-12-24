<script lang="ts">
  import { asset, gameStatus, processKey, versionName, type Game, type GameStatus } from './games/api'
  import { gameState } from './games/state.svelte'
  import { listen } from '@tauri-apps/api/event'
  import { onMount } from 'svelte'

  /** Home of the Glacier Games side: every game as a card, and room for the next ones. */
  let { onOpen }: { onOpen: (id: string) => void } = $props()

  let states = $state<Record<string, GameStatus>>({})

  function check(list: Game[]) {
    for (const g of list) {
      gameStatus(g.id)
        .then((s) => (states[g.id] = s))
        .catch(() => {})
    }
  }

  $effect(() => check(gameState.games))

  onMount(() => {
    const stop = listen<{ instance_id: string }>('java-process-changed', (e) =>
      check(gameState.games.filter((g) => processKey(g.id) === e.payload.instance_id)),
    )
    return () => void stop.then((off) => off())
  })

  function line(s: GameStatus | undefined): string {
    if (!s) return ''
    if (s.running) return 'Running now'
    if (!s.installed) return 'Not installed'
    if (s.updateAvailable && s.latest) return `Update to ${s.latest.version} ready`
    return versionName(s.installed.version)
  }
</script>

<div class="games">
  <h1>Games by Glacier Productions</h1>
  {#if gameState.error && !gameState.games.length}
    <div class="empty-state">
      <i class="fa-solid fa-triangle-exclamation"></i>
      <span>{gameState.error}</span>
      <button type="button" class="btn-sm" onclick={() => gameState.load()}>Try again</button>
    </div>
  {:else}
    <ul>
      {#each gameState.games as g (g.id)}
        <li>
          <button type="button" class="card" style="--tint: {g.accent}" onclick={() => onOpen(g.id)}>
            <img src={asset(g.id, 'cover.webp')} alt="" decoding="async" />
            <span class="foot">
              <strong>{g.name}</strong>
              <span>{line(states[g.id])}</span>
            </span>
          </button>
        </li>
      {/each}
      <li class="card soon">
        <span class="mark"><img src="/images/icon.svg" alt="" /></span>
        <span class="foot">
          <strong>More games coming soon</strong>
          <span>They show up here when they are ready</span>
        </span>
      </li>
    </ul>
  {/if}
</div>

<style>
  .games {
    flex: 1;
    align-self: stretch;
    min-height: 0;
    overflow-y: auto;
    padding: 8px 24px 24px;
    pointer-events: auto;
  }
  h1 {
    margin: 4px 0 20px;
    font-family: var(--font-display);
    font-size: 30px;
    font-weight: 600;
    letter-spacing: -0.025em;
    color: var(--text);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(340px, 1fr));
    gap: 16px;
    max-width: 1400px;
  }
  .card {
    width: 100%;
    height: 100%;
    box-sizing: border-box;
    padding: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border-radius: 16px;
    border: 1px solid var(--line-strong);
    background: var(--bg-panel);
    color: var(--text);
    font: inherit;
    text-align: left;
  }
  button.card {
    cursor: pointer;
    transition: border-color 150ms ease-out;
  }
  button.card:hover {
    border-color: var(--tint);
  }
  button.card:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .card > img,
  .mark {
    display: block;
    width: 100%;
    aspect-ratio: 16 / 9;
    object-fit: cover;
  }
  .mark {
    display: grid;
    place-items: center;
    background: var(--bg-inset);
  }
  .mark img {
    width: 72px;
    height: 72px;
  }
  .foot {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 14px 16px 16px;
    min-height: 36px;
  }
  .foot strong {
    font-size: 15px;
    font-weight: 600;
  }
  .foot span {
    font-size: 12px;
    color: var(--text-dim);
  }
</style>
