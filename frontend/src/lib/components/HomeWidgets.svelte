<script lang="ts">
  import type { SavedServer } from '../settings'

  type WidgetId = 'news' | 'recent' | 'servers' | 'stats'
  type LayoutEntry = { id: WidgetId; visible: boolean }
  type NewsEntry = { icon: string; title: string; subtitle: string; url: string }

  let {
    news,
    recents,
    servers,
    instanceCount,
    instancesView,
    onOpenUrl,
    onOpenPanel,
  }: {
    news: NewsEntry[]
    recents: string[]
    servers: SavedServer[]
    instanceCount: number
    instancesView: string
    onOpenUrl: (url: string) => void
    onOpenPanel: (view: string) => void
  } = $props()

  /// Per-viewer layout (order + visibility). Stored in localStorage only:
  /// it is a convenience, so every read and write is guarded and the
  /// widgets still render with the default layout if storage is unavailable.
  const STORAGE_KEY = 'gl.homeWidgets.v1'
  const DEFAULT_LAYOUT: LayoutEntry[] = [
    { id: 'news', visible: true },
    { id: 'recent', visible: true },
    { id: 'servers', visible: true },
    { id: 'stats', visible: true },
  ]
  const LABELS: Record<WidgetId, string> = {
    news: 'News',
    recent: 'Recent instances',
    servers: 'Servers',
    stats: 'Stats',
  }

  function loadLayout(): LayoutEntry[] {
    try {
      const parsed: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? 'null')
      if (!Array.isArray(parsed)) return DEFAULT_LAYOUT.map((e) => ({ ...e }))
      const seen = new Set<WidgetId>()
      const out: LayoutEntry[] = []
      for (const raw of parsed as Partial<LayoutEntry>[]) {
        const def = DEFAULT_LAYOUT.find((d) => d.id === raw?.id)
        if (!def || seen.has(def.id)) continue
        seen.add(def.id)
        out.push({ id: def.id, visible: raw.visible !== false })
      }
      // Append any widget added in a later version so it is never lost.
      for (const d of DEFAULT_LAYOUT) if (!seen.has(d.id)) out.push({ ...d })
      return out
    } catch {
      return DEFAULT_LAYOUT.map((e) => ({ ...e }))
    }
  }

  function saveLayout(next: LayoutEntry[]) {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(next))
    } catch {
      // Storage unavailable: the layout still works for this session.
    }
  }

  let layout = $state<LayoutEntry[]>(loadLayout())
  let customizing = $state(false)
  const visibleLayout = $derived(layout.filter((e) => e.visible))
  const newsShown = $derived(news.slice(0, 4))
  const recentShown = $derived(recents.slice(0, 5))
  const serversShown = $derived(servers.slice(0, 5))

  function commit(next: LayoutEntry[]) {
    layout = next
    saveLayout(next)
  }

  function toggle(id: WidgetId) {
    commit(layout.map((e) => (e.id === id ? { ...e, visible: !e.visible } : e)))
  }

  function move(index: number, dir: -1 | 1) {
    const target = index + dir
    if (target < 0 || target >= layout.length) return
    const next = [...layout]
    ;[next[index], next[target]] = [next[target], next[index]]
    commit(next)
  }

  function resetLayout() {
    commit(DEFAULT_LAYOUT.map((e) => ({ ...e })))
  }
</script>

<section class="home-widgets" aria-label="Home widgets">
  <div class="hw-toolbar">
    <button
      type="button"
      class="hw-customize-btn"
      aria-expanded={customizing}
      onclick={() => (customizing = !customizing)}
      onmousedown={(e) => e.stopPropagation()}
    >
      <i class="fa-solid fa-sliders"></i>
      <span>{customizing ? 'Done' : 'Customize home'}</span>
    </button>
  </div>

  {#if customizing}
    <div class="hw-editor">
      {#each layout as entry, i (entry.id)}
        <div class="hw-editor-row">
          <label>
            <input type="checkbox" checked={entry.visible} onchange={() => toggle(entry.id)} />
            <span>{LABELS[entry.id]}</span>
          </label>
          <div class="hw-editor-move">
            <button type="button" aria-label="Move {LABELS[entry.id]} up" disabled={i === 0} onclick={() => move(i, -1)}>
              <i class="fa-solid fa-chevron-up"></i>
            </button>
            <button type="button" aria-label="Move {LABELS[entry.id]} down" disabled={i === layout.length - 1} onclick={() => move(i, 1)}>
              <i class="fa-solid fa-chevron-down"></i>
            </button>
          </div>
        </div>
      {/each}
      <button type="button" class="hw-reset-btn" onclick={resetLayout}>Reset layout</button>
    </div>
  {/if}

  <div class="hw-grid">
    {#each visibleLayout as entry, i (entry.id)}
      <div class="hw-card" style="animation-delay: {i * 40}ms">
        <h3 class="hw-title">{LABELS[entry.id]}</h3>

        {#if entry.id === 'news'}
          {#if newsShown.length === 0}
            <p class="hw-empty">No news right now.</p>
          {:else}
            <ul class="hw-list">
              {#each newsShown as item (item.url + item.title)}
                <li>
                  <button type="button" class="hw-row" onclick={() => onOpenUrl(item.url)}>
                    <i class={item.icon}></i>
                    <span class="hw-row-main">{item.title}</span>
                    {#if item.subtitle}<span class="hw-row-sub">{item.subtitle}</span>{/if}
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        {:else if entry.id === 'recent'}
          {#if recentShown.length === 0}
            <p class="hw-empty">Nothing launched yet.</p>
          {:else}
            <ul class="hw-list">
              {#each recentShown as item (item)}
                <li>
                  <button type="button" class="hw-row" onclick={() => onOpenPanel(instancesView)}>
                    <i class="fa-solid fa-clock-rotate-left"></i>
                    <span class="hw-row-main">{item.startsWith('Java ') ? item.slice(5) : item}</span>
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        {:else if entry.id === 'servers'}
          {#if serversShown.length === 0}
            <p class="hw-empty">No saved servers.</p>
          {:else}
            <ul class="hw-list">
              {#each serversShown as server (server.Address + server.Port)}
                <li>
                  <button type="button" class="hw-row" onclick={() => onOpenPanel('servers')}>
                    <i class={server.Icon || 'fa-solid fa-server'}></i>
                    <span class="hw-row-main">{server.Name || server.Address}</span>
                    <span class="hw-row-sub">{server.Address}</span>
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        {:else}
          <div class="hw-stats">
            <button type="button" class="hw-stat" onclick={() => onOpenPanel(instancesView)}>
              <span class="hw-stat-value">{instanceCount}</span>
              <span class="hw-stat-label">Instances</span>
            </button>
            <button type="button" class="hw-stat" onclick={() => onOpenPanel('servers')}>
              <span class="hw-stat-value">{servers.length}</span>
              <span class="hw-stat-label">Servers</span>
            </button>
            <button type="button" class="hw-stat" onclick={() => onOpenPanel(instancesView)}>
              <span class="hw-stat-value">{recents.length}</span>
              <span class="hw-stat-label">Recent launches</span>
            </button>
          </div>
        {/if}
      </div>
    {/each}
  </div>
</section>

<style>
  .home-widgets {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: min(760px, 100%);
    margin: 0 auto;
    padding: 0 16px;
    color: var(--text);
  }

  .hw-toolbar {
    display: flex;
    justify-content: flex-end;
  }

  .hw-customize-btn,
  .hw-reset-btn,
  .hw-row,
  .hw-stat,
  .hw-editor-move button {
    background: var(--bg-item);
    color: var(--text);
    border: 1px solid var(--glass-border);
    border-radius: 8px;
    cursor: pointer;
    font: inherit;
    transition: transform 150ms ease, opacity 150ms ease;
  }

  .hw-customize-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    font-size: 12px;
  }

  .hw-customize-btn:hover,
  .hw-row:hover,
  .hw-stat:hover,
  .hw-reset-btn:hover,
  .hw-editor-move button:hover:not(:disabled) {
    background: var(--bg-item-hover);
    transform: translateY(-1px);
  }

  .hw-editor {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    background: var(--bg-panel);
    border: 1px solid var(--glass-border);
    border-radius: 10px;
  }

  .hw-editor-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 13px;
  }

  .hw-editor-row label {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }

  .hw-editor-move {
    display: flex;
    gap: 4px;
  }

  .hw-editor-move button {
    width: 26px;
    height: 26px;
    padding: 0;
  }

  .hw-editor-move button:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .hw-reset-btn {
    align-self: flex-start;
    padding: 4px 10px;
    font-size: 12px;
  }

  .hw-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 10px;
  }

  .hw-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 12px;
    background: var(--bg-panel);
    border: 1px solid var(--glass-border);
    border-radius: 12px;
    animation: hw-in 260ms ease-out both;
  }

  @keyframes hw-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .hw-title {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    opacity: 0.75;
  }

  .hw-empty {
    margin: 0;
    font-size: 13px;
    color: var(--text-dim);
  }

  .hw-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .hw-row {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 6px 8px;
    text-align: left;
    font-size: 13px;
    border-color: transparent;
    background: transparent;
  }

  .hw-row-main {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hw-row-sub {
    max-width: 45%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11px;
    color: var(--text-dim);
  }

  .hw-stats {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
  }

  .hw-stat {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    padding: 8px 4px;
    border-color: transparent;
    background: transparent;
  }

  .hw-stat-value {
    font-size: 20px;
    font-weight: 700;
  }

  .hw-stat-label {
    font-size: 11px;
    color: var(--text-dim);
  }

  @media (prefers-reduced-motion: reduce) {
    .hw-card {
      animation: none;
    }
    .hw-customize-btn,
    .hw-row,
    .hw-stat,
    .hw-reset-btn,
    .hw-editor-move button {
      transition: none;
    }
  }
</style>
