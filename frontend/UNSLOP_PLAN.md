# Glacier Launcher unslop plan

Direction: cold, exact, quick. Neutral graphite surfaces, one ice cyan-teal accent used rarely, quiet hairlines, no glows.
Hard limits: Celeron N5100 (compositor-only motion: transform/opacity; no blur, no box-shadow/filter animation, no width/height transitions). Keep every feature, class name, markup structure and JS. Do not commit or revert. Do not run builds (the coordinator builds once at the end).

## USER OVERRIDE: NO COLOR CHANGES
The existing palette is deliberate. Ignore every color/accent/surface/text-ramp/violet/gradient/glow-color instruction below. Only non-color passes: spacing, radii, type, icons, copy, motion/perf (remove looping glow/shimmer animations and heavy shadows, keep colors).

## Shared rules (all agents)
- Accent: `#4fc3d9` (hover `#7bd4e4`, press `#3aa8bd`); text on accent `#06141a`. `--accent-glow` becomes `transparent`. Replace blurple `#7289da`/`#8ea0e0`/`#5b6eb8` and violets (`#a855f7`) in chrome. Loader colors (Quilt/Oderso etc.) survive only as small dots/borders, never washes.
- Surfaces neutral graphite: bg `#0e0f11`, panel `#16181b`, inset `#0b0c0e`; text `#e8eaed`, dim `#9aa0a8`, muted `#6b7179`. Borders: hairline `rgba(255,255,255,.07)`.
- Remove: hue gradients, radial washes, colored glows/shadows, glow-pulse/shimmer loops, bounce overshoot easing (use the existing out curve), scale hovers (keep :active press scale ≤ .98), width/height transitions (use transform scaleX/clip-path), `drop-shadow` filters. Static shadows become small neutral ones (`0 8px 24px rgba(0,0,0,.35)` max; panels hairline only). Keep only a transform/opacity-only pulse on genuinely live status dots.
- Type: weights 400/500 only (600 rare); no 700–900. Uppercase+tracked labels become sentence case, no tracking. No negative tracking below 18px. Sizes on a scale (11/12/13/14/16/20/28), `tabular-nums` on numbers.
- Spacing: 4px grid (2px nudges ok). Radii map to 8 (controls) / 12 (cards) / 16 (panels); keep 999/50% for pills/circles, 3–4 for tiny chips.
- Icons: `fa-wand-magic-sparkles` stays only on "Explain with AI" in LogsPanel; elsewhere use a neutral fa icon (Tweaks: `fa-sliders`; themes: `fa-palette`; Oderso tab: `fa-cube`; others: pick sensible).
- Copy: no exclamation marks, no trailing period on short labels/messages, "installed" not "installed!".
- Do not touch Rust, package files, or files outside your list. Use Edit (never rewrite whole large files). Re-read before editing.
- Finish with a short report: what changed per pass, anything skipped and why.

## Agents (disjoint ownership)
1. CSS-A: `src/app.css` lines 1–3900, incl. `:root` tokens (sole owner of tokens, light/legacy theme blocks).
2. CSS-B: `src/app.css` lines 3900–end (use token vars from agent 1; edit only inside range).
3. Views-1: SettingsView, ProfileView, Footer, UtilitiesView, SyncPacksView, ServersView.
4. Views-2: JavaModsView, LauncherClientsView, ThemeStudioView, VersionsView, InstanceDetailView, JavaInstancesView, LogsPanel, CreditsView, TweaksView, ImportLauncherView.
5. Views-3: everything else in `src/lib` incl. `components/*` (HomeSkin, NotificationsFlyout, OnboardingModal, UpdateAvailableModal, StatsPanel, Bedrock*/Levi*/Java* remaining views, SubTabs, EditionTabs).

## After
Coordinator: `npm run build` + svelte-check in frontend, grep for leftovers (gradients, glows, uppercase, weights, sparkles), screenshot via dev window if feasible, `graphify update .`.
