<script lang="ts">
  /**
   * The full changelog: one section per launcher version, each with every
   * change that version brought. Commits come from GitHub; a click opens the
   * commit there.
   */
  import { invoke } from '@tauri-apps/api/core'
  import { onMount } from 'svelte'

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

  let { onToast = () => {} }: { onToast?: (message: string, kind?: string) => void } = $props()

  let versions = $state<Changelog[]>([])
  let error = $state('')
  let loading = $state(true)

  async function load() {
    loading = true
    error = ''
    try {
      versions = await invoke<Changelog[]>('launcher_changelog_history')
    } catch (e) {
      error = String(e)
    } finally {
      loading = false
    }
  }

  function open(url: string) {
    invoke('open_url', { url }).catch((e) => onToast(String(e), 'error'))
  }

  function when(iso: string): string {
    const d = new Date(iso)
    return Number.isNaN(d.getTime()) ? '' : d.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' })
  }

  onMount(() => {
    void load()
  })
</script>

<div class="ch">
  {#if loading}
    <div class="ch-skel" aria-label="Loading the changelog"><span></span><span></span><span></span><span></span></div>
  {:else if error}
    <div class="cache-notice"><i class="fa-solid fa-triangle-exclamation"></i><span>{error}</span></div>
    <button type="button" class="btn-sm" onclick={load}><i class="fa-solid fa-rotate"></i> Try again</button>
  {:else if versions.length === 0}
    <p class="ch-empty">No released versions to show yet.</p>
  {:else}
    {#each versions as v, i (v.to)}
      <details class="ch-ver" open={i === 0}>
        <summary>
          <span class="ch-tag">{v.to}</span>
          <span class="ch-when">{when(v.publishedAt)}</span>
          <span class="ch-count">{v.total} {v.total === 1 ? 'change' : 'changes'}</span>
          <i class="fa-solid fa-chevron-down ch-caret" aria-hidden="true"></i>
        </summary>
        {#if v.commits.length === 0}
          <p class="ch-empty">No commits recorded for this version.</p>
        {:else}
          <ul class="ch-list">
            {#each v.commits as c (c.sha)}
              <li>
                <button type="button" class="ch-commit" onclick={() => open(c.url)} title="Open this commit on GitHub">
                  <span class="ch-title">{c.title}</span>
                  <span class="ch-meta">{c.author}{when(c.date) ? ` · ${when(c.date)}` : ''} · <code>{c.sha}</code></span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
        <button type="button" class="ch-compare" onclick={() => open(v.url)}>
          Compare {v.from} → {v.to} on GitHub <i class="fa-solid fa-arrow-up-right-from-square"></i>
        </button>
      </details>
    {/each}
  {/if}
</div>

<style>
  .ch {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .ch-ver {
    border-radius: var(--r-md, 12px);
    background: var(--bg-item);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .ch-ver summary {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 11px 14px;
    cursor: pointer;
    list-style: none;
    font-size: 13px;
  }
  .ch-ver summary::-webkit-details-marker {
    display: none;
  }
  .ch-tag {
    font-weight: 700;
    color: var(--accent);
    font-variant-numeric: tabular-nums;
  }
  .ch-when,
  .ch-count {
    color: var(--text-dim);
    font-size: 12px;
  }
  .ch-count {
    margin-left: auto;
  }
  .ch-caret {
    font-size: 11px;
    color: var(--text-dim);
    transition: transform var(--t, 0.15s);
  }
  .ch-ver[open] .ch-caret {
    transform: rotate(180deg);
  }
  .ch-list {
    list-style: none;
    margin: 0;
    padding: 0 6px 6px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .ch-commit {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--r-sm, 8px);
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .ch-commit:hover {
    background: var(--bg-item-hover);
  }
  .ch-title {
    font-size: 13px;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
  .ch-meta {
    font-size: 11px;
    color: var(--text-dim);
  }
  .ch-meta code {
    font-size: 11px;
  }
  .ch-compare {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0 14px 12px;
    border: 0;
    background: transparent;
    color: var(--accent);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    padding: 0;
  }
  .ch-empty {
    margin: 0;
    font-size: 12px;
    color: var(--text-dim);
  }
  .ch-skel {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .ch-skel span {
    display: block;
    height: 38px;
    border-radius: var(--r-md, 12px);
    background: var(--bg-item);
    animation: ch-pulse 1.2s ease-in-out infinite;
  }
  @keyframes ch-pulse {
    50% {
      opacity: 0.45;
    }
  }
</style>
