<script lang="ts">
  import { t } from '../i18nStore.svelte'
  /**
   * Port of `Components/SkinViewer.razor` (200 lines).
   *
   * The original drove a `glacierSkin` JS-interop object (three.js) for its
   * 3D mode. This port replaces that bespoke interop with `skinview3d`
   * (MIT, built on three.js) — the standard library for exactly this job —
   * wired directly into the canvas via `$effect` instead of Blazor's
   * OnAfterRenderAsync/JSInvoke dance. Behavior matches the original:
   * 2D/3D toggle, Steve/Alex model toggle, and a cape/elytra/off cycle
   * pill that only appears in 3D mode when a cape is available. All three
   * choices persist to settings exactly as `SetMode`/`SetModel`/`CycleCape`
   * did. The 2D static-image mode (mc-heads.net body render, crafatar
   * fallback) is kept intact as-is.
   *
   * A local skin (or a player with no uuid) is drawn flat by `SkinFront`.
 *
 * No scoped <style>: .skin-viewer/.skin-stage/.skin-body/.skin-canvas/
   * .skin-loading/.spinner/.skin-pills/.skin-pill/.skin-pill-sep all live
   * in app.css.
   */
  import type { LauncherSettings } from '../settings'
  import { untrack } from 'svelte'
  import {
    BoxGeometry,
    Group,
    Mesh,
    Vector2,
    type BufferAttribute,
    type Material,
    type Texture,
    type Object3D,
  } from 'three'
  import { SkinViewer as GlSkinViewer, WalkingAnimation } from 'skinview3d'
  import SkinFront from './SkinFront.svelte'

  let {
    uuid = '',
    username = '',
    capeUrl = '',
    version = 0,
    localSkinUrl = '',
    settings,
    onChange,
    hidePills = false,
    mode: controlledMode,
    onModeChange,
    slim,
  }: {
    uuid?: string
    username?: string
    capeUrl?: string
    version?: number
    localSkinUrl?: string
    settings: LauncherSettings
    onChange: (next: LauncherSettings) => void
    /** Hide the built-in 2D/3D + Steve/Alex + cape pill row (parent owns those controls). */
    hidePills?: boolean
    /** Controlled 2D/3D mode; when set, the parent owns the toggle. */
    mode?: string
    onModeChange?: (next: string) => void
    /** Arm width chosen by the parent; overrides the saved Steve/Alex setting. */
    slim?: boolean
  } = $props()

  // Seeded from settings exactly as `OnInitialized` did. A parent-supplied
  // `mode` prop takes ownership of the 2D/3D toggle.
  let mode = $state((controlledMode ?? untrack(() => settings.SkinViewerMode)) || '2d')

  // Sync to a controlled mode prop when it changes externally.
  $effect(() => {
    if (controlledMode !== undefined && controlledMode !== mode) {
      mode = controlledMode
    }
  })

  let model = $state(untrack(() => settings.SkinViewerModel) || 'default')
  let capeMode = $state(untrack(() => settings.SkinViewerCapeMode) || 'cape') // cape | elytra | off
  const shownModel = $derived(slim === undefined ? model : slim ? 'slim' : 'default')
  let ready = $state(false)
  let failed = $state(false)

  const cleanUuid = $derived((uuid ?? '').replace(/-/g, '').trim())
  const displayName = $derived(!username || !username.trim() ? 'Player' : username)
  const versionQuery = $derived(version > 0 ? `?v=${version}` : '')
  const skinTextureUrl = $derived(
    localSkinUrl ? localSkinUrl : `https://mc-heads.net/skin/${cleanUuid}${versionQuery}`,
  )
  const bodyRenderUrl = $derived(`https://mc-heads.net/body/${cleanUuid}/right${versionQuery}`)
  const fallbackRenderUrl = $derived(
    `https://crafatar.com/renders/body/${cleanUuid}?overlay&scale=10${version > 0 ? `&v=${version}` : ''}`,
  )
  const capeLabel = $derived(capeMode === 'elytra' ? 'Elytra' : capeMode === 'off' ? 'No cape' : 'Cape')

  /** Custom cape geometry (Bedrock format) used to render the cape in 3D view. */
  type CapeGeometry = {
    bones: {
      name: string
      parent?: string
      pivot?: number[]
      rotation?: number[]
      cubes?: { origin: number[]; size: number[]; uv: number[] }[]
    }[]
  }
  const CAPE_GEOMETRY: CapeGeometry = {
    bones: [
      { name: 'waist', pivot: [0.0, 12.0, 0.0] },
      { name: 'body', parent: 'waist', pivot: [0.0, 24.0, 0.0] },
      {
        name: 'cape',
        parent: 'body',
        pivot: [0.0, 24.0, 3.0],
        rotation: [0.0, 180.0, 0.0],
        cubes: [{ origin: [-5.0, 8.0, 3.0], size: [10, 16, 1], uv: [0, 0] }],
      },
    ],
  }

  /**
   * Replicate skinview3d's internal `setCapeUVs` (texture 64x32) so a custom
   * BoxGeometry gets the same cape UV layout as the built-in cape mesh.
   */
  function setCapeUVs(box: BoxGeometry, u: number, v: number, width: number, height: number, depth: number) {
    const toFaceVertices = (x1: number, y1: number, x2: number, y2: number) => [
      new Vector2(x1 / 64, 1.0 - y2 / 32),
      new Vector2(x2 / 64, 1.0 - y2 / 32),
      new Vector2(x2 / 64, 1.0 - y1 / 32),
      new Vector2(x1 / 64, 1.0 - y1 / 32),
    ]
    const top = toFaceVertices(u + depth, v, u + width + depth, v + depth)
    const bottom = toFaceVertices(u + width + depth, v, u + width * 2 + depth, v + depth)
    const left = toFaceVertices(u, v + depth, u + depth, v + depth + height)
    const front = toFaceVertices(u + depth, v + depth, u + width + depth, v + depth + height)
    const right = toFaceVertices(u + width + depth, v + depth, u + width + depth * 2, v + height + depth)
    const back = toFaceVertices(u + width + depth * 2, v + depth, u + width * 2 + depth * 2, v + height + depth)
    const uvAttr = box.attributes.uv as BufferAttribute
    const uvRight = [right[3], right[2], right[0], right[1]]
    const uvLeft = [left[3], left[2], left[0], left[1]]
    const uvTop = [top[3], top[2], top[0], top[1]]
    const uvBottom = [bottom[0], bottom[1], bottom[3], bottom[2]]
    const uvFront = [front[3], front[2], front[0], front[1]]
    const uvBack = [back[3], back[2], back[0], back[1]]
    const newUVData: number[] = []
    for (const uvArray of [uvRight, uvLeft, uvTop, uvBottom, uvFront, uvBack]) {
      for (const uv of uvArray) {
        newUVData.push(uv.x, uv.y)
      }
    }
    uvAttr.set(new Float32Array(newUVData))
    uvAttr.needsUpdate = true
  }

  /**
   * Build the cape bone hierarchy + cube mesh from a Bedrock geometry
   * description, using `material` for the cube. Returns a `Group` whose
   * `.map` setter drives the cape texture (so `skinview3d`'s
   * `recreateCapeTexture` keeps working).
   */
  function buildCapeFromGeometry(geo: CapeGeometry, material: Material): Group {
    const bones = new Map<string, Group>()
    const pivots = new Map<string, number[]>()
    for (const b of geo.bones) pivots.set(b.name, b.pivot ?? [0, 0, 0])

    for (const b of geo.bones) {
      const g = new Group()
      g.name = b.name
      // Bedrock pivots are absolute model-space coordinates; the parent link only
      // propagates rotation, so a bone's local offset is pivot - parentPivot.
      const pivot = pivots.get(b.name)!
      const parentPivot = b.parent ? pivots.get(b.parent)! : [0, 0, 0]
      g.position.set(pivot[0] - parentPivot[0], pivot[1] - parentPivot[1], pivot[2] - parentPivot[2])
      if (b.rotation) {
        g.rotation.set(
          (b.rotation[0] ?? 0) * (Math.PI / 180),
          (b.rotation[1] ?? 0) * (Math.PI / 180),
          (b.rotation[2] ?? 0) * (Math.PI / 180),
        )
      }
      bones.set(b.name, g)
    }

    const container = new Group()
    for (const b of geo.bones) {
      const g = bones.get(b.name)!
      if (b.parent) bones.get(b.parent)!.add(g)
      else container.add(g)
    }

    for (const b of geo.bones) {
      if (!b.cubes) continue
      const bone = bones.get(b.name)!
      const pivot = pivots.get(b.name)!
      for (const c of b.cubes) {
        const [w, h, d] = c.size
        const box = new BoxGeometry(w, h, d)
        setCapeUVs(box, c.uv[0] ?? 0, c.uv[1] ?? 0, w, h, d)
        const mesh = new Mesh(box, material)
        // Cube origins are absolute; place mesh centre relative to bone pivot.
        mesh.position.set(
          c.origin[0] - pivot[0] + w / 2,
          c.origin[1] - pivot[1] + h / 2,
          c.origin[2] - pivot[2] + d / 2,
        )
        bone.add(mesh)
      }
    }
    return container
  }

  /**
   * Swap skinview3d's default cape mesh for the custom geometry cape, keeping
   * the same material so the cape texture still loads and updates.
   */
  function applyCustomCape(v: GlSkinViewer) {
    const capeObj = v.playerObject.cape as unknown as {
      material: Material & { map: Texture | null }
      cape: Object3D & { geometry: BoxGeometry }
      add: (o: Object3D) => void
      remove: (o: Object3D) => void
    }
    const root = buildCapeFromGeometry(CAPE_GEOMETRY, capeObj.material)
    Object.defineProperty(root, 'map', {
      enumerable: true,
      configurable: true,
      get() {
        return capeObj.material.map
      },
      set(value: Texture | null) {
        capeObj.material.map = value
        capeObj.material.needsUpdate = true
      },
    })
    capeObj.cape.geometry.dispose()
    capeObj.remove(capeObj.cape)
    capeObj.add(root)
    capeObj.cape = root as never

    // Re-apply the custom cape transform whenever joints are reset.
    const origReset = v.playerObject.resetJoints.bind(v.playerObject)
    v.playerObject.resetJoints = function (this: unknown) {
      origReset.call(this)
      root.position.set(0, -16, 0)
      root.rotation.set(0, Math.PI, 0)
    }
  }

  let canvasEl: HTMLCanvasElement | undefined = $state()
  let viewer: GlSkinViewer | null = null

  function disposeViewer() {
    if (viewer) {
      try {
        viewer.dispose()
      } catch {
        /* ignore */
      }
      viewer = null
    }
  }

  function fitCanvas(v: GlSkinViewer) {
    if (!canvasEl) return
    const rect = canvasEl.parentElement?.getBoundingClientRect()
    const w = Math.max(1, Math.round(rect?.width ?? 300))
    const h = Math.max(1, Math.round(rect?.height ?? 300))
    v.setSize(w, h)
    canvasEl.style.width = '100%'
    canvasEl.style.height = '100%'
  }

  /** 3D could not start: go back to flat, and tell a parent that owns the toggle. */
  function fallBackTo2d() {
    failed = true
    mode = '2d'
    if (onModeChange) onModeChange('2d')
    else onChange({ ...settings, SkinViewerMode: '2d' })
  }

  // (Re)build the 3D scene whenever we're in 3D mode and the relevant
  // inputs change — mirrors `Init3d`/`_need3dInit` from the original.
  $effect(() => {
    const skinUrl = skinTextureUrl
    const cape = capeMode === 'off' ? '' : capeUrl
    const capeEquip = capeMode === 'elytra' ? 'elytra' : 'cape'
    const currentModel = shownModel

    if (mode !== '3d' || !canvasEl) {
      disposeViewer()
      return
    }

    ready = false
    failed = false

    let cancelled = false
    let resize: ResizeObserver | undefined
    disposeViewer()

    try {
      const v = new GlSkinViewer({
        canvas: canvasEl,
        animation: new WalkingAnimation(),
      })
      v.autoRotate = false
      // Asking the driver for compile errors makes the window wait for it.
      v.renderer.debug.checkShaderErrors = false
      viewer = v
      fitCanvas(v)
      if (canvasEl.parentElement) {
        resize = new ResizeObserver(() => fitCanvas(v))
        resize.observe(canvasEl.parentElement)
      }

      v.loadSkin(skinUrl, { model: currentModel === 'slim' ? 'slim' : 'default' })
        .then(() => {
          if (cancelled) return
          if (cape) {
            return v.loadCape(cape, { backEquipment: capeEquip })
              .then(() => {
                if (cancelled) return
                applyCustomCape(v)
              })
              .catch(() => {
                /* cape load failure shouldn't sink the whole viewer */
              })
          }
        })
        .then(() => {
          if (cancelled) return
          ready = true
        })
        .catch(() => {
          if (cancelled) return
          fallBackTo2d()
        })
    } catch {
      fallBackTo2d()
    }

    return () => {
      cancelled = true
      resize?.disconnect()
    }
  })

  $effect(() => {
    return () => disposeViewer()
  })

  function setMode(next: string) {
    if (mode === next) return
    mode = next
    if (onModeChange) {
      onModeChange(next)
    } else {
      onChange({ ...settings, SkinViewerMode: next })
    }
  }

  function setModel(next: string) {
    if (model === next) return
    model = next
    onChange({ ...settings, SkinViewerModel: next })
    if (mode !== '3d') {
      // Jump to 3D so the change is visible, matching the original.
      mode = '3d'
      onChange({ ...settings, SkinViewerModel: next, SkinViewerMode: '3d' })
    }
  }

  function cycleCape() {
    capeMode = capeMode === 'cape' ? 'elytra' : capeMode === 'elytra' ? 'off' : 'cape'
    onChange({ ...settings, SkinViewerCapeMode: capeMode })
  }
</script>

<div class="skin-viewer">
  <div class="skin-stage">
    {#if mode === '3d'}
      <canvas bind:this={canvasEl} class="skin-canvas"></canvas>
      {#if !ready}
        <div class="skin-loading"><span class="spinner"></span></div>
      {/if}
    {:else if localSkinUrl || !cleanUuid}
      <div class="skin-flat">
        <SkinFront src={localSkinUrl} slim={shownModel === 'slim'} label="{displayName} skin" />
      </div>
    {:else}
      <img
        class="skin-body"
        src={bodyRenderUrl}
        alt="{displayName} skin"
        onerror={(e) => {
          const img = e.currentTarget as HTMLImageElement
          img.onerror = null
          img.src = fallbackRenderUrl
        }}
      />
    {/if}
  </div>

  {#if !hidePills}
    <div class="skin-pills" onmousedown={(e) => e.stopPropagation()} role="presentation">
      <button class="skin-pill {mode === '2d' ? 'active' : ''}" onclick={() => setMode('2d')}>2D</button>
      <button class="skin-pill {mode === '3d' ? 'active' : ''}" onclick={() => setMode('3d')}>3D</button>
      <span class="skin-pill-sep"></span>
      <button
        class="skin-pill {model === 'default' ? 'active' : ''}"
        onclick={() => setModel('default')}
        data-tooltip={t('tt.classicModel')}>{t('x.steve')}</button>
      <button
        class="skin-pill {model === 'slim' ? 'active' : ''}"
        onclick={() => setModel('slim')}
        data-tooltip={t('tt.slimModel')}>{t('x.alex')}</button>
      {#if capeUrl && mode === '3d'}
        <button class="skin-pill" onclick={cycleCape} data-tooltip={t('tt.capeElytraOff')}>
          <i class="fa-solid fa-feather"></i> {capeLabel}
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .skin-flat {
    position: absolute;
    inset: 16px;
  }

  /* responsive skin-canvas sizing — the canvas is styled to fill its parent */
  :global(.skin-canvas) {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>