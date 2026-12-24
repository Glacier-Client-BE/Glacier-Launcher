<script module lang="ts">
  import { convertFileSrc } from '@tauri-apps/api/core'
  import type { PackPart } from './api'

  const part = (anchor: string, x: number, y: number): PackPart => ({
    anchor,
    offset: [x, y],
    size: 1,
    alpha: 1,
    visible: true,
  })

  /** Where the game puts its parts when no pack says otherwise (board 810 high). */
  export const DEFAULT_PARTS: Record<string, PackPart> = {
    sign: part('top_left', 24, 0),
    guide: part('right_middle', -24, 0),
    body: part('top_left', 24, 200),
    minimap: part('bottom_left', 24, -24),
    calendar: part('top_right', -24, 24),
    wheel: part('bottom_right', -24, -24),
    prompt: part('bottom_middle', 0, -48),
    messages: part('left_middle', 24, 0),
    goal: part('top_middle', 0, 24),
  }

  /** A part's place: the game's own, then what the pack says (unsaid keys arrive as null). */
  export function placeOf(name: string, own?: PackPart): PackPart {
    const said = Object.entries(own ?? {}).filter(([, value]) => value != null)
    return { ...DEFAULT_PARTS[name], ...Object.fromEntries(said) }
  }

  /** A picture on disk; `stamp` makes a repainted file load again. */
  export const fileUrl = (path: string, stamp: number) => `${convertFileSrc(path)}?v=${stamp}`
</script>

<script lang="ts">
  import { asset, type Game } from './api'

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

  const H = 810
  let wide = $state(false)
  let boardW = $derived(wide ? 1800 : 1440)
  let width = $state(0)

  let color = $derived(
    Object.fromEntries(game.packs.colors.map((c) => [c.key, colors[c.key] ?? c.default])) as Record<string, string>,
  )

  const url = (name: string) => pieces[name] ?? asset(game.id, `ui/${name}.png`)

  function fallback(e: Event, name: string) {
    const img = e.currentTarget as HTMLImageElement
    const original = asset(game.id, `ui/${name}.png`)
    if (!img.src.endsWith(original)) img.src = original
  }

  /** The part's own corner sits on the same corner of the screen, moved by the offset. */
  function place(name: string, w: number, h: number): string {
    const p = placeOf(name, parts[name])
    const fx = p.anchor.endsWith('left') || p.anchor === 'left_middle' ? 0 : p.anchor.includes('right') ? 1 : 0.5
    const fy = p.anchor.startsWith('top') ? 0 : p.anchor.startsWith('bottom') ? 1 : 0.5
    const left = fx * (boardW - w * p.size) + p.offset[0]
    const top = fy * (H - h * p.size) + p.offset[1]
    const hidden = !p.visible && name !== 'sign' && name !== 'prompt'
    return `left:${left}px;top:${top}px;width:${w}px;height:${h}px;transform:scale(${p.size});opacity:${p.alpha};${hidden ? 'display:none' : ''}`
  }
</script>

{#snippet piece(name: string, style: string)}
  <img src={url(name)} alt="" {style} draggable="false" onerror={(e) => fallback(e, name)} />
{/snippet}

{#snippet board(name: string, w: number, h: number, base: string, text: string, textColor: string)}
  <div class="part" style={place(name, w, h)}>
    {@render piece(base, `left:0;top:0;width:${w}px;height:${h}px`)}
    <span style:color={textColor}>{text}</span>
  </div>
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
    <div class="board" style="width:{boardW}px;height:{H}px;transform:scale({width / boardW})">
      <img class="still" src={asset(game.id, 'panorama/night/still.webp')} alt="" draggable="false" />

      <div class="part" style={place('sign', 336, 176)}>
        {@render piece('sign', 'left:0;top:0;width:336px;height:176px')}
        {#each [0, 1, 2, 3, 4] as i (i)}
          {@render piece(i < 3 ? 'heart_full' : 'heart_empty', `left:${40 + i * 34}px;top:28px;width:28px;height:28px`)}
        {/each}
        {#each [76, 124] as y (y)}
          {#each [0, 1, 2, 3, 4, 5, 6, 7] as i (i)}
            {@render piece(i < 5 ? 'notch_full' : 'notch_empty', `left:${40 + i * 22}px;top:${y}px;width:18px;height:28px;object-fit:contain`)}
          {/each}
        {/each}
      </div>

      <div class="part" style={place('wheel', 272, 272)}>
        {@render piece('wheel', 'left:0;top:0;width:272px;height:272px')}
      </div>

      <div class="part" style={place('prompt', 240, 48)}>
        {@render piece('label', 'left:48px;top:0;width:192px;height:48px')}
        {@render piece('key', 'left:0;top:4px;width:40px;height:40px')}
        <b style:color={color.ink}>E</b>
        <span class="beside" style:color={color.ink}>Open the door</span>
      </div>

      <div class="part" style={place('minimap', 288, 228)}>
        {@render piece('note', 'left:0;top:0;width:288px;height:228px')}
        <span style:color={color.ink}>Map</span>
      </div>

      {@render board('calendar', 176, 48, 'label', 'Day 3', color.ink)}
      {@render board('goal', 320, 48, 'plank', 'Find the cabin', color.accent)}
      {@render board('messages', 288, 48, 'plank', 'You picked up wood', color.text)}
      {@render board('guide', 224, 48, 'label', 'Guide', color.ink)}
      {@render board('body', 224, 48, 'plank', 'Warm and fed', color.text_2)}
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
    font-size: 22px;
    line-height: 48px;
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
    transform-origin: 0 0;
  }
  .part :global(img) {
    position: absolute;
    display: block;
    max-width: none;
  }
  .part span,
  .part b {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    text-align: center;
    white-space: nowrap;
  }
  .part b {
    right: auto;
    width: 40px;
  }
  .part .beside {
    left: 48px;
  }
</style>
