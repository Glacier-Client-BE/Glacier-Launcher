<script lang="ts">
  import { t } from './i18nStore.svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import HorizonServers from './horizon/HorizonServers.svelte'
  import './horizon/horizon.css'

  /**
   * Horizon's Servers panel, laid out like Bedrock's Servers: Refresh and New
   * server in the header, then Horizon servers made, started and backed up
   * through `horizon-server`.
   */
  let {
    onBack,
    onNavigate,
  }: {
    onBack?: () => void
    onNavigate?: (view: string) => void
  } = $props()

  let servers = $state<{ startCreate: () => void; reload: () => void; blockReason: () => string } | undefined>()
  const blocked = $derived(servers?.blockReason() ?? '')
</script>

{#snippet headerActions()}
  <button
    type="button"
    class="panel-icon-btn"
    onclick={() => servers?.reload()}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip="Refresh servers and Tailscale"
    aria-label="Refresh servers and Tailscale"
  >
    <i class="fa-solid fa-rotate"></i>
  </button>
  <button
    type="button"
    class="btn-sm btn-primary hsv-new"
    aria-disabled={!!blocked}
    onclick={() => servers?.startCreate()}
    onmousedown={(e) => e.stopPropagation()}
    data-tooltip={blocked || 'Make a Horizon server'}
  >
    <i class="fa-solid fa-plus"></i>
    <span>New server</span>
  </button>
{/snippet}

<PanelHeader subtitle="Horizon" title="Servers" {onBack} extraActions={headerActions} />

<SubTabs strip="horizon-content" active="servers" onNavigate={(k) => onNavigate?.(k)} />

<div class="panel-body horizon-view">
  <HorizonServers bind:this={servers} />
</div>

<style>
  .btn-sm.hsv-new[aria-disabled='true'],
  .btn-sm.hsv-new[aria-disabled='true']:hover {
    background: var(--bg-inset);
    border: 1px solid var(--line);
    color: var(--text-dim);
    cursor: not-allowed;
  }
</style>
