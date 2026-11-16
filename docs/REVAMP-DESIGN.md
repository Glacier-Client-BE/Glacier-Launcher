# Glacier Launcher — Revamp design contract

The launcher is being restyled to match the design boards extracted in
`design-pages/`. Every board page is a plain-HTML mockup with inline styles:
read the assigned `page-*.html` file before touching a view, and copy its
structure/proportions, not its placeholder lorem.

## Where the design system lives

- `frontend/src/styles/revamp.css` — the revamp layer, loaded last. It already
  defines the tokens and the shared shell/primitive styles.
- **Do not edit** `app.css`, `revamp.css`, `App.svelte`, `main.ts`. If a board
  needs a primitive the layer lacks, express it in the view's own scoped
  `<style>` block using the tokens below.

## Tokens (already defined by revamp.css)

| Token | Value | Use |
| --- | --- | --- |
| `--bg` | `#0a0b14` | app background |
| `--bg-rail` | `#0c0d18` | rail, segmented-control tracks, insets |
| `--bg-panel` | `#121526` | cards, rows, fields |
| `--bg-item-hover` | `#1a1d33` | hover / selected row |
| `--text` | `#eaecf6` | primary text |
| `--text-dim` | `#9aa1b8` | meta, hints |
| `--text-muted` | `#c3c8da` | secondary body |
| `--line` | `rgba(255,255,255,.06)` | hairlines, card ring |
| `--line-strong` | `rgba(255,255,255,.08)` | buttons, fields |
| `--accent` | `#7289da` | selection + the one primary action |
| `--on-accent` | `#0a0b14` | text on accent (dark!) |
| `--r-sm` / `--r-md` / `--r-lg` | `10px` / `16px` / `20px` | controls / cards / modals |
| `--green` / `--orange` / `--red` | `#43b581` / `#faa61a` / `#f04747` | status |

Shared classes already restyled by the layer: `.btn-sm`, `.btn-primary`,
`.btn-danger`, `.panel-header`, `.panel-body`, `.panel-section-label`,
`.version-row`, `.setting-row`, `.client-card`, `.toggle`, `.inst-seg`,
`.panel-search-input`, `.setting-select`, `.modal-box`, `.empty-state`.

## Rules

1. **Accent is scarce.** `#7289da` fills exactly one control per screen (the
   primary action, the selected row ring, or the selected segment thumb). Never
   accent a whole toolbar.
2. **Surfaces, not shadows.** Cards are `--bg-panel` + 1px `--line` ring +
   16px radius. Rows are the same at a smaller height. No `box-shadow` glow on
   resting cards; hover swaps to `--bg-item-hover`.
3. **Rows are 1px-ring cards**, not underlined rows: `height: 56–72px`,
   `padding: 0 16px`, `border-radius: 16px`, `gap: 12px`, title 14px/600,
   meta 12px `--text-dim`. Selected = `--bg-item-hover` + accent ring
   (`border-color: var(--accent)`).
4. **Buttons**: 36px high, radius 10, `padding: 0 16px`, 13px/600, card
   surface + `--line-strong` border. Primary: accent background, `--on-accent`
   text, no border. Small icon-only buttons: 36×36.
5. **Headers**: each view opens with a 60px row (already drawn by the shell)
   holding the view name. Inside a panel, the 52px toolbar row holds the back
   button and the view's own actions (`PanelHeader`'s `extraActions` snippet).
   Section labels: 12px/600 `--text-dim`, no trailing rule.
6. **Two-column layouts**: `grid-template-columns: minmax(0,1fr) 320px`,
   `gap: 16–20px`, padding `16px 24px`. The right aside is a stack of 16px
   cards, not a second list.
7. **Segmented controls** (sort mode, tabs, filters): track `--bg-rail`,
   radius 12, `padding: 4px`, `gap: 4px`; each option 32px high, radius 8,
   12px/600; active = accent fill + `--on-accent` text.
8. **Toggles** are 44×26 pills with a 20px `#eaecf6` thumb (the layer styles
   `.toggle`; just use it).
9. **Numbers** are tabular (`font-variant-numeric: tabular-nums`) in meta.
10. **Type**: 30px/600 `-0.025em` for the single page hero (home only),
    16px/600 section titles, 14px/600 card titles, 13px body, 12px meta,
    11px captions. Weights never exceed 600.
11. Keep every existing handler, binding, ARIA attribute, i18n call and
    conditional. This is a visual revamp: no behaviour changes, no removed
    features, no new dependencies.
12. Prefer editing markup + a scoped `<style>` block. If a view already has
    scoped rules that fight the board, replace them rather than layering more.

## Verification

Compile each file you touched (fast, no bundling):

```
node scripts/check-svelte.cjs frontend/src/lib/Foo.svelte frontend/src/lib/Bar.svelte
```

It prints `OK <file>` or the compiler error with a line number. Fix to green
before reporting. Do not run the full `vite build` (other agents share the
output directory).
