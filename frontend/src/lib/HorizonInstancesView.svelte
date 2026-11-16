<script lang="ts">
  import { onMount, onDestroy } from 'svelte'
  import PanelHeader from './components/PanelHeader.svelte'
  import SubTabs from './components/SubTabs.svelte'
  import HorizonInstances from './horizon/HorizonInstances.svelte'
  import { routeHorizonDrops } from './horizon/dropRoute'
  import './horizon/horizon.css'

  /** Horizon's Instances panel: named instances with their own worlds, options and packs. */
  let {
    onBack,
    onNavigate,
    onToast = () => {},
  }: {
    onBack?: () => void
    onNavigate?: (view: string) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  let stopDrops: (() => void) | undefined
  let gone = false

  onMount(() => {
    // The Instances section takes the drops; anywhere else says where they go.
    routeHorizonDrops((paths) => {
      if (paths.length > 0) onToast('Drop an instance (.mrpack or a game folder .zip) onto the Instances section.', 'info')
    })
      .then((fn) => {
        if (gone) fn()
        else stopDrops = fn
      })
      .catch((e) => onToast(String(e), 'error'))
  })
  onDestroy(() => {
    gone = true
    stopDrops?.()
  })
</script>

<PanelHeader subtitle="Horizon" title="Instances" {onBack} />

<SubTabs strip="horizon-play" active="instances" onNavigate={(k) => onNavigate?.(k)} />

<div class="horizon-view horizon-instances-view">
  <HorizonInstances {onToast} />
</div>
