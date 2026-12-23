<script lang="ts">
  /**
   * The player's own Java character on the home screen: the account's skin,
   * by UUID. (Bedrock has no home-screen character.)
   *
   * Cost: shows a saved picture of the posed model. The 3D library and its
   * WebGL context (which can freeze the window for 2 seconds while the driver
   * compiles) start only when the skin itself has changed, or when the pointer
   * is over the figure to turn it. Nothing animates on its own.
   */
  import { onDestroy } from 'svelte'

  let {
    javaUuid = '',
    slim = false,
    version = 0,
    paused = false,
    hidden = false,
    name = '',
    onToggle,
  }: {
    javaUuid?: string
    slim?: boolean
    /** Bumped when the skin changes, to bypass the image cache. */
    version?: number
    /** True while a panel covers the home screen. */
    paused?: boolean
    /** True when the user has hidden the character. Nothing is loaded then. */
    hidden?: boolean
    /** Minecraft name shown on the name tag. */
    name?: string
    /** Flips the persisted HomeSkinVisible setting. */
    onToggle: () => void
  } = $props()

  /** The picture of the last skin shown, kept across visits and restarts. */
  const PICTURE_KEY = 'glacier.homeSkin'
  type Picture = { key: string; texture: string; data: string }

  let canvasEl = $state<HTMLCanvasElement>()
  let picture = $state('')
  /** The live model replaces the picture once the pointer has been over it. */
  let live = $state(false)
  let skinUrl = $state('')

  type Viewer = {
    dispose(): void
    render(): void
    renderPaused: boolean
    autoRotate: boolean
    zoom: number
    fov: number
    controls: { enableZoom: boolean; enablePan: boolean }
    playerObject: { rotation: { y: number } }
    renderer: { debug: { checkShaderErrors: boolean } }
    loadSkin(url: string, opts: { model: 'slim' | 'default' | 'auto-detect' }): Promise<void>
  }
  let viewer: Viewer | null = null

  // Which texture to show.
  $effect(() => {
    const uuid = javaUuid.replace(/-/g, '')
    const v = version
    if (hidden) {
      skinUrl = ''
      return
    }
    skinUrl = uuid ? `https://mc-heads.net/skin/${uuid}${v > 0 ? `?v=${v}` : ''}` : ''
  })

  /** Goes up whenever the viewer is thrown away; older work then stops. */
  let generation = 0
  /** The one viewer being built or shown, shared by the picture and the pointer. */
  let starting: Promise<Viewer | null> | null = null

  function dispose() {
    generation++
    starting = null
    try {
      viewer?.dispose()
    } catch {
      /* already gone */
    }
    viewer = null
    live = false
  }

  function savedPicture(key: string): Picture | null {
    try {
      const saved = JSON.parse(localStorage.getItem(PICTURE_KEY) ?? 'null') as Picture | null
      return saved?.key === key ? saved : null
    } catch {
      return null
    }
  }

  /** The skin image itself, so a skin changed anywhere else is noticed too. */
  async function fetchTexture(url: string): Promise<string> {
    const res = await fetch(url)
    if (!res.ok) throw new Error(`skin: ${res.status}`)
    const blob = await res.blob()
    return new Promise((resolve, reject) => {
      const reader = new FileReader()
      reader.onload = () => resolve(reader.result as string)
      reader.onerror = () => reject(reader.error)
      reader.readAsDataURL(blob)
    })
  }

  /** Builds the posed 3D model on the canvas and draws one frame of it. */
  async function build(el: HTMLCanvasElement, url: string, model: 'slim' | 'default') {
    const mine = generation
    const { SkinViewer } = await import('skinview3d')
    if (mine !== generation) return null
    const v = new SkinViewer({ canvas: el, width: 210, height: 290 }) as unknown as Viewer
    // Asking the driver for compile errors makes it finish compiling first.
    v.renderer.debug.checkShaderErrors = false
    v.autoRotate = false
    v.fov = 40
    v.zoom = 0.95
    v.controls.enableZoom = false
    v.controls.enablePan = false
    v.playerObject.rotation.y = 0.45
    viewer = v
    await v.loadSkin(url, { model })
    if (mine !== generation) return null
    v.renderPaused = true
    v.render()
    return v
  }

  $effect(() => {
    const url = skinUrl
    const el = canvasEl
    const model = slim ? 'slim' : 'default'
    dispose()
    picture = ''
    if (!url || !el) return
    const mine = generation
    const key = `${model} ${url}`
    const saved = savedPicture(key)
    picture = saved?.data ?? ''
    // Checking for a new skin can wait until the window has settled; a first
    // picture can't.
    const timer = setTimeout(
      async () => {
        try {
          const texture = await fetchTexture(url)
          if (mine !== generation || saved?.texture === texture) return
          const v = await (starting ??= build(el, texture, model))
          if (!v) return
          // The pointer may have started this viewer with the older image.
          await v.loadSkin(texture, { model })
          if (mine !== generation) return
          v.render()
          // Right after render(), before the browser clears the drawing buffer.
          picture = el.toDataURL('image/png')
          localStorage.setItem(PICTURE_KEY, JSON.stringify({ key, texture, data: picture } satisfies Picture))
          if (!live && !hovered) dispose()
        } catch {
          // Offline: the saved picture stays.
          if (mine === generation && !live) dispose()
        }
      },
      saved ? 5000 : 0,
    )
    return () => clearTimeout(timer)
  })

  // The pointer is over the figure: swap the picture for the model and draw.
  let hovered = false
  async function setLive(on: boolean) {
    hovered = on
    if (viewer && live) {
      viewer.renderPaused = !on || paused
      return
    }
    if (!on || paused || !canvasEl || !skinUrl) return
    const mine = generation
    try {
      const v = await (starting ??= build(canvasEl, skinUrl, slim ? 'slim' : 'default'))
      if (!v || mine !== generation) return
      live = true
      v.renderPaused = !hovered || paused
    } catch {
      if (mine === generation) dispose()
    }
  }
  $effect(() => {
    if (paused && viewer) viewer.renderPaused = true
  })

  onDestroy(dispose)
</script>

{#if hidden}
  <button
    type="button"
    class="home-skin-show"
    onclick={onToggle}
    onmousedown={(e) => e.stopPropagation()}
  >
    <i class="fa-regular fa-eye"></i> Show character
  </button>
{:else if skinUrl}
  <div
    class="home-stage"
    class:ready={!!picture || live}
    role="img"
    aria-label="Your Minecraft character"
    onpointerenter={() => setLive(true)}
    onpointerleave={() => setLive(false)}
    onmousedown={(e) => e.stopPropagation()}
  >
    {#if name}
      <div class="home-tag">
        <img src="/images/mc-java-logo.png" alt="" width="16" height="16" />
        <span title={name}>{name}</span>
      </div>
    {/if}
    <div class="home-figure">
      <div class="home-spot" aria-hidden="true"></div>
      {#if picture && !live}<img class="home-picture" src={picture} alt="" draggable="false" />{/if}
      <canvas bind:this={canvasEl} class:waiting={!live}></canvas>
      <div class="home-ground" aria-hidden="true"></div>
    </div>
    <button
      type="button"
      class="home-skin-hide"
      aria-label="Hide character"
      data-tooltip="Hide character"
      data-tooltip-pos="left"
      onclick={onToggle}
      onmousedown={(e) => e.stopPropagation()}
    >
      <i class="fa-regular fa-eye-slash"></i>
    </button>
  </div>
{/if}

<style>
  /* The character stands on a lit platform directly above the launch row,
     with its name tag floating over its head: one object, not a sticker on
     the wallpaper. Everything here is static; only opacity transitions. */
  .home-stage {
    position: relative;
    width: 300px;
    margin: 0 auto -6px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    pointer-events: auto;
    opacity: 0;
    transition: opacity 0.25s ease;
  }
  .home-stage.ready {
    opacity: 1;
  }

  .home-tag {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    max-width: 100%;
    height: 28px;
    padding: 0 12px 0 8px;
    box-sizing: border-box;
    border-radius: var(--r-pill);
    background: color-mix(in srgb, var(--bg) 78%, transparent);
    border: 1px solid color-mix(in srgb, var(--text) 10%, transparent);
    color: var(--text);
    font-size: 12px;
    font-weight: 500;
  }
  .home-tag img {
    object-fit: contain;
    flex-shrink: 0;
  }
  .home-tag span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Sized by the window's height only, so it is the same size for every
     edition and state, and the bottom bar stays on screen in short windows. */
  .home-figure {
    --fig-h: clamp(150px, 27vh, 290px);
    position: relative;
    height: var(--fig-h);
    width: calc(var(--fig-h) * 210 / 290);
    cursor: grab;
  }
  .home-figure:active {
    cursor: grabbing;
  }
  .home-picture {
    position: absolute;
    inset: 0;
    z-index: 1;
    width: 100%;
    height: 100%;
  }
  .home-figure canvas.waiting {
    opacity: 0;
  }
  .home-figure canvas {
    position: relative;
    z-index: 1;
    display: block;
    /* The viewer writes a fixed pixel size inline; the box decides instead,
       so the figure shrinks with it on shorter windows. */
    width: 100% !important;
    height: 100% !important;
  }

  /* Soft light behind the figure so it separates from the wallpaper. */
  .home-spot {
    position: absolute;
    z-index: 0;
    left: 50%;
    top: 44%;
    width: 300px;
    height: 300px;
    margin: -150px 0 0 -150px;
    border-radius: 50%;
    background: radial-gradient(closest-side, color-mix(in srgb, var(--accent) 22%, transparent), transparent);
  }

  /* The platform it stands on: a lit ellipse with a contact shadow. */
  .home-ground {
    position: absolute;
    z-index: 0;
    left: 50%;
    bottom: 8px;
    width: 220px;
    height: 34px;
    margin-left: -110px;
    border-radius: 50%;
    background:
      radial-gradient(closest-side, rgba(0, 0, 0, 0.7), transparent 65%),
      radial-gradient(closest-side, color-mix(in srgb, var(--accent) 60%, transparent), transparent);
  }

  .home-skin-hide {
    position: absolute;
    top: 0;
    right: 0;
    width: 32px;
    height: 32px;
    padding: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    border: 1px solid var(--line-strong);
    background: color-mix(in srgb, var(--bg) 78%, transparent);
    color: var(--text-dim);
    cursor: pointer;
    opacity: 0;
    transition: opacity var(--dur-pop, 200ms) var(--ease-out), transform var(--dur-fast, 120ms) var(--ease-out);
  }
  .home-stage:hover .home-skin-hide,
  .home-skin-hide:focus-visible {
    opacity: 1;
  }
  .home-skin-hide:hover {
    color: var(--text);
  }

  .home-skin-show {
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    margin: 0 auto;
    padding: 0 12px;
    border-radius: var(--r-pill);
    border: 1px solid var(--line-strong);
    background: color-mix(in srgb, var(--bg) 78%, transparent);
    color: var(--text-dim);
    font-size: 11px;
    cursor: pointer;
    transition: background-color var(--dur-base, 180ms) var(--ease-out), color var(--dur-base, 180ms) var(--ease-out), transform var(--dur-fast, 120ms) var(--ease-out);
  }
  .home-skin-show:hover {
    background: var(--bg-item-hover);
    color: var(--text);
  }
  .home-skin-show:active,
  .home-skin-hide:active {
    transform: scale(0.97);
  }
  .home-skin-hide:focus-visible,
  .home-skin-show:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  /* Not enough height for the stack above the launch row. */
  @media (max-height: 560px) {
    .home-stage,
    .home-skin-show {
      display: none;
    }
  }
</style>
