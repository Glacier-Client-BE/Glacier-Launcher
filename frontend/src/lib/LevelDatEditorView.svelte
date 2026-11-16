<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { invoke } from '@tauri-apps/api/core'
  import PanelHeader from './components/PanelHeader.svelte'
  import SettingRow from './components/SettingRow.svelte'
  import Toggle from './components/Toggle.svelte'
  import Spinner from './components/Spinner.svelte'
  import ListSkeleton from './components/ListSkeleton.svelte'

  // Ported from Pages/Home.LevelDat.cs. The backend
  // (src-tauri/src/commands/leveldat.rs) backs up level.dat, writes to a
  // temp file, re-reads + verifies it matches what was intended, and only
  // then atomically renames it over the original — so a save here either
  // fully succeeds with a `.bak-<timestamp>` left behind, or fails leaving
  // the original file completely untouched.
  let { worldDir, onBack }: { worldDir: string; onBack?: () => void } = $props()

  type Summary = {
    game_type: number
    difficulty: number
    cheats_enabled: boolean
    generator: number
    random_seed: number
    has_random_seed: boolean
    experiments: Record<string, boolean>
  }

  const gameTypeOptions = [
    [0, 'Survival'],
    [1, 'Creative'],
    [2, 'Adventure'],
    [3, 'Spectator'],
  ] as const
  const difficultyOptions = [
    [0, 'Peaceful'],
    [1, 'Easy'],
    [2, 'Normal'],
    [3, 'Hard'],
  ] as const
  const generatorOptions = [
    [0, 'Legacy'],
    [1, 'Infinite'],
    [2, 'Flat'],
  ] as const

  let summary = $state<Summary | null>(null)
  let loading = $state(true)
  let error = $state('')
  let saving = $state(false)
  let saveMessage = $state('')

  async function load() {
    loading = true
    error = ''
    saveMessage = ''
    try {
      summary = await invoke<Summary>('read_level_dat_summary', { worldDir })
    } catch (e) {
      error = String(e)
      summary = null
    } finally {
      loading = false
    }
  }

  function update<K extends keyof Summary>(key: K, value: Summary[K]) {
    if (!summary) return
    summary = { ...summary, [key]: value }
  }

  function toggleExperiment(name: string) {
    if (!summary) return
    summary = { ...summary, experiments: { ...summary.experiments, [name]: !summary.experiments[name] } }
  }

  async function save() {
    if (!summary || saving) return
    saving = true
    error = ''
    saveMessage = ''
    try {
      const backupPath = await invoke<string>('write_level_dat_summary', { worldDir, summary })
      saveMessage = `Saved. Backup kept at ${backupPath}`
    } catch (e) {
      error = String(e)
    } finally {
      saving = false
    }
  }

  load()
</script>

<style>
  .ld-body { padding: 20px 24px; gap: 16px; }
  .ld-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(360px, 100%), 1fr)); align-content: start; align-items: stretch; gap: 16px; }
  .ld-card { border-radius: 16px; background: var(--bg-panel); border: 1px solid var(--line); overflow: hidden; }
  .ld-card-head { padding: 16px 16px 12px; }
  .ld-card-head strong { font-weight: 600; font-size: 13px; }
  .ld-card :global(.server-sub) { font-family: inherit; font-size: 12px; color: var(--text-dim); }
  .ld-card :global(.setting-row) {
    min-height: 56px; padding: 0 16px; border: 0; border-top: 1px solid var(--line-strong);
    border-radius: 0; background: transparent; box-shadow: none;
  }
  .ld-card :global(.setting-select) {
    height: 30px; padding: 0 8px; border-radius: 8px; background: var(--bg-inset);
    border: 1px solid var(--line-strong); color: var(--text); font-size: 12px; outline: none;
  }
  .leveldat-saved { border-radius: 10px; background: var(--bg-inset); color: var(--text-muted); font-size: 12px; padding: 12px; }
  :global(.panel-footer-bar:has(.panel-footer-note)) { height: 64px; padding: 0 24px; gap: 12px; }
  .leveldat-retry {
    margin-top: 10px;
  }
  .leveldat-error {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .leveldat-saved {
    margin-top: 10px;
  }
  .leveldat-saved-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .panel-footer-note {
    flex: 1;
    font-size: 12px;
    color: var(--text-dim);
  }
  /* Board pass: weights capped at 600, tabular numbers for NBT values. */
  .leveldat-saved-text { font-weight: 500; }
  input[type='number'] { font-variant-numeric: tabular-nums; }
</style>

{#snippet headerActions()}
  <button type="button" class="panel-icon-btn {loading ? 'spinning' : ''}" onclick={load} disabled={loading} data-tooltip={t('tt.reload')} aria-label={t('tt.reload')}>
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.4-5.7L20 8.6M20 4v4.6h-4.6"/></svg>
  </button>
{/snippet}
<PanelHeader title={t('panel.levelDatEditor')} {onBack} extraActions={headerActions} />

<div class="panel-body ld-body">
  {#if loading}
    <ListSkeleton rows={2} />
  {:else if !summary}
    <div class="empty-state">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10.3 4.2L2.6 17.5A2 2 0 0 0 4.3 20.5h15.4a2 2 0 0 0 1.7-3L13.7 4.2a2 2 0 0 0-3.4 0z"/><path d="M12 10v4M12 17h.01"/></svg>
      <span>{t('empty.couldnTReadLevelDat')}</span>
      <small>{error}</small>
      <button type="button" class="btn-sm leveldat-retry" onclick={load}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.4-5.7L20 8.6M20 4v4.6h-4.6"/></svg> {t('common.retry')}
      </button>
    </div>
  {:else}
    <div class="ld-grid">
    <section class="ld-card" aria-label="World">
    <header class="ld-card-head"><strong>World</strong></header>
    <SettingRow label="Game type">
      {#snippet trailing()}
        <select
          class="setting-select"
          value={summary!.game_type}
          onchange={(e) => update('game_type', Number((e.target as HTMLSelectElement).value))}
        >
          {#each gameTypeOptions as [value, label] (value)}
            <option {value}>{label}</option>
          {/each}
        </select>
      {/snippet}
    </SettingRow>

    <SettingRow label="Difficulty">
      {#snippet trailing()}
        <select
          class="setting-select"
          value={summary!.difficulty}
          onchange={(e) => update('difficulty', Number((e.target as HTMLSelectElement).value))}
        >
          {#each difficultyOptions as [value, label] (value)}
            <option {value}>{label}</option>
          {/each}
        </select>
      {/snippet}
    </SettingRow>

    <SettingRow label="Cheats enabled">
      {#snippet trailing()}
        <Toggle on={summary!.cheats_enabled} onChanged={(v) => update('cheats_enabled', v)} />
      {/snippet}
    </SettingRow>

    <SettingRow label="World generator">
      {#snippet trailing()}
        <select
          class="setting-select"
          value={summary!.generator}
          onchange={(e) => update('generator', Number((e.target as HTMLSelectElement).value))}
        >
          {#each generatorOptions as [value, label] (value)}
            <option {value}>{label}</option>
          {/each}
        </select>
      {/snippet}
    </SettingRow>

    {#if summary.has_random_seed}
      <SettingRow label="Random seed" hint="Read-only — regenerating terrain from a new seed isn't supported.">
        {#snippet trailing()}
          <span class="server-sub">{summary!.random_seed}</span>
        {/snippet}
      </SettingRow>
    {/if}
    </section>

    {#if Object.keys(summary.experiments).length > 0}
      <section class="ld-card" aria-label="Experiments">
      <header class="ld-card-head"><strong>{t('x.experiments')}</strong></header>
      {#each Object.entries(summary.experiments) as [name, enabled] (name)}
        <SettingRow label={name}>
          {#snippet trailing()}
            <Toggle on={enabled} onChanged={() => toggleExperiment(name)} />
          {/snippet}
        </SettingRow>
      {/each}
      </section>
    {/if}
    </div>

    {#if error}
      <span class="error-text leveldat-error"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10.3 4.2L2.6 17.5A2 2 0 0 0 4.3 20.5h15.4a2 2 0 0 0 1.7-3L13.7 4.2a2 2 0 0 0-3.4 0z"/><path d="M12 10v4M12 17h.01"/></svg> {error}</span>
    {/if}
    {#if saveMessage}
      <div class="logs-share-url leveldat-saved">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M8 12.5l3 3 5-6"/></svg>
        <span class="leveldat-saved-text">{saveMessage}</span>
      </div>
    {/if}
  {/if}
</div>

{#if summary}
  <div class="panel-footer-bar">
    <span class="panel-footer-note">
      A backup is made automatically before every save.
    </span>
    <button type="button" class="btn-sm btn-primary" disabled={saving} onclick={save}>
      {#if saving}
        <Spinner size={14} />
        <span>Saving…</span>
      {:else}
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 3h11l3 3v15H5zM8 3v5h7V3M8 21v-6h8v6"/></svg> Save
      {/if}
    </button>
  </div>
{/if}
