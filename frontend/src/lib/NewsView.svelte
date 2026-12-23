<script lang="ts">
  import { t } from './i18nStore.svelte'
  // Ported from the "news" panel in Home.razor (lines ~5407-5493) /
  // Home.Announcement.cs + NewsService.cs. Uses the `get_news` /
  // `get_announcement` commands that already exist for the home-screen
  // ticker (src-tauri/src/commands/integrations.rs) — this gives them a
  // full list view instead of a scrolling one-line strip.
  //
  // Changelog section uses the new `list_launcher_releases` command
  // (src-tauri/src/commands/update.rs, backed by gl-update's
  // UpdateChecker::recent_releases — a port of
  // AutoUpdateService.GetRecentReleasesAsync). `formatChangelog` below is a
  // direct port of Home.razor.cs's `FormatChangelog`: HTML-escape, then
  // regex-convert **bold** and [text](url) markdown to <strong>/<a>, then
  // newlines to <br/>.
  import { invoke } from '@tauri-apps/api/core'
  import { onMount } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import Cover from './components/Cover.svelte'
  import { invokeCached } from './invokeCache'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import { formatChangelog } from './format'

  import { swr, peek, invalidatePrefix } from './ui/swr'

  const RELEASES_TTL_MS = 10 * 60 * 1000
  const NEWS_TTL_MS = 2 * 60 * 1000

  let { onBack, initialSection }: {
    onBack?: () => void
    initialSection?: 'glacier' | 'latite' | 'launcher'
  } = $props()

  type NewsPost = { icon: string; title: string; subtitle: string; url: string; date: string }
  type Announcement = { id: string; title: string; message: string; kind: string; url: string }
  type LauncherRelease = { tag: string; published_at: string; changelog: string }

  let posts = $state<NewsPost[]>([])
  let announcement = $state<Announcement | null>(null)
  let launcherReleases = $state<LauncherRelease[]>([])
  let clientReleases = $state<LauncherRelease[]>([])
  let glacierReleases = $state<LauncherRelease[]>([])
  /** Redesign: `.news-row`s restyled as `.client-card`s, single column (not
   *  a multi-column grid — these are read top-to-bottom, not scanned tile by
   *  tile) with a real expanding body for the changelog entries. The
   *  changelog source picker stays tabs (`.mcv-channel-tabs`, one source
   *  shown at a time), same as before the redesign. */
  type Section = 'glacier' | 'latite' | 'launcher'
  let changelogTab = $state<Section>(initialSection ?? 'glacier')
  let expandedTag = $state<string | null>(null)
  let loading = $state(true)
  let updatedAt = $state(0)
  let nowTick = $state(Date.now())
  const updatedLabel = $derived.by(() => {
    if (!updatedAt) return ''
    const m = Math.max(0, Math.floor((nowTick - updatedAt) / 60000))
    return m < 1 ? 'Updated just now' : m < 60 ? `Updated ${m}m ago` : `Updated ${Math.floor(m / 60)}h ago`
  })

  const CHANGELOG_SECTIONS: { key: Section; label: string }[] = [
    { key: 'glacier', label: 'Glacier' },
    { key: 'latite', label: 'Latite' },
    { key: 'launcher', label: 'Launcher' },
  ]

  const hasNothing = $derived(
    !announcement && posts.length === 0 && glacierReleases.length === 0 && clientReleases.length === 0 && launcherReleases.length === 0
  )

  const releases = $derived(
    changelogTab === 'glacier' ? glacierReleases :
    changelogTab === 'latite' ? clientReleases :
    launcherReleases
  )

  /**
   * Port of `OpenUrl` (Home.razor.cs:670). `window.open` is inert inside the
   * WebView2 host, so this goes through the `open_url` command.
   */
  function openUrl(url: string) {
    if (url) invoke('open_url', { url }).catch(() => {})
  }


  /** Stable generated cover colour from a name: one of 8 hues. */
  function coverTint(name: string): string {
    let h = 0
    for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0
    return `hsl(${(h % 8) * 45} 55% 55%)`
  }

  function formatDate(iso: string): string {
    if (!iso) return ''
    const d = new Date(iso)
    return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString()
  }

  function toggleRelease(tag: string) {
    expandedTag = expandedTag === tag ? null : tag
  }

  function selectChangelogTab(s: Section) {
    changelogTab = s
    expandedTag = null
  }

  async function load(manual?: unknown) {
    // Manual refresh (button click passes the event) bypasses the cache.
    if (manual) {
      invalidatePrefix('news:')
    }
    // First paint from cache when available so the panel never flashes a skeleton twice.
    const cachedNews = peek<NewsPost[] | null>('news:posts')
    if (cachedNews && !manual) {
      posts = cachedNews
      loading = false
    } else {
      loading = true
    }
    try {
      const [news, ann, glacierRel, clientRel, launcherRel] = await Promise.all([
        swr<NewsPost[] | null>('news:posts', () => invoke<NewsPost[] | null>('get_news'), {
          ttlMs: NEWS_TTL_MS,
          onUpdate: (fresh) => { posts = fresh ?? [] },
        }).catch(() => null),
        swr<Announcement | null>('news:announcement', () => invoke<Announcement | null>('get_announcement'), {
          ttlMs: NEWS_TTL_MS,
          onUpdate: (fresh) => { announcement = fresh },
        }).catch(() => null),
        invokeCached<LauncherRelease[]>('list_glacier_client_releases', { max: 12 }, RELEASES_TTL_MS).catch(() => []),
        invokeCached<LauncherRelease[]>('list_client_releases', { max: 12 }, RELEASES_TTL_MS).catch(() => []),
        invokeCached<LauncherRelease[]>('list_launcher_releases', { max: 12 }, RELEASES_TTL_MS).catch(() => []),
      ])
      posts = news ?? []
      announcement = ann
      glacierReleases = glacierRel ?? []
      clientReleases = clientRel ?? []
      launcherReleases = launcherRel ?? []
    } finally {
      loading = false
      updatedAt = Date.now()
      nowTick = updatedAt
    }
  }

  onMount(() => {
    void load()
    const id = setInterval(() => (nowTick = Date.now()), 30000)
    return () => clearInterval(id)
  })
</script>

{#snippet extIcon()}
  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 17L17 7M9 7h8v8"/></svg>
{/snippet}

<PanelHeader title={t('panel.newsAndUpdates')} subtitle={updatedLabel || undefined} {onBack}>
  {#snippet extraActions()}
    <button type="button" class="news-icon-btn" class:spinning={loading} disabled={loading} data-tooltip={t('tt.refresh')} aria-label={t('tt.refresh')} onclick={() => load(true)}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-2.64-6.36L21 8M21 3v5h-5"/></svg>
    </button>
  {/snippet}
</PanelHeader>

<div class="panel-body news-body">
  {#if loading}
    <ListSkeleton rows={3} />
  {:else if hasNothing}
    <div class="news-empty">
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5h13v14H6a2 2 0 0 1-2-2zM17 9h3v8a2 2 0 0 1-2 2M7 9h6M7 13h6M7 17h4"/></svg>
      <span>No news yet</span>
      <small>Updates and announcements will show up here.</small>
    </div>
  {:else}
    <div class="news-layout">
      <section class="news-main" aria-label="Latest">
        {#if announcement}
          <div class="news-announce" role="link" tabindex="0" onclick={() => announcement && openUrl(announcement.url)} onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); announcement && openUrl(announcement.url) } }}>
            <span class="news-announce-icon">
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 10v4h4l9 5V5L7 10zM19 9a4 4 0 0 1 0 6"/></svg>
            </span>
            <span class="news-announce-meta">
              <span class="news-title">{announcement.title}</span>
              <span class="news-sub">{announcement.message}</span>
            </span>
            {#if announcement.url}<span class="news-ext">{@render extIcon()}</span>{/if}
          </div>
        {/if}

        <span class="news-section-title">{t('x.latest')}</span>
        {#if posts.length > 0}
          <div class="news-posts">
            {#each posts as p (p.url + p.title)}
              {@const tint = coverTint(p.title)}
              <div
                class="news-post"
                role="link"
                tabindex="0"
                onclick={() => openUrl(p.url)}
                onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); openUrl(p.url) } }}
              >
                <div class="news-post-cover">
                  <Cover tint={tint} mark="/images/icon.svg" height={96} />
                </div>
                <div class="news-post-body">
                  <span class="news-post-title" title={p.title}>{p.title}</span>
                  <span class="news-post-sub" title={p.subtitle}>{p.subtitle}</span>
                  <span class="news-post-date">{p.date}</span>
                </div>
              </div>
            {/each}
          </div>
        {:else}
          <div class="news-notice">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 8v.01M12 11v5"/></svg>
            <span>No news available (offline or rate-limited).</span>
          </div>
        {/if}
      </section>

      <section class="news-side" aria-label="Changelog">
        <div class="news-side-head">
          <span class="news-section-title">{t('x.changelog')}</span>
          <div class="mcv-channel-tabs">
            {#each CHANGELOG_SECTIONS as cs (cs.key)}
              <button
                type="button"
                class="mcv-channel-tab {changelogTab === cs.key ? 'active' : ''}"
                onclick={() => selectChangelogTab(cs.key)}
              >{cs.label}</button>
            {/each}
          </div>
        </div>

        {#if releases.length > 0}
          <div class="news-releases">
            {#each releases as r, i (r.tag)}
              <div class="news-release" class:is-open={expandedTag === r.tag}>
                <div
                  class="news-release-head"
                  role="button"
                  tabindex="0"
                  aria-expanded={expandedTag === r.tag}
                  onclick={() => toggleRelease(r.tag)}
                  onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); toggleRelease(r.tag) } }}
                >
                  <span class="news-release-meta">
                    <span class="news-release-tag">{r.tag}</span>
                    <span class="news-release-date">{formatDate(r.published_at)}</span>
                  </span>
                  {#if i === 0}<span class="news-latest"><span class="news-latest-dot"></span>Latest</span>{/if}
                  <svg class="news-chev" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    {#if expandedTag === r.tag}<path d="M6 15l6-6 6 6"/>{:else}<path d="M6 9l6 6 6-6"/>{/if}
                  </svg>
                </div>
                {#if expandedTag === r.tag}
                  <!-- eslint-disable-next-line svelte/no-at-html-tags -->
                  <div class="news-changelog-body">{@html formatChangelog(r.changelog)}</div>
                {/if}
              </div>
            {/each}
          </div>
        {:else}
          <div class="news-notice">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 8v.01M12 11v5"/></svg>
            <span>No {changelogTab === 'glacier' ? 'Glacier Client' : changelogTab === 'latite' ? 'Latite' : 'launcher'} changelog available.</span>
          </div>
        {/if}
      </section>
    </div>
  {/if}
</div>

<style>
  /* Board: article cards at 16px radius/16px padding, date + version chips on
     var(--bg-raised), a 320px changelog column whose source picker is the shared
     segmented control (revamp.css already styles .mcv-channel-tabs). */
  .news-updated {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .news-icon-btn {
    width: 36px;
    height: 36px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: var(--bg-panel);
    color: var(--text-muted);
    cursor: pointer;
  }
  .news-icon-btn:hover:not(:disabled) {
    background: var(--bg-item-hover);
    color: var(--text);
  }
  .news-icon-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .news-icon-btn:focus-visible,
  .news-announce:focus-visible,
  .news-post:focus-visible,
  .news-release-head:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .news-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 32px 16px;
    color: var(--text-dim);
    text-align: center;
  }
  .news-empty small {
    font-size: 12px;
  }

  .news-layout {
    padding-top: 8px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 400px;
    gap: 24px;
    align-items: start;
  }
  @media (max-width: 900px) {
    .news-layout {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .news-main,
  .news-side {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .news-section-title {
    font-size: 12px;
    font-weight: 500;
    color: var(--text-dim);
  }
  .news-side-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-width: 0;
  }

  /* Announcement: the board's 40px icon chip on a 16px card. */
  .news-announce {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 16px;
    border-radius: var(--r-lg);
    background: var(--bg-panel);
    border: 1px solid var(--line);
    color: var(--text);
    cursor: pointer;
  }
  .news-announce:hover {
    background: var(--bg-item-hover);
    border-color: var(--line-strong);
  }
  .news-announce-icon {
    width: 40px;
    height: 40px;
    flex: none;
    border-radius: 12px;
    background: var(--bg-item-hover);
    color: var(--text-muted);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .news-announce-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .news-title {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .news-sub {
    font-size: 12px;
    color: var(--text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .news-ext {
    color: var(--text-dim);
    display: inline-flex;
    flex: none;
  }

  /* Article cards: 2-up grid, cover on top, headline / excerpt / date below. */
  .news-posts {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  @media (max-width: 560px) {
    .news-posts {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .news-post {
    display: flex;
    flex-direction: column;
    min-width: 0;
    border-radius: var(--r-lg);
    background: var(--bg-panel);
    border: 1px solid var(--line);
    overflow: hidden;
    cursor: pointer;
  }
  .news-post:hover {
    background: var(--bg-item-hover);
    border-color: var(--line-strong);
  }
  .news-post-cover {
    height: 96px;
    flex: none;
    overflow: hidden;
    background: var(--bg-item-hover);
  }
  .news-post-body {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px 16px 16px;
  }
  .news-post-title {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .news-post-sub {
    font-size: 12px;
    color: var(--text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .news-post-date {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }

  .news-release-tag {
    font-size: 13px;
    font-weight: 500;
    color: var(--text);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .news-release-date {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .news-notice {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 16px;
    border-radius: var(--r-md);
    background: var(--bg-panel);
    border: 1px solid var(--line);
    color: var(--text-dim);
    font-size: 13px;
  }

  /* Changelog: hairline-separated 56px rows inside one 16px card. */
  .news-releases {
    display: flex;
    flex-direction: column;
    border-radius: var(--r-lg);
    background: var(--bg-panel);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .news-release + .news-release {
    border-top: 1px solid var(--line-strong);
  }
  .news-release-head {
    min-height: 56px;
    padding: 0 16px;
    display: flex;
    align-items: center;
    gap: 12px;
    cursor: pointer;
  }
  .news-release-head:hover {
    background: var(--bg-item-hover);
  }
  .news-release-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .news-latest {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 400;
    color: var(--ok-text);
    flex: none;
  }
  .news-latest-dot {
    display: none;
  }
  .news-chev {
    color: var(--text-dim);
    flex: none;
  }
  .news-changelog-body {
    max-height: 260px;
    overflow: auto;
    padding: 0 16px 16px;
    font-size: 12px;
    line-height: 1.5;
    text-wrap: pretty;
    color: var(--text-muted);
  }
</style>
