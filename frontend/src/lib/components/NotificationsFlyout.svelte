<script lang="ts">
  /**
   * Notification centre: active downloads on top, then the saved
   * notification feed grouped by day. Opens under the bell in the top bar.
   *
   * Presentational only: the shell owns the data and the commands, this
   * component owns layout, filtering and keyboard handling.
   */
  export type FlyoutDownload = { id: string; label: string; status: string; progress: number }
  export type FlyoutNotification = {
    Id: string
    Title: string
    Message: string
    Kind: string
    Icon: string
    TimeIso: string
    Read: boolean
    Url: string
  }
  type Category = 'all' | 'downloads' | 'updates' | 'social'

  let {
    downloads,
    notifications,
    categoryOf,
    onClose,
    onRemove,
    onClearAll,
    onViewDownloads,
    onOpenUrl,
  }: {
    downloads: FlyoutDownload[]
    notifications: FlyoutNotification[]
    categoryOf: (n: FlyoutNotification) => Category
    onClose: () => void
    onRemove: (id: string) => void
    onClearAll: () => void
    onViewDownloads: () => void
    onOpenUrl: (url: string) => void
  } = $props()

  let filter = $state<Category>('all')
  let confirmClear = $state(false)

  const CATEGORIES: { id: Category; label: string }[] = [
    { id: 'all', label: 'All' },
    { id: 'downloads', label: 'Downloads' },
    { id: 'updates', label: 'Updates' },
    { id: 'social', label: 'Social' },
  ]

  const counts = $derived.by(() => {
    const c: Record<Category, number> = { all: notifications.length, downloads: 0, updates: 0, social: 0 }
    for (const n of notifications) {
      const k = categoryOf(n)
      if (k !== 'all') c[k]++
    }
    return c
  })
  // Only offer a filter that would actually narrow something down.
  const tabs = $derived(CATEGORIES.filter((c) => c.id === 'all' || counts[c.id] > 0))
  $effect(() => {
    if (!tabs.some((c) => c.id === filter)) filter = 'all'
  })

  const activeDownloads = $derived(downloads.filter((d) => d.status === 'Downloading' || d.status === 'Queued'))
  const shownDownloads = $derived((activeDownloads.length ? activeDownloads : downloads).slice(0, 4))

  function dayLabel(iso: string): string {
    const then = new Date(iso)
    if (Number.isNaN(then.getTime())) return 'Earlier'
    const startOfToday = new Date()
    startOfToday.setHours(0, 0, 0, 0)
    const days = Math.floor((startOfToday.getTime() - new Date(then).setHours(0, 0, 0, 0)) / 86400000)
    if (days <= 0) return 'Today'
    if (days === 1) return 'Yesterday'
    if (days < 7) return 'This week'
    return 'Earlier'
  }

  function timeLabel(iso: string): string {
    const then = Date.parse(iso)
    if (Number.isNaN(then)) return ''
    const mins = Math.floor((Date.now() - then) / 60000)
    if (mins < 1) return 'Just now'
    if (mins < 60) return `${mins}m ago`
    const hours = Math.floor(mins / 60)
    if (hours < 24) return `${hours}h ago`
    const days = Math.floor(hours / 24)
    if (days < 7) return `${days}d ago`
    return new Date(then).toLocaleDateString()
  }

  /** Feed for the current filter, newest first, split into day sections. */
  const groups = $derived.by(() => {
    const list = (filter === 'all' ? notifications : notifications.filter((n) => categoryOf(n) === filter))
      .slice()
      .sort((a, b) => (Date.parse(b.TimeIso) || 0) - (Date.parse(a.TimeIso) || 0))
    const out: { label: string; items: FlyoutNotification[] }[] = []
    for (const n of list) {
      const label = dayLabel(n.TimeIso)
      const last = out[out.length - 1]
      if (last && last.label === label) last.items.push(n)
      else out.push({ label, items: [n] })
    }
    return out
  })

  // Toasts are saved with a generic title ("Info", "Error"...). The icon
  // already says that, so the message itself becomes the headline.
  const GENERIC = new Set(['info', 'success', 'error', 'warning'])
  function headline(n: FlyoutNotification): string {
    return GENERIC.has(n.Title.trim().toLowerCase()) && n.Message ? n.Message : n.Title
  }
  function detail(n: FlyoutNotification): string {
    return headline(n) === n.Message ? '' : n.Message
  }

  function kindOf(n: FlyoutNotification): string {
    return ['success', 'warning', 'error'].includes(n.Kind) ? n.Kind : 'info'
  }

  function clearAll() {
    if (!confirmClear) {
      confirmClear = true
      return
    }
    confirmClear = false
    onClearAll()
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation()
      onClose()
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="nf-backdrop" role="presentation" onclick={onClose}></div>
<div class="nf" role="dialog" aria-label="Notifications" tabindex="-1" onmousedown={(e) => e.stopPropagation()}>
  <header class="nf-head">
    <h2>Notifications</h2>
    {#if notifications.length > 0}
      <button type="button" class="nf-link" class:danger={confirmClear} onclick={clearAll} onblur={() => (confirmClear = false)}>
        {confirmClear ? `Clear ${notifications.length}?` : 'Clear all'}
      </button>
    {/if}
    <button type="button" class="nf-close" onclick={onClose} aria-label="Close notifications">
      <i class="fa-solid fa-xmark"></i>
    </button>
  </header>

  <div class="nf-scroll">
    {#if downloads.length > 0}
      <section class="nf-section">
        <div class="nf-section-head">
          <span>{activeDownloads.length > 0 ? `Downloading ${activeDownloads.length}` : 'Recent downloads'}</span>
          <button type="button" class="nf-link" onclick={onViewDownloads}>View all</button>
        </div>
        {#each shownDownloads as d (d.id)}
          {@const pct = Math.round(Math.min(1, Math.max(0, d.progress)) * 100)}
          <div class="nf-dl">
            <span class="nf-ico info"><i class="fa-solid fa-arrow-down"></i></span>
            <div class="nf-body">
              <div class="nf-dl-row">
                <span class="nf-title one" title={d.label}>{d.label}</span>
                <span class="nf-pct">{d.status === 'Downloading' ? `${pct}%` : d.status}</span>
              </div>
              {#if d.status === 'Downloading'}
                <div class="nf-bar"><span style="transform:scaleX({pct / 100})"></span></div>
              {/if}
            </div>
          </div>
        {/each}
      </section>
    {/if}

    {#if tabs.length > 1}
      <div class="nf-tabs" role="tablist" aria-label="Filter notifications">
        {#each tabs as c (c.id)}
          <button type="button" role="tab" aria-selected={filter === c.id} class:active={filter === c.id} onclick={() => (filter = c.id)}>
            {c.label}<span>{counts[c.id]}</span>
          </button>
        {/each}
      </div>
    {/if}

    {#if notifications.length === 0}
      <div class="nf-empty">
        <i class="fa-regular fa-bell"></i>
        <strong>You're all caught up</strong>
        <span>Finished downloads, updates and warnings will show up here.</span>
      </div>
    {:else}
      {#each groups as g (g.label)}
        <section class="nf-section">
          <div class="nf-section-head"><span>{g.label}</span></div>
          {#each g.items as n (n.Id)}
            <div class="nf-item" class:unread={!n.Read}>
              <span class="nf-ico {kindOf(n)}"><i class={n.Icon || 'fa-solid fa-bell'}></i></span>
              <div class="nf-body">
                <div class="nf-title">{headline(n)}</div>
                {#if detail(n)}<div class="nf-msg">{detail(n)}</div>{/if}
                <div class="nf-meta">
                  <span>{timeLabel(n.TimeIso)}</span>
                  {#if n.Url}
                    <button type="button" class="nf-link" onclick={() => onOpenUrl(n.Url)}>
                      Open <i class="fa-solid fa-arrow-up-right-from-square"></i>
                    </button>
                  {/if}
                </div>
              </div>
              <button type="button" class="nf-dismiss" onclick={() => onRemove(n.Id)} aria-label={`Dismiss: ${headline(n)}`}>
                <i class="fa-solid fa-xmark"></i>
              </button>
            </div>
          {/each}
        </section>
      {/each}
    {/if}
  </div>
</div>

<style>
  .nf-backdrop {
    position: fixed;
    inset: 0;
    z-index: 190;
  }

  .nf {
    position: absolute;
    top: calc(var(--topbar-h, 60px) + 6px);
    right: 12px;
    z-index: 200;
    width: min(380px, calc(100% - 24px));
    max-height: min(560px, calc(100% - var(--topbar-h, 60px) - 20px));
    display: flex;
    flex-direction: column;
    background: var(--bg-panel);
    border: 1px solid color-mix(in srgb, var(--text) 10%, transparent);
    border-radius: var(--r-md);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35);
    overflow: hidden;
    outline: none;
    transform-origin: top right;
    animation: nf-in calc(var(--dur-pop, 200ms) * var(--anim-mult, 1)) var(--ease-out);
  }

  @keyframes nf-in {
    from {
      opacity: 0;
      transform: scale(0.95);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .nf {
      animation: none;
    }
  }

  .nf-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 16px 8px 12px 16px;
    border-bottom: 1px solid var(--line-strong);
    flex-shrink: 0;
  }

  .nf-head h2 {
    flex: 1;
    margin: 0;
    font-size: 14px;
    font-weight: 500;
    color: var(--text);
  }

  .nf-link {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 32px;
    padding: 4px 8px;
    border: none;
    border-radius: 8px;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    transition: background-color var(--t), color var(--t);
  }

  .nf-link:hover {
    background: var(--accent-bg);
  }

  .nf-link.danger {
    color: var(--danger-text);
    background: var(--red-bg);
  }

  .nf-link i {
    font-size: 11px;
  }

  .nf-close,
  .nf-dismiss {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border: none;
    border-radius: 8px;
    background: none;
    color: var(--text-dim);
    font-size: 12px;
    cursor: pointer;
    flex-shrink: 0;
    transition: background-color var(--t), color var(--t), opacity var(--t);
  }

  .nf-close:hover,
  .nf-dismiss:hover {
    background: var(--bg-item-hover);
    color: var(--text);
  }

  .nf-scroll {
    overflow-y: auto;
    padding: 4px 8px 12px;
    min-height: 0;
  }

  .nf-section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 8px 4px;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-dim);
  }

  .nf-tabs {
    display: flex;
    gap: 4px;
    padding: 10px 8px 2px;
  }

  .nf-tabs button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-pill);
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    transition: background-color var(--t), color var(--t), border-color var(--t);
  }

  .nf-tabs button:hover {
    color: var(--text);
  }

  .nf-tabs button.active {
    background: var(--accent-bg);
    border-color: color-mix(in srgb, var(--accent) 35%, transparent);
    color: var(--accent);
  }

  .nf-tabs button span {
    font-variant-numeric: tabular-nums;
    opacity: 0.7;
  }

  .nf-item,
  .nf-dl {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 8px;
    border-radius: var(--r-sm);
  }

  .nf-item {
    position: relative;
    transition: background-color var(--t);
  }

  .nf-item:hover {
    background: var(--bg-item-hover);
  }

  .nf-item.unread::before {
    content: '';
    position: absolute;
    left: 1px;
    top: 20px;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: var(--accent);
  }

  .nf-ico {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    font-size: 12px;
    flex-shrink: 0;
    background: var(--accent-bg);
    color: var(--accent);
  }

  .nf-ico.success {
    background: var(--green-bg);
    color: var(--ok-text);
  }

  .nf-ico.warning {
    background: var(--orange-bg);
    color: var(--warn-text);
  }

  .nf-ico.error {
    background: var(--red-bg);
    color: var(--danger-text);
  }

  .nf-body {
    flex: 1;
    min-width: 0;
  }

  .nf-title {
    font-size: 12px;
    font-weight: 500;
    color: var(--text);
    line-height: 1.35;
    overflow-wrap: anywhere;
  }

  .nf-title.one {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .nf-msg {
    margin-top: 2px;
    font-size: 11px;
    line-height: 1.5;
    text-wrap: pretty;
    color: var(--text-dim);
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .nf-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
    font-size: 11px;
    color: var(--text-dim);
    opacity: 0.85;
    font-variant-numeric: tabular-nums;
  }

  .nf-meta .nf-link {
    min-height: 0;
    padding: 1px 4px;
    font-size: 11px;
  }

  /* Always in the layout (so rows don't shift) and reachable by keyboard;
     it only brightens when the row is hovered or focused. */
  .nf-dismiss {
    opacity: 0.35;
  }

  .nf-item:hover .nf-dismiss,
  .nf-dismiss:focus-visible {
    opacity: 1;
  }

  .nf-dl-row {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  .nf-dl-row .nf-title {
    flex: 1;
    min-width: 0;
  }

  .nf-pct {
    font-size: 11px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
    flex-shrink: 0;
  }

  .nf-bar {
    height: 4px;
    margin-top: 8px;
    border-radius: 2px;
    background: var(--line-strong);
    overflow: hidden;
  }

  .nf-bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform 0.25s linear;
  }

  .nf-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 34px 24px 30px;
    text-align: center;
    color: var(--text-dim);
    font-size: 11px;
    line-height: 1.5;
  }

  .nf-empty i {
    font-size: 20px;
    opacity: 0.45;
    margin-bottom: 6px;
  }

  .nf-empty strong {
    font-size: 13px;
    color: var(--text);
  }

  :global(.nf-close:focus-visible),
  .nf-dismiss:focus-visible,
  .nf-link:focus-visible,
  .nf-tabs button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  /* Board DlgNotifications: flat 380px flyout, 56px header, neutral icon tiles,
     ghost text actions (accent kept for selection only). */
  .nf {
    width: min(380px, calc(100% - 24px));
    border-radius: 16px;
    border: 1px solid var(--line-strong);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.5);
    animation: none;
  }
  .nf-head {
    height: 56px;
    box-sizing: border-box;
    gap: 4px;
    padding: 0 8px 0 16px;
    border-bottom: 1px solid var(--line);
  }
  .nf-head h2 {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .nf-link {
    min-height: 32px;
    padding: 0 8px;
    border-radius: 8px;
    color: var(--text-muted);
    font-weight: 500;
  }
  .nf-link:hover {
    background: var(--bg-raised);
  }
  .nf-link.danger {
    color: var(--danger-text);
    background: transparent;
  }
  .nf-close,
  .nf-dismiss {
    width: 32px;
    height: 32px;
    border-radius: 10px;
  }
  .nf-close:hover,
  .nf-dismiss:hover {
    background: var(--bg-raised);
  }
  .nf-section-head {
    padding: 12px 8px 4px;
    color: var(--text-dim);
    font-weight: 500;
  }
  .nf-ico,
  .nf-ico.success,
  .nf-ico.warning,
  .nf-ico.error,
  .nf-ico.info {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    background: var(--bg-raised);
    color: var(--text-muted);
  }
  .nf-ico.success {
    color: var(--ok-text);
  }
  .nf-ico.warning {
    color: var(--warn-text);
  }
  .nf-ico.error {
    color: var(--danger-text);
  }
  .nf-ico.info {
    color: var(--text-muted);
  }
  .nf-title {
    font-weight: 500;
  }
  .nf-msg,
  .nf-meta,
  .nf-pct {
    font-variant-numeric: tabular-nums;
  }
  .nf-item.unread::before {
    background: var(--accent);
  }
</style>
