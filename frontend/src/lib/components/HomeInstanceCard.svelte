<script lang="ts">
  /**
   * The selected-instance card under the home's Launch row, the same for every
   * edition. The whole card opens the instance, a picker switches the selected
   * one when there is more than one, and the side button lists every instance.
   * Its height never changes, so the home keeps one size.
   */
  interface Option {
    id: string
    name: string
  }

  let {
    eyebrow = 'Selected instance',
    name,
    meta = '',
    initials = '',
    tint = 'var(--accent)',
    iconSrc = '',
    options = [],
    selectedId = '',
    onOpen,
    onSelect,
    onAll,
    openLabel = 'Open this instance',
    allLabel = 'All instances',
    onPrewarm,
  }: {
    eyebrow?: string
    name: string
    meta?: string
    initials?: string
    tint?: string
    iconSrc?: string
    options?: Option[]
    selectedId?: string
    onOpen: () => void
    onSelect?: (id: string) => void
    onAll: () => void
    openLabel?: string
    allLabel?: string
    onPrewarm?: () => void
  } = $props()
</script>

<div class="hic" role="presentation" style="--hic-tint: {tint};" onmousedown={(e) => e.stopPropagation()}>
  <button type="button" class="hic-main" onclick={onOpen} data-tooltip={openLabel} aria-label="{eyebrow}: {name}. {openLabel}">
    <span class="hic-icon" aria-hidden="true">
      {#if iconSrc}<img src={iconSrc} alt="" />{:else}{initials}{/if}
    </span>
    <span class="hic-text">
      <span class="hic-eyebrow">{eyebrow}</span>
      <span class="hic-name">{name}</span>
      <span class="hic-meta">{meta}</span>
    </span>
    <i class="fa-solid fa-chevron-down hic-chevron" aria-hidden="true"></i>
  </button>
  {#if options.length > 1 && onSelect}
    <select
      class="setting-select hic-select"
      aria-label="Instance to select"
      value={selectedId}
      onchange={(e) => onSelect?.((e.currentTarget as HTMLSelectElement).value)}
    >
      {#each options as o (o.id)}
        <option value={o.id}>{o.name}</option>
      {/each}
    </select>
  {/if}
  <button type="button" class="hic-side" style="display:none" onpointerenter={onPrewarm} onfocus={onPrewarm} onclick={onAll} data-tooltip={allLabel} aria-label={allLabel}>
    <i class="fa-solid fa-layer-group"></i>
    <span>Instances</span>
  </button>
</div>

<style>
  /* Revamp: the card is the board's instance picker — full width of the
     launch card's right column, one 56px row with a small tile, the name,
     its meta line, and a chevron on the trailing edge. */
  .hic {
    /* The home area passes pointer events through so the skin can be dragged;
       the card has to take its own clicks. */
    pointer-events: auto;
    box-sizing: border-box;
    height: 56px;
    width: 100%;
    margin: 0;
    display: flex;
    gap: 8px;
    align-items: stretch;
  }
  .hic-main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 14px;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: var(--bg-item);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: background var(--t, 0.15s), border-color var(--t, 0.15s);
  }
  .hic-main:hover {
    background: var(--bg-item-hover);
    border-color: color-mix(in srgb, var(--hic-tint) 45%, transparent);
  }
  .hic-main:focus-visible,
  .hic-side:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .hic-icon {
    width: 32px;
    height: 32px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    border-radius: 8px;
    background: var(--bg-item-active, var(--bg-raised));
    color: var(--hic-tint);
    font-weight: 600;
    font-size: 12px;
    overflow: hidden;
  }
  .hic-icon img {
    width: 18px;
    height: 18px;
    object-fit: contain;
  }
  .hic-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 0;
  }
  .hic-eyebrow,
  .hic-name,
  .hic-meta {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    line-height: 1.3;
  }
  .hic-eyebrow {
    display: none;
  }
  .hic-name {
    font-size: 16px;
    font-weight: 600;
  }
  .hic-meta {
    font-size: 12px;
    color: var(--text-dim);
  }
  .hic-chevron {
    color: var(--text-dim);
    font-size: 16px;
  }
  .hic-select {
    max-width: 120px;
    align-self: center;
  }
  .hic-side {
    flex-shrink: 0;
    width: 40px;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border-radius: 10px;
    border: 1px solid var(--line-strong);
    background: var(--bg-item);
    color: var(--text-dim);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }
  .hic-side span {
    display: none;
  }
  .hic-side:hover {
    color: var(--text);
    background: var(--line-strong);
  }
</style>
