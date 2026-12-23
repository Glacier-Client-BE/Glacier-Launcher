<script lang="ts">
  import { t } from './i18nStore.svelte'
  // Feature 42 (UI polish pass): a small dismissible first-run checklist,
  // separate from the OnboardingModal wizard (which only runs once and
  // collects edition/username/accessibility). This card appears once the
  // wizard is done and stays until the user dismisses it, checking off
  // items as the corresponding settings state becomes true — no separate
  // "mark done" action needed.
  import type { LauncherSettings } from './settings'
  import SystemDoctorPanel from './SystemDoctorPanel.svelte'

  let showDoctor = $state(false)

  let {
    settings,
    onChange,
    onNavigate,
  }: {
    settings: LauncherSettings
    onChange: (next: LauncherSettings) => void
    onNavigate?: (view: string) => void
  } = $props()

  type ChecklistItem = { key: string; label: string; icon: string; done: boolean; view?: string }

  const items = $derived<ChecklistItem[]>([
    {
      key: 'xbox',
      label: 'Connect Xbox account',
      icon: 'fa-brands fa-xbox',
      done: !!settings.XboxGamertag,
      view: 'settings',
    },
    {
      key: 'server',
      label: 'Add a server',
      icon: 'fa-solid fa-server',
      done: (settings.SavedServers?.length ?? 0) > 0,
      view: 'servers',
    },
    {
      key: 'client',
      label: 'Install a client',
      icon: 'fa-solid fa-puzzle-piece',
      done: !!settings.SelectedClient && settings.SelectedClient !== 'Vanilla',
      view: 'clients',
    },
    {
      key: 'launch',
      label: 'Launch the game',
      icon: 'fa-solid fa-play',
      done: settings.TotalPlaytimeSeconds > 0,
    },
  ])

  const doneCount = $derived(items.filter((i) => i.done).length)
  const allDone = $derived(doneCount === items.length)
  const nextKey = $derived(items.find((i) => !i.done)?.key ?? null)
  const progressScale = $derived(items.length ? doneCount / items.length : 0)

  function dismiss() {
    onChange({ ...settings, OnboardingChecklistDismissed: true })
  }

  function goTo(item: ChecklistItem) {
    if (item.view) onNavigate?.(item.view)
  }
</script>

<div class="onboarding-checklist-card" role="region" aria-label="Get started">
  <div class="onboarding-checklist-header">
    <span class="onboarding-checklist-title">
      {#if allDone}
        <i class="fa-solid fa-circle-check"></i> All set
      {:else}
        <i class="fa-solid fa-list-check"></i> Get started
      {/if}
      <span class="onboarding-checklist-count">{doneCount} of {items.length}</span>
    </span>
    <button
      type="button"
      class="onboarding-checklist-dismiss"
      onclick={dismiss}
      onmousedown={(e) => e.stopPropagation()}
      aria-label={t('tt.dismissChecklist')}
    >
      <i class="fa-solid fa-xmark"></i>
    </button>
  </div>
  <div class="onboarding-checklist-progress" aria-hidden="true">
    <span class="onboarding-checklist-progress-bar" style="transform: scaleX({progressScale})"></span>
  </div>
  <div class="onboarding-checklist-items">
    {#each items as item (item.key)}
      {#if item.view}
        <button
          type="button"
          class="onboarding-checklist-item {item.done ? 'done' : ''} {item.key === nextKey ? 'next' : ''}"
          onclick={() => goTo(item)}
          onmousedown={(e) => e.stopPropagation()}
          data-tooltip={item.done ? undefined : `Go to ${item.label}`}
        >
          <i class={item.done ? 'fa-solid fa-circle-check' : 'fa-regular fa-circle'}></i>
          <i class={item.icon}></i>
          <span class="onboarding-checklist-label">{item.label}</span>
          <span class="onboarding-checklist-state">{item.done ? 'Done' : 'To do'}</span>
        </button>
      {:else}
        <div class="onboarding-checklist-item {item.done ? 'done' : ''} {item.key === nextKey ? 'next' : ''}">
          <i class={item.done ? 'fa-solid fa-circle-check' : 'fa-regular fa-circle'}></i>
          <i class={item.icon}></i>
          <span class="onboarding-checklist-label">{item.label}</span>
          <span class="onboarding-checklist-state">{item.done ? 'Done' : 'To do'}</span>
        </div>
      {/if}
    {/each}
  </div>
  <div class="onboarding-checklist-doctor">
    {#if showDoctor}
      <SystemDoctorPanel onDismiss={() => (showDoctor = false)} />
    {:else}
      <button type="button" class="onboarding-checklist-doctor-toggle" onclick={() => (showDoctor = true)}>
        <i class="fa-solid fa-stethoscope"></i> Check this PC for missing requirements
      </button>
    {/if}
  </div>
</div>

<style>
  .onboarding-checklist-doctor {
    margin-top: 10px;
  }
  .onboarding-checklist-doctor-toggle {
    border: 1px dashed var(--border, rgba(255, 255, 255, 0.15));
    background: transparent;
    color: inherit;
    border-radius: 8px;
    padding: 6px 10px;
    cursor: pointer;
    font-size: 0.9em;
  }
  /* N5100-safe: opacity/transform-only motion, no box-shadow or filter animation. */
  .onboarding-checklist-card.onboarding-checklist-card {
    margin: 0;
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    border-radius: 16px;
    box-shadow: none;
    animation: onboarding-checklist-in var(--dur-base, 180ms) var(--ease-out);
  }

  @keyframes onboarding-checklist-in {
    from { opacity: 0; transform: translateY(-5px); }
    to { opacity: 1; transform: translateY(0); }
  }

  @media (prefers-reduced-motion: reduce) {
    .onboarding-checklist-card.onboarding-checklist-card {
      animation: none;
    }
  }

  .onboarding-checklist-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 32px;
  }

  .onboarding-checklist-title {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }

  .onboarding-checklist-title i {
    color: var(--text-muted);
    font-size: 16px;
  }

  .onboarding-checklist-count {
    margin-left: 4px;
    font-weight: 500;
    font-size: 12px;
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
  }

  .onboarding-checklist-dismiss {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    background: transparent;
    border: 0;
    border-radius: 8px;
    color: var(--text-dim);
    cursor: pointer;
    font-size: 16px;
    transition: background var(--t), color var(--t);
  }

  .onboarding-checklist-dismiss:hover {
    background: var(--bg-item);
    color: var(--text);
  }

  .onboarding-checklist-dismiss:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .onboarding-checklist-progress {
    height: 4px;
    background: var(--bg-inset);
    border-radius: 4px;
    overflow: hidden;
  }

  .onboarding-checklist-progress-bar {
    display: block;
    width: 100%;
    height: 100%;
    background: var(--green);
    border-radius: 4px;
    transform-origin: left center;
    transition: transform 0.3s var(--ease-out);
  }

  @media (prefers-reduced-motion: reduce) {
    .onboarding-checklist-progress-bar {
      transition: none;
    }
  }

  .onboarding-checklist-items {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .onboarding-checklist-item {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 44px;
    box-sizing: border-box;
    padding: 0 12px;
    background: var(--bg-inset);
    border: 1px solid var(--line);
    border-radius: 10px;
    color: var(--text-muted);
    font-family: inherit;
    font-size: 13px;
    font-weight: 500;
    text-align: left;
  }

  .onboarding-checklist-item i {
    flex: none;
    width: 16px;
    font-size: 16px;
    text-align: center;
    color: var(--text-dim);
  }

  .onboarding-checklist-item.done {
    color: var(--text);
  }

  .onboarding-checklist-item.done i:first-child {
    color: var(--green);
  }

  .onboarding-checklist-item.done i:nth-child(2) {
    color: var(--text);
  }

  .onboarding-checklist-item.next {
    background: var(--bg-raised);
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
  }

  .onboarding-checklist-item.next i:nth-child(2) {
    color: var(--accent);
  }

  .onboarding-checklist-label {
    flex: 1;
    min-width: 0;
  }

  .onboarding-checklist-state {
    font-size: 12px;
    font-weight: 400;
    color: var(--text-dim);
  }

  .onboarding-checklist-item.done .onboarding-checklist-state {
    color: var(--green);
    font-weight: 500;
  }

  button.onboarding-checklist-item {
    cursor: pointer;
    transition: border-color var(--t), transform var(--dur-fast, 120ms) var(--ease-out);
  }

  button.onboarding-checklist-item:hover {
    border-color: color-mix(in srgb, var(--text) 14%, transparent);
  }

  button.onboarding-checklist-item.next:hover {
    border-color: color-mix(in srgb, var(--accent) 70%, transparent);
  }

  button.onboarding-checklist-item:active {
    transform: scale(0.98);
  }

  button.onboarding-checklist-item:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
