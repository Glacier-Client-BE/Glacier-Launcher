<script lang="ts">
  /**
   * A preview of the launcher's changes, fetched from GitHub's commit list for
   * the release range (not a link to a page). Used by the update dialog, the
   * What's new dialog and the footer's Changelog popover.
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
    total: number
    commits: ChangeCommit[]
    url: string
  }

  let {
    from = undefined,
    to = undefined,
    limit = 8,
    onToast = () => {},
  }: {
    /** The release the changes start after. Empty for the release before `to`. */
    from?: string
    /** The release the changes end at. Empty for the running version. */
    to?: string
    limit?: number
    onToast?: (message: string, kind?: 'info' | 'success' | 'error') => void
  } = $props()

  let log = $state<Changelog | null>(null)
  let error = $state('')
  let loading = $state(true)

  async function load() {
    loading = true
    error = ''
    try {
      log = await invoke<Changelog>('launcher_changelog', { from: from || null, to: to || null })
    } catch (e) {
      error = String(e)
    } finally {
      loading = false
    }
  }

  function openGitHub(url: string) {
    invoke('open_url', { url }).catch((e) => onToast(String(e), 'error'))
  }

  function when(iso: string): string {
    const d = new Date(iso)
    return Number.isNaN(d.getTime()) ? '' : d.toLocaleDateString(undefined, { month: 'short', day: 'numeric' })
  }

  onMount(() => {
    void load()
  })
</script>

<div class="cl-preview">
  {#if loading}
    <div class="cl-skel" aria-label="Loading changes"><span></span><span></span><span></span></div>
  {:else if error}
    <div class="cache-notice"><i class="fa-solid fa-triangle-exclamation"></i><span>{error}</span></div>
    <button type="button" class="btn-sm" onclick={load}><i class="fa-solid fa-rotate"></i> Try again</button>
  {:else if log}
    <div class="cl-head">
      <span class="cl-range">{log.from} → {log.to}</span>
      <span class="cl-count">{log.total} {log.total === 1 ? 'change' : 'changes'}</span>
    </div>
    {#if log.commits.length === 0}
      <p class="cl-empty">No commits between these releases.</p>
    {:else}
      <ul class="cl-list">
        {#each log.commits.slice(0, limit) as c (c.sha)}
          <li class="cl-item">
            <button type="button" class="cl-commit" onclick={() => openGitHub(c.url)} title="Open this commit on GitHub">
              <span class="cl-title">{c.title}</span>
              <span class="cl-meta">{c.author}{when(c.date) ? ` · ${when(c.date)}` : ''} · <code>{c.sha}</code></span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if log.total > 0}
      <button type="button" class="cl-more" onclick={() => openGitHub(log!.url)}>
        {log.total > limit ? `Show all ${log.total} on GitHub` : 'Compare on GitHub'}
        <i class="fa-solid fa-arrow-up-right-from-square"></i>
      </button>
    {/if}
  {/if}
</div>

<style>
  .cl-preview {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .cl-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .cl-range {
    font-weight: 600;
    color: var(--text);
    font-variant-numeric: tabular-nums;
  }
  .cl-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .cl-commit {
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
  .cl-commit:hover {
    background: var(--bg-item-hover);
  }
  .cl-title {
    font-size: 13px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cl-meta {
    font-size: 11px;
    color: var(--text-dim);
  }
  .cl-meta code {
    font-size: 11px;
  }
  .cl-more {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: transparent;
    color: var(--accent);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    padding: 4px 2px;
  }
  .cl-empty {
    font-size: 12px;
    color: var(--text-dim);
    margin: 0;
  }
  .cl-skel {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .cl-skel span {
    display: block;
    height: 14px;
    border-radius: 6px;
    background: var(--line);
    animation: cl-pulse 1.2s ease-in-out infinite;
  }
  .cl-skel span:nth-child(2) {
    width: 80%;
  }
  .cl-skel span:nth-child(3) {
    width: 60%;
  }
  @keyframes cl-pulse {
    50% {
      opacity: 0.45;
    }
  }
</style>
