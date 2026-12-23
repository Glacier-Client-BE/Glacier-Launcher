<script lang="ts">
  // System check (board Doctor21): what Minecraft and the launcher need on this
  // PC. A repair always shows what it changes first; nothing runs from one click.
  import { onMount } from 'svelte'
  import { invoke } from '@tauri-apps/api/core'
  import PanelHeader from './components/PanelHeader.svelte'
  import { formatRelativeTime } from './format'
  import { runSystemCheck, systemCheck, type CheckResult } from './systemCheck.svelte'

  type Snapshot = { cpu_name: string; gpus: { name: string }[]; total_ram_bytes: number }

  let {
    reason = null,
    onBack,
    onClearReason,
    onNavigate,
    onToast,
  }: {
    /** Why the last launch failed, when the user comes from that message. */
    reason?: string | null
    onBack?: () => void
    onClearReason?: () => void
    onNavigate?: (view: string) => void
    onToast?: (message: string, kind?: string) => void
  } = $props()

  let openId = $state<string | null>(null)
  let busyId = $state<string | null>(null)
  let pc = $state<Snapshot | null>(null)
  let game = $state('')
  let windows = $state('')

  const attention = $derived(systemCheck.results.filter((r) => r.status !== 'ok'))
  const working = $derived(systemCheck.results.filter((r) => r.status === 'ok'))
  const repairs = $derived(attention.filter((r) => r.fix).length)
  const notes = $derived(attention.length - repairs)
  const headline = $derived(
    !attention.length
      ? 'This PC has everything Minecraft needs'
      : [repairs && `${repairs} ${repairs === 1 ? 'thing' : 'things'} to repair`, notes && `${notes} to look at`].filter(Boolean).join(', '),
  )
  const facts = $derived(
    [
      ['Windows', windows],
      ['Processor', pc?.cpu_name],
      ['Graphics', pc?.gpus.map((g) => g.name).join(', ')],
      ['Memory', pc ? `${Math.round(pc.total_ram_bytes / 1024 ** 3)} GB` : ''],
      ['Bedrock', game],
    ].filter((f): f is [string, string] => !!f[1]),
  )

  onMount(() => {
    void runSystemCheck()
    // The browser part knows the Windows generation; the backend only says "windows".
    const ua = (navigator as Navigator & { userAgentData?: { getHighEntropyValues(h: string[]): Promise<{ platformVersion?: string }> } }).userAgentData
    ua?.getHighEntropyValues(['platformVersion']).then((v) => (windows = parseInt(v.platformVersion ?? '0') >= 13 ? '11' : '10')).catch(() => {})
    invoke<Snapshot>('get_system_snapshot').then((s) => (pc = s)).catch(() => {})
    invoke<{ installed: boolean; display_version: string }>('installed_bedrock_version').then((v) => (game = v.installed ? v.display_version : 'Not installed')).catch(() => {})
  })

  async function repair(check: CheckResult) {
    busyId = check.id
    try {
      onToast?.(await invoke<string>('apply_system_fix', { check: check.id }), 'success')
    } catch (e) {
      onToast?.(`Repair failed: ${String(e)}`, 'error')
    } finally {
      busyId = null
      openId = null
    }
    await runSystemCheck()
  }

  async function copyReport() {
    const lines = [
      ...facts.map(([k, v]) => `${k}: ${v}`),
      ...systemCheck.results.map((r) => `${r.status === 'ok' ? 'OK' : 'PROBLEM'}  ${r.title}: ${r.detail}`),
    ]
    if (reason) lines.push(`Last launch: ${reason}`)
    const ok = await window.copyToClipboard?.(lines.join('\n'))
    onToast?.(ok ? 'Report copied' : "Couldn't copy the report", ok ? 'success' : 'error')
  }
</script>

{#snippet actions()}
  <button type="button" class="vcs-btn" onclick={runSystemCheck} disabled={systemCheck.running} onmousedown={(e) => e.stopPropagation()}>
    <i class="fa-solid fa-rotate"></i> {systemCheck.running ? 'Checking' : 'Check again'}
  </button>
{/snippet}
<PanelHeader title="System check" subtitle="What Minecraft needs on this PC" {onBack} extraActions={actions} />

<div class="panel-body sc-body">
  <div class="sc-main">
    {#if reason}
      <section class="sc-banner is-bad" role="status">
        <i class="fa-solid fa-circle-exclamation" aria-hidden="true"></i>
        <div><h2>The last launch failed</h2><p>{reason}</p></div>
        <button type="button" class="icon-btn" aria-label="Dismiss" data-tooltip="Dismiss" onclick={onClearReason}><i class="fa-solid fa-xmark"></i></button>
      </section>
    {/if}

    {#if systemCheck.error}
      <section class="sc-banner is-bad" role="status">
        <i class="fa-solid fa-circle-exclamation" aria-hidden="true"></i>
        <div><h2>The check could not run</h2><p>{systemCheck.error}</p></div>
      </section>
    {:else if systemCheck.results.length}
      <section class="sc-banner" class:is-warn={attention.length > 0} class:is-ok={attention.length === 0} aria-live="polite">
        <i class="fa-solid {attention.length ? 'fa-triangle-exclamation' : 'fa-circle-check'}" aria-hidden="true"></i>
        <div>
          <h2>{headline}</h2>
          <p>{working.length} of {systemCheck.results.length} checks are fine. {systemCheck.running ? 'Checking again now.' : `Checked ${formatRelativeTime(new Date(systemCheck.at).toISOString())}.`}</p>
        </div>
      </section>
    {:else}
      <section class="sc-banner"><i class="fa-solid fa-stethoscope" aria-hidden="true"></i><div><h2>Checking this PC</h2><p>This takes a few seconds.</p></div></section>
    {/if}

    {#if attention.length}
      <section class="sc-card">
        <h2>Needs attention <span>{attention.length}</span></h2>
        {#each attention as r (r.id)}
          <article class="sc-issue">
            <i class="fa-solid {r.fix ? 'fa-wrench' : 'fa-triangle-exclamation'}" aria-hidden="true"></i>
            <div class="sc-text">
              <strong>{r.title}</strong>
              <p>{r.detail}</p>
              {#if r.fix && openId === r.id}
                <div class="sc-confirm">
                  <p>{r.fix.description}{r.fix.needs_elevation ? ' Windows will ask for administrator approval.' : ''}</p>
                  <div class="sc-row">
                    <button type="button" class="btn btn-primary" disabled={busyId !== null} onclick={() => repair(r)}>{busyId === r.id ? 'Working…' : 'Continue'}</button>
                    <button type="button" class="btn btn-ghost" disabled={busyId !== null} onclick={() => (openId = null)}>Cancel</button>
                  </div>
                </div>
              {/if}
            </div>
            {#if r.fix && openId !== r.id}
              <button type="button" class="btn btn-secondary" disabled={busyId !== null} onclick={() => (openId = r.id)}>Repair</button>
            {/if}
          </article>
        {/each}
      </section>
    {/if}

    {#if working.length}
      <section class="sc-card">
        <h2>Working <span>{working.length}</span></h2>
        <ul>
          {#each working as r (r.id)}
            <li><i class="fa-solid fa-check" aria-hidden="true"></i><span>{r.title}</span><small>{r.detail}</small></li>
          {/each}
        </ul>
      </section>
    {/if}
  </div>

  <aside class="sc-side">
    <section class="sc-card">
      <h2>This PC</h2>
      <dl>
        {#each facts as [label, value] (label)}<dt>{label}</dt><dd>{value}</dd>{/each}
      </dl>
      <button type="button" class="btn btn-secondary" onclick={copyReport}><i class="fa-regular fa-copy"></i> Copy for support</button>
    </section>
    <section class="sc-card">
      <h2>Still not starting?</h2>
      <p>The logs show what the game said last.</p>
      <button type="button" class="btn btn-secondary" onclick={() => onNavigate?.('logs')}><i class="fa-solid fa-file-lines"></i> Open logs</button>
    </section>
  </aside>
</div>

<style>
  .sc-body {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
    align-items: start;
    gap: 16px;
    padding: 16px 24px 24px;
  }
  .sc-main, .sc-side { display: flex; flex-direction: column; gap: 16px; min-width: 0; }
  .sc-card, .sc-banner {
    padding: 16px;
    border: 1px solid var(--line-strong);
    border-radius: 16px;
    background: var(--bg-panel);
  }
  .sc-card { display: flex; flex-direction: column; gap: 12px; }
  .sc-card h2 { font-size: 14px; font-weight: 600; }
  .sc-card h2 span { margin-left: 4px; font-size: 12px; font-weight: 500; color: var(--text-dim); }
  .sc-card p, .sc-banner p { font-size: 13px; line-height: 1.5; color: var(--text-muted); overflow-wrap: anywhere; }
  .sc-banner { --tone: var(--text-dim); display: flex; align-items: center; gap: 16px; padding: 20px; }
  .sc-banner.is-warn { --tone: var(--orange); }
  .sc-banner.is-ok { --tone: var(--green); }
  .sc-banner.is-bad { --tone: var(--red); }
  .sc-banner.is-warn, .sc-banner.is-ok, .sc-banner.is-bad {
    border-color: color-mix(in srgb, var(--tone) 40%, transparent);
    background: color-mix(in srgb, var(--tone) 9%, var(--bg-panel));
  }
  .sc-banner > i { font-size: 24px; color: var(--tone); }
  .sc-banner > div { flex: 1; min-width: 0; }
  .sc-banner h2 { font-size: 18px; font-weight: 600; letter-spacing: -0.015em; }
  .sc-issue {
    display: flex;
    align-items: flex-start;
    gap: 14px;
    padding: 14px;
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    background: var(--bg-inset);
  }
  .sc-issue > i { margin-top: 3px; color: var(--warn-text); }
  .sc-text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .sc-text strong { font-size: 14px; font-weight: 600; }
  .sc-confirm { margin-top: 8px; padding: 12px; border-radius: 10px; background: var(--bg-raised); display: flex; flex-direction: column; gap: 10px; }
  .sc-row { display: flex; gap: 8px; }
  ul { list-style: none; }
  li { display: flex; align-items: center; gap: 12px; padding: 10px 0; border-top: 1px solid var(--line); font-size: 14px; }
  li i { color: var(--ok-text); }
  li span { flex: 1; min-width: 0; }
  li small { font-size: 13px; color: var(--text-dim); }
  dl { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 10px 16px; font-size: 13px; }
  dt { color: var(--text-dim); }
  dd { text-align: right; overflow-wrap: anywhere; }
  @media (max-width: 760px) { .sc-body { grid-template-columns: minmax(0, 1fr); } }
</style>
