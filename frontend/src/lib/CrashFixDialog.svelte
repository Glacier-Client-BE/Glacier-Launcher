<script lang="ts" module>
  export type CrashCause =
    | 'out_of_memory'
    | 'wrong_java'
    | 'wrong_game_version'
    | 'missing_mod'
    | 'mod_failed'
    | 'damaged_file'
    | 'graphics'
    | 'unknown'

  export type Diagnosis = {
    cause: CrashCause
    title: string
    message: string
    mod_file: string | null
    mod_name: string | null
    needs: string | null
    evidence: string
  }

  /** Passed back to the backend unchanged; `version` is opaque here. */
  export type FixAction =
    | { kind: 'install_mod'; file: string | null; project_id: string; version: unknown }
    | { kind: 'turn_mod_off'; file: string }
    | { kind: 'raise_memory'; max_mb: number }
    | { kind: 'auto_java' }
    | { kind: 'repair' }

  export type Fix = { label: string; detail: string; action: FixAction }

  export type CrashReport = {
    instance_id: string
    instance_name: string
    diagnosis: Diagnosis
    fixes: Fix[]
    log_path: string | null
    exit_code: number | null
  }

  /** Moves focus into a Modal, keeps Tab inside it and gives focus back after. */
  export function dialogFocus(node: HTMLElement) {
    const before = document.activeElement as HTMLElement | null
    const box = node.closest<HTMLElement>('.modal-box') ?? node
    queueMicrotask(() => (node.querySelector<HTMLElement>('[data-autofocus]') ?? box).focus())

    function trap(e: KeyboardEvent) {
      if (e.key !== 'Tab') return
      const items = [
        ...box.querySelectorAll<HTMLElement>('button, input, summary, [href], [tabindex]:not([tabindex="-1"])'),
      ].filter((el) => !el.matches(':disabled') && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== 'hidden')
      const first = items[0]
      const last = items[items.length - 1]
      const at = document.activeElement
      if (!first) {
        e.preventDefault()
        box.focus()
      } else if (e.shiftKey && (at === first || at === box || !box.contains(at))) {
        e.preventDefault()
        last.focus()
      } else if (!e.shiftKey && (at === last || !box.contains(at))) {
        e.preventDefault()
        first.focus()
      }
    }
    window.addEventListener('keydown', trap)
    return {
      destroy() {
        window.removeEventListener('keydown', trap)
        if (before?.isConnected) before.focus()
      },
    }
  }
</script>

<script lang="ts">
  import { untrack } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import Modal from './components/Modal.svelte'

  let {
    report,
    onClose,
    onLaunch,
    onRepair,
    onToast,
  }: {
    report: CrashReport | null
    onClose: () => void
    onLaunch: (instanceId: string) => void
    onRepair: (instanceId: string) => void
    onToast: (msg: string, kind: 'success' | 'error' | 'info') => void
  } = $props()

  /** Index into report.fixes; fixes.length is "Change nothing". */
  let choice = $state(0)
  let busy = $state(false)
  let error = $state('')
  let share = $state<'idle' | 'confirm' | 'sharing' | 'done'>('idle')
  let link = $state('')
  let copied = $state(false)
  // Answers for an earlier report are ignored.
  let generation = 0

  $effect(() => {
    void report
    untrack(() => {
      generation++
      choice = 0
      busy = false
      error = ''
      share = 'idle'
      link = ''
      copied = false
    })
  })

  const fix = $derived(report?.fixes[choice] ?? null)
  const changes = $derived(!!fix && fix.action.kind !== 'repair')

  function close() {
    if (!busy) onClose()
  }

  async function main() {
    if (!report || busy) return
    const id = report.instance_id
    const chosen = fix
    if (!chosen) {
      onClose()
      return
    }
    if (chosen.action.kind === 'repair') {
      onClose()
      onRepair(id)
      return
    }
    const mine = generation
    busy = true
    error = ''
    try {
      const message = await invoke<string>('apply_crash_fix', { instanceId: id, action: chosen.action })
      onToast(message, 'success')
      if (mine !== generation) return
      busy = false
      onClose()
      onLaunch(id)
    } catch (e) {
      if (mine !== generation) return
      busy = false
      error = String(e)
    }
  }

  async function copyLink() {
    try {
      await navigator.clipboard.writeText(link)
      copied = true
    } catch {
      copied = false
    }
  }

  async function shareLog() {
    const path = report?.log_path
    if (!path) return
    const mine = generation
    share = 'sharing'
    error = ''
    try {
      const content = await invoke<string>('read_log', { path })
      if (mine !== generation) return
      const url = await invoke<string>('share_log', { content })
      if (mine !== generation) return
      link = url
      share = 'done'
      await copyLink()
    } catch (e) {
      if (mine !== generation) return
      share = 'idle'
      error = `Couldn't share the log: ${e}`
    }
  }

  /** The Share button is disabled meanwhile, so focus moves to the question. */
  function focusNow(node: HTMLElement) {
    node.focus()
  }

  async function openLog() {
    const path = report?.log_path
    if (!path) return
    error = ''
    try {
      await invoke('open_path', { path })
    } catch (e) {
      error = `Couldn't open the log: ${e}`
    }
  }
</script>

<Modal
  open={report !== null}
  title={report?.diagnosis.title ?? ''}
  class={busy ? 'gl-dlg gl-locked' : 'gl-dlg'}
  closeOnBackdrop={!busy}
  onClose={close}
>
  {#if report}
    <div class="wrap" use:dialogFocus aria-busy={busy}>
      <div class="scroll">
        <p class="message">{report.diagnosis.message}</p>

        {#if report.fixes.length > 0}
          <div class="choices" role="radiogroup" aria-label="What to do">
            {#each report.fixes as f, i (i)}
              <label class="choice" class:selected={choice === i}>
                <input type="radio" name="gl-crash-fix" value={i} bind:group={choice} disabled={busy} data-autofocus={i === 0 ? '' : undefined} />
                <span class="text">
                  <span class="label">{f.label}</span>
                  <span class="detail">{f.detail}</span>
                </span>
                {#if i === 0}<span class="badge">Recommended</span>{/if}
              </label>
            {/each}
            <label class="choice" class:selected={choice === report.fixes.length}>
              <input type="radio" name="gl-crash-fix" value={report.fixes.length} bind:group={choice} disabled={busy} />
              <span class="text">
                <span class="label">Change nothing</span>
                <span class="detail">Only read the log</span>
              </span>
            </label>
          </div>
        {/if}

        {#if changes}
          <p class="undo">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 14L4 9l5-5M4 9h11a5 5 0 0 1 0 10h-3" /></svg>
            The old file is kept. You can undo this from the instance page.
          </p>
        {/if}

        {#if report.diagnosis.evidence}
          <details>
            <summary>What the game said</summary>
            <pre>{report.diagnosis.evidence}</pre>
          </details>
        {/if}
      </div>

      {#if share === 'confirm' || share === 'sharing'}
        <div class="panel" role="group" aria-label="Share the log" tabindex="-1" use:focusNow>
          <p>This uploads the log to mclo.gs, a public website. Anyone with the link can read it.</p>
          <div class="panel-actions">
            <button type="button" class="btn btn-ghost" disabled={share === 'sharing'} onclick={() => (share = 'idle')}>Cancel</button>
            <button type="button" class="btn btn-secondary" disabled={share === 'sharing'} onclick={shareLog}>
              {share === 'sharing' ? 'Uploading...' : 'Upload and copy link'}
            </button>
          </div>
        </div>
      {:else if share === 'done'}
        <div class="panel" role="status">
          <p>{copied ? 'Link copied.' : 'The log is uploaded. Copy the link:'}</p>
          <input class="link" readonly value={link} aria-label="Link to the log" onfocus={(e) => e.currentTarget.select()} />
          <div class="panel-actions">
            <button type="button" class="btn btn-secondary" onclick={copyLink}>Copy link</button>
          </div>
        </div>
      {/if}

      {#if error}<p class="error" role="alert">{error}</p>{/if}

      <div class="dlg-foot">
        {#if report.log_path}
          <button type="button" class="btn btn-ghost" disabled={share !== 'idle'} onclick={() => (share = 'confirm')}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 4h14M12 20V9M7 13l5-5 5 5" /></svg>
            Share log
          </button>
          <button type="button" class="btn btn-ghost" onclick={openLog}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 3h14v18H5zM9 8h6M9 12h6M9 16h4" /></svg>
            Open log
          </button>
        {/if}
        <button type="button" class="btn btn-primary main" disabled={busy} onclick={main} data-autofocus={report.fixes.length === 0 ? '' : undefined}>
          {#if busy}
            Fixing...
          {:else if !fix}
            Close
          {:else if fix.action.kind === 'repair'}
            Check files
          {:else}
            <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M8 5l11 7-11 7z" /></svg>
            Fix and launch
          {/if}
        </button>
      </div>
    </div>
  {/if}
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
  }
  .scroll {
    overflow-y: auto;
    /* Room for focus rings inside the scroll box. */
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
  .choices {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .choice {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 14px;
    border-radius: 12px;
    background: var(--bg-inset);
    border: 1px solid var(--line);
    cursor: pointer;
  }
  .choice.selected {
    background: var(--accent-bg);
    border-color: var(--accent);
  }
  .choice input {
    margin: 2px 0 0;
    accent-color: var(--accent);
    flex: none;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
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
  .badge {
    flex: none;
    font-size: 12px;
    font-weight: 600;
    color: var(--accent-text);
  }
  .undo {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .undo svg {
    flex: none;
  }
  details,
  .panel {
    border-radius: 10px;
    background: var(--bg-inset);
    padding: 12px 14px;
  }
  summary {
    cursor: pointer;
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }
  pre {
    margin: 8px 0 0;
    max-height: 140px;
    overflow: auto;
    font-family: Consolas, 'Cascadia Mono', monospace;
    font-size: 12px;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--text-muted);
    user-select: text;
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .panel-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    flex-wrap: wrap;
  }
  .link {
    width: 100%;
    box-sizing: border-box;
    height: 36px;
    padding: 0 12px;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: var(--bg-panel);
    color: var(--text);
    font: 13px var(--font-body);
  }
  .error {
    color: var(--red);
  }
  .dlg-foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .dlg-foot .main {
    margin-left: auto;
  }
</style>
