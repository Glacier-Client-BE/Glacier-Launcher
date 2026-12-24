<script lang="ts">
  import { onMount } from 'svelte'
  import { asset } from './api'

  /**
   * The slowly turning view from inside a game, behind its home. Six cube
   * faces (0 to 3 all round, 4 up, 5 down) drawn by one small shader, at most
   * 30 pictures a second. It stands still while the window is hidden or
   * unfocused, and `still.webp` takes over for reduced motion or on any failure.
   */
  let { game, mood, turn = null, paused = false }: { game: string; mood: string; turn?: boolean | null; paused?: boolean } = $props()

  const TURN_SECONDS = 120
  const FRAME_MS = 1000 / 30

  let canvas = $state<HTMLCanvasElement>()
  let ready = $state(false)
  let calm = $state(false)
  let awake = $state(true)
  let angle = 0

  onMount(() => {
    const motion = window.matchMedia('(prefers-reduced-motion: reduce)')
    const checkMotion = () => (calm = motion.matches || !!document.querySelector('.no-animations'))
    const checkFocus = () => (awake = !document.hidden && document.hasFocus())
    checkMotion()
    checkFocus()
    motion.addEventListener('change', checkMotion)
    document.addEventListener('visibilitychange', checkFocus)
    window.addEventListener('focus', checkFocus)
    window.addEventListener('blur', checkFocus)
    return () => {
      motion.removeEventListener('change', checkMotion)
      document.removeEventListener('visibilitychange', checkFocus)
      window.removeEventListener('focus', checkFocus)
      window.removeEventListener('blur', checkFocus)
    }
  })

  const VERTEX = `attribute vec2 p; varying vec2 v; void main() { v = p; gl_Position = vec4(p, 0.0, 1.0); }`
  const FRAGMENT = `precision highp float;
    varying vec2 v; uniform vec2 view; uniform vec2 yaw; uniform sampler2D f[6];
    void main() {
      vec3 d = vec3(v * view, 1.0);
      d = vec3(d.x * yaw.x + d.z * yaw.y, d.y, d.z * yaw.x - d.x * yaw.y);
      vec3 a = abs(d);
      vec2 c;
      if (a.y >= a.x && a.y >= a.z) {
        c = vec2(d.x, d.y > 0.0 ? -d.z : d.z) / a.y;
        c = c * 0.5 + 0.5;
        gl_FragColor = d.y > 0.0 ? texture2D(f[4], c) : texture2D(f[5], c);
      } else if (a.z >= a.x) {
        c = vec2(d.z > 0.0 ? d.x : -d.x, d.y) / a.z;
        c = c * 0.5 + 0.5;
        gl_FragColor = d.z > 0.0 ? texture2D(f[0], c) : texture2D(f[2], c);
      } else {
        c = vec2(d.x > 0.0 ? -d.z : d.z, d.y) / a.x;
        c = c * 0.5 + 0.5;
        gl_FragColor = d.x > 0.0 ? texture2D(f[1], c) : texture2D(f[3], c);
      }
    }`

  type Scene = { draw: () => void; free: () => void }
  let scene = $state.raw<Scene | null>(null)

  async function build(node: HTMLCanvasElement, urls: string[], alive: () => boolean): Promise<Scene | null> {
    const pictures = await Promise.all(
      urls.map(async (url) => createImageBitmap(await (await fetch(url)).blob(), { imageOrientation: 'flipY' })),
    )
    const close = () => pictures.forEach((p) => p.close())
    const gl = alive() ? node.getContext('webgl', { alpha: false, antialias: false, depth: false, powerPreference: 'low-power' }) : null
    if (!gl) {
      close()
      return null
    }
    const program = gl.createProgram()!
    for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]] as const) {
      const shader = gl.createShader(type)!
      gl.shaderSource(shader, source)
      gl.compileShader(shader)
      gl.attachShader(program, shader)
    }
    gl.linkProgram(program)
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      close()
      return null
    }
    gl.useProgram(program)
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
    gl.enableVertexAttribArray(0)
    gl.vertexAttribPointer(gl.getAttribLocation(program, 'p'), 2, gl.FLOAT, false, 0, 0)
    pictures.forEach((picture, i) => {
      gl.activeTexture(gl.TEXTURE0 + i)
      gl.bindTexture(gl.TEXTURE_2D, gl.createTexture())
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, picture)
    })
    close()
    gl.uniform1iv(gl.getUniformLocation(program, 'f'), [0, 1, 2, 3, 4, 5])
    const view = gl.getUniformLocation(program, 'view')
    const yaw = gl.getUniformLocation(program, 'yaw')
    return {
      draw() {
        // One picture point per CSS point is enough for a soft background.
        const shrink = Math.min(1, 1280 / Math.max(1, node.clientWidth))
        const w = Math.max(1, Math.round(node.clientWidth * shrink))
        const h = Math.max(1, Math.round(node.clientHeight * shrink))
        if (node.width !== w || node.height !== h) {
          node.width = w
          node.height = h
          gl.viewport(0, 0, w, h)
        }
        const tall = Math.tan((62 * Math.PI) / 360)
        gl.uniform2f(view, (tall * w) / h, tall)
        gl.uniform2f(yaw, Math.cos(angle), Math.sin(angle))
        gl.drawArrays(gl.TRIANGLES, 0, 3)
      },
      free() {
        gl.getExtension('WEBGL_lose_context')?.loseContext()
      },
    }
  }

  // One canvas per set of pictures: a lost context cannot be used again.
  $effect(() => {
    const node = canvas
    if (!node) return
    const urls = [0, 1, 2, 3, 4, 5].map((i) => asset(game, `panorama/${mood}/panorama_${i}.webp`))
    let alive = true
    let mine: Scene | null = null
    const lost = () => {
      ready = false
      scene = null
    }
    node.addEventListener('webglcontextlost', lost)
    build(node, urls, () => alive)
      .then((built) => {
        mine = built
        if (!alive) return built?.free()
        scene = built
        built?.draw()
        ready = !!built
      })
      .catch(() => {})
    return () => {
      alive = false
      node.removeEventListener('webglcontextlost', lost)
      ready = false
      scene = null
      mine?.free()
    }
  })

  const moving = $derived(!!scene && awake && !paused)

  $effect(() => {
    const now = scene
    if (!now) return
    const resized = () => now.draw()
    window.addEventListener('resize', resized)
    let frame = 0
    let last = performance.now()
    const step = (time: number) => {
      frame = requestAnimationFrame(step)
      const passed = time - last
      if (passed < FRAME_MS - 2) return
      last = time
      angle = (angle + (Math.min(passed, 100) / 1000 / TURN_SECONDS) * 2 * Math.PI) % (2 * Math.PI)
      now.draw()
    }
    if (moving) frame = requestAnimationFrame(step)
    return () => {
      cancelAnimationFrame(frame)
      window.removeEventListener('resize', resized)
    }
  })
</script>

<div class="panorama" aria-hidden="true">
  <img src={asset(game, `panorama/${mood}/still.webp`)} alt="" decoding="async" />
  {#if turn ?? !calm}
    {#key `${game}/${mood}`}<canvas bind:this={canvas} class:ready></canvas>{/key}
  {/if}
  <div class="fade"></div>
</div>

<style>
  .panorama,
  .panorama img,
  .panorama canvas,
  .fade {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .panorama {
    z-index: 0;
    background: #0d1115;
  }
  .panorama img {
    object-fit: cover;
  }
  .panorama canvas {
    opacity: 0;
    transition: opacity 600ms ease-out;
  }
  .panorama canvas.ready {
    opacity: 1;
  }
  /* Text stands on the left and at the bottom, in every theme. */
  .fade {
    background:
      linear-gradient(90deg, rgba(13, 17, 21, 0.9) 0%, rgba(13, 17, 21, 0.72) 34%, rgba(13, 17, 21, 0.12) 68%),
      linear-gradient(0deg, rgba(13, 17, 21, 0.85) 0%, rgba(13, 17, 21, 0) 42%),
      linear-gradient(180deg, rgba(13, 17, 21, 0.6) 0%, rgba(13, 17, 21, 0) 90px);
  }
</style>
