<script lang="ts">
  /**
   * Flat picture of a cape: the outer 10x16 face of the cape texture. Used for
   * the cape chooser in the Skin Library.
   */
  let { capeUrl = '' }: { capeUrl?: string } = $props()

  let canvasEl: HTMLCanvasElement | undefined = $state()
  let failed = $state(false)

  $effect(() => {
    const url = capeUrl
    failed = !url
    if (!url || !canvasEl) return
    const canvas = canvasEl
    let stale = false
    const img = new Image()
    img.onload = () => {
      const ctx = canvas.getContext('2d')
      if (stale || !ctx) return
      // Cape textures are 64 wide, or a multiple of that.
      const k = img.naturalWidth / 64
      canvas.width = 10 * k
      canvas.height = 16 * k
      ctx.imageSmoothingEnabled = false
      ctx.drawImage(img, k, k, 10 * k, 16 * k, 0, 0, 10 * k, 16 * k)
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

<canvas bind:this={canvasEl} width="10" height="16" class="cape-canvas" class:failed aria-hidden="true"></canvas>

<style>
  .cape-canvas {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: contain;
    image-rendering: pixelated;
  }
  .cape-canvas.failed {
    visibility: hidden;
  }
</style>
