<script lang="ts">
  /**
   * The picture strip across the top of a card (worlds, servers, clients,
   * modpacks, instances...). One component so every panel shows covers the
   * same way:
   *
   *  - `src` is the real picture (a world thumbnail, a client banner, a
   *    modpack gallery image, an instance's latest screenshot). It loads
   *    lazily and decodes off the main thread.
   *  - With no `src`, or if it fails to load, a generated cover is drawn from
   *    `tint` (a CSS colour) with `mark` (a logo) as a faint watermark, so a
   *    card never shows a broken picture or an empty box.
   *  - Anything passed as children (status pills, a menu button) is laid
   *    over the cover.
   *
   * The card that hosts it should carry class `cv-card` (see styles/cover.css)
   * and set `--cv-tint` if it wants a colour for the generated cover.
   */
  import type { Snippet } from 'svelte'

  let {
    src = '',
    tint = '',
    mark = '',
    height = 96,
    children,
  }: {
    src?: string
    tint?: string
    mark?: string
    height?: number
    children?: Snippet
  } = $props()

  let failed = $state('')
  const showImg = $derived(!!src && failed !== src)
</script>

<div class="cv" class:is-generated={!showImg} style="--cv-h:{height}px;{tint ? `--cv-tint:${tint};` : ''}">
  {#if showImg}
    <img class="cv-img" {src} alt="" loading="lazy" decoding="async" onerror={() => (failed = src)} />
  {:else if mark}
    <img class="cv-mark" src={mark} alt="" loading="lazy" decoding="async" />
  {/if}
  <div class="cv-shade"></div>
  {#if children}
    <div class="cv-over">{@render children()}</div>
  {/if}
</div>
