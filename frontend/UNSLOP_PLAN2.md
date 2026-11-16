# Round 2: apply the user's design-term and animation rules

User supplied two lists ("20 design terms" and "20 ways to make beautiful animations"). Apply the ones that fit a Tauri/WebView2 desktop launcher on a Celeron N5100.

Hard limits (unchanged): NO color changes (palette is deliberate: do not touch any color value, gradient or glow color). Compositor-only motion: transform + opacity (clip-path ok for reveals); NO blur, no box-shadow/filter animation, no width/height/top/left/margin transitions. Keep all features, class names, markup structure, JS. Do not commit, do not build. Use small Edit calls with unique strings, never rewrite whole files. Python/PS text round trips of UTF-8 are forbidden (use Edit).

## Rules to apply
Motion
- Entrances ease-out; moves ease-in-out. Never bounce/overshoot on everyday UI.
- Dropdowns/menus/popovers 150-250ms. Popovers/menus start at scale(.95) + opacity 0, and `transform-origin` at the trigger side (origin-aware), e.g. top left/right/center of the anchor.
- Exits ~20% shorter than the matching enter (enter 180ms -> exit 144-150ms). Exits go back toward the trigger (same transform-origin).
- Press: `:active` scale(.97) on buttons/cards/tiles. No hover scale.
- Stagger list/row entrances 30ms per row via `animation-delay` or `transition-delay: calc(var(--i, 0) * var(--stagger, 30ms))` (cap at ~8 rows), opacity+translateY(4-6px) only.
- Interruptible: prefer CSS transitions over keyframes for hover/state/toggle changes so they can reverse mid-flight. Do not tween properties while an element is held/dragged (`.dragging`, active sliders).
- Moving knobs (toggle/slider thumb): stretch ~12% along travel axis while moving (scaleX(1.12)) then settle.
- Success confirmation: short transform/opacity pulse (once, not looping).
- Icon swaps: crossfade opacity + tiny scale (no blur). Reveals: clip-path or transform mask where a width/height anim was removed. Overlap old and new states (no blank gap).
- Respect `prefers-reduced-motion` (keep/extend existing blocks).
Type / layout
- `font-variant-numeric: tabular-nums` on every numeric readout (versions, sizes, ping, counts, progress %, timers).
- Tracking: tight only on display sizes (>=20px, -0.01em at most), none/slightly positive on <=12px text.
- Leading: body 1.5, UI labels 1.3-1.4, headings 1.2.
- Widows/line length: `text-wrap: pretty` on paragraphs/descriptions, `text-wrap: balance` on short headings/titles; description text max-width ~60-70ch.
- Layout shift: reserve space (fixed min-height/width, `aspect-ratio`, `scrollbar-gutter: stable`) for images, status chips that appear, toasts and counters; no content jumping on load.
- Touch/click targets: interactive controls at least 32px tall (hit area may be extended with padding or ::after, keep visual size).
- Affordance: every clickable has `cursor: pointer`, hover and a visible `:focus-visible` outline (use existing accent var for the ring; do not introduce colors).
- Optical centre: icon+text buttons and badges visually centered (nudge play icons etc. by 1-2px only where clearly off).
- Progressive disclosure: do NOT restructure UI; only where something is already collapsible keep it smooth.
Skip (not applicable): OKLCH, safe area, rubber band, shared layoutId/View Transitions (known WebView2 deadlock), blur crossfade.

## Tokens (CSS-A adds to :root in app.css, non-color only)
`--dur-fast:120ms; --dur-base:180ms; --dur-pop:200ms; --dur-exit:150ms; --stagger:30ms; --ease-out:(existing); --ease-move: cubic-bezier(.65,0,.35,1)`. Others reference them as `var(--dur-base, 180ms)` etc. so order does not matter.

## Ownership (same as round 1, disjoint)
1. CSS-A: `src/app.css` lines 1-3900 + :root tokens.
2. CSS-B: `src/app.css` from `.version-row.oderso-active-row` to end (locate by content).
3. Views-1: SettingsView, ProfileView, Footer, UtilitiesView, SyncPacksView, ServersView.
4. Views-2: JavaModsView, LauncherClientsView, ThemeStudioView, VersionsView, InstanceDetailView, JavaInstancesView, LogsPanel, CreditsView, TweaksView, ImportLauncherView.
5. Views-3: all other `src/lib/*.svelte` incl. `components/*`, plus `src/App.svelte` (<style> + inline only; dropdowns/popovers/menus in App.svelte are the main popover surfaces).
Also fix where you find them: progress bars the previous round left snapping (width transition removed because JS sets width inline): if the JS sets `style:width`, leave as is unless you can switch to `transform: scaleX(var(--p))` with `transform-origin:left` safely in the same file; do not edit JS logic outside your files.

Finish with a short report: what changed per rule, what skipped and why.
