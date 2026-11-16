<script lang="ts" generics="T">
  /**
   * Renders only the rows inside (or near) the viewport of its own scroll box.
   * Rows must share one fixed height. Set `columns` > 1 for grids: each
   * virtual row holds that many items and is `rowHeight` tall.
   *
   * Usage:
   *   <VirtualList items={mods} rowHeight={64} height="60vh">
   *     {#snippet row(mod, i)}<ModRow {mod} />{/snippet}
   *   </VirtualList>
   */
  import type { Snippet } from 'svelte'
  import { visibleRange } from './virtualWindow'

  interface Props {
    items: T[]
    rowHeight: number
    columns?: number
    overscanRows?: number
    height?: string
    class?: string
    row: Snippet<[T, number]>
  }

  let {
    items,
    rowHeight,
    columns = 1,
    overscanRows = 3,
    height = '70vh',
    class: className = '',
    row,
  }: Props = $props()

  let scrollTop = $state(0)
  let viewportHeight = $state(600)
  let box: HTMLDivElement | undefined = $state()

  const range = $derived(
    visibleRange({
      itemCount: items.length,
      columns,
      rowHeight,
      viewportHeight,
      scrollTop,
      overscanRows,
    }),
  )

  const rendered = $derived.by(() => {
    const out: { item: T; index: number }[] = []
    const cols = Math.max(1, columns)
    const from = range.start * cols
    const to = Math.min(items.length, range.end * cols)
    for (let i = from; i < to; i++) out.push({ item: items[i], index: i })
    return out
  })

  // Keep the scroll position sane when the list shrinks (e.g. after a filter).
  $effect(() => {
    if (box && box.scrollTop > range.rowCount * rowHeight) box.scrollTop = 0
  })
</script>

<div
  class="virtual-list {className}"
  style:height
  bind:this={box}
  bind:clientHeight={viewportHeight}
  onscroll={(e) => (scrollTop = (e.currentTarget as HTMLDivElement).scrollTop)}
>
  <div class="virtual-spacer" style:padding-top="{range.padTop}px" style:padding-bottom="{range.padBottom}px">
    {#if columns > 1}
      <div class="virtual-grid" style:grid-template-columns="repeat({columns}, minmax(0, 1fr))">
        {#each rendered as r (r.index)}
          <div class="virtual-cell" style:height="{rowHeight}px">{@render row(r.item, r.index)}</div>
        {/each}
      </div>
    {:else}
      {#each rendered as r (r.index)}
        <div class="virtual-row" style:height="{rowHeight}px">{@render row(r.item, r.index)}</div>
      {/each}
    {/if}
  </div>
</div>

<style>
  .virtual-list {
    overflow-y: auto;
    overflow-x: hidden;
    contain: strict;
    min-height: 0;
  }
  .virtual-spacer {
    box-sizing: border-box;
  }
  .virtual-row,
  .virtual-cell {
    box-sizing: border-box;
    padding-bottom: 6px;
    overflow: hidden;
  }
  .virtual-grid {
    display: grid;
  }
</style>
