<script lang="ts">
  import { t } from './i18nStore.svelte'
  /**
   * 1:1 port of the `javaprofile` panel — `Pages/Home.razor` lines 5166-5354 —
   * plus its code-behind: `Home.BigFeatures.cs` (_instanceMaxRam,
   * OnInstanceMaxRamChange, PlayerCleanUuid, PlayerName, OpenPlayerNameMc,
   * DownloadPlayerSkin, CopyPlayerUuid, _changeSkinSlim, ChangeSkinAsync,
   * ResetSkinAsync, LastAppliedSkinUrl, capes), `Home.Clients.cs`
   * (instance switch/new/clone/rename/delete/import), `Home.QuickActions.cs`
   * (FormatPlaytime), `Home.razor.cs` (FormatRelativeTime, IsJava, mcRunning)
   * and `Home.Settings.cs` (OpenStats/OpenLogs/OpenSkinLibrary/OpenBackups).
   *
   * The previous contents of this file were an invented "Xbox profile card"
   * (avatar / gamerscore / XUID / bio tiles, a Sign out button) that exists
   * nowhere in the original. It has been deleted wholesale.
   *
   * Backend gaps. Every one is surfaced as a visibly disabled control with a
   * tooltip — never faked, never silently dropped:
   *   - skin upload / reset: no `upload_skin` / `reset_skin` command.
   *   - capes: no `get_capes` / `set_cape` / `hide_cape` command, so the cape
   *     wardrobe list stays empty. The original only renders the card when
   *     `_capesLoading || _capes.Count > 0`, so with no data the card does not
   *     render at all — that is the original's own empty behaviour, preserved.
   *   - `mcRunning`: now wired to App.svelte's `pollMcRunning`, which for
   *     Java checks `is_java_game_running` (the last-launched PID's liveness)
   *     rather than name-matching `java.exe`.
   *
   * No `.panel-overlay` / `.panel-handle`: App.svelte supplies those.
   */
  import { open } from '@tauri-apps/plugin-dialog'
  import { invoke } from '@tauri-apps/api/core'
  import PanelHeader from './components/PanelHeader.svelte'
  import SkinViewer from './components/SkinViewer.svelte'
  import Toggle from './components/Toggle.svelte'
  import type { LauncherSettings, JavaInstance } from './settings'
  import ListSkeleton from './components/ListSkeleton.svelte'
  import { once, isBusy } from './ui/once'

  let {
    settings,
    onChange,
    onBack,
    onNavigate,
    onToast,
    mcRunning = false,
  }: {
    settings: LauncherSettings
    onChange: (next: LauncherSettings) => void
    onBack?: () => void
    onNavigate?: (view: string) => void
    onToast?: (message: string, kind?: string) => void
    mcRunning?: boolean
  } = $props()

  function toast(message: string, kind = 'info') {
    onToast?.(message, kind)
  }

  // ---------------------------------------------------------------- profile

  /** Port of `PlayerCleanUuid`. */
  const playerCleanUuid = $derived((settings.JavaUuid ?? '').replace(/-/g, ''))

  /** Port of `PlayerName`. */
  const playerName = $derived(
    settings.JavaUsername ? settings.JavaUsername : settings.XboxGamertag ? settings.XboxGamertag : 'Player',
  )

  /** Port of `IsJava`. */
  const isJava = $derived((settings.Edition ?? '').toLowerCase() === 'java')

  /** Port of `LastAppliedSkinUrl` — the local-file preview. The rewrite has no
   *  `FileToLocalUrl` host bridge, so this stays empty and the viewer falls
   *  back to the remote render, exactly as it does in the original when the
   *  file is missing or the change is older than an hour. */
  const lastAppliedSkinUrl = ''

  /** Port of `FormatPlaytime`. */
  function formatPlaytime(seconds: number): string {
    if (seconds <= 0) return '0m'
    const h = Math.floor(seconds / 3600)
    const m = Math.floor((seconds % 3600) / 60)
    return h > 0 ? `${h}h ${m}m` : `${m}m`
  }

  /** Port of `FormatRelativeTime`. */
  function formatRelativeTime(isoTimestamp: string): string {
    try {
      const dt = new Date(isoTimestamp)
      if (Number.isNaN(dt.getTime())) return ''
      const diffMs = Date.now() - dt.getTime()
      const minutes = diffMs / 60000
      const hours = diffMs / 3600000
      const days = diffMs / 86400000
      if (minutes < 2) return 'just now'
      if (hours < 1) return `${Math.floor(minutes)}m ago`
      if (days < 1) return `${Math.floor(hours)}h ago`
      if (days < 7) return `${Math.floor(days)}d ago`
      return dt.toLocaleDateString('en-US', { month: 'short', day: 'numeric' })
    } catch {
      return ''
    }
  }

  /** Port of `CopyPlayerUuid`. */
  async function copyPlayerUuid() {
    if (!playerCleanUuid) return
    try {
      await navigator.clipboard.writeText(playerCleanUuid)
      toast('UUID copied', 'success')
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  /**
   * Port of the panel's Change-skin action. The picker has to originate in the
   * host: WebView2 exposes no real path for a file chosen inside the page.
   * Slim/classic follows the panel's own `JavaSkinSlimModel` toggle, as the
   * original does.
   */
  async function changeSkin() {
    await once('profile-change-skin', changeSkinInner)
  }
  async function changeSkinInner() {
    const path = await open({
      title: 'Choose a skin PNG',
      multiple: false,
      directory: false,
      filters: [{ name: 'Minecraft skin (PNG)', extensions: ['png'] }],
    })
    if (!path || typeof path !== 'string') return
    try {
      await invoke('apply_skin', { path, slim: settings?.JavaSkinSlimModel ?? false })
      onToast?.(t('toast.skinApplied'), 'success')
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  }

  async function resetSkin() {
    await once('profile-reset-skin', resetSkinInner)
  }
  async function resetSkinInner() {
    try {
      await invoke('reset_skin', {})
      onToast?.(t('toast.skinResetDefault'), 'success')
    } catch (e) {
      onToast?.(String(e), 'error')
    }
  }

  function openPlayerNameMc() {
    void invoke('open_url', { url: `https://namemc.com/profile/${playerCleanUuid}` })
  }

  /** Port of `DownloadPlayerSkin`. */
  function downloadPlayerSkin() {
    void invoke('open_url', { url: `https://crafatar.com/skins/${playerCleanUuid}` })
  }

  /** Port of `_changeSkinSlim`'s setter (writes `JavaSkinSlimModel`). */
  function setChangeSkinSlim(value: boolean) {
    onChange({ ...settings, JavaSkinSlimModel: value })
  }

  type XboxProfile = {
    gamertag: string
    xuid: string
    gamer_picture_url: string
    gamerscore: string
    account_tier: string
    bio: string
  }
  type MinecraftProfile = { uuid: string; name: string; skin_url: string }
  type SignInResult = {
    xbox_profile: XboxProfile
    minecraft_profile: MinecraftProfile
    minecraft_access_token: string
    minecraft_access_token_expiry_unix: number
    live_refresh_token: string | null
  }

  /** The original's `OpenXboxModal` opens a sign-in modal that has no port in
   *  the rewrite; the modal's only action is `XboxSignIn`, so this button runs
   *  that directly. Field-for-field the same settings writes as
   *  `XboxProfileService.SignInAsync`. */
  async function openXboxModal() {
    await once('profile-xbox-signin', openXboxModalInner)
  }
  async function openXboxModalInner() {
    try {
      const r = await invoke<SignInResult>('sign_in')
      onChange({
        ...settings,
        XboxGamertag: r.xbox_profile.gamertag,
        XboxXuid: r.xbox_profile.xuid,
        XboxGamerPictureUrl: r.xbox_profile.gamer_picture_url,
        XboxGamerscore: r.xbox_profile.gamerscore,
        XboxAccountTier: r.xbox_profile.account_tier,
        XboxBio: r.xbox_profile.bio,
        XboxLiveRefreshToken: r.live_refresh_token ?? settings.XboxLiveRefreshToken,
        JavaUsername: r.minecraft_profile.name,
        JavaUuid: r.minecraft_profile.uuid,
        JavaAccessToken: r.minecraft_access_token,
        JavaAccessTokenExpiry: new Date(r.minecraft_access_token_expiry_unix * 1000).toISOString(),
        JavaSkinUrl: r.minecraft_profile.skin_url,
      })
      toast(`Signed in as ${r.xbox_profile.gamertag}`, 'success')
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  // ------------------------------------------------------------------ capes

  /** Port of `_capes` / `_capesLoading` / `NoCapeActive` / `ActiveCapeUrl`.
   *  No backend command exists to populate these, so the list stays empty and
   *  (as in the original) the wardrobe card does not render. */
  type CapeInfo = { id: string; alias: string; url: string; active: boolean }
  const capes: CapeInfo[] = []
  const capesLoading = false
  const noCapeActive = $derived(capes.length > 0 && capes.every((c) => !c.active))
  const activeCapeUrl = $derived(capes.find((c) => c.active)?.url ?? '')

  // -------------------------------------------------------------- instances
  //
  // Full instance management (rename/clone/export/delete/groups/import/JVM
  // presets) moved to `JavaInstancesView.svelte`, reachable from MC Versions
  // via the `versions-instances` cross-nav — same split as Bedrock's
  // Versions/Instances panels. Only what the stats grid below needs (the
  // active instance's name and memory setting) stays here.

  let instances = $state<JavaInstance[]>([])
  let instanceMaxRam = $state(0)

  /** Port of `JavaInstances.ActiveInstance`. */
  const activeInstance = $derived(
    instances.find((i) => i.id === settings.JavaActiveInstanceId) ?? instances[0] ?? null,
  )

  async function reloadInstances() {
    try {
      instances = await invoke<JavaInstance[]>('list_java_instances')
      instanceMaxRam = activeInstance?.max_ram_mb ?? 0
    } catch (e) {
      toast(String(e), 'error')
    }
  }

  $effect(() => {
    void reloadInstances()
  })
</script>

{#snippet ic(name: string)}
  <svg width="16" height="16" viewBox="0 0 24 24" fill={name === 'ellipsis' ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    {#if name === 'user-astronaut'}<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/>
    {:else if name === 'microsoft'}<rect x="3" y="3" width="8" height="8"/><rect x="13" y="3" width="8" height="8"/><rect x="3" y="13" width="8" height="8"/><rect x="13" y="13" width="8" height="8"/>
    {:else if name === 'copy'}<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V5a2 2 0 0 1 2-2h10"/>
    {:else if name === 'upload'}<path d="M12 16V4m-5 5 5-5 5 5M4 20h16"/>
    {:else if name === 'shirt'}<path d="M8 3l4 2 4-2 4 3-2 4-2-1v11H8V9l-2 1-2-4z"/>
    {:else if name === 'ellipsis'}<circle cx="5" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="19" cy="12" r="1.8"/>
    {:else if name === 'download'}<path d="M12 4v12m-5-5 5 5 5-5M4 20h16"/>
    {:else if name === 'rotate-left'}<path d="M3 12a9 9 0 1 0 3-6.7M3 4v5h5"/>
    {:else if name === 'stopwatch'}<circle cx="12" cy="13" r="8"/><path d="M12 9v4l2 2M10 2h4"/>
    {:else if name === 'calendar-day'}<path d="M4 5h16v15H4zM4 10h16M8 3v4M16 3v4"/>
    {:else if name === 'layer-group'}<path d="M12 3l9 5-9 5-9-5zM3 13l9 5 9-5"/>
    {:else if name === 'microchip'}<path d="M7 7h10v10H7zM10 2v3M14 2v3M10 19v3M14 19v3M2 10h3M2 14h3M19 10h3M19 14h3"/>
    {:else if name === 'chart-simple'}<path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/>
    {:else if name === 'chevron-right'}<path d="M9 6l6 6-6 6"/>
    {:else if name === 'box-archive'}<path d="M3 4h18v4H3zM5 8v12h14V8M10 12h4"/>
    {:else if name === 'file-lines'}<path d="M6 3h8l4 4v14H6zM9 12h6M9 16h6"/>
    {:else if name === 'id-card'}<rect x="3" y="5" width="18" height="14" rx="2"/><circle cx="9" cy="11" r="2"/><path d="M14 10h4M14 14h3"/>
    {:else if name === 'arrow-up-right-from-square'}<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>
    {:else if name === 'feather'}<path d="M20 4c-7 0-12 5-12 12v4M8 16l8-8M4 20l4-4"/>
    {:else if name === 'ban'}<circle cx="12" cy="12" r="9"/><path d="M5.6 5.6l12.8 12.8"/>
    {/if}
  </svg>
{/snippet}

<PanelHeader title={t('panel.profile')} {onBack} />

<div class="panel-body">
  {#if !settings.JavaUuid || !settings.JavaUuid.trim()}
    <div class="empty-state pf-signin">
      {@render ic('user-astronaut')}
      <span>You're not signed in</span>
      <small>Sign in with your Microsoft account to see your skin, change it and play on online servers.</small>
      <button type="button" class="btn-sm btn-primary" onclick={openXboxModal} disabled={isBusy('profile-xbox-signin')}>
        {@render ic('microsoft')} Sign in with Microsoft
      </button>
    </div>
  {:else}
    <div class="pf-layout">
      <section class="pf-skin" aria-label="Skin">
        <img class="pf-skin-bg" src="images/bg.jpg" alt="" />
        <div class="pf-skin-shade"></div>
        <SkinViewer
          uuid={settings.JavaUuid}
          username={playerName}
          capeUrl={activeCapeUrl}
          version={settings.SkinChangedTicks}
          localSkinUrl={lastAppliedSkinUrl}
          {settings}
          {onChange}
        />
      </section>

      <div class="pf-right">
      <section class="pf-id" aria-label="Identity">
        <div class="pf-name-row">
          <h2 class="pf-name" title={playerName}>{playerName}</h2>
          {#if mcRunning}
            <span class="pf-live"><span aria-hidden="true"></span>{t('x.inGame')}</span>
          {/if}
        </div>
        <div class="pf-account">
          {@render ic('microsoft')}
          <span>Microsoft account · {isJava ? 'Java Edition' : 'Bedrock'}</span>
        </div>

        <button type="button" class="pf-uuid" onclick={copyPlayerUuid} data-tooltip={t('tt.copyUuid')}>
          <span class="pf-uuid-k">{t('x.uuid')}</span>
          <span class="pf-uuid-v">{playerCleanUuid}</span>
          {@render ic('copy')}
        </button>

        <div class="pf-skin-actions">
          <button type="button" class="btn-sm btn-primary" onclick={changeSkin} disabled={isBusy('profile-change-skin')}>
            {@render ic('upload')} Change skin
          </button>
          <button type="button" class="btn-sm" onclick={() => onNavigate?.('skinlibrary')}>
            {@render ic('shirt')} Skin library
          </button>
          <details class="pf-more">
            <summary aria-label="More actions" data-tooltip="More actions">{@render ic('ellipsis')}</summary>
            <div class="pf-more-menu">
              <button type="button" class="btn-sm" onclick={downloadPlayerSkin}>
                {@render ic('download')} Download
              </button>
              <button type="button" class="btn-sm" onclick={resetSkin} disabled={isBusy('profile-reset-skin')}>
                {@render ic('rotate-left')} {t('common.reset')}
              </button>
            </div>
          </details>
        </div>

        <div class="pf-slim">
          <div class="pf-slim-text">
            <span>Slim arms (Alex model)</span>
            <small>Used the next time you upload a skin.</small>
          </div>
          <Toggle on={!!settings.JavaSkinSlimModel} onChanged={setChangeSkinSlim} />
        </div>
      </section>

    <div class="pf-stats">
      <div class="pf-stat">
        <span class="pf-stat-k">{t('x.playtime')}</span>
        <span class="pf-stat-v">{formatPlaytime(settings.TotalPlaytimeSeconds)}</span>
      </div>
      <div class="pf-stat">
        <span class="pf-stat-k">{t('x.lastPlayed')}</span>
        <span class="pf-stat-v">{!settings.LastPlayed ? 'Never' : formatRelativeTime(settings.LastPlayed)}</span>
      </div>
      <button type="button" class="pf-stat is-link" onclick={() => onNavigate?.('java-instances')} data-tooltip="Open instances">
        <span class="pf-stat-k">{t('x.instance')}</span>
        <span class="pf-stat-v" title={activeInstance?.name ?? ''}>{activeInstance?.name ?? 'None'}</span>
      </button>
      <div class="pf-stat">
        <span class="pf-stat-k">{t('label.memory')}</span>
        <span class="pf-stat-v">{instanceMaxRam > 0 ? instanceMaxRam : settings.JavaMaxRamMb} MB</span>
      </div>
    </div>

    <div class="pf-links" role="group" aria-label="Profile links">
      <button type="button" class="pf-link" onclick={() => onNavigate?.('stats')}>
        {@render ic('chart-simple')}
        <span class="pf-link-text"><span>Statistics</span><small>Playtime by day and recent sessions</small></span>
        {@render ic('chevron-right')}
      </button>
      <button type="button" class="pf-link" onclick={() => onNavigate?.('backups')}>
        {@render ic('box-archive')}
        <span class="pf-link-text"><span>World backups</span><small>Back up and restore your saves</small></span>
        {@render ic('chevron-right')}
      </button>
      <button type="button" class="pf-link" onclick={() => onNavigate?.('logs')}>
        {@render ic('file-lines')}
        <span class="pf-link-text"><span>Logs</span><small>Game logs and crash reports</small></span>
        {@render ic('chevron-right')}
      </button>
      <button type="button" class="pf-link" onclick={openPlayerNameMc}>
        {@render ic('id-card')}
        <span class="pf-link-text"><span>NameMC profile</span><small>Name history and past skins, in your browser</small></span>
        {@render ic('arrow-up-right-from-square')}
      </button>
    </div>
      </div>
    </div>

    {#if capesLoading || capes.length > 0}
      <div class="capes-card">
        <div class="capes-head">
          {@render ic('feather')} Cape wardrobe{capes.length > 0 ? ` (${capes.length})` : ''}
        </div>
        {#if capesLoading}
          <ListSkeleton rows={2} />
        {:else}
          <div class="capes-grid">
            <button class="cape-tile {noCapeActive ? 'active' : ''}" title="No cape" aria-pressed={noCapeActive}>
              <div class="cape-thumb cape-none">{@render ic('ban')}</div>
              <span class="cape-label">{t('x.none')}</span>
            </button>
            {#each capes as c (c.id)}
              <button class="cape-tile {c.active ? 'active' : ''}" title={c.alias} aria-pressed={c.active}>
                <div class="cape-thumb" style="background-image:url('{c.url}')"></div>
                <span class="cape-label">{c.alias}</span>
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .pf-signin {
    margin: auto 0;
  }

  .pf-layout {
    flex: 1 1 auto;
    padding-top: 8px;
    display: grid;
    grid-template-columns: 320px minmax(0, 1fr);
    gap: 16px;
    min-width: 0;
  }
  @media (max-width: 760px) {
    .pf-layout {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .pf-right {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }

  .pf-skin {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 360px;
    padding: 12px;
    border-radius: var(--r-lg);
    background: var(--bg-item);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .pf-skin-bg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0.5;
    pointer-events: none;
  }
  .pf-skin-shade {
    position: absolute;
    inset: 0;
    background: rgba(5, 6, 12, 0.6);
    pointer-events: none;
  }
  .pf-skin :global(.skin-viewer) {
    position: relative;
    padding: 0;
    gap: 8px;
  }
  .pf-skin :global(.skin-pills) {
    flex-wrap: nowrap;
    max-width: none;
    gap: 4px;
    padding: 4px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--bg-inset) 80%, transparent);
  }

  .pf-id {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
    padding: 20px;
    border-radius: var(--r-lg);
    background: var(--bg-item);
    border: 1px solid var(--line);
  }

  .pf-name-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .pf-name {
    margin: 0;
    min-width: 0;
    font-family: var(--font-display);
    font-size: 24px;
    font-weight: 600;
    letter-spacing: -0.01em;
    line-height: 1.2;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Status is a dot and short text, not a pill. */
  .pf-live {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    font-weight: 500;
    line-height: 1.3;
    color: var(--green);
    flex-shrink: 0;
  }
  .pf-live span {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
  }

  .pf-account {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    line-height: 1.4;
    color: var(--text-dim);
  }

  .pf-uuid {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 40px;
    padding: 0 12px;
    box-sizing: border-box;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    background: var(--bg-inset);
    color: var(--text-dim);
    font: inherit;
    cursor: pointer;
  }
  .pf-uuid:hover {
    border-color: color-mix(in srgb, var(--text) 14%, transparent);
    color: var(--text);
  }
  .pf-uuid-k {
    font-size: 12px;
    flex-shrink: 0;
  }
  .pf-uuid-v {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: var(--text);
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pf-skin-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  /* Secondary actions collapse behind one More control. */
  .pf-more {
    position: relative;
  }
  .pf-more > summary {
    list-style: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: var(--r-sm);
    border: 1px solid var(--line-strong);
    background: var(--bg-item);
    color: var(--text-dim);
    cursor: pointer;
  }
  .pf-more > summary::-webkit-details-marker {
    display: none;
  }
  .pf-more[open] > summary {
    color: var(--text);
  }
  .pf-more-menu {
    position: absolute;
    left: 0;
    top: calc(100% + 4px);
    z-index: 5;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 160px;
    padding: 4px;
    border-radius: var(--r-sm);
    border: 1px solid var(--line-strong);
    background: var(--bg-panel);
  }
  .pf-more-menu .btn-sm {
    justify-content: flex-start;
  }

  .pf-slim {
    display: flex;
    align-items: center;
    gap: 16px;
    padding-top: 16px;
    border-top: 1px solid var(--line-strong);
  }
  .pf-slim-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
  }
  .pf-slim-text small {
    font-size: 12px;
    font-weight: 400;
    line-height: 1.5;
    color: var(--text-dim);
  }

  .pf-stats {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
  }

  .pf-stat {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding: 12px 16px;
    border-radius: 12px;
    background: var(--bg-item);
    border: 1px solid var(--line);
    color: inherit;
    font: inherit;
    text-align: left;
  }
  .pf-stat.is-link {
    cursor: pointer;
  }
  .pf-stat.is-link:hover {
    background: var(--bg-item-hover);
  }
  .pf-stat-k {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--text-dim);
  }
  .pf-stat-k i {
    font-size: 12px;
    color: var(--text-dim);
  }
  .pf-stat-v {
    font-size: 16px;
    font-weight: 500;
    color: var(--text);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pf-links {
    flex: 1;
    display: flex;
    flex-direction: column;
    border-radius: var(--r-lg);
    background: var(--bg-item);
    border: 1px solid var(--line);
    overflow: hidden;
  }

  .pf-link {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 16px;
    border: none;
    border-top: 1px solid var(--line-strong);
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    text-align: left;
    min-height: 56px;
    cursor: pointer;
  }
  .pf-link:first-child {
    border-top: none;
  }
  .pf-link:hover {
    background: var(--bg-item-hover);
    color: var(--text);
  }
  .pf-link > i:first-child {
    width: 18px;
    text-align: center;
    font-size: 18px;
    color: var(--text-dim);
  }
  .pf-link > i:last-child {
    font-size: 14px;
    color: var(--text-dim);
  }
  .pf-link-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text);
  }
  .pf-link-text small {
    font-size: 12px;
    font-weight: 400;
    line-height: 1.5;
    color: var(--text-dim);
  }

  .pf-uuid:focus-visible,
  .pf-link:focus-visible,
  .pf-stat.is-link:focus-visible,
  .pf-more > summary:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
</style>
