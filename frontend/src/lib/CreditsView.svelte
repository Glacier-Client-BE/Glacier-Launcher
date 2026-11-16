<script lang="ts">
  import { t } from './i18nStore.svelte'
  import { invoke } from '@tauri-apps/api/core'
  import PanelHeader from './components/PanelHeader.svelte'

  let { edition, onBack, onNavigate }: {
    edition: 'bedrock' | 'java'
    onBack?: () => void
    onNavigate?: (view: string) => void
  } = $props()

  /** Port of `OpenUrl` (Home.razor.cs:670) — routed through the `open_url`
   * command since there's no browser chrome around the WebView2 host for
   * `window.open` to hand off to. */
  function openUrl(url: string) {
    if (url) invoke('open_url', { url }).catch(() => {})
  }

  type Credit = {
    /** Image path; empty when `faIcon` (a Font Awesome class) is used instead. */
    icon: string
    faIcon?: string
    name: string
    /** i18n key for the subtitle line. */
    sub: string
    /** Each link's tooltip is an i18n key. */
    links: { tooltip: string; icon: string; url: string }[]
  }

  const clients: Credit[] = [
    {
      icon: 'images/clients/latite.png', name: 'Latite Client', sub: 'credits.latiteSub',
      links: [
        { tooltip: 'tt.githubReleases', icon: 'fa-brands fa-github', url: 'https://github.com/Imrglop/Latite-Releases' },
        { tooltip: 'tt.discord', icon: 'fa-brands fa-discord', url: 'https://discord.gg/latite' },
      ],
    },
    {
      icon: 'images/clients/flarial.svg', name: 'Flarial Client', sub: 'credits.flarialSub',
      links: [
        { tooltip: 'tt.website', icon: 'fa-solid fa-globe', url: 'https://flarial.xyz' },
        { tooltip: 'tt.discord', icon: 'fa-brands fa-discord', url: 'https://discord.gg/flarial' },
      ],
    },
    {
      icon: 'images/clients/oderso.png', name: 'OderSo Client', sub: 'credits.oderSoSub',
      links: [
        { tooltip: 'tt.github', icon: 'fa-brands fa-github', url: 'https://github.com/MasonOderSo/oderso-data' },
      ],
    },
    {
      icon: 'images/clients/horizon.svg', name: 'Horizon', sub: 'credits.horizonSub',
      links: [
        { tooltip: 'tt.website', icon: 'fa-solid fa-globe', url: 'https://playhorizon.dev' },
        { tooltip: 'tt.github', icon: 'fa-brands fa-github', url: 'https://github.com/horizon-rust/horizon' },
      ],
    },
    {
      icon: 'images/clients/dawn.png', name: 'Dawn Client', sub: 'credits.dawnSub',
      links: [
        { tooltip: 'tt.website', icon: 'fa-solid fa-globe', url: 'https://dawn.gg' },
      ],
    },
    {
      icon: 'images/clients/norisk.svg', name: 'NoRisk Client', sub: 'credits.noRiskSub',
      links: [
        { tooltip: 'tt.website', icon: 'fa-solid fa-globe', url: 'https://norisk.gg' },
        { tooltip: 'tt.github', icon: 'fa-brands fa-github', url: 'https://github.com/NoRiskClient' },
      ],
    },
  ]

  const tweaks: Credit[] = [
    {
      icon: 'images/vanilla-tweaks.png', name: 'VanillaTweaks', sub: 'credits.vanillaTweaksSub',
      links: [
        { tooltip: 'tt.website', icon: 'fa-solid fa-globe', url: 'https://vanillatweaks.net' },
      ],
    },
    {
      icon: 'images/bedrock-tweaks.png', name: 'BedrockTweaks', sub: 'credits.bedrockTweaksSub',
      links: [
        { tooltip: 'tt.website', icon: 'fa-solid fa-globe', url: 'https://bedrocktweaks.net' },
        { tooltip: 'tt.github', icon: 'fa-brands fa-github', url: 'https://github.com/BedrockTweaks/Files' },
      ],
    },
  ]
</script>

{#snippet cardActions(links: Credit['links'])}
  {#if links.length === 1}
    <button type="button" class="credits-link-btn" data-tooltip={t(links[0].tooltip)} aria-label={t(links[0].tooltip)} onclick={() => openUrl(links[0].url)}>
      {@render linkIcon(links[0].icon)}
    </button>
  {:else if links.length > 1}
    <details class="credits-more">
      <summary class="credits-link-btn" aria-label="More actions" data-tooltip="More actions">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><circle cx="5" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="19" cy="12" r="1.8"/></svg>
      </summary>
      <div class="credits-more-menu">
        {#each links as l (l.tooltip)}
          <button type="button" class="credits-link-btn" data-tooltip={t(l.tooltip)} aria-label={t(l.tooltip)} onclick={() => openUrl(l.url)}>
            {@render linkIcon(l.icon)}
          </button>
        {/each}
      </div>
    </details>
  {/if}
{/snippet}

{#snippet linkIcon(name: string)}
  {#if name.includes('github')}
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 19c-4 1.5-4-2-6-2m12 4v-3.5a3 3 0 0 0-.8-2.3c2.7-.3 5.5-1.3 5.5-6a4.6 4.6 0 0 0-1.3-3.2 4.3 4.3 0 0 0-.1-3.2s-1-.3-3.3 1.3a11.4 11.4 0 0 0-6 0C6.6 2.3 5.6 2.6 5.6 2.6a4.3 4.3 0 0 0-.1 3.2A4.6 4.6 0 0 0 4.2 9c0 4.7 2.8 5.7 5.5 6a3 3 0 0 0-.8 2.3V21"/></svg>
  {:else if name.includes('discord')}
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 6.5C7 5.5 9.5 5 12 5s5 .5 7 1.5c1.5 2.5 2 6 2 9-2 1.5-4 2-5 2l-1-2M5 6.5C3.5 9 3 12 3 15c2 1.5 4 2 5 2l1-2"/><circle cx="9" cy="12" r="1"/><circle cx="15" cy="12" r="1"/></svg>
  {:else}
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3.5 3 14.5 0 18M12 3c-3 3.5-3 14.5 0 18"/></svg>
  {/if}
{/snippet}

<PanelHeader title={t('panel.credits')} {onBack} />

<div class="panel-body credits-body">
  <section class="credits-hero">
    <div class="credits-hero-icon">
      <img src="images/icon.svg" alt="" />
    </div>
    <div class="credits-hero-meta">
      <span class="credits-hero-name">Glacier Launcher</span>
      <span class="credits-hero-sub">{t('credits.builtBy')}</span>
    </div>
    <div class="credits-card-actions">
      <button class="credits-link-btn" data-tooltip={t('tt.github')} aria-label={t('tt.github')} onclick={() => openUrl('https://github.com/Glacier-Client-BE')}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 19c-4 1.5-4-2-6-2m12 4v-3.5a3 3 0 0 0-.8-2.3c2.7-.3 5.5-1.3 5.5-6a4.6 4.6 0 0 0-1.3-3.2 4.3 4.3 0 0 0-.1-3.2s-1-.3-3.3 1.3a11.4 11.4 0 0 0-6 0C6.6 2.3 5.6 2.6 5.6 2.6a4.3 4.3 0 0 0-.1 3.2A4.6 4.6 0 0 0 4.2 9c0 4.7 2.8 5.7 5.5 6a3 3 0 0 0-.8 2.3V21"/></svg>
      </button>
      <button class="credits-link-btn" data-tooltip={t('tt.website')} aria-label={t('tt.website')} onclick={() => openUrl('https://glacierclient.xyz')}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3.5 3 14.5 0 18M12 3c-3 3.5-3 14.5 0 18"/></svg>
      </button>
      <button class="credits-link-btn" data-tooltip={t('tt.discord')} aria-label={t('tt.discord')} onclick={() => openUrl('https://discord.glacierclient.xyz')}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 6.5C7 5.5 9.5 5 12 5s5 .5 7 1.5c1.5 2.5 2 6 2 9-2 1.5-4 2-5 2l-1-2M5 6.5C3.5 9 3 12 3 15c2 1.5 4 2 5 2l1-2"/><circle cx="9" cy="12" r="1"/><circle cx="15" cy="12" r="1"/></svg>
      </button>
    </div>
  </section>

  <span class="credits-section-title">{t('label.clients')}</span>

  <div class="credits-grid">
    {#each clients as c (c.name)}
      <div class="credits-card">
        <div class="credits-card-icon">
          {#if c.icon}
            <img src={c.icon} class="credits-icon-img" alt="" />
          {:else}
            <i class={c.faIcon}></i>
          {/if}
        </div>
        <div class="credits-card-meta">
          <span class="credits-card-name" title={c.name}>{c.name}</span>
          <span class="credits-card-sub" title={t(c.sub)}>{t(c.sub)}</span>
        </div>
        <div class="credits-card-actions">
          {@render cardActions(c.links)}
        </div>
      </div>
    {/each}
  </div>

  <span class="credits-section-title">{t('label.tweaks')}</span>

  <div class="credits-grid credits-grid-2">
    {#each tweaks as tw (tw.name)}
      <div class="credits-card">
        <div class="credits-card-icon"><img src={tw.icon} class="credits-icon-img" alt="" /></div>
        <div class="credits-card-meta">
          <span class="credits-card-name" title={tw.name}>{tw.name}</span>
          <span class="credits-card-sub" title={t(tw.sub)}>{t(tw.sub)}</span>
        </div>
        <div class="credits-card-actions">
          {@render cardActions(tw.links)}
        </div>
      </div>
    {/each}
  </div>

  <div class="credits-oss-row">
    <span class="credits-oss-text">{t('credits.openSource')}</span>
    <button class="credits-oss-btn" onclick={() => openUrl('https://github.com/Glacier-Client-BE/Glacier-Launcher')}>
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 19c-4 1.5-4-2-6-2m12 4v-3.5"/></svg>
      {t('common.view')}
    </button>
  </div>
</div>

<style>
  .credits-body {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 24px;
  }
  .credits-hero {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 16px 20px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  .credits-hero-icon {
    width: 56px;
    height: 56px;
    border-radius: 16px;
    background: var(--bg-raised);
    display: flex;
    align-items: center;
    justify-content: center;
    flex: none;
  }
  .credits-hero-icon img {
    width: 36px;
    height: 36px;
  }
  .credits-hero-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .credits-hero-name {
    font-size: 16px;
    font-weight: 600;
    color: var(--text);
  }
  .credits-hero-sub,
  .credits-card-sub {
    font-size: 12px;
    color: var(--text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .credits-section-title {
    display: block;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-dim);
    margin-top: 8px;
  }

  .credits-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
  }
  .credits-grid-2 {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  @media (max-width: 720px) {
    .credits-grid,
    .credits-grid-2 {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .credits-card {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
    min-width: 0;
  }
  .credits-card-icon {
    width: 40px;
    height: 40px;
    border-radius: 12px;
    background: var(--bg-raised);
    color: var(--text-muted);
    display: flex;
    align-items: center;
    justify-content: center;
    flex: none;
    padding: 8px;
    box-sizing: border-box;
  }
  .credits-icon-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .credits-card-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0;
  }
  .credits-card-name {
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .credits-card-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: none;
  }

  /* 32px hit area. */
  .credits-link-btn {
    width: 32px;
    height: 32px;
    border-radius: 10px;
    background: transparent;
    border: 0;
    color: var(--text-dim);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    list-style: none;
  }
  .credits-hero .credits-link-btn {
    width: 36px;
    height: 36px;
    border-radius: 11px;
    background: var(--bg-raised);
    border: 1px solid var(--line-strong);
    color: var(--text-muted);
  }
  .credits-link-btn:hover {
    color: var(--text);
  }
  .credits-link-btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .credits-more {
    position: relative;
  }
  .credits-more > summary {
    list-style: none;
  }
  .credits-more > summary::-webkit-details-marker {
    display: none;
  }
  .credits-more-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 5;
    display: flex;
    gap: 4px;
    padding: 4px;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: var(--bg-panel);
  }

  .credits-oss-row {
    margin-top: auto;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 16px;
    border-radius: 16px;
    background: var(--bg-panel);
    border: 1px solid var(--line);
  }
  .credits-oss-text {
    flex: 1;
    min-width: 0;
    color: var(--text-muted);
  }
  .credits-oss-btn {
    height: 36px;
    padding: 0 14px;
    display: flex;
    align-items: center;
    gap: 8px;
    border-radius: 11px;
    background: var(--bg-raised);
    border: 1px solid var(--line-strong);
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
  }
  .credits-oss-btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
