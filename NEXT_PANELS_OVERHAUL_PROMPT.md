# Prompt for the next chat

Copy everything below into a new chat to continue the panel overhaul.

---

Continue the panel-layout overhaul in this Tauri + Svelte 5 launcher (`C:\Users\User\MinecraftLauncher`). Settings, Profile, Java Mods, Bedrock Packs, and Tweaks have already been redone — read those files first to pick up the established patterns before touching anything:

- `frontend/src/lib/SettingsView.svelte` + the `.settings-layout`/`.settings-nav-rail`/`.settings-content`/`.settings-section` rules in `frontend/src/app.css`
- `frontend/src/lib/JavaModsView.svelte` (7-tab horizontal strip → vertical master-detail rail)
- `frontend/src/lib/TweaksView.svelte` (accordion → master-detail rail + `.client-card-cols` grid of toggle-cards)
- `frontend/src/lib/ProfileView.svelte` (hero card + separated full-width `.profile-stats-grid` dashboard row)
- `frontend/src/lib/BedrockPacksView.svelte` (revived a dead kind-switcher, `.version-list.grid-view` for the pack grid)

## Established patterns to reuse, not reinvent

1. **Master-detail rail**: a fixed-width `<nav class="settings-nav-rail">` of `.settings-nav-btn` buttons + `<div class="settings-content">` pane, wrapped in `<div class="settings-layout">`. This is the IA to reach for whenever a panel is currently a horizontal tab strip or an accordion with more than ~3 sections.
2. **Card grids**: `.client-card-cols` (auto-fit, 220px min) for description-heavy cards; `.version-list.grid-view` (auto-fit, 150px min) for icon-first tiles. Don't invent a third grid pattern without a real reason.
3. **Wide mode**: panels needing real column room must be added to `WIDE_DASHBOARD_VIEWS` in `frontend/src/App.svelte` (`openPanel`/`goBack` auto-expand the sidebar to 860px for exactly those views, then collapse on exit). The global `--sidebar-w` default (460px) is untouched on purpose — don't widen it globally, every other panel is tuned for it.
4. **Tab-button consistency**: any tab/pill button (including rail buttons) should visually match `.vcs-btn` — a visible resting chip (`background: var(--bg-item)`), not a transparent-until-hover text link. Settings/Java-Mods rails were just fixed to match this; keep new rails consistent too.
5. **Panel title underline**: `.panel-title-underline` (used by every `PanelHeader`) is now a fixed 22×3px accent mark under the title text, not a full-header-width gradient. Don't touch this unless you're fixing it further app-wide.

## Suggested next targets, roughly in priority order

- `BrowseAddonsView.svelte` — the CurseForge/Modrinth addon browser, likely the next-largest panel after Java Mods.
- `UtilitiesView.svelte` — a hub with several sub-tabs (Options/Shaders/Library/System/Backups/Photos per `SubTabs.svelte`'s `UTILITIES` array); a strong master-detail-rail candidate.
- `ModpacksView.svelte` + `MCVersionsView.svelte` / `VersionsView.svelte` — version/modpack browsing lists.
- `InstancesView.svelte` / `InstanceDetailView.svelte` — instance management, may overlap conceptually with Profile's Instances tab now.
- `BedrockWorldsView.svelte` / `ServersView.svelte` — world/server lists, likely simpler grid conversions.

Don't assume every panel needs the full master-detail treatment — some (e.g. a flat world/server list) may just need the `.client-card-cols`/`grid-view` treatment and nothing structural. Read the panel first, decide whether it's genuinely IA-shaped or just needs a grid, and say which before diving in if it's ambiguous.

## Verification

- Run `npx svelte-check --workspace .` from `frontend/` after every batch of edits — must stay at 0 errors.
- For visual verification, the app is a native Tauri window, not browser-renderable (it needs `window.__TAURI_INTERNALS__`, which only exists in the real webview). Use the `computer-use` MCP tools: `request_access` on `glacier-launcher.exe` (the dev build's actual process name, not "Glacier Launcher" — that resolves to the *installed* production build instead), start the dev server via `npm run dev` (wraps `cargo tauri dev`, ~1–2 min cold build), then screenshot/click through the real window.
- Known gotcha: `textinputhost.exe` (a Windows input-method helper) sometimes pops up frontmost and steals clicks/screenshots mid-session — if a click errors citing it, take a fresh screenshot and retry rather than requesting access to it (the user will reasonably deny that grant, it's a system process).
- A backend/Rust change needs `cargo check -p glacier-launcher --no-default-features` from the repo root (can take 1–4 min; run it in the background and poll rather than blocking).

## Known open issue (not yet verified live)

VanillaTweaks/BedrockTweaks pack icons weren't loading — two separate causes, both fixed but neither verified inside the actual running app yet (only confirmed the resulting URLs load in a plain browser tab):
1. **BedrockTweaks: wrong host entirely.** `crates/gl-integrations/src/tweaks.rs` was building icon URLs against `cdn.jsdelivr.net/gh/BedrockTweaks/Files@devel/...`, a GitHub-raw mirror path that 404s. BedrockTweaks actually serves icons from its own site: `bedrocktweaks.net/static/resource_packs/files/{cat_id}/{id}/pack_icon.png` (confirmed: `.../aesthetic/alternate_block_destruction/pack_icon.png` loads a real 90×90 PNG). Fixed to use that host.
2. **VanillaTweaks: right URL, request was getting blocked.** The URL pattern itself was correct (confirmed loading directly in a browser), but the backend's bare `reqwest` GET (no `Accept`/`Accept-Language`) likely reads as bot traffic to CDN-fronted hosts that a real browser sails past. Added those headers to `fetch_image_bytes` in `src-tauri/src/commands/tweaks.rs`.

Also: `TweaksView.svelte`'s `resolveIcon` used to swallow fetch failures in an empty `catch {}` — now logs via `console.warn` so a real failure is visible instead of looking identical to "icon doesn't exist." If icons are still missing after these fixes, check the console for that warning first.

## CSS housekeeping

`frontend/src/app.css` is one large monolithic stylesheet (7000+ lines) that every panel edit has to search through and add to. While overhauling panels, look for a natural opportunity to shorten or split it:
- Delete rules that become dead code as panels get restructured (check with `grep` across `frontend/src` before removing anything — don't assume, verify no `.svelte` file still references a class).
- If splitting into multiple files, keep it import-based (`@import` or separate `<link>`s bundled by Vite) so nothing's hand-copied out of sync — a per-concern split (e.g. `panels.css`, `components.css`, `theme.css`) is more useful than an arbitrary line-count split. Confirm Vite's CSS bundling actually preserves cascade order across files before committing to a split — get this wrong and specificity/order bugs are easy to introduce silently.
- Don't do this as a separate flag-day rewrite — fold it into the panel work so every change is verified against a real diff, not a giant mechanical reshuffle that's hard to review.
