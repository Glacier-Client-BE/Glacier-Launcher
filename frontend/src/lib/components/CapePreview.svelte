<script lang="ts">
  /**
   * Renders a single cape in 3D using the custom Bedrock cape geometry
   * (geometry.cape: waist → body → cape bone chain). Used for the cape
   * preview thumbnails in the Skin Library cape chooser.
   *
   * No skin is loaded — skinview3d keeps `playerObject.skin` invisible by
   * default, so only the cape cube is drawn.
   */
  import { onMount } from 'svelte'
  import { SkinViewer as GlSkinViewer } from 'skinview3d'
  import {
    BoxGeometry,
    Group,
    Mesh,
    Vector2,
    type BufferAttribute,
    type Material,
    type Object3D,
    type Texture,
  } from 'three'

  let { capeUrl = '' }: { capeUrl?: string } = $props()

  let canvasEl: HTMLCanvasElement | undefined = $state()
  let viewer: GlSkinViewer | null = null

  /** Custom cape geometry (Bedrock format), mirrors geometry.cape. */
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

  /** Replicates skinview3d's internal `setCapeUVs` (64x32 cape texture). */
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
    const faces = [
      [right[3], right[2], right[0], right[1]],
      [left[3], left[2], left[0], left[1]],
      [top[3], top[2], top[0], top[1]],
      [bottom[0], bottom[1], bottom[3], bottom[2]],
      [front[3], front[2], front[0], front[1]],
      [back[3], back[2], back[0], back[1]],
    ]
    const newUVData: number[] = []
    for (const face of faces) {
      for (const uv of face) newUVData.push(uv.x, uv.y)
    }
    uvAttr.set(new Float32Array(newUVData))
    uvAttr.needsUpdate = true
  }

  function buildCapeFromGeometry(geo: CapeGeometry, material: Material): Group {
    const bones = new Map<string, Group>()
    const pivots = new Map<string, number[]>()
    for (const b of geo.bones) pivots.set(b.name, b.pivot ?? [0, 0, 0])

    for (const b of geo.bones) {
      const g = new Group()
      g.name = b.name
      const pivot = pivots.get(b.name)!
      const parentPivot = b.parent ? pivots.get(b.parent)! : [0, 0, 0]
      // Bedrock pivots are absolute model-space coords; the parent link only
      // propagates rotation, so a bone's local offset is pivot - parentPivot.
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

  function applyCustomCape(v: GlSkinViewer) {
    const capeObj = v.playerObject.cape as unknown as {
      material: Material & { map: Texture | null }
      cape: Object3D & { geometry: BoxGeometry }
      add: (o: Object3D) => void
      remove: (o: Object3D) => void
    }
    const root = buildCapeFromGeometry(CAPE_GEOMETRY, capeObj.material)

    // Keep skinview3d's texture plumbing working on the replacement group.
    Object.defineProperty(root, 'map', {
      enumerable: true,
      configurable: true,
      get: () => capeObj.material.map,
      set: (value: Texture | null) => {
        capeObj.material.map = value
        capeObj.material.needsUpdate = true
      },
    })

    capeObj.cape.geometry.dispose()
    capeObj.remove(capeObj.cape)
    capeObj.add(root)
    capeObj.cape = root as never

    // Map Bedrock model space (0..32) onto skinview3d space (-16..16) and put
    // the cape behind the player. Re-applied on every resetJoints call so
    // animation/crouch changes can't pull it out of place.
    const apply = () => {
      root.position.set(0, -16, 0)
      root.rotation.set(0, Math.PI, 0)
    }
    apply()
    const origReset = v.playerObject.resetJoints.bind(v.playerObject)
    v.playerObject.resetJoints = function (this: unknown) {
      origReset()
      apply()
    }
  }

  function fitCanvas(v: GlSkinViewer) {
    if (!canvasEl) return
    const rect = canvasEl.parentElement?.getBoundingClientRect()
    const w = Math.max(1, Math.round(rect?.width ?? 100))
    const h = Math.max(1, Math.round(rect?.height ?? 100))
    v.setSize(w, h)
    // skinview3d writes an inline px size; let the tile control the layout.
    canvasEl.style.width = '100%'
    canvasEl.style.height = '100%'
  }

  onMount(() => {
    if (!canvasEl || !capeUrl) return

    const v = new GlSkinViewer({ canvas: canvasEl })
    viewer = v
    v.autoRotate = false
    // Frame the cape rather than a full player: it only spans y -8..8.
    v.zoom = 1.35
    v.camera.position.y = 0
    v.resetCameraPose()
    fitCanvas(v)

    // Only the cape is needed — the skin object starts hidden.
    void v
      .loadCape(capeUrl, { backEquipment: 'cape' })
      .then(() => {
        if (!viewer) return
        applyCustomCape(v)
        v.render()
      })
      .catch(() => {
        /* keep the empty canvas rather than breaking the grid */
      })

    const ro = new ResizeObserver(() => fitCanvas(v))
    if (canvasEl.parentElement) ro.observe(canvasEl.parentElement)

    return () => {
      ro.disconnect()
      try {
        v.dispose()
      } catch {
        /* ignore */
      }
      viewer = null
    }
  })
</script>

<canvas bind:this={canvasEl} class="cape-canvas"></canvas>

<style>
  .cape-canvas {
    display: block;
    width: 100%;
    height: 100%;
  }
</style>
