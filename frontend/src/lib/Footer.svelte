<script module lang="ts">
  // Outside the component: the footer is rebuilt on every visit to Home, and
  // this is meant to happen once per launch.
  let discordRefreshed = false
</script>

<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { invoke } from '@tauri-apps/api/core'
  import { listen } from '@tauri-apps/api/event'
  import { onDestroy } from 'svelte'
  import type { LauncherSettings } from './settings'
  import { portal } from './portal'
  import Modal from './components/Modal.svelte'
  import { gameState } from './games/state.svelte'

  let {
    settings,
    onChange,
    onOpenMcVersions,
    onOpenProfile,
  }: {
    settings: LauncherSettings
    onChange: (next: LauncherSettings) => void
    onOpenMcVersions?: () => void
    onOpenProfile?: () => void
  } = $props()

  const CLIENT_ICONS: Record<string, string> = {
    'Custom DLL': 'fa-solid fa-file-code',
  }

  const CLIENT_IMAGES: Record<string, string> = {
    'Flarial Client': '/images/clients/flarial.svg',
    'OderSo Client': '/images/clients/oderso.png',
    'Latite Client': '/images/clients/latite.png',
    'LeviLamina Client': '/images/clients/levi-lamina.svg',
    'LeviLamina': '/images/clients/levi-lamina.svg',
    Vanilla: '/images/mc-logo.png',
  }

  /// Small inline notice (failed stop / RPC toggle / version lookup). The
  /// footer has no toast host of its own, so this is the local equivalent.
  const NOTICE_MS = 5000
  let notice = $state('')
  let noticeTimer: ReturnType<typeof setTimeout> | undefined

  function showNotice(message: string) {
    notice = message
    if (noticeTimer) clearTimeout(noticeTimer)
    noticeTimer = setTimeout(() => {
      notice = ''
      noticeTimer = undefined
    }, NOTICE_MS)
  }

  function errorText(err: unknown): string {
    if (typeof err === 'string') return err
    if (err instanceof Error) return err.message
    return String(err)
  }

  /// Installed Bedrock build for the `.footer-mc-version` chip.
  type InstalledBedrockVersion = { installed: boolean; display_version: string; is_preview: boolean }
  /** null until the first answer: "not installed" must never be a guess. */
  let mcVersion = $state<InstalledBedrockVersion | null>(null)
  const mcLabel = $derived(
    !mcVersion ? '…' : mcVersion.installed ? `${mcVersion.is_preview ? 'Preview ' : ''}${mcVersion.display_version}` : t('x.notInstalled'),
  )

  async function loadMcVersion() {
    try {
      mcVersion = await invoke<InstalledBedrockVersion>('installed_bedrock_version')
    } catch (err) {
      mcVersion = null
      showNotice(`Could not read Minecraft version: ${errorText(err)}`)
    }
  }
  loadMcVersion()

  /// Port of `GetFooterVersionLabel` (Home.razor.cs).
  function footerVersionLabel(): string {
    const client = settings?.SelectedClient
    if (client === 'Flarial Client') return 'Flarial Client'
    if (client === 'OderSo Client') return 'OderSo Client'
    if (client === 'LeviLamina Client') return 'LeviLamina Client'
    if (client === 'Vanilla') return 'Vanilla'
    if (client === 'Custom DLL') {
      const path = settings?.CustomDllPath ?? ''
      if (!path) return 'Custom DLL'
      const base = path.split(/[\\/]/).pop() ?? path
      return base.replace(/\.[^.]+$/, '')
    }
    return settings?.LastUsedVersion ? settings.LastUsedVersion : 'Latite Client'
  }

  const clientLabel = $derived(footerVersionLabel())
  const clientImage = $derived(CLIENT_IMAGES[clientLabel])
  const clientIconClass = $derived(CLIENT_ICONS[clientLabel])

  // Failed image URLs are remembered per URL, so a new account/skin URL gets a
  // fresh attempt while a broken one falls back to the default.
  const DEFAULT_AVATAR = '/favicon.svg'
  let failedClientImage = $state('')
  let failedHoverPicture = $state('')
  const shownClientImage = $derived(clientImage && clientImage !== failedClientImage ? clientImage : '')

  const xboxSignedIn = $derived(!!settings.XboxGamertag)
  const discordSignedIn = $derived(settings.DiscordLoggedIn)

  const effectiveProfile = $derived.by(() => {
    switch (settings.ProfileDisplayMode) {
      case 'xbox':
        return xboxSignedIn ? 'xbox' : 'none'
      case 'discord':
        return discordSignedIn ? 'discord' : 'none'
      default:
        if (xboxSignedIn) return 'xbox'
        if (discordSignedIn) return 'discord'
        return 'none'
    }
  })

  const footerName = $derived(
    effectiveProfile === 'xbox'
      ? settings.XboxGamertag
      : effectiveProfile === 'discord'
        ? settings.DiscordUsername
        : settings.Username || 'Not signed in',
  )
  const footerHandle = $derived(
    effectiveProfile === 'xbox' ? 'Xbox Live' : effectiveProfile === 'discord' ? 'Discord' : settings.UserHandle,
  )
  const footerAvatarClass = $derived(
    effectiveProfile === 'xbox' ? 'xbox-connected' : effectiveProfile === 'discord' ? 'discord-connected' : '',
  )

  const avatarSrc = $derived.by(() => {
    // Xbox/Discord take priority over the Minecraft skin head on both
    // editions - a Java install can still have Xbox connected (used for
    // Bedrock features / cross-play), and previously this branch short-
    // circuited straight to the skin head for any Java install with a
    // JavaUuid, so a connected Xbox account's gamerpic never showed there.
    if (effectiveProfile === 'xbox' && settings.XboxGamerPictureUrl) return settings.XboxGamerPictureUrl
    if (effectiveProfile === 'discord' && settings.DiscordAvatar) return settings.DiscordAvatar
    if (settings.Edition === 'java' && settings.JavaUuid) {
      const ticks = settings.SkinChangedTicks
      const uuid = settings.JavaUuid.replace(/-/g, '')
      return `https://mc-heads.net/avatar/${uuid}${ticks > 0 ? `?v=${ticks}` : ''}`
    }
    return '/favicon.svg'
  })

  let failedAvatarSrc = $state('')
  const shownAvatarSrc = $derived(avatarSrc === failedAvatarSrc ? DEFAULT_AVATAR : avatarSrc)
  // The Java mc-heads sprite is a CSS background, which cannot report load
  // errors; it is used only while the URL is known to load.
  const useMcHeadSprite = $derived(
    settings.Edition === 'java' &&
      !!settings.JavaUuid &&
      effectiveProfile === 'none' &&
      shownAvatarSrc === avatarSrc,
  )

  $effect(() => {
    if (!useMcHeadSprite) return
    const url = avatarSrc
    const probe = new Image()
    probe.onerror = () => {
      failedAvatarSrc = url
    }
    probe.src = url
    return () => {
      probe.onerror = null
    }
  })

  const switchTooltip = $derived(
    settings.ProfileDisplayMode === 'xbox'
      ? 'Showing Xbox — click to switch to Discord'
      : settings.ProfileDisplayMode === 'discord'
        ? 'Showing Discord — click to switch to Auto'
        : 'Auto (prefers Xbox) — click to switch to Xbox',
  )

  function cycleProfileDisplay() {
    const next =
      settings.ProfileDisplayMode === 'auto'
        ? 'xbox'
        : settings.ProfileDisplayMode === 'xbox'
          ? 'discord'
          : 'auto'
    onChange({ ...settings, ProfileDisplayMode: next })
  }


  // Once per launch: renew the Discord token if it expired and pull the current
  // avatar/username, so the footer picture doesn't go stale after ~7 days.
  $effect(() => {
    if (discordRefreshed || !settings.DiscordLoggedIn) return
    discordRefreshed = true
    invoke<{ username: string; avatar: string } | null>('refresh_discord_profile')
      .then((p) => {
        if (p && (p.avatar !== settings.DiscordAvatar || p.username !== settings.DiscordUsername)) {
          onChange({ ...settings, DiscordAvatar: p.avatar, DiscordUsername: p.username })
        }
      })
      .catch((err) => showNotice(errorText(err)))
  })

  // The backend follows this setting by itself.
  function toggleDiscordRpc() {
    onChange({ ...settings, DiscordRichPresence: !settings.DiscordRichPresence })
  }

  // --- Phase 4: running Java instances badge -------------------------------
  // Polls `list_running_instances` (cheap — a `Vec` clone off a `Mutex`) on a
  // slow interval and additionally refreshes on `java-process-changed`, so
  // the badge updates immediately on launch/exit without needing a tight
  // poll loop (this targets a Celeron N5100 — see project perf notes).
  type RunningProcess = { instance_id: string; pid: number; started_at: number }
  let runningInstances = $state<RunningProcess[]>([])
  let showRunningDropdown = $state(false)
  let killingId = $state('')

  async function refreshRunning() {
    try {
      const list = await invoke<RunningProcess[]>('list_running_instances')
      runningInstances = list
      // Nothing left to show: close the dropdown so it does not reappear
      // unexpectedly the next time a process starts.
      if (list.length === 0) showRunningDropdown = false
    } catch {
      // Background refresh only: the next event or tick retries, and a
      // failed read must not replace the list with an error.
    }
  }

  function displayName(instanceId: string): string {
    if (instanceId.startsWith('game:')) return gameState.games.find((g) => g.id === instanceId.slice(5))?.name ?? instanceId.slice(5).replace(/-/g, ' ')
    return instanceId.startsWith('version:') ? instanceId.slice('version:'.length) : instanceId
  }

  async function stopInstance(instanceId: string) {
    // One kill at a time: a second click while one is in flight is ignored.
    if (killingId) return
    killingId = instanceId
    try {
      await invoke('kill_instance', { instanceId })
    } catch (err) {
      showNotice(`Could not stop ${displayName(instanceId)}: ${errorText(err)}`)
    } finally {
      killingId = ''
      await refreshRunning()
    }
  }

  let unlistenProcessChanged: (() => void) | undefined
  let runningPollHandle: ReturnType<typeof setInterval> | undefined
  let footerDestroyed = false

  // Close the running dropdown on an outside click or Escape.
  function onDocumentClick(e: MouseEvent) {
    if (!showRunningDropdown) return
    const target = e.target
    if (target instanceof Element && target.closest('.footer-running-badge-wrap')) return
    showRunningDropdown = false
  }
  function onDocumentKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') showRunningDropdown = false
  }
  // Catch up immediately when the window comes back (no new polling: the
  // interval below is unchanged and still rests while hidden).
  function onVisibilityChange() {
    if (!document.hidden) void refreshRunning()
  }
  document.addEventListener('click', onDocumentClick)
  document.addEventListener('keydown', onDocumentKeydown)
  document.addEventListener('visibilitychange', onVisibilityChange)

  refreshRunning()
  // Process start/stop already arrives as an event; this is only a slow
  // safety net, and it rests while the launcher is minimised or hidden.
  runningPollHandle = setInterval(() => {
    if (!document.hidden) void refreshRunning()
  }, 20000)
  listen('java-process-changed', () => refreshRunning())
    .then((un) => {
      // If the footer was torn down before the listener resolved, release it
      // immediately instead of leaking it.
      if (footerDestroyed) un()
      else unlistenProcessChanged = un
    })
    .catch(() => {
      // Outside the Tauri shell listen() rejects; the interval still covers it.
    })

  onDestroy(() => {
    footerDestroyed = true
    if (runningPollHandle) clearInterval(runningPollHandle)
    if (noticeTimer) clearTimeout(noticeTimer)
    document.removeEventListener('click', onDocumentClick)
    document.removeEventListener('keydown', onDocumentKeydown)
    document.removeEventListener('visibilitychange', onVisibilityChange)
    unlistenProcessChanged?.()
  })
</script>

<div class="footer" role="region" aria-label="Account and launcher status">
  {#if notice}
    <div class="footer-notice" role="status" aria-live="polite">{notice}</div>
  {/if}

  <div class="footer-profile-area" use:portal={'tb-account'}>
    <button type="button" class="profile-open" aria-label="Profile: {footerName}" data-tooltip="Open profile" onclick={() => onOpenProfile?.()} onmousedown={(e) => e.stopPropagation()}>
    <span class="avatar-wrap">
    {#if useMcHeadSprite}
      <span
        class="avatar avatar-mchead"
        role="img"
        aria-label={footerName}
        style="background-image:url('{avatarSrc}'), url('{avatarSrc}');"
      ></span>
    {:else if shownAvatarSrc === DEFAULT_AVATAR}
      <span class="avatar avatar-none" role="img" aria-label={footerName}>
        <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21a8 8 0 0 1 16 0"/></svg>
      </span>
    {:else}
      <img
        class="avatar {footerAvatarClass}"
        src={shownAvatarSrc}
        alt=""
        width="32"
        height="32"
        decoding="async"
        onerror={() => {
          if (shownAvatarSrc === avatarSrc) failedAvatarSrc = avatarSrc
        }}
      />
    {/if}
    {#if effectiveProfile !== 'none'}<span class="avatar-dot" aria-hidden="true"></span>{/if}
    </span>

    <div class="user-info">
      <span class="username" title={footerName}>{footerName}</span>
      <span class="user-handle" title={footerHandle}>{footerHandle}</span>
    </div>
    </button>

    <button
      type="button"
      class="profile-switch-btn"
      aria-label={switchTooltip}
      data-tooltip={switchTooltip}
      onclick={(e) => {
        e.stopPropagation()
        cycleProfileDisplay()
      }}
    >
      <i class="fa-solid fa-arrows-rotate"></i>
    </button>

    <button
      type="button"
      class="profile-switch-btn"
      class:rpc-active={settings.DiscordRichPresence}
      aria-pressed={settings.DiscordRichPresence}
      aria-label={settings.DiscordRichPresence ? 'Disable Discord RPC' : 'Enable Discord RPC'}
      data-tooltip={settings.DiscordRichPresence ? 'Disable Discord RPC' : 'Enable Discord RPC'}
      onclick={(e) => {
        e.stopPropagation()
        toggleDiscordRpc()
      }}
    >
      <i class="fa-brands fa-discord"></i>
    </button>

    {#if effectiveProfile === 'xbox' && xboxSignedIn}
      <div class="xbox-hover-card">
        <div class="xbox-hover-header">
          {#if settings.XboxGamerPictureUrl && failedHoverPicture !== settings.XboxGamerPictureUrl}
            <img
              class="xbox-hover-avatar"
              src={settings.XboxGamerPictureUrl}
              alt=""
              width="40"
              height="40"
              decoding="async"
              onerror={() => {
                failedHoverPicture = settings.XboxGamerPictureUrl ?? ''
              }}
            />
          {:else}
            <div class="xbox-hover-avatar xbox-hover-avatar-placeholder" aria-hidden="true"><i class="fa-solid fa-user"></i></div>
          {/if}
          <div class="xbox-hover-identity">
            <span class="xbox-hover-gamertag" title={settings.XboxGamertag}>{settings.XboxGamertag}</span>
            {#if settings.XboxAccountTier}
              <span class="xbox-hover-tier-badge">{settings.XboxAccountTier}</span>
            {/if}
          </div>
        </div>
        {#if settings.XboxBio}
          <p class="xbox-hover-bio">{settings.XboxBio}</p>
        {/if}
        <div class="xbox-hover-stats">
          <div class="xbox-hover-stat">
            <i class="fa-solid fa-trophy xbox-icon-gold"></i>
            <span class="xbox-hover-stat-val">{settings.XboxGamerscore || '0'}</span>
            <span class="xbox-hover-stat-lbl">Gamerscore</span>
          </div>
          <div class="xbox-hover-stat">
            <i class="fa-solid fa-id-badge xbox-icon-green"></i>
            <span class="xbox-hover-stat-val xbox-hover-xuid">{settings.XboxXuid || '—'}</span>
            <span class="xbox-hover-stat-lbl">XUID</span>
          </div>
        </div>
        <div class="xbox-hover-footer">
          <i class="fa-solid fa-gamepad xbox-icon-green"></i>
          <span>Xbox Live</span>
          <span class="xbox-hover-dot">•</span>
          <span>{t('x.clickToManage')}</span>
        </div>
      </div>
    {/if}
  </div>

  <div class="footer-right">
    {#if runningInstances.length > 0}
      <div class="footer-running-badge-wrap">
        <button
          type="button"
          class="footer-client-label footer-running-badge"
          aria-haspopup="true"
          aria-expanded={showRunningDropdown}
          aria-label="{runningInstances.length} running Java instances"
          onclick={(e) => {
            e.stopPropagation()
            showRunningDropdown = !showRunningDropdown
          }}
          data-tooltip={t('tt.runningJavaInstances')}
        >
          <i class="fa-solid fa-circle-play"></i>
          <span>{runningInstances.length} running</span>
        </button>
        {#if showRunningDropdown}
          <div class="footer-running-dropdown" role="group" aria-label="Running Java instances">
            {#each runningInstances as p (p.instance_id)}
              <div class="footer-running-row">
                <span class="footer-running-name" title={p.instance_id}>{displayName(p.instance_id)}</span>
                <span class="footer-running-pid">PID {p.pid}</span>
                <button
                  type="button"
                  class="btn-sm footer-running-stop"
                  aria-label="Stop {displayName(p.instance_id)}"
                  aria-busy={killingId === p.instance_id}
                  data-tooltip="Stop {displayName(p.instance_id)}"
                  disabled={killingId !== ''}
                  onclick={(e) => {
                    e.stopPropagation()
                    stopInstance(p.instance_id)
                  }}
                >
                  {#if killingId === p.instance_id}
                    <i class="fa-solid fa-spinner fa-spin"></i>
                  {:else}
                    <i class="fa-solid fa-stop"></i>
                  {/if}
                  Stop
                </button>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
    {#if settings.Edition !== 'horizon' && settings.Edition !== 'glacier'}
    <div class="fcl" role="presentation">
    <button
      type="button"
      class="footer-mc-version"
      class:footer-mc-version-missing={mcVersion?.installed === false}
      onclick={() => onOpenMcVersions?.()}
      onmousedown={(e) => e.stopPropagation()}
      aria-label={`Minecraft Bedrock ${mcLabel}, manage versions`}
      data-tooltip={mcVersion?.installed === false
        ? t('tt.minecraftBedrockNotDetectedClickInstall')
        : `Minecraft ${mcVersion?.is_preview ? 'Preview' : 'Bedrock'} — click to manage versions`}
    >
      <img class="chip-img" src="/images/mc-logo.png" alt="" width="14" height="14" decoding="async" />
      <span class="footer-mc-text" title={mcLabel}>{mcLabel}</span>
    </button>
    </div>
    {/if}
    <button
      type="button"
      class="footer-discord-chip"
      class:on={settings.DiscordRichPresence}
      aria-pressed={settings.DiscordRichPresence}
      data-tooltip={settings.DiscordRichPresence ? 'Discord status on, click to turn off' : 'Discord status off, click to turn on'}
      onclick={(e) => { e.stopPropagation(); toggleDiscordRpc() }}
      onmousedown={(e) => e.stopPropagation()}
    ><span class="fdc-dot" aria-hidden="true"></span>Discord</button>
  </div>
</div>

<style>
  .avatar-none { display: inline-flex; align-items: center; justify-content: center; background: var(--bg-raised); color: var(--text-dim); border-radius: 8px; }
  .footer-discord-chip {
    height: 40px; padding: 0 14px; display: inline-flex; align-items: center; gap: 8px;
    border-radius: 10px; background: var(--bg-panel); border: 1px solid var(--line-strong);
    color: var(--text-muted); font: 600 13px var(--font-body); cursor: pointer; flex: none;
  }
  .footer-discord-chip:hover:not(:disabled) { background: var(--bg-raised); color: var(--text); }
  .fdc-dot { width: 7px; height: 7px; border-radius: 999px; background: var(--text-dim); }
  .footer-discord-chip.on .fdc-dot { background: var(--green); }
  .fcl {
    position: relative;
    display: inline-flex;
    flex: 0 0 auto;
  }
  /* The client name never widens the row: long names end in an ellipsis. */
  .footer-right > .footer-client-label {
    flex: 0 1 auto;
    max-width: 130px;
    min-width: 0;
    overflow: hidden;
  }
  .fcl-btn {
    gap: 6px;
  }
  .fcl-btn i {
    font-size: 11px;
  }
  /* Opens above the footer, so it never sits under the window's bottom edge. */

  /* Footer rhythm: outer gutter and band tokens, compact 32px row. */
  .footer {
    gap: var(--panel-band);
    padding: 0 var(--panel-gutter) var(--panel-gutter);
    align-items: center;
    min-width: 0;
  }
  /* Both groups may shrink, so on a narrow window they share the row instead
     of overlapping; their text ellipsizes (see the rules below). */
  .footer-profile-area {
    min-width: 0;
    flex: 0 1 auto;
  }
  .footer-right {
    position: relative;
    gap: var(--panel-band);
    /* A fixed width, so the changelog card above and the row under it always line up. */
    width: min(310px, 100%);
    box-sizing: border-box;
    flex: 0 1 auto;
    max-width: 100%;
  }
  .user-info {
    min-width: 0;
    flex: 1;
  }
  .user-info > span {
    min-width: 0;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .username,
  .user-handle,
  .footer-mc-text,
  .footer-client-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
    max-width: min(180px, 100%);
  }
  .footer-mc-version,
  .footer-client-label {
    min-width: 0;
    max-width: 100%;
  }
  .footer-mc-version {
    font-family: inherit;
    line-height: 1.3;
    font-variant-numeric: tabular-nums;
  }
  .footer-running-badge {
    font-family: inherit;
    font-size: 12px;
    line-height: 1.3;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .footer-running-pid {
    font-variant-numeric: tabular-nums;
  }
  .username,
  .user-handle,
  .footer-mc-text,
  .footer-client-text {
    line-height: 1.3;
  }
  /* Secondary line goes first on narrow windows rather than overlapping. */
  @media (max-width: 639px) {
    .user-handle {
      display: none;
    }
  }
  .footer-notice {
    position: absolute;
    bottom: calc(100% + 8px);
    left: var(--panel-gutter);
    max-width: min(360px, calc(100% - 2 * var(--panel-gutter)));
    padding: 8px 12px;
    border-radius: var(--r-sm);
    border: 1px solid var(--border);
    background: var(--bg-panel);
    color: var(--danger-text);
    font-size: 12px;
    box-shadow: var(--shadow-md);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    line-height: 1.4;
    z-index: 60;
    transform-origin: bottom left;
    animation: footer-notice-in var(--dur-base, 180ms) var(--ease-out, cubic-bezier(0.23, 1, 0.32, 1)) both;
  }
  @keyframes footer-notice-in {
    from {
      opacity: 0;
      transform: translateY(4px) scale(0.95);
    }
  }
  .footer-profile-area {
    padding: var(--row-pad-y) var(--row-pad-x) var(--row-pad-y) 8px;
    box-shadow: none;
    cursor: default;
    transition: background-color var(--t);
  }
  .profile-open {
    display: flex;
    align-items: center;
    gap: inherit;
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .footer-profile-area:hover {
    box-shadow: none;
    background: var(--bg-item-hover);
  }
  .profile-switch-btn {
    transition: background-color var(--t), color var(--t), transform var(--dur-fast, 120ms) ease-out;
    margin-left: 0;
    min-width: 32px;
    min-height: 32px;
  }
  .profile-switch-btn:active:not(:disabled),
  .footer-mc-version:active,
  .footer-running-badge:active,
  .footer-running-stop:active:not(:disabled) {
    transform: scale(0.97);
  }
  .profile-switch-btn:hover {
    background: var(--bg-item-hover);
    border-color: var(--border);
    color: var(--text);
  }
  .profile-switch-btn.rpc-active {
    color: var(--accent);
  }
  .profile-switch-btn:disabled,
  .footer-running-stop:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .footer-mc-version,
  .footer-client-label {
    padding: 4px var(--row-pad-x);
    min-height: 32px;
    box-sizing: border-box;
    transition: background-color var(--t), border-color var(--t), transform var(--dur-fast, 120ms) ease-out;
  }
  .footer-mc-version:hover {
    background: var(--bg-item-hover);
    border-color: var(--border);
  }
  .footer-mc-version:focus-visible,
  .profile-switch-btn:focus-visible,
  .footer-running-badge:focus-visible,
  .footer-running-stop:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .footer-running-badge i {
    color: var(--ok-text);
  }
  .xbox-hover-gamertag {
    min-width: 0;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .footer-running-row:hover {
    background: var(--bg-item-hover);
  }
  .avatar.xbox-connected {
    border-color: var(--green);
    box-shadow: none;
  }
  .profile-switch-btn:disabled {
    opacity: 0.5;
    cursor: wait;
  }
  .chip-img {
    width: 14px;
    height: 14px;
    object-fit: contain;
    flex-shrink: 0;
  }
  .xbox-icon-gold {
    color: var(--warn-text);
  }
  .xbox-icon-green {
    color: var(--ok-text);
  }
  .footer-running-stop {
    min-height: 32px;
  }
  @media (prefers-reduced-motion: reduce) {
    .footer-notice {
      animation: none;
    }
    .profile-switch-btn:active,
    .footer-mc-version:active,
    .footer-running-badge:active,
    .footer-running-stop:active {
      transform: none;
    }
  }

  /* Board: 32px round avatar with a 10px status dot, 13/12px name stack,
     32px ghost icon buttons, 32px chips on var(--bg-panel) with 10px radius. */
  .avatar-wrap {
    position: relative;
    width: 32px;
    height: 32px;
    flex: none;
    display: block;
  }
  .avatar-dot {
    position: absolute;
    right: -2px;
    bottom: -2px;
    width: 10px;
    height: 10px;
    box-sizing: border-box;
    border-radius: 999px;
    background: var(--green);
    border: 2px solid var(--bg-inset);
  }
  :global(.window) .footer-profile-area {
    height: 40px;
    padding: 0 8px 0 4px;
    gap: 10px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    box-shadow: none;
    max-width: none;
  }
  :global(.window) .footer-profile-area:hover {
    background: var(--bg-item);
    box-shadow: none;
  }
  :global(.window) .footer-profile-area .avatar {
    width: 32px;
    height: 32px;
    border: 0;
    background-color: var(--bg-raised);
    box-shadow: none;
  }
  :global(.window) .footer-profile-area .user-info {
    gap: 0;
  }
  :global(.window) .footer-profile-area .username {
    font-size: 13px;
    font-weight: 600;
    line-height: 1.3;
    color: var(--text);
    max-width: 180px;
  }
  :global(.window) .footer-profile-area .user-handle {
    display: block;
    font-size: 12px;
    line-height: 1.3;
    color: var(--text-dim);
  }
  :global(.window) .footer-profile-area .profile-switch-btn {
    display: flex;
    width: 32px;
    height: 32px;
    min-width: 32px;
    min-height: 32px;
    margin: 0;
    border: 0;
    border-radius: 10px;
    background: transparent;
    color: var(--text-dim);
    font-size: 16px;
  }
  :global(.window) .footer-profile-area .profile-switch-btn:hover:not(:disabled) {
    background: var(--bg-item);
    color: var(--text);
  }
  :global(.window) .footer-profile-area .profile-switch-btn.rpc-active {
    background: transparent;
    color: var(--accent, var(--accent));
  }
  :global(.window) .footer .footer-right {
    gap: 8px;
  }
  :global(.window) .footer .footer-mc-version,
  :global(.window) .footer .footer-client-label {
    height: 32px;
    min-height: 32px;
    padding: 0 12px 0 8px;
    gap: 8px;
    border-radius: 10px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    color: var(--text);
    font-size: 12px;
    font-weight: 500;
  }
  :global(.window) .footer .footer-client-label:not(.footer-running-badge) {
    color: var(--text-muted);
  }
  :global(.window) .footer .footer-mc-version:hover {
    background: var(--bg-panel);
    border-color: color-mix(in srgb, var(--text) 16%, transparent);
  }
  .footer-notice {
    border-radius: 10px;
    background: var(--bg-panel);
    border: 1px solid var(--line-strong);
    color: var(--danger-text);
    box-shadow: none;
  }
</style>
