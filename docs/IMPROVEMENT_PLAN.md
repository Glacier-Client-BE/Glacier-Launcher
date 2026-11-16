# Glacier Launcher — competitive improvement plan (2026-11-15)

Sources analysed: CopperGolemLauncher (Tauri+Vue, 0.0.4-pre), LeviLauncher (Go+Wails+React, LiteLDev),
NoRiskClient launcher (Tauri+React). Glacier already has more breadth than all three (Java + Bedrock,
Horizon, clients, modpacks, skins, sync, theme studio, level.dat editor). The gaps are polish, robustness
and a few power-user features.

## Phase 1 — Quick wins (one build at the end)
| Item | From | Notes |
|---|---|---|
| Theme "Follow time" (07:00 light / 20:00 dark) + preview cards | CopperGolem | timer in settings store, no polling loop |
| Motion: Fast / Fluid / Silky | CopperGolem | single `--motion-scale` CSS var multiplies all durations |
| Per-version Debug console + Editor mode toggles | CopperGolem | `-editor` launch arg; console = attach AllocConsole via injector |
| Download centre: concurrency picker, Resume all, row actions (open/folder/info/remove) | CopperGolem | gl-download already queues; expose limit + persisted history |
| Version list: LeviLamina-compatible + Downloaded badges, pinned latest release/preview | CopperGolem / LeviLauncher | LL compat from LIP index |

## Phase 2 — Bedrock robustness (LeviLauncher's strengths)
| Item | Notes |
|---|---|
| Pre-launch dependency check: VC++ x64 runtime, Gaming Services, GameInput, WebView2, Developer Mode (UWP) | detect + one-click install, surfaced in a "Doctor" panel |
| Native `preload-native` DLL mod loader support | alongside existing injection |
| Mod enable/disable/update + backup before LeviLamina update | LeviLauncher `backupmods` |
| Instance ops: copy-data, rename, register/unregister existing installs, desktop shortcut | we have shortcut partially |
| Sideload mirrors list for versions | fallback when primary CDN fails |
| Pack/skin-pack/behavior-pack separate pages with import/copy between instances | |

## Phase 3 — Glacier CLI (LeviLauncher)
`glacier.exe <noun> <verb>` when args present, GUI otherwise: `play`, `install`, `use`, `stop`,
`instance|mod|loader|world|pack|backup|process|account|config ...`. Reuses the gl-* crates directly,
no Tauri window. Enables scripts, Stream Deck, shortcuts.

## Phase 4 — Java/social layer (NoRisk's strengths)
| Item | Notes |
|---|---|
| Crash analyser: parse crash report/log, match known causes, offer fix (missing dep, wrong Java, bad mod) | NoRisk `crash_fix_command` |
| Detached live log window per running game | NoRisk minecraft-log-window |
| Launcher import from Prism/Modrinth/CurseForge/MultiMC | we have ImportLauncherView — extend sources |
| Deep links `glacier://install/<modpack>` | partial today |
| 3D skin + cape preview render | NoRisk skin_render |
| Friends / presence (optional, needs backend) | lowest priority |

## Phase 5 — Home redesign (CopperGolem)
Simple/Default toggle, "continue playing" hero + version picker, recent worlds & servers across all
instances (Bedrock + Java) with thumbnails, mods sidebar for selected instance. Compositor-only motion (N5100).

## Phase 6 — Content market upgrades (beat all three)
Unified search across Modrinth + CurseForge + LIP + bedrinth, chip filters (source/type/version), paged
results with scroller, EN/中 translation of descriptions, LeviLamina mod type, compatibility badge per instance.

## Order & sizing
1 (S) → 2 (M) → 5 (L) → 6 (M) → 4 (M–L) → 3 (M). Each phase = one build + verify over CDP, one commit.
