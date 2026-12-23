<script lang="ts">
  import { t } from '../i18nStore.svelte'
  import { UTILITIES } from './SubTabs.svelte'

  /**
   * The section list shared by Utilities, Bedrock Backups and Photos. The
   * parent decides what a choice does: switch a tab or open another panel.
   * Surfaces and states come from the global `.settings-nav-*` rules.
   */
  let { active, onSelect }: { active: string; onSelect: (key: string) => void } = $props()

  const sections = [...UTILITIES, { key: 'system-check', label: 'System check' }]

  const ICONS: Record<string, string> = {
    options: 'M4 7h10M18 7h2M4 17h2M10 17h10M14 5v4M8 15v4',
    shaders: 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M2 12h2M20 12h2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4',
    clients: 'M3 8l9-4 9 4v9l-9 4-9-4zM3 8l9 4 9-4M12 12v9',
    system: 'M3 4h18v12H3zM8 20h8M12 16v4',
    backups: 'M3 12a9 9 0 1 0 3-6.7M3 4v5h5M12 7v5l3 2',
    photos: 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4',
    'system-check': 'M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6zM8.5 12l2.5 2.5 4.5-5',
  }
</script>

<nav class="settings-nav-rail" aria-label={t('tt.utilitiesSections')}>
  {#each sections as section (section.key)}
    <button
      type="button"
      class="settings-nav-btn {active === section.key ? 'active' : ''}"
      aria-current={active === section.key ? 'page' : undefined}
      onclick={() => onSelect(section.key)}
      onmousedown={(e) => e.stopPropagation()}
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={ICONS[section.key]} /></svg>
      <span>{section.label}</span>
    </button>
  {/each}
</nav>
