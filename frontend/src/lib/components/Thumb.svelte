<script lang="ts">
  /**
   * Small cached thumbnail of a local image. Shows a neutral placeholder until
   * the Rust side has produced the JPEG; never falls back to the full-size file.
   */
  import { thumbUrl } from './thumbs'

  interface Props {
    path: string
    alt?: string
    edge?: number
    class?: string
  }

  let { path, alt = '', edge = 320, class: className = '' }: Props = $props()
  let src = $state<string | null>(null)

  $effect(() => {
    const p = path
    const e = edge
    let alive = true
    src = null
    thumbUrl(p, e)
      .then((u) => {
        if (alive) src = u
      })
      .catch(() => {})
    return () => {
      alive = false
    }
  })
</script>

{#if src}
  <img {src} {alt} class={className} loading="lazy" decoding="async" />
{:else}
  <span class="thumb-placeholder {className}" aria-hidden="true"></span>
{/if}

<style>
  .thumb-placeholder {
    display: block;
    background: var(--thumb-placeholder-bg, rgba(127, 127, 127, 0.12));
  }
</style>
