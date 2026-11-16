<script lang="ts">
  /**
   * Settings > Horizon: Horizon's look and desktop shortcut, shown as a
   * category of the launcher's own Settings. The shortcut plays the
   * instance picked in Horizon's Instances panel.
   */
  import { onMount } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import HorizonAppearance from './HorizonAppearance.svelte'
  import { horizonSelection } from './selection.svelte'
  import { toast } from '../ui/toastBus'

  let instances = $state<{ id: string; name: string }[]>([])
  const selectedInstance = $derived(
    instances.find((i) => i.id === (horizonSelection.id || 'horizon')) ?? instances[0] ?? null,
  )

  onMount(async () => {
    try {
      const res = await invoke<{ instances: { id: string; name: string }[] }>('horizon_instances_list', { args: {} })
      instances = res.instances
    } catch {
      instances = []
    }
  })
</script>

<div class="hz-wrap">
  <header class="hz-head">
    <span class="hz-logo"><img src="/images/clients/horizon.svg" alt="" width="24" height="24" /></span>
    <div class="hz-titles">
      <h1 class="hz-title">Horizon</h1>
      <span class="hz-sub">Look and desktop shortcut for the Horizon edition</span>
    </div>
  </header>
  <HorizonAppearance instance={selectedInstance} onToast={(m, k) => toast(m, k ?? 'info')} />
</div>

<style>
  .hz-wrap {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .hz-head {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .hz-logo {
    width: 40px;
    height: 40px;
    flex: none;
    border-radius: 12px;
    background: var(--bg-raised);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .hz-logo img {
    width: 24px;
    height: 24px;
  }
  .hz-titles {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .hz-title {
    margin: 0;
    font-size: 18px;
    font-weight: 600;
    color: var(--text);
  }
  .hz-sub {
    color: var(--text-dim);
    font-size: 12px;
  }
</style>
