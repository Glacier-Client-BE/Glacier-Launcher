<script module lang="ts">
  import { convertFileSrc } from '@tauri-apps/api/core'
  import type { Game, PackPart } from './api'

  type Spec = Game['packs']['parts'][number]

  /** A part's place: the game's own, then what the pack says (unsaid keys arrive as null). */
  export function placeOf(spec: Spec, own?: PackPart): PackPart {
    const said = Object.entries(own ?? {}).filter(([, value]) => value != null)
    return { anchor: spec?.anchor, offset: spec?.offset, size: 1, alpha: 1, visible: true, ...Object.fromEntries(said) }
  }

  /** A picture on disk; `stamp` makes a repainted file load again. */
  export const fileUrl = (path: string, stamp: number) => `${convertFileSrc(path)}?v=${stamp}`
</script>

<script lang="ts">
  import { asset } from './api'

  let {
    game,
    pieces = {},
    colors = {},
    parts = {},
    caption = '',
  }: {
    game: Game
    pieces?: Record<string, string>
    colors?: Record<string, string>
    parts?: Record<string, PackPart>
    caption?: string
  } = $props()

  const H = 720
  let wide = $state(false)
  let boardW = $derived(wide ? 1600 : 1280)
  let width = $state(0)

  let color = $derived(
    Object.fromEntries(game.packs.colors.map((c) => [c.key, colors[c.key] ?? c.default])) as Record<string, string>,
  )

  let vars = $derived(Object.entries(color).map(([key, value]) => `--${key}:${value}`).join(';'))

  const url = (name: string) => pieces[name] ?? asset(game.id, `ui/${name}.png`)

  function fallback(e: Event, name: string) {
    const img = e.currentTarget as HTMLImageElement
    const original = asset(game.id, `ui/${name}.png`)
    if (!img.src.endsWith(original)) img.src = original
  }

  /** The same places as the CSS the pack editor writes (`css` in crates/gl-games/src/packs.rs). */
  function place(name: string): string {
    const spec = game.packs.parts.find((p) => p.name === name)
    if (!spec) return 'display:none'
    const p = placeOf(spec, parts[name])
    const [x, y] = p.offset
    const across = p.anchor.includes('left')
      ? `left:${x}px`
      : p.anchor.includes('right')
        ? `right:${-x}px`
        : spec.width
          ? `left:50%;margin-left:${x - spec.width / 2}px`
          : `left:${x}px;right:${-x}px;align-items:center;justify-content:center`
    const down = p.anchor.startsWith('top') ? `top:${y}px` : p.anchor.startsWith('bottom') ? `bottom:${-y}px` : `top:50%;margin-top:${y}px`
    const hidden = !p.visible && spec.canHide
    return `${across};${down};transform:scale(${p.size});opacity:${p.alpha};${hidden ? 'display:none' : ''}`
  }

  const back = (name: string) => `background-image:url("${url(name)}")`
</script>

{#snippet piece(name: string, style: string)}
  <img src={url(name)} alt="" {style} draggable="false" onerror={(e) => fallback(e, name)} />
{/snippet}

<div class="preview">
  <header>
    <h2>Preview</h2>
    <div class="ratio" role="group" aria-label="Screen shape">
      <button type="button" class:on={!wide} aria-pressed={!wide} onclick={() => (wide = false)}>16:9</button>
      <button type="button" class:on={wide} aria-pressed={wide} onclick={() => (wide = true)}>20:9</button>
    </div>
  </header>
  <div
    class="screen"
    style:aspect-ratio="{boardW} / {H}"
    bind:clientWidth={width}
    role="img"
    aria-label="{game.name}: the game screen with these pictures, {wide ? '20:9' : '16:9'}"
  >
    <div class="board" style="width:{boardW}px;height:{H}px;transform:scale({width / boardW});{vars}">
      <img class="still" src={asset(game.id, 'panorama/night/still.webp')} alt="" draggable="false" />

      <div class="part goal" style="{place('goal')};{back('plank_on')}"><span>Find the cabin</span><small>20 m</small></div>

      <div class="part column corner" style={place('corner')}>
        <div class="map"></div>
        <div class="paper" style={back('label')}>The old cabin<small>Day 3</small></div>
      </div>

      <div class="part column left" style={place('left')}>
        <div class="need" style={back('plank')}><i></i></div>
        <div class="life" style={back('plank')}>
          <div class="line hearts">
            {#each [0, 1, 2, 3, 4] as i (i)}{@render piece(i < 3 ? 'heart_full' : 'heart_empty', 'width:28px;height:28px')}{/each}
          </div>
          <div class="line">
            {#each [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] as i (i)}{@render piece(i < 6 ? 'notch_full' : 'notch_empty', 'width:12px;height:24px')}{/each}
          </div>
        </div>
      </div>

      <div class="part column middle" style={place('middle')}>
        <span class="lit">Lantern</span>
        <div class="line">
          {#each [1, 2, 3, 4, 5] as i (i)}<div class="slot" style={back(i === 1 ? 'slot_on' : 'slot')}><small>{i}</small></div>{/each}
        </div>
      </div>

      <div class="part row right" style={place('right')}><b>Tab</b><span class="lit">Backpack</span></div>
      <div class="part column messages" style={place('messages')}><span class="lit">You picked up wood</span></div>
      <div class="part row prompt" style={place('prompt')}><b>E</b><span class="lit">Open the door</span></div>
    </div>
  </div>
  {#if caption}<p>{caption}</p>{/if}
</div>

<style>
  .preview {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    padding: 16px;
    border: 1px solid var(--line);
    border-radius: 16px;
    background: var(--bg-panel);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  p {
    margin: 0;
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-dim);
  }
  .ratio {
    display: flex;
    gap: 4px;
    padding: 3px;
    border: 1px solid var(--line);
    border-radius: 12px;
  }
  .ratio button {
    height: 30px;
    padding: 0 12px;
    border: 0;
    border-radius: 9px;
    background: transparent;
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
  .ratio button.on {
    background: var(--accent);
    color: var(--on-accent);
  }
  .ratio button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .screen {
    position: relative;
    width: 100%;
    overflow: hidden;
    border-radius: 12px;
    background: var(--bg-inset);
  }
  .board {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
    font-family: 'Laterne', serif;
    font-size: 16px;
    line-height: 1.25;
    color: var(--chalk);
    user-select: none;
    pointer-events: none;
  }
  .still {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .part {
    position: absolute;
    display: flex;
  }
  .part :global(img) {
    display: block;
    object-fit: contain;
  }
  .part,
  .part div {
    background-size: 100% 100%;
  }
  small {
    font-size: 14px;
  }
  .column {
    flex-direction: column;
    gap: 8px;
  }
  .row {
    align-items: center;
    gap: 8px;
  }
  .line {
    display: flex;
    gap: 4px;
  }
  .lit {
    text-shadow: 0 1px 3px #000;
  }
  .goal {
    box-sizing: border-box;
    width: 400px;
    min-height: 56px;
    padding: 14px 28px 14px 44px;
    align-items: center;
    justify-content: space-between !important;
    font-size: 17px;
  }
  .goal span {
    color: var(--lamp);
  }
  .goal small {
    color: var(--chalk-2);
  }
  .corner {
    align-items: center;
    gap: 16px;
  }
  .map {
    width: 136px;
    height: 136px;
    border: 3px solid var(--dark);
    border-radius: 50%;
    background: var(--chalk-3);
    box-sizing: border-box;
  }
  .paper {
    display: flex;
    flex-direction: column;
    padding: 6px 20px 8px;
    text-align: center;
    color: var(--ink);
  }
  .paper small {
    color: var(--ink-2);
  }
  .left {
    align-items: flex-start;
    gap: 2px;
  }
  .need {
    box-sizing: border-box;
    width: 180px;
    height: 22px;
    padding: 8px 16px 8px 48px;
  }
  .need i {
    display: block;
    width: 60%;
    height: 6px;
    border-radius: 3px;
    background: var(--chalk-2);
  }
  .life {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
    box-sizing: border-box;
    width: 232px;
    height: 84px;
    padding: 12px 24px 12px 36px;
  }
  .life .line {
    gap: 2px;
  }
  .life .hearts {
    gap: 4px;
  }
  .middle,
  .messages {
    align-items: center;
  }
  .slot {
    display: flex;
    align-items: flex-end;
    justify-content: flex-end;
    box-sizing: border-box;
    width: 64px;
    height: 64px;
    padding: 0 8px 4px 0;
    color: var(--chalk-2);
  }
  .part b {
    min-width: 24px;
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--chalk);
    color: var(--ink);
    font-size: 14px;
    font-weight: 400;
    text-align: center;
    box-sizing: border-box;
  }
  .prompt {
    font-size: 18px;
  }
</style>
