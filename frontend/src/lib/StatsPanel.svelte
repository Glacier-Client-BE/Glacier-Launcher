<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { invoke } from '@tauri-apps/api/core'
  import PanelHeader from './components/PanelHeader.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import { swr, peek, invalidate } from './ui/swr'

  const STATS_KEY = 'stats:summary:14:20'

  // Ported from Components/StatsPanel.razor + Services/StatsService.cs.
  let { onBack }: { onBack?: () => void } = $props()

  type PlaySession = { started_at: string; seconds: number; edition: string; label: string }
  type StatsSummary = {
    total_seconds: number
    session_count: number
    longest_session_seconds: number
    daily_totals: [string, number][]
    recent_sessions: PlaySession[]
    top_labels: [string, number][]
  }

  type InstancePlaytime = { name: string; playtime_seconds?: number }

  const EDITIONS: Record<string, { name: string; icon: string }> = {
    java: { name: 'Java', icon: '/images/mc-java-logo.png' },
    bedrock: { name: 'Bedrock', icon: '/images/mc-logo.png' },
    horizon: { name: 'Horizon', icon: '/images/clients/horizon.svg' },
  }
  function editionOf(s: PlaySession) {
    return EDITIONS[(s.edition ?? '').toLowerCase()] ?? { name: 'Minecraft', icon: '/images/mc-logo.png' }
  }

  let stats = $state<StatsSummary | null>(null)
  let instancePlaytime = $state<InstancePlaytime[]>([])
  let loading = $state(true)
  let error = $state('')

  function fmtDuration(seconds: number): string {
    const h = Math.floor(seconds / 3600)
    const m = Math.floor((seconds % 3600) / 60)
    if (h > 0) return `${h}h ${m}m`
    return `${m}m`
  }

  function fmtDay(iso: string): string {
    const [, , d] = iso.split('-')
    return d
  }

  /** "Today, 18:42" / "Yesterday, 10:41" / "Nov 14, 21:03". */
  function fmtSessionWhen(iso: string): string {
    const d = new Date(iso)
    if (Number.isNaN(d.getTime())) return ''
    const now = new Date()
    const sameDay = (a: Date, b: Date) => a.toDateString() === b.toDateString()
    const yest = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1)
    const time = d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false })
    if (sameDay(d, now)) return `Today, ${time}`
    if (sameDay(d, yest)) return `Yesterday, ${time}`
    const day = d.toLocaleDateString([], { month: 'short', day: 'numeric' })
    return `${day}, ${time}`
  }

  /** `force` (refresh/retry buttons pass their click event) bypasses the cache. */
  async function load(force?: unknown) {
    if (force) invalidate(STATS_KEY)
    const cached = peek<StatsSummary>(STATS_KEY)
    if (cached && !force) {
      stats = cached
      loading = false
    } else {
      loading = true
    }
    error = ''
    try {
      stats = await swr<StatsSummary>(
        STATS_KEY,
        () => invoke<StatsSummary>('get_stats_summary', { days: 14, recentCount: 20 }),
        { ttlMs: 30_000, onUpdate: (fresh) => { stats = fresh } },
      )
      // Per-instance playtime lives on each Java instance; a failure here
      // should not hide the global stats, so it is fetched separately.
      instancePlaytime = await invoke<InstancePlaytime[]>('list_java_instances')
        .then((list) => list.filter((i) => (i.playtime_seconds ?? 0) > 0)
          .sort((a, b) => (b.playtime_seconds ?? 0) - (a.playtime_seconds ?? 0)))
        .catch(() => [])
    } catch (e) {
      error = String(e)
    } finally {
      loading = false
    }
  }

  load()
</script>

<PanelHeader title={t('panel.stats')} {onBack}>
  {#snippet extraActions()}
    <span class="stats-range">{t('x.last14Days')}</span>
    <button type="button" class="stats-icon-btn {loading ? 'spinning' : ''}" onclick={load} data-tooltip={t('tt.refresh')} aria-label={t('tt.refresh')}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12a9 9 0 1 1-2.64-6.36L21 8M21 3v5h-5"/></svg>
    </button>
  {/snippet}
</PanelHeader>

<div class="panel-body stats-body">
  {#if loading}
    <ListSkeleton rows={3} />
  {:else if error}
    <div class="stats-error">
      <span class="error-text">{error}</span>
      <button type="button" class="btn-sm" onclick={load}>{t('common.retry')}</button>
    </div>
  {:else if !stats || stats.session_count === 0}
    <div class="stats-empty">
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/></svg>
      <span>{t('empty.noPlaySessionsRecordedYet')}</span>
      <small>Play Minecraft and your play time shows up here.</small>
    </div>
  {:else}
    <div class="stats-cards">
      <div class="stats-card">
        <span class="stats-label">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg>
          {t('x.totalPlayed')}
        </span>
        <span class="stats-val">{fmtDuration(stats.total_seconds)}</span>
      </div>
      <div class="stats-card">
        <span class="stats-label">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 6h16v12H4zM8 10h8"/></svg>
          {t('x.sessions')}
        </span>
        <span class="stats-val">{stats.session_count}</span>
      </div>
      <div class="stats-card">
        <span class="stats-label">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 2h12M6 22h12M7 2c0 5 10 5 10 10S7 17 7 22M17 2c0 5-10 5-10 10s10 5 10 10"/></svg>
          {t('x.longestSession')}
        </span>
        <span class="stats-val">{fmtDuration(stats.longest_session_seconds)}</span>
      </div>
      <div class="stats-card">
        <span class="stats-label">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l2.8 5.7 6.2.9-4.5 4.4 1 6.2L12 17.3 6.5 20.2l1-6.2-4.5-4.4 6.2-.9z"/></svg>
          {t('x.mostPlayed')}
        </span>
        <span class="stats-val">{stats.top_labels[0]?.[0] ?? '—'}</span>
      </div>
    </div>

    {#if instancePlaytime.length > 0}
      <section class="stats-panel">
      <span class="stats-panel-title">Playtime per Java instance</span>
      <div class="stats-category-list">
        {#each instancePlaytime as inst (inst.name)}
          {@const maxSecs = Math.max(...instancePlaytime.map((i) => i.playtime_seconds ?? 0), 1)}
          {@const pct = Math.round(((inst.playtime_seconds ?? 0) / maxSecs) * 100)}
          <div class="stats-category-row">
            <span class="stats-category-name">{inst.name}</span>
            <div class="stats-category-bar-track"><div class="stats-category-bar-fill" style="width:{pct}%"></div></div>
            <span class="stats-category-count">{fmtDuration(inst.playtime_seconds ?? 0)}</span>
          </div>
        {/each}
      </div>
      </section>
    {/if}
    <div class="stats-split">
      <section class="stats-panel stats-panel-chart">
        <span class="stats-panel-title">Daily time</span>
        <div class="stats-chart">
          {#each stats.daily_totals as [day, seconds] (day)}
            {@const maxSeconds = Math.max(...stats.daily_totals.map(([, s]) => s), 1)}
            <div class="stats-bar-col">
              <div class="stats-bar-track">
                <div class="stats-bar-fill" style="height:{Math.max((seconds / maxSeconds) * 100, seconds > 0 ? 4 : 0)}%;" title={fmtDuration(seconds)}></div>
              </div>
              <span class="stats-bar-day">{fmtDay(day)}</span>
            </div>
          {/each}
        </div>
      </section>

      {#if stats.top_labels.length > 0}
        <section class="stats-panel">
          <span class="stats-panel-title">{t('x.byInstanceVersion')}</span>
          <div class="stats-category-list">
            {#each stats.top_labels as [label, count] (label)}
              {@const maxCount = Math.max(...stats.top_labels.map(([, c]) => c), 1)}
              {@const pct = Math.round((count / maxCount) * 100)}
              <div class="stats-category-row">
                <div class="stats-category-head">
                  <img class="stats-cube" src="/images/mc-logo.png" alt="" />
                  <span class="stats-category-name" title={label}>{label}</span>
                  <span class="stats-category-count">{count} {count === 1 ? 'session' : 'sessions'}</span>
                </div>
                <div class="stats-category-bar-track"><div class="stats-category-bar-fill" style="width:{pct}%"></div></div>
              </div>
            {/each}
          </div>
        </section>
      {/if}
    </div>

    <section class="stats-panel stats-panel-list">
      <span class="stats-panel-title">{t('x.recentSessions')}</span>
      {#each stats.recent_sessions as s, i (i)}
        {@const edition = editionOf(s)}
        <div class="stats-session-row">
          <img class="stats-cube" src={edition.icon} alt={edition.name} aria-label={edition.name} data-tooltip={edition.name} />
          <span class="stats-session-label" title={s.label || edition.name}>{s.label || edition.name}</span>
          <span class="stats-session-when">{fmtSessionWhen(s.started_at)}</span>
          <span class="stats-session-dur">{fmtDuration(s.seconds)}</span>
        </div>
      {/each}
    </section>
  {/if}
</div>

<style>
  .stats-cube {
    width: 18px;
    height: 18px;
    flex: none;
  }
  .stats-body {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .stats-range {
    font-size: 12px;
    color: var(--text-dim);
    white-space: nowrap;
  }
  .stats-icon-btn {
    width: 36px;
    height: 36px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: var(--bg-panel);
    color: var(--text-dim);
    cursor: pointer;
  }
  .stats-icon-btn:hover {
    color: var(--text);
  }
  .stats-error {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    min-width: 0;
  }
  .stats-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 32px 16px;
    color: var(--text-dim);
    text-align: center;
  }
  .stats-empty small {
    font-size: 12px;
  }

  .stats-cards {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
  }
  .stats-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  .stats-label {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--text-dim);
    min-width: 0;
  }
  .stats-val {
    font-size: 24px;
    font-weight: 600;
    line-height: 1.1;
    color: var(--text);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .stats-split {
    display: grid;
    grid-template-columns: minmax(0, 1.6fr) minmax(0, 1fr);
    gap: 16px;
    align-items: stretch;
  }
  @media (max-width: 760px) {
    .stats-split {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .stats-panel {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    padding: 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  .stats-panel-title {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }
  .stats-panel-list {
    padding: 12px 16px;
  }

  .stats-chart {
    flex: 1;
    min-height: 160px;
    display: flex;
    align-items: flex-end;
    gap: 8px;
    padding-top: 8px;
  }
  .stats-bar-col {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: center;
    gap: 8px;
  }
  .stats-bar-track {
    width: 100%;
    max-width: 32px;
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: flex-end;
  }
  .stats-bar-fill {
    width: 100%;
    min-height: 0;
    border-radius: 6px 6px 2px 2px;
    background: #3a3f5c;
  }
  .stats-bar-col:last-child .stats-bar-fill {
    background: var(--text-dim);
  }
  .stats-bar-day {
    font-size: 11px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }

  .stats-category-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 100%;
    text-align: left;
  }
  .stats-category-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    width: 100%;
  }
  .stats-category-head {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    width: 100%;
  }
  .stats-category-head .stats-category-count {
    margin-left: auto;
    white-space: nowrap;
  }
  .stats-category-name,
  .stats-session-label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .stats-category-name {
    flex: 1;
    font-size: 13px;
    color: var(--text);
  }
  .stats-category-count,
  .stats-session-when {
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
    flex: none;
  }
  .stats-category-bar-track {
    width: 100%;
    height: 4px;
    border-radius: 4px;
    background: var(--bg-raised);
    overflow: hidden;
  }
  .stats-category-bar-fill {
    height: 100%;
    border-radius: 4px;
    background: var(--text-muted);
  }

  .stats-session-row {
    height: 44px;
    display: flex;
    align-items: center;
    gap: 12px;
    border-top: 1px solid var(--line-strong);
  }
  .stats-session-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .stats-session-label {
    flex: 1;
    font-size: 13px;
    color: var(--text);
  }
  .stats-session-dur {
    width: 64px;
    text-align: right;
    font-size: 13px;
    font-weight: 500;
    color: var(--text);
    font-variant-numeric: tabular-nums;
    flex: none;
  }
</style>
