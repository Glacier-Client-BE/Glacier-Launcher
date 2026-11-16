<script lang="ts">
  import { t } from '../i18nStore.svelte'
  import type { Snippet } from 'svelte'
  import { portal } from '../portal'

  /**
   * Every panel's back control now uses the same glyph and the same
   * position (leading, before the title) — matching the mockup's
   * slideOutFrame header. `backIcon` stays overridable for the rare case
   * that genuinely needs a different affordance, but nothing passes it
   * anymore.
   */
  let {
    title,
    subtitle,
    onBack,
    extraActions,
    lead,
    backIcon = 'fa-arrow-left',
    breadcrumb = [],
    onBreadcrumbJump,
    inline = false,
  }: {
    title: string
    /** Muted line under the title (mockup header subline), e.g. a count or
     *  the edition name. Omitted or empty renders nothing. */
    subtitle?: string
    onBack?: () => void
    extraActions?: Snippet
    /** Inline content after the title, e.g. "for" + instance picker in
     *  "Mods & content for <instance>". */
    lead?: Snippet
    backIcon?: string
    /** Optional trail e.g. ['Home', 'Utilities', 'Shaders']. Empty/omitted
     * renders nothing, so panels that don't opt in look exactly as before. */
    breadcrumb?: string[]
    /** QOL: jump back multiple levels at once instead of clicking Back
     *  repeatedly. Called with the clicked segment's index; omitted (the
     *  default) keeps every non-current segment as inert text, exactly as
     *  before this existed. */
    onBreadcrumbJump?: (index: number) => void
    /** Render in place (dialogs) instead of in the top bar's slots. */
    inline?: boolean
  } = $props()
</script>

<div class="panel-header {onBack ? 'has-back' : ''} {inline ? 'panel-header-inline' : ''}">
  {#if onBack}
    <button type="button" class="panel-back-btn" use:portal={inline ? null : 'tb-back'} data-tooltip={t('tt.back')} aria-label={t('tt.back')} onclick={onBack} onmousedown={(e) => e.stopPropagation()}>
      <i class="fa-solid {backIcon}"></i>
    </button>
  {/if}
  <div class="panel-title-wrap">
    {#if breadcrumb.length > 0}
      <div class="panel-breadcrumb">
        {#each breadcrumb as segment, i (i)}
          {#if i > 0}<i class="fa-solid fa-chevron-right panel-breadcrumb-sep"></i>{/if}
          {#if onBreadcrumbJump && i < breadcrumb.length - 1}
            <button
              type="button"
              class="panel-breadcrumb-seg panel-breadcrumb-seg-btn"
              onclick={() => onBreadcrumbJump(i)}
              onmousedown={(e) => e.stopPropagation()}
            >{segment}</button>
          {:else}
            <span class="panel-breadcrumb-seg {i === breadcrumb.length - 1 ? 'current' : ''}">{segment}</span>
          {/if}
        {/each}
      </div>
    {/if}
    <span class="panel-title">{title}</span>
    {#if subtitle}<span class="panel-subtitle" use:portal={inline ? null : 'tb-lead'}>{subtitle}</span>{/if}
    <div class="panel-title-underline"></div>
  </div>
  {#if lead}<div class="panel-header-lead" use:portal={inline ? null : 'tb-lead'}>{@render lead()}</div>{/if}
  {#if onBack}<div class="panel-header-spacer"></div>{/if}
  {#if extraActions}
    <div class="panel-header-actions" use:portal={inline ? null : 'tb-actions'}>{@render extraActions()}</div>
  {/if}
</div>

<!-- .panel-header / .panel-title / .panel-back-btn etc. are defined in
     app.css (ported 1:1) — no scoped styles here. Note: the old scoped
     version referenced an invented `--text-h` token that doesn't exist in
     the real design system, which silently broke the title color; using
     the global `.panel-title` rule (var(--text)) fixes that too. -->
