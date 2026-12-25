<script lang="ts">
  import { t } from '../i18nStore.svelte'
  import type { Snippet } from 'svelte'
  import { dialogFocus } from '../ui/dialogFocus'

  let {
    open,
    title = '',
    icon = '',
    iconColor,
    class: cls = '',
    closeOnBackdrop = true,
    onClose,
    children,
  }: {
    open: boolean
    title?: string
    icon?: string
    iconColor?: string
    class?: string
    closeOnBackdrop?: boolean
    onClose?: () => void
    children?: Snippet
  } = $props()

  function handleBackdropClick() {
    if (closeOnBackdrop) onClose?.()
  }

  function handleKeydown(e: KeyboardEvent) {
    if (open && e.key === 'Escape' && onClose) {
      e.preventDefault()
      e.stopImmediatePropagation()
      onClose()
    }
  }
</script>

<!-- Before the app's own Escape, which would leave the screen behind the dialog. -->
<svelte:window onkeydowncapture={handleKeydown} />

{#if open}
  <div class="modal-overlay" role="presentation" onclick={handleBackdropClick}>
    <div
      class="modal-box {cls}"
      role="dialog"
      aria-modal="true"
      aria-label={title}
      tabindex="-1"
      use:dialogFocus
      onclick={(e) => e.stopPropagation()}
    >
      <div class="modal-header">
        {#if icon}
          <span class="modal-icon"><i class={icon} style:color={iconColor ?? 'var(--accent)'}></i></span>
        {/if}
        <h2 class="modal-title">{title}</h2>
        <button type="button" class="modal-close-btn" aria-label={t('tt.close')} onclick={() => onClose?.()}>
          <i class="fa-solid fa-xmark"></i>
        </button>
      </div>
      <div class="modal-body">
        {#if children}{@render children()}{/if}
      </div>
    </div>
  </div>
{/if}

<!-- .modal-overlay / .modal-box / .modal-header / .modal-title /
     .modal-close-btn / .modal-body are defined in app.css (ported 1:1) —
     no scoped styles here. -->
