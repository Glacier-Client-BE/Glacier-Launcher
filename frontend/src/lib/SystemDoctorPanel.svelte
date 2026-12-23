<script lang="ts">
  // System doctor: checks what Minecraft and the launcher need on this PC.
  // Every repair goes through an explicit confirm step that shows exactly what
  // will change. Nothing runs from a single click on the repair button.
  import { invoke } from '@tauri-apps/api/core'

  type CheckStatus = 'ok' | 'warn' | 'fix_available'
  type FixPlan = { description: string; action: unknown; needs_elevation: boolean }
  type CheckResult = { id: string; title: string; status: CheckStatus; detail: string; fix: FixPlan | null }

  let {
    reason = null,
    onDismiss,
  }: {
    reason?: string | null
    onDismiss?: () => void
  } = $props()

  let results = $state<CheckResult[]>([])
  let loading = $state(false)
  let error = $state<string | null>(null)
  let pendingId = $state<string | null>(null)
  let busyId = $state<string | null>(null)
  let message = $state<string | null>(null)

  const problemCount = $derived(results.filter((r) => r.status !== 'ok').length)

  async function runChecks() {
    loading = true
    error = null
    try {
      results = await invoke<CheckResult[]>('run_system_doctor')
    } catch (e) {
      error = String(e)
    } finally {
      loading = false
    }
  }

  async function applyFix(check: CheckResult) {
    busyId = check.id
    message = null
    try {
      message = await invoke<string>('apply_system_fix', { check: check.id })
    } catch (e) {
      message = `Repair failed: ${String(e)}`
    } finally {
      busyId = null
      pendingId = null
    }
    await runChecks()
  }

  $effect(() => {
    void runChecks()
  })
</script>

<section class="system-doctor" aria-label="System check">
  <header class="system-doctor-header">
    <span class="system-doctor-title">
      <i class="fa-solid fa-stethoscope"></i> System check
      {#if results.length && !loading}
        <span class="system-doctor-count">{problemCount === 0 ? 'All good' : `${problemCount} to fix`}</span>
      {/if}
    </span>
    <span class="system-doctor-actions">
      <button type="button" class="system-doctor-btn" onclick={runChecks} disabled={loading}>
        <i class="fa-solid fa-rotate"></i> Check again
      </button>
      {#if onDismiss}
        <button type="button" class="system-doctor-btn" onclick={onDismiss} aria-label="Close system check">
          <i class="fa-solid fa-xmark"></i>
        </button>
      {/if}
    </span>
  </header>

  {#if reason}
    <p class="system-doctor-reason">The launch failed: {reason}</p>
  {/if}

  {#if loading && !results.length}
    <p class="system-doctor-note">Checking this PC…</p>
  {:else if error}
    <p class="system-doctor-note system-doctor-error">Could not run the check: {error}</p>
  {/if}

  <ul class="system-doctor-list">
    {#each results as r (r.id)}
      <li class="system-doctor-row system-doctor-{r.status}">
        <span class="system-doctor-icon" aria-hidden="true">
          {#if r.status === 'ok'}
            <i class="fa-solid fa-circle-check"></i>
          {:else if r.status === 'warn'}
            <i class="fa-solid fa-triangle-exclamation"></i>
          {:else}
            <i class="fa-solid fa-wrench"></i>
          {/if}
        </span>
        <div class="system-doctor-body">
          <div class="system-doctor-name">{r.title}</div>
          <div class="system-doctor-detail">{r.detail}</div>
          {#if pendingId === r.id && r.fix}
            <div class="system-doctor-confirm" role="alertdialog" aria-label="Confirm repair">
              <p><strong>This will change your PC:</strong> {r.fix.description}</p>
              {#if r.fix.needs_elevation}
                <p class="system-doctor-note">Windows will ask for administrator approval.</p>
              {/if}
              <div class="system-doctor-actions">
                <button
                  type="button"
                  class="system-doctor-btn system-doctor-btn-primary"
                  onclick={() => applyFix(r)}
                  disabled={busyId !== null}
                >
                  {busyId === r.id ? 'Working…' : 'Confirm repair'}
                </button>
                <button type="button" class="system-doctor-btn" onclick={() => (pendingId = null)} disabled={busyId !== null}>
                  Cancel
                </button>
              </div>
            </div>
          {:else if r.fix}
            <button type="button" class="system-doctor-btn" onclick={() => (pendingId = r.id)} disabled={busyId !== null}>
              <i class="fa-solid fa-wrench"></i> Repair…
            </button>
          {/if}
        </div>
      </li>
    {/each}
  </ul>

  {#if message}
    <p class="system-doctor-note" role="status">{message}</p>
  {/if}
</section>

<style>
  .system-doctor {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    border-radius: 12px;
    background: var(--surface-2, rgba(255, 255, 255, 0.04));
    border: 1px solid var(--border, rgba(255, 255, 255, 0.08));
  }
  .system-doctor-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .system-doctor-title {
    font-weight: 600;
    display: inline-flex;
    gap: 8px;
    align-items: center;
  }
  .system-doctor-count {
    font-weight: 400;
    opacity: 0.7;
    font-size: 0.85em;
  }
  .system-doctor-actions {
    display: inline-flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .system-doctor-btn {
    border: 1px solid var(--border, rgba(255, 255, 255, 0.12));
    background: transparent;
    color: inherit;
    border-radius: 8px;
    padding: 4px 10px;
    cursor: pointer;
    font-size: 0.85em;
  }
  .system-doctor-btn-primary {
    background: var(--accent, #4f8cff);
    border-color: transparent;
    color: #fff;
  }
  .system-doctor-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .system-doctor-reason,
  .system-doctor-note {
    margin: 0;
    font-size: 0.85em;
    opacity: 0.85;
  }
  .system-doctor-error {
    color: var(--danger, #ff6b6b);
  }
  .system-doctor-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .system-doctor-row {
    display: flex;
    gap: 10px;
    align-items: flex-start;
  }
  .system-doctor-icon {
    width: 1.4em;
    text-align: center;
    padding-top: 2px;
  }
  .system-doctor-ok .system-doctor-icon {
    color: var(--success, #4ade80);
  }
  .system-doctor-warn .system-doctor-icon {
    color: var(--warn, #facc15);
  }
  .system-doctor-fix_available .system-doctor-icon {
    color: var(--accent, #4f8cff);
  }
  .system-doctor-body {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .system-doctor-name {
    font-weight: 500;
  }
  .system-doctor-detail {
    font-size: 0.85em;
    opacity: 0.75;
    overflow-wrap: anywhere;
  }
  .system-doctor-confirm {
    margin-top: 4px;
    padding: 10px;
    border-radius: 8px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.12));
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 0.9em;
  }
  .system-doctor-confirm p {
    margin: 0;
  }
</style>
