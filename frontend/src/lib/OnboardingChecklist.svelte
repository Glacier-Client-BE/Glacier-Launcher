<script lang="ts">
  import { t } from './i18nStore.svelte'
  // A small dismissible first-run checklist,
  // separate from the OnboardingModal wizard (which only runs once and
  // collects edition/username/accessibility). This card appears once the
  // wizard is done and stays until the user dismisses it, checking off
  // items as the corresponding settings state becomes true — no separate
  // "mark done" action needed.
  import type { LauncherSettings } from './settings'

  let {
    settings,
    onChange,
    onNavigate,
  }: {
    settings: LauncherSettings
    onChange: (next: LauncherSettings) => void
    onNavigate?: (view: string) => void
  } = $props()

  type ChecklistItem = { key: string; label: string; hint: string; done: boolean; view?: string }

  const items = $derived<ChecklistItem[]>([
    {
      key: 'xbox',
      label: 'Connect Xbox account',
      hint: 'Your name and friends in the launcher',
      done: !!settings.XboxGamertag,
      view: 'settings',
    },
    {
      key: 'server',
      label: 'Add a server',
      hint: 'Join it from here with one click',
      done: (settings.SavedServers?.length ?? 0) > 0,
      view: 'servers',
    },
    {
      key: 'client',
      label: 'Install a client',
      hint: 'Flarial, Latite, OderSo or LeviLamina',
      done: !!settings.SelectedClient && settings.SelectedClient !== 'Vanilla',
      view: 'clients',
    },
    {
      key: 'launch',
      label: 'Launch the game',
      hint: 'Press Launch',
      done: settings.TotalPlaytimeSeconds > 0,
    },
  ])

  const doneCount = $derived(items.filter((i) => i.done).length)
  const allDone = $derived(doneCount === items.length)
  /** One step at a time: the rest is only shown as progress. */
  const next = $derived(items.find((i) => !i.done) ?? null)

  function dismiss() {
    onChange({ ...settings, OnboardingChecklistDismissed: true })
  }
</script>

<section class="ocl home-card" aria-label="Get started">
  <h2 class="home-card-title">
    {allDone ? 'All set' : 'Get started'}
    <small>{doneCount} of {items.length} done</small>
    <button type="button" class="ocl-close" onclick={dismiss} onmousedown={(e) => e.stopPropagation()} aria-label={t('tt.dismissChecklist')} data-tooltip={t('tt.dismissChecklist')}>
      <i class="fa-solid fa-xmark"></i>
    </button>
  </h2>
  <div class="ocl-steps" aria-hidden="true">
    {#each items as item, i (item.key)}<span class:done={i < doneCount}></span>{/each}
  </div>
  {#if next}
    <div class="ocl-next">
      <span><strong>{next.label}</strong><small>{next.hint}</small></span>
      {#if next.view}
        <button type="button" class="btn btn-secondary" onclick={() => onNavigate?.(next.view!)} onmousedown={(e) => e.stopPropagation()}>Open</button>
      {/if}
    </div>
  {/if}
</section>

<style>
  .ocl-close {
    margin-left: auto;
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }
  .ocl-close:hover { background: var(--bg-item-hover); color: var(--text); }
  .ocl-steps { display: flex; gap: 4px; }
  .ocl-steps span { flex: 1; height: 4px; border-radius: 4px; background: var(--line-strong); }
  .ocl-steps .done { background: var(--accent); }
  .ocl-next { display: flex; align-items: center; gap: 12px; }
  .ocl-next > span { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .ocl-next strong { font-size: 13px; font-weight: 600; }
  .ocl-next small { font-size: 12px; color: var(--text-dim); }
</style>
