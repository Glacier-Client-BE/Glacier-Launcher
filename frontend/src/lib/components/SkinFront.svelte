<script lang="ts">
  /**
   * Flat front view of a player skin, drawn from the skin texture onto a small
   * canvas. Only drawImage is used, so a tainted canvas is fine.
   */
  let { src = '', slim = false, label = '' }: { src?: string; slim?: boolean; label?: string } = $props()

  let canvasEl: HTMLCanvasElement | undefined = $state()
  let visible = $state(false)
  let failed = $state(false)

  // Nothing is loaded until the canvas is about to be seen.
  $effect(() => {
    if (!canvasEl) return
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          visible = true
          io.disconnect()
        }
      },
      { rootMargin: '200px' },
    )
    io.observe(canvasEl.parentElement ?? canvasEl)
    return () => io.disconnect()
  })

  function draw(img: HTMLImageElement, slimArms: boolean) {
    const ctx = canvasEl?.getContext('2d')
    if (!canvasEl || !ctx) return
    // HD skins are multiples of 64; old skins are 64x32.
    const k = img.naturalWidth / 64
    const legacy = img.naturalHeight * 2 === img.naturalWidth
    canvasEl.width = 16 * k
    canvasEl.height = 32 * k
    ctx.imageSmoothingEnabled = false

    const part = (sx: number, sy: number, w: number, h: number, dx: number, dy: number, mirror = false) => {
      ctx.save()
      ctx.translate((mirror ? dx + w : dx) * k, dy * k)
      if (mirror) ctx.scale(-1, 1)
      ctx.drawImage(img, sx * k, sy * k, w * k, h * k, 0, 0, w * k, h * k)
      ctx.restore()
    }
    const arm = slimArms ? 3 : 4

    part(8, 8, 8, 8, 4, 0) // head
    part(20, 20, 8, 12, 4, 8) // body
    part(44, 20, arm, 12, 4 - arm, 8) // right arm
    part(4, 20, 4, 12, 4, 20) // right leg
    if (legacy) {
      // Old skins have one arm and one leg texture; the left side mirrors it.
      part(44, 20, arm, 12, 12, 8, true)
      part(4, 20, 4, 12, 8, 20, true)
    } else {
      part(36, 52, arm, 12, 12, 8) // left arm
      part(20, 52, 4, 12, 8, 20) // left leg
    }

    part(40, 8, 8, 8, 4, 0) // hat
    if (!legacy) {
      part(20, 36, 8, 12, 4, 8)
      part(44, 36, arm, 12, 4 - arm, 8)
      part(52, 52, arm, 12, 12, 8)
      part(4, 36, 4, 12, 4, 20)
      part(4, 52, 4, 12, 8, 20)
    }
  }

  $effect(() => {
    const url = src
    const slimArms = slim
    failed = !url
    if (!url || !visible) return
    let stale = false
    const img = new Image()
    img.onload = () => {
      if (!stale) draw(img, slimArms)
    }
    img.onerror = () => {
      if (!stale) failed = true
    }
    img.src = url
    return () => {
      stale = true
    }
  })
</script>

<span class="skin-front">
  <canvas
    bind:this={canvasEl}
    width="16"
    height="32"
    class:hidden={failed}
    role={label ? 'img' : undefined}
    aria-label={label || undefined}
    aria-hidden={label ? undefined : 'true'}
  ></canvas>
  {#if failed}
    <svg class="skin-front-none" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0" /></svg>
  {/if}
</span>

<style>
  .skin-front {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
  }
  canvas {
    width: 100%;
    height: 100%;
    object-fit: contain;
    image-rendering: pixelated;
  }
  canvas.hidden {
    display: none;
  }
  .skin-front-none {
    width: 32px;
    height: 32px;
    color: var(--text-dim);
  }
</style>
