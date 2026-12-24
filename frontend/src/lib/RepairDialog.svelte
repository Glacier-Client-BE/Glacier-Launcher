<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { listen } from '@tauri-apps/api/event'
  import Modal from './components/Modal.svelte'
  import { dialogFocus } from './CrashFixDialog.svelte'

  type Part = {
    id: string
    label: string
    detail: string
    state: 'fine' | 'damaged' | 'not_checked'
    damaged: number
  }
  type RepairReport = {
    instance_name: string
    parts: Part[]
    damaged: number
    download_bytes: number
    reinstall_loader: boolean
    not_installed: boolean
  }
  type Progress = { instance_id: string; stage: 'check' | 'download'; done: number; total: number }

  let {
    instanceId,
    onClose,
    onReinstallLoader,
    onToast,
  }: {
    instanceId: string | null
    onClose: () => void
    onReinstallLoader: (instanceId: string) => void
    onToast: (msg: string, kind: 'success' | 'error' | 'info') => void
  } = $props()

  let report = $state<RepairReport | null>(null)
  let working = $state<'check' | 'repair' | null>(null)
  let progress = $state<Progress | null>(null)
  let error = $state('')
  let body = $state<HTMLElement>()
  // A late answer for a closed or replaced dialog is ignored.
  let generation = 0

  async function run(id: string, command: 'check_game_files' | 'repair_game_files') {
    const mine = generation
    const repairing = command === 'repair_game_files'
    working = repairing ? 'repair' : 'check'
    progress = null
    error = ''
    // The pressed button goes away, so keep focus inside.
    if (repairing) tick().then(() => body?.focus())
    try {
      const result = await invoke<RepairReport>(command, { instanceId: id })
      if (mine !== generation) return
      report = result
      if (repairing) {
        const left = result.damaged
        onToast(left === 0 ? 'The game files are complete' : `${count(left)} still damaged`, left === 0 ? 'success' : 'info')
      }
    } catch (e) {
      if (mine !== generation) return
      error = String(e)
    }
    working = null
  }

  $effect(() => {
    const id = instanceId
    if (!id) return
    let gone = false
    let stop: (() => void) | undefined
    untrack(() => {
      generation++
      report = null
      working = 'check'
      progress = null
      error = ''
      Promise.all([
        listen<Progress>('repair-progress', (e) => {
          if (e.payload.instance_id === id) progress = e.payload
        }),
        // A version that was never downloaded reports like any install.
        listen<{ percent: number }>('java-install-progress', (e) => {
          if (working === 'repair') progress = { instance_id: id, stage: 'download', done: e.payload.percent, total: 100 }
        }),
      ])
        .catch(() => [])
        .then((all) => {
          if (gone) {
            for (const un of all) un()
            return
          }
          stop = () => all.forEach((un) => un())
          run(id, 'check_game_files')
        })
    })
    return () => {
      gone = true
      generation++
      stop?.()
    }
  })

  function count(n: number): string {
    return n === 1 ? '1 file is' : `${n} files are`
  }

  function size(bytes: number): string {
    if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(1)} GB`
    if (bytes >= 1024 ** 2) return `${(bytes / 1024 ** 2).toFixed(1)} MB`
    return `${Math.max(1, Math.round(bytes / 1024))} KB`
  }

  const unchecked = $derived(!!report?.parts.some((p) => p.state === 'not_checked'))
  const title = $derived.by(() => {
    if (working === 'repair') return 'Repairing game files'
    if (working === 'check') return 'Checking game files'
    if (!report) return "Couldn't check the files"
    if (report.not_installed) return 'Not downloaded yet'
    if (report.damaged > 0) return `${count(report.damaged)} damaged`
    return unchecked ? 'No damaged files found' : 'All files are fine'
  })
  const pct = $derived(progress && progress.total > 0 ? Math.min(100, Math.round((progress.done / progress.total) * 100)) : null)
  const stageText = $derived(
    progress?.stage === 'download' ? 'Downloading files' : working === 'repair' && !progress ? 'Starting the repair' : 'Checking files',
  )

  // Only the loader's installer can make these, so a repair would change nothing.
  const repairable = $derived(
    !!report && report.damaged > 0 && !(report.reinstall_loader && report.parts.every((p) => p.id === 'loader' || p.damaged === 0)),
  )

  function close() {
    if (working !== 'repair') onClose()
  }

  function reinstall() {
    const id = instanceId
    if (!id) return
    onClose()
    onReinstallLoader(id)
  }
</script>

<Modal
  open={instanceId !== null}
  {title}
  class={working === 'repair' ? 'gl-dlg gl-locked' : 'gl-dlg'}
  closeOnBackdrop={working !== 'repair'}
  onClose={close}
>
  <div class="wrap" bind:this={body} tabindex="-1" use:dialogFocus aria-busy={working !== null}>
    <div class="scroll">
      {#if working}
        <div class="progress">
          <div class="progress-text">
            <span>{stageText}</span>
            {#if pct !== null}<span>{pct}%</span>{/if}
          </div>
          <div
            class="bar"
            role="progressbar"
            aria-label={stageText}
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow={pct ?? undefined}
          >
            <div class="fill" style:transform="scaleX({(pct ?? 0) / 100})"></div>
          </div>
          {#if working === 'repair'}<p>Keep this open until it is done.</p>{/if}
        </div>
      {:else if report}
        <p>
          {#if report.not_installed}
            {report.instance_name} gets its game files when you play it, or now.
          {:else}
            {report.instance_name} was checked against the official file list.
          {/if}
          {#if report.download_bytes > 0}Repairing downloads {size(report.download_bytes)}.{/if}
        </p>
        <ul>
          {#each report.parts as part (part.id)}
            <li>
              <svg class={part.state} width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                {#if part.state === 'fine'}
                  <path d="M5 12l5 5 9-10" />
                {:else if part.state === 'damaged'}
                  <path d="M12 4l9 16H3zM12 10v4M12 17v.01" />
                {:else}
                  <path d="M6 12h12" />
                {/if}
              </svg>
              <span class="text">
                <span class="label">{part.label}</span>
                <span class="detail">{part.detail}</span>
              </span>
              <span class="status {part.state}">
                {part.state === 'fine' ? 'Fine' : part.state === 'damaged' ? (report.not_installed ? 'Missing' : `${part.damaged} damaged`) : 'Not checked'}
              </span>
            </li>
          {/each}
        </ul>
        {#if report.reinstall_loader}
          <div class="panel">
            <p>Some mod loader files can't be downloaded. The mod loader has to be installed again.</p>
            <button type="button" class="btn {repairable ? 'btn-secondary' : 'btn-primary'}" onclick={reinstall}>Reinstall mod loader</button>
          </div>
        {/if}
        <p class="note">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 3v6c0 5-3.500 7.500-8 9-4.500-1.500-8-4-8-9V6zM8.500 12l2.500 2.500 4.500-5" /></svg>
          Worlds, mods, packs and settings are not touched.
        </p>
      {/if}
    </div>

    {#if error}<p class="error" role="alert">{error}</p>{/if}

    {#if working !== 'repair'}
      <div class="dlg-foot">
        <button type="button" class="btn btn-ghost" onclick={close} data-autofocus>Close</button>
        {#if !working && !report && instanceId}
          <button type="button" class="btn btn-primary" onclick={() => instanceId && run(instanceId, 'check_game_files')}>Try again</button>
        {:else if !working && report && repairable}
          <button type="button" class="btn btn-primary" onclick={() => instanceId && run(instanceId, 'repair_game_files')}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14.500 6a4 4 0 0 0-5 5L4 16.500 7.500 20l5.500-5.500a4 4 0 0 0 5-5L15.500 12 12 8.500z" /></svg>
            {report.not_installed ? 'Download now' : `Repair ${report.damaged} ${report.damaged === 1 ? 'file' : 'files'}`}
          </button>
        {/if}
      </div>
    {/if}
  </div>
</Modal>

<style>
  :global(.modal-box.gl-dlg) {
    width: 560px;
    max-height: calc(100% - 32px);
  }
  :global(.modal-box.gl-dlg .modal-body) {
    min-height: 0;
  }
  :global(.modal-box.gl-locked .modal-close-btn) {
    visibility: hidden;
  }
  .wrap,
  .scroll {
    display: flex;
    flex-direction: column;
    min-height: 0;
    gap: 12px;
  }
  .wrap {
    gap: 16px;
    outline: none;
  }
  .scroll {
    overflow-y: auto;
    padding: 2px;
    margin: -2px;
  }
  .scroll > :global(*) {
    flex: none;
  }
  p {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
    border-top: 1px solid var(--line);
  }
  li svg {
    flex: none;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-wrap: anywhere;
  }
  .label {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .detail {
    font-size: 12px;
    color: var(--text-muted);
  }
  .status {
    flex: none;
    font-size: 13px;
  }
  .fine {
    color: var(--ok-text);
  }
  .damaged {
    color: var(--warn-text);
  }
  .not_checked {
    color: var(--text-dim);
  }
  .note,
  .panel {
    border-radius: 10px;
    background: var(--bg-inset);
    padding: 12px 14px;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .note svg {
    flex: none;
  }
  .panel {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }
  .progress {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .progress-text {
    display: flex;
    justify-content: space-between;
    font-size: 13px;
    color: var(--text-muted);
  }
  .bar {
    height: 8px;
    border-radius: 999px;
    background: var(--bg-inset);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform 0.2s linear;
  }
  .error {
    color: var(--red);
  }
  .dlg-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
