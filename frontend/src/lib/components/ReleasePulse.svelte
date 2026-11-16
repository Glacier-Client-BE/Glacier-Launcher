<script lang="ts">
  /**
   * The release pulse: one bar per launcher version, oldest to newest, as tall
   * as that version's number of changes. The newest is in the accent colour.
   * It fills the footer's free space beside the version and client chips.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { onMount } from 'svelte'

  interface Changelog {
    to: string
    total: number
  }

  let versions = $state<Changelog[]>([])
  let loaded = $state(false)
  let failed = $state('')

  onMount(() => {
    invoke<Changelog[]>('launcher_changelog_history')
      .then((v) => (versions = v))
      .catch((e) => (failed = String(e)))
      .finally(() => (loaded = true))
  })

  const bars = $derived(
    [...versions].reverse().map((v) => ({ tag: v.to, total: v.total })),
  )
  const peak = $derived(Math.max(1, ...bars.map((b) => b.total)))
</script>

<div class="rp" aria-label="Changes per release, {bars.length} releases" title="{bars.length} releases · newest is highlighted">
  {#if !loaded}
    <span class="rp-skel" aria-hidden="true"></span>
  {:else if failed}
    <span class="rp-empty" title={failed}>Offline</span>
  {:else if bars.length === 0}
    <span class="rp-empty">No releases yet</span>
  {:else}
    <span class="rp-bars">
      {#each bars as b, i (b.tag)}
        <span
          class="rp-bar {i === bars.length - 1 ? 'is-latest' : ''}"
          style="--h: {Math.max(12, Math.round((b.total / peak) * 100))}%"
          title="{b.tag} · {b.total} {b.total === 1 ? 'change' : 'changes'}"
        ></span>
      {/each}
    </span>
  {/if}
</div>

<style>
  .rp {
    flex: 1 1 0;
    min-width: 60px;
    height: 32px;
    box-sizing: border-box;
    display: flex;
    align-items: flex-end;
    gap: 6px;
    padding: 0 8px 4px;
    border-radius: var(--r-sm, 8px);
    border: 1px solid var(--line-strong);
    background: var(--bg-item);
  }
  .rp-bars {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: flex-end;
    gap: 3px;
  }
  .rp-bar {
    flex: 1 1 0;
    max-width: 10px;
    height: var(--h);
    min-height: 3px;
    border-radius: 2px 2px 0 0;
    background: var(--bg-item-hover);
    transition: background var(--t, 0.15s);
  }
  .rp-bar:hover {
    background: var(--bg-item-hover);
  }
  .rp-bar.is-latest {
    background: var(--accent);
  }
  .rp-caption {
    flex-shrink: 0;
    align-self: center;
    font-size: 10px;
    color: var(--text-dim);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .rp-empty {
    align-self: center;
    font-size: 10px;
    color: var(--text-dim);
  }
  .rp-skel {
    align-self: center;
    width: 100%;
    height: 8px;
    border-radius: 4px;
    background: var(--line);
  }
</style>
