<script lang="ts">
  /**
   * The card above the footer's version and client chips. It shows the newest
   * version's latest changes; clicking it grows in place (smooth height
   * transition) into the full changelog, one section per version.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { onMount } from 'svelte'
  import ChangelogHistory from './ChangelogHistory.svelte'

  interface ChangeCommit {
    sha: string
    title: string
    author: string
    date: string
    url: string
  }
  interface Changelog {
    from: string
    to: string
    publishedAt: string
    total: number
    commits: ChangeCommit[]
    url: string
  }

  let log = $state<Changelog | null>(null)
  let error = $state('')
  let expanded = $state(false)
  /** The full history mounts on first open and then stays, so closing is instant. */
  let everOpened = $state(false)

  function toggle() {
    expanded = !expanded
    if (expanded) everOpened = true
  }

  onMount(() => {
    invoke<Changelog>('launcher_changelog')
      .then((l) => (log = l))
      .catch((e) => (error = String(e)))
  })
</script>

<div class="lcc {expanded ? 'is-open' : ''}" role="region" aria-label="What's new" onmousedown={(e) => e.stopPropagation()}>
  <button type="button" class="lcc-head" onclick={toggle} aria-expanded={expanded} aria-label={expanded ? 'Collapse the changelog' : 'Open the full changelog'}>
    <i class="fa-solid fa-list-check" aria-hidden="true"></i>
    <span class="lcc-title">What's new</span>
    {#if log}<span class="lcc-tag">{log.to}</span>{/if}
    <i class="fa-solid fa-chevron-up lcc-chev" aria-hidden="true"></i>
  </button>

  <div class="lcc-anim lcc-peek">
    <div class="lcc-anim-inner">
      <div class="lcc-peek-body">
        {#if error}
          <span class="lcc-dim">Changelog unavailable</span>
        {:else if !log}
          <span class="lcc-skel"><span></span><span></span></span>
        {:else if log.commits.length === 0}
          <span class="lcc-dim">No changes listed</span>
        {:else}
          <ul class="lcc-list">
            {#each log.commits.slice(0, 3) as c (c.sha)}
              <li class="lcc-line">{c.title}</li>
            {/each}
          </ul>
          {#if log.total > 3}<span class="lcc-more">+{log.total - 3} more · open</span>{/if}
        {/if}
      </div>
    </div>
  </div>

  <div class="lcc-anim lcc-full">
    <div class="lcc-anim-inner">
      <div class="lcc-full-body">
        {#if everOpened}<ChangelogHistory />{/if}
      </div>
    </div>
  </div>
</div>

<style>
  /* Anchored above the footer's right group, the width of the version and client chips. */
  .lcc {
    position: absolute;
    right: 0;
    bottom: calc(100% + 8px);
    width: 100%;
    max-width: 80vw;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    border-radius: var(--r-md, 12px);
    border: 1px solid color-mix(in srgb, var(--text) 10%, transparent);
    background: color-mix(in srgb, var(--bg-panel, #15161d) 92%, transparent);
    color: var(--text);
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.35);
    overflow: hidden;
  }
  .lcc-head {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 10px 12px;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }
  .lcc-head:hover {
    background: var(--bg-item-hover);
  }
  .lcc-head:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .lcc-head > i:first-child {
    color: var(--accent);
    font-size: 11px;
  }
  .lcc-title {
    flex: 1;
  }
  .lcc-tag {
    font-size: 11px;
    color: var(--accent);
    font-variant-numeric: tabular-nums;
  }
  .lcc-chev {
    font-size: 9px;
    color: var(--text-dim);
    transition: transform 320ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .lcc.is-open .lcc-chev {
    transform: rotate(180deg);
  }

  /* The height transition: a grid row animates from 0fr to 1fr, so the card
     grows to its content with no measuring. */
  .lcc-anim {
    display: grid;
    grid-template-rows: 1fr;
    transition: grid-template-rows 320ms cubic-bezier(0.2, 0.8, 0.2, 1), opacity 220ms ease;
  }
  .lcc-anim-inner {
    min-height: 0;
    overflow: hidden;
  }
  .lcc-peek-body {
    padding: 0 12px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .lcc-full {
    grid-template-rows: 0fr;
    opacity: 0;
  }
  .lcc.is-open .lcc-peek {
    grid-template-rows: 0fr;
    opacity: 0;
  }
  .lcc.is-open .lcc-full {
    grid-template-rows: 1fr;
    opacity: 1;
  }
  .lcc-full-body {
    /* Stops below the top bar: the header, the card's own top edge and the footer share the window. */
    max-height: min(380px, calc(100vh - 250px));
    overflow-y: auto;
    border-top: 1px solid var(--line);
    padding: 8px;
  }

  .lcc-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .lcc-line {
    display: block;
    font-size: 12px;
    line-height: 1.35;
    color: var(--text);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .lcc-dim {
    color: var(--text-dim);
    font-size: 11px;
  }
  .lcc-more {
    color: var(--accent);
    font-size: 11px;
    font-weight: 600;
  }
  .lcc-skel {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .lcc-skel span {
    display: block;
    height: 9px;
    border-radius: 4px;
    background: var(--bg-item-hover);
  }
  .lcc-skel span:nth-child(2) {
    width: 70%;
  }

  @media (prefers-reduced-motion: reduce) {
    .lcc-anim,
    .lcc-chev {
      transition: none;
    }
  }
</style>
