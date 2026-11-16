# Graph Report - MinecraftLauncher  (2026-11-16)

## Corpus Check
- 373 files · ~1,562,931 words
- Verdict: corpus is large enough that graph structure adds value.

## Summary
- 5108 nodes · 12900 edges · 224 communities (203 shown, 12 thin omitted)
- Extraction: 98% EXTRACTED · 2% INFERRED · 0% AMBIGUOUS · INFERRED: 260 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `5e345ff8`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- InstanceService
- CurseForgeClient
- launch.rs
- ShaderService
- SkinViewer.svelte
- gl-auth/src/lib.rs
- utilities.rs
- gl-nbt/src/lib.rs
- java_loaders.rs
- resume.rs
- BedrockInstanceService
- themes.rs
- GitHubApiCache
- sync_packs.rs
- gl-injection/src/lib.rs
- wu.rs
- commands/horizon_content.rs
- App.svelte
- worlds.rs
- tests.rs
- levilamina.rs
- versions.rs
- mod_analyzer.rs
- @tauri-apps/plugin-dialog
- horizon_instances.rs
- CLAUDE.md
- server_ping.rs
- gl-clients/src/hash.rs
- modpack.rs
- releases.rs
- frontend/package.json
- clients.rs
- mmc.rs
- src/notifications.rs
- tauri.conf.json
- BedrockOptionsService
- gl-settings/src/lib.rs
- data_move.rs
- logs.rs
- PARITY.md (parity ledger)
- skin_library.rs
- src/bedrock.rs
- horizon.rs
- Footer.svelte
- src/pack_tools.rs
- Option
- LoaderClient
- settings.ts
- flarial.rs
- bedrock_addons.rs
- mod_loader.rs
- video/package.json
- src/horizon_content.rs
- src/tweaks.rs
- modpack_transfer.rs
- java_process.rs
- swr.ts
- collector
- version_service.rs
- jar_inspect.rs
- DownloadQueue
- list_jar_names
- paths.rs
- src/glacier_client.rs
- gl-download/src/download.rs
- []
- gl-persistence/src/lib.rs
- commands/bedrock.rs
- gdk.rs
- RuntimeDownloadService
- OnboardingModal.svelte
- gl-clients/src/models.rs
- java_mods.rs
- DownloadHandle
- manifest.rs
- console.rs
- BedrockBackupService
- gl-win32chrome/src/lib.rs
- commands/java.rs
- system.rs
- launcher.rs
- tooltip.ts
- DiscordRpcService
- mod_provenance.rs
- SyncEngine
- compilerOptions
- processors.rs
- integrations.rs
- io_err
- SyncTarget
- latite.rs
- throwaway_host.rs
- parse_sha256sums
- commands/levilamina_mods.rs
- AppState
- assetMap
- .new
- SyncRegistry
- compilerOptions
- glacier-launcher
- java_packs.rs
- reuse.rs
- commands/glacier_client.rs
- import.rs
- gl-integrations/src/models.rs
- atlauncher.rs
- InstanceDetailView.svelte
- interop.js
- commands/skins.rs
- oderso.rs
- InstallProfile
- .parse
- DownloadError
- modrinth_app.rs
- ImportCandidate
- compilerOptions
- OptionsDocument
- safeTriangle.ts
- .export_world
- package.json
- src/skins.rs
- setup_tray
- parse_version_db
- default.json
- set_settings
- JavaInstance
- ModpackError
- inject_bedrock_client
- ClientsError
- IntegrationError
- horizon_modpacks.rs
- gl-update/src/error.rs
- tsconfig.json
- assetMap
- interop.d.ts
- ai.rs
- svelte.config.js
- pack_preview.rs
- commands/tweaks.rs
- commands/mod.rs
- queue.rs
- Prompt for the next chat
- SyncReport
- update.rs
- version.rs
- String
- gl-modpack/src/models.rs
- devDependencies
- gl-bedrock/src/util.rs
- launchers.rs
- install_service.rs
- theme.ts
- .list_packs
- Release.tsx
- assetMap
- Clients.tsx
- assetMap
- dependencies
- scripts
- java_screenshots.rs
- effective.rs
- HorizonLayout
- Speed.tsx
- Intro.tsx
- .list_screenshots
- music.py
- ImportLauncherView.svelte
- gl-bedrock/src/model.rs
- SettingsView.svelte
- run_client_auto_updates
- ModrinthClient
- horizon_servers.rs
- make_art.py
- Round 2: apply the user's design-term and animation rules
- UtilitiesView.svelte
- resolve_modrinth_node
- launcher_import.rs
- horizon_appearance.rs
- horizon_registry.rs
- DownloadRequest
- horizon_datapacks.rs
- read_instance
- Glacier Launcher unslop plan
- LauncherRelease
- src/client_library.rs
- assetMap
- io_err
- commands/client_library.rs
- gl-java/src/util.rs
- GlacierClientVersion
- assetMap
- UnifiedMod
- DownloadClient
- Glacier Launcher — competitive improvement plan (2026-11-15)
- detect.rs
- HorizonModsView.svelte
- ModpacksView.svelte
- loader_map.rs
- Glacier Launcher — Revamp design contract
- bisect.cjs
- bisect2.cjs
- check-nesting.cjs
- check-svelte.cjs
- extract2.mjs
- try-compile.cjs
- mini.cjs
- extract-designs.mjs
- split-designs.mjs
- patcher.rs
- list_bedrock_packs
- prewarm.ts
- tauriCoreShim.ts
- gl-bedrock/src/lib.rs
- .new
- flash

## God Nodes (most connected - your core abstractions)
1. `AppState` - 381 edges
2. `[]` - 56 edges
3. `InstanceService` - 44 edges
4. `DownloadQueue` - 36 edges
5. `horizon_registry_install()` - 29 edges
6. `BedrockInstanceService` - 26 edges
7. `io_err()` - 26 edges
8. `SyncReport` - 26 edges
9. `ThemeDefinition` - 25 edges
10. `ImportCandidate` - 23 edges

## Surprising Connections (you probably didn't know these)
- `frontend/README.md (Svelte+Vite template doc)` --semantically_similar_to--> `Glacier Launcher (product)`  [INFERRED] [semantically similar]
  frontend/README.md → README.md
- `ensure_server_jar()` --calls--> `hashes_equal()`  [INFERRED]
  src-tauri/src/commands/launchers.rs → crates/gl-clients/src/hash.rs
- `dir_size()` --calls--> `walk()`  [INFERRED]
  crates/gl-java/src/packs.rs → src-tauri/src/commands/data_move.rs
- `dir_size()` --calls--> `walk()`  [INFERRED]
  crates/gl-java/src/worlds.rs → src-tauri/src/commands/data_move.rs
- `find_javaw_under()` --calls--> `walk()`  [INFERRED]
  crates/gl-launch/src/java.rs → src-tauri/src/commands/data_move.rs

## Import Cycles
- None detected.

## Hyperedges (group relationships)
- **No path to install a current Bedrock build (GdkArchiveService + StoreInstallService + WU cap)** — concept_gdkarchiveservice, concept_storeinstallservice, concept_wu_rs [EXTRACTED 1.00]
- **CI/build verification gates for the cutover commit** — github_workflows_ci, github_workflows_build, concept_cutover_commit [EXTRACTED 1.00]
- **Transcription ledger and its supporting line-range inventories** — parity, docs_inventory_shell, docs_inventory_bedrock_panels, docs_inventory_bedrock_services [EXTRACTED 1.00]

## Communities (224 total, 12 thin omitted)

### Community 0 - "InstanceService"
Cohesion: 0.08
Nodes (43): count_files_with_ext(), count_mods(), count_worlds(), dir_size_bytes(), Path, copy_dir_recursive(), import_many(), import_one() (+35 more)

### Community 1 - "CurseForgeClient"
Cohesion: 0.17
Nodes (16): CurseForgeClient, game_versions_of(), html_decode(), parse_addon(), parse_file(), parses_search_addon_fixture(), Client, Into (+8 more)

### Community 2 - "launch.rs"
Cohesion: 0.11
Nodes (48): PrelaunchWarning, available_ram_mb(), cancel_launch(), console_stop_game(), emit_java_log_line(), emit_log(), emit_status(), ensure_java_version_ready() (+40 more)

### Community 3 - "ShaderService"
Cohesion: 0.13
Nodes (28): AppliedShader, Into, Path, PathBuf, Result, Self, String, Vec (+20 more)

### Community 4 - "SkinViewer.svelte"
Cohesion: 0.09
Nodes (13): bodyRenderUrl, capeLabel, capeMode, cleanUuid, displayName, failed, fallbackRenderUrl, model (+5 more)

### Community 5 - "gl-auth/src/lib.rs"
Cohesion: 0.05
Nodes (68): B, authenticate_with_minecraft(), AuthError, DisplayClaims, exchange_code(), exchange_code_against_live_endpoint(), exchange_code_for_live_token(), exchange_for_xbl_token() (+60 more)

### Community 6 - "utilities.rs"
Cohesion: 0.06
Nodes (81): blank_entry(), decide_update(), decide_update_detects_matching_and_changed_hash(), hash_and_size(), head_matches_recorded_size(), index_path(), kind_for_extension(), library_dir() (+73 more)

### Community 7 - "gl-nbt/src/lib.rs"
Cohesion: 0.06
Nodes (50): apply_summary_to_root(), find_byte(), find_int(), gzip_compress(), gzip_decompress(), gzip_helpers_round_trip(), level_dat_rejects_bad_header(), level_dat_round_trip_with_header() (+42 more)

### Community 8 - "java_loaders.rs"
Cohesion: 0.27
Nodes (19): get_instance_loader(), install_loader(), InstanceLoaderDto, java_root_dir(), list_loader_versions(), LoaderInstallProgress, meta_loader_versions(), parse_loader() (+11 more)

### Community 9 - "resume.rs"
Cohesion: 0.32
Nodes (12): clear_pending_marker(), clear_pending_marker_is_idempotent(), marker_path(), marker_pointing_at_missing_file_is_ignored(), marker_pointing_at_real_file_is_returned_and_consumed(), no_marker_returns_none(), Option, Path (+4 more)

### Community 10 - "BedrockInstanceService"
Cohesion: 0.20
Nodes (12): BedrockInstanceService, IndexFile, BedrockInstance, Into, Option, Path, PathBuf, Result (+4 more)

### Community 11 - "themes.rs"
Cohesion: 0.07
Nodes (48): css_vars_cover_every_variable_the_original_emits(), duplicated_gets_a_fresh_id(), exports_dir(), fmt3(), light_text_uses_subtler_item_overlays(), lighten(), new_id(), overlay_strength_scales_the_overlay_alphas() (+40 more)

### Community 12 - "GitHubApiCache"
Cohesion: 0.22
Nodes (13): CachedResponse, Entry, expires_after_ttl(), GitHubApiCache, hit_after_store(), miss_when_empty(), HashMap, Instant (+5 more)

### Community 13 - "sync_packs.rs"
Cohesion: 0.35
Nodes (19): apply_sync_pack(), clear_sync_conflict_override(), create_sync_pack(), delete_sync_pack(), detach_sync_pack(), get_sync_report(), instance_dir(), instance_dirs() (+11 more)

### Community 14 - "gl-injection/src/lib.rs"
Cohesion: 0.08
Nodes (37): c_void, activate_application(), enable_debug_privilege(), find_process_by_name(), find_processes_by_name(), grant_uwp_access(), inject_dll(), inject_rejects_missing_dll_before_touching_win32() (+29 more)

### Community 15 - "wu.rs"
Cohesion: 0.16
Nodes (27): client(), describe_send_error(), extract_appx(), fetch_updates(), find_text(), generic_version(), get_auth_cookie(), get_download_url() (+19 more)

### Community 16 - "commands/horizon_content.rs"
Cohesion: 0.26
Nodes (24): cached_pack_png(), fill_icons(), game_dir(), horizon_backup_world(), horizon_content_folder(), horizon_content_import(), horizon_content_list(), horizon_content_remove() (+16 more)

### Community 17 - "App.svelte"
Cohesion: 0.09
Nodes (8): i(), [], lang, pct(), busyKeys, DeferDeleteOptions, pending, ViewMode

### Community 18 - "worlds.rs"
Cohesion: 0.08
Nodes (66): copy_dir_recursive(), delete_pack(), dir_size(), import_a_loose_shaderpack_folder(), import_list_delete_a_zip_pack(), import_pack(), importing_a_missing_source_is_an_error(), list_packs() (+58 more)

### Community 19 - "tests.rs"
Cohesion: 0.25
Nodes (14): dir_link_apply_with_keep_existing_then_detach_materialize_round_trips_no_data_loss(), dir_link_conflict_requires_explicit_adopt_strategy(), file_copy_apply_and_detach_discard(), instance_dirs(), make_pack(), mods_target_reports_missing_and_present(), options_txt_merge_preserves_key_order_and_untouched_local_keys(), preview_never_touches_the_filesystem() (+6 more)

### Community 20 - "levilamina.rs"
Cohesion: 0.06
Nodes (46): detects_not_found_payload(), falls_back_to_first_zip_when_no_windows_asset(), get_text_cached(), GitHubAsset, GitHubRelease, mod_asset_prefers_zip_over_other_files(), parse_release(), parses_release_and_picks_windows_zip() (+38 more)

### Community 21 - "versions.rs"
Cohesion: 0.21
Nodes (27): available_free_space(), delete_latite_version(), delete_vanilla_bedrock_version(), download_latite_version(), download_vanilla_bedrock_version(), ensure_disk_space(), latite_dir(), latite_dll_path() (+19 more)

### Community 22 - "mod_analyzer.rs"
Cohesion: 0.19
Nodes (26): analyze(), analyze_dir(), analyzes_fabric_mod_json(), analyzes_forge_mods_toml(), built_ins(), capture(), delete_mod(), is_disabled_jar() (+18 more)

### Community 23 - "@tauri-apps/plugin-dialog"
Cohesion: 0.07
Nodes (19): busy, formatBytes(), loadError, message, messageIsError, move(), pickDestination(), refresh() (+11 more)

### Community 24 - "horizon_instances.rs"
Cohesion: 0.12
Nodes (68): add_instance(), add_pack_instance(), collect(), copy_tree(), CreateArgs, default_instance_cannot_be_removed(), default_record(), DeleteArgs (+60 more)

### Community 26 - "server_ping.rs"
Cohesion: 0.08
Nodes (50): extract_between(), LanGame, parse_lan_packet(), parses_well_formed_lan_packet(), Option, Result, String, Vec (+42 more)

### Community 27 - "gl-clients/src/hash.rs"
Cohesion: 0.24
Nodes (6): AsRef, Path, Result, String, sha256_hex_bytes(), sha256_hex_file()

### Community 28 - "modpack.rs"
Cohesion: 0.25
Nodes (23): check_modpack_updates(), extract_overrides(), install_curseforge_modpack(), install_modrinth_modpack(), ModpackInstallResult, ModpackUpdateStatus, pack_source_path(), PackManifestIds (+15 more)

### Community 29 - "releases.rs"
Cohesion: 0.14
Nodes (19): asset_prefers_exe_over_other_files(), fixture(), no_update_when_current_is_latest(), pick_asset(), pick_update(), picks_newest_non_draft_with_newer_version(), recent_releases(), recent_releases_skips_drafts_and_caps_at_max() (+11 more)

### Community 30 - "frontend/package.json"
Cohesion: 0.10
Nodes (19): typescript, name, private, type, version, devInvokeShim, SHIM, esbuild (+11 more)

### Community 31 - "clients.rs"
Cohesion: 0.15
Nodes (44): LeviLaminaRelease, String, OderSoDllEntry, active_oderso_dll(), check_flarial_dll_up_to_date(), check_levilamina_up_to_date(), check_oderso_up_to_date(), delete_flarial_client() (+36 more)

### Community 32 - "mmc.rs"
Cohesion: 0.38
Nodes (11): MmcComponent, MmcPack, parse_instance_cfg_name(), read_instance(), Option, Path, Result, String (+3 more)

### Community 33 - "src/notifications.rs"
Cohesion: 0.14
Nodes (22): AppNotification, detached(), ids_are_unique_and_guid_n_shaped(), items_come_back_newest_first(), mark_all_read_clears_the_count(), new_id(), note(), notifications_path() (+14 more)

### Community 34 - "tauri.conf.json"
Cohesion: 0.05
Nodes (37): debugApplicationIdSuffix, app, security, trayIcon, windows, enable, scope, build (+29 more)

### Community 35 - "BedrockOptionsService"
Cohesion: 0.13
Nodes (18): append_ext(), BedrockOptionsService, find_meta(), infer_kind(), known_keys(), Meta, prettify(), HashMap (+10 more)

### Community 36 - "gl-settings/src/lib.rs"
Cohesion: 0.16
Nodes (22): cache_dir(), default_settings_round_trip_through_persistence(), JavaAccount, launcher_root(), LauncherSettings, legacy_settings_path(), load(), load_from_disk() (+14 more)

### Community 37 - "data_move.rs"
Cohesion: 0.06
Nodes (74): add_dir_to_zip(), add_file_to_zip(), export_curseforge(), loader_id(), Path, PathBuf, Result, SimpleFileOptions (+66 more)

### Community 38 - "logs.rs"
Cohesion: 0.14
Nodes (38): chrono_like_day(), civil_from_days(), CrashReportInfo, day_to_iso(), days_from_civil(), export_support_bundle(), get_stats_summary(), latest_java_crash_report() (+30 more)

### Community 39 - "PARITY.md (parity ledger)"
Cohesion: 0.13
Nodes (25): Bedrock-first, then Java (order of work), BedrockContentView merged-panels defect (Worlds/Packs/Backups/Screenshots), BedrockTabs (bottom tab strip, Home.BigFeatures.cs:54-75), Missing com.mojang root resolution (highest-risk finding), Console window rendered main app (console.html missing bug), rust-tauri-cutover branch cutover commit, GdkArchiveService (Bedrock GDK version source), gl-injection crate (Win32 DLL injection port) (+17 more)

### Community 40 - "skin_library.rs"
Cohesion: 0.17
Nodes (25): add_from_file(), add_from_username(), base64_decode(), base64_roundtrip_matches_known_vector(), delete_skin(), list_skins(), MojangProfileByName, resolve_skin_texture() (+17 more)

### Community 41 - "src/bedrock.rs"
Cohesion: 0.17
Nodes (26): Command, activate_via_com(), BedrockPackageInfo, connect_external_server(), escape_data_string(), extract_application_id(), find_game_process(), find_game_process_for() (+18 more)

### Community 42 - "horizon.rs"
Cohesion: 0.12
Nodes (24): build_commit(), commit_of_release(), expected_sha256(), HorizonRelease, is_game_release(), is_short_sha(), missing_windows_zip_is_an_error(), not_found_payload_is_reported() (+16 more)

### Community 43 - "Footer.svelte"
Cohesion: 0.08
Nodes (19): avatarSrc, discordSignedIn, displayName(), effectiveProfile, failedAvatarSrc, footerAvatarClass, footerHandle, footerName (+11 more)

### Community 44 - "src/pack_tools.rs"
Cohesion: 0.05
Nodes (102): ColorType, bedrock_back_to_java_round_trips_the_textures(), bedrock_name(), ConvertReport, file_names(), file_stem(), has(), invalid() (+94 more)

### Community 45 - "Option"
Cohesion: 0.17
Nodes (24): decode_entity(), find_client_root(), find_official_install(), find_official_install_with(), has_vanilla_26_3(), is_built(), is_playable(), java_home_from_javaw() (+16 more)

### Community 46 - "LoaderClient"
Cohesion: 0.18
Nodes (13): extract_xml_tag_values(), extracts_xml_versions(), is_pre_release(), LoaderClient, Client, Result, Self, String (+5 more)

### Community 47 - "settings.ts"
Cohesion: 0.07
Nodes (19): canAdvance(), create(), next(), describeInstance(), INSTANCE_ACCENTS, InstanceInfo, instanceSummary(), LoaderId (+11 more)

### Community 48 - "flarial.rs"
Cohesion: 0.26
Nodes (9): fetch_remote_hash(), local_hash(), local_hash_matches_known_file_contents(), parse_remote_hash(), parses_release_hash_from_fixture(), Client, Path, Result (+1 more)

### Community 49 - "bedrock_addons.rs"
Cohesion: 0.25
Nodes (26): BedrockAddonInstallResult, check_bedrock_pack_conflicts(), copy_dir_recursive(), default_dir_name_for_class(), extract_to_temp(), find_pack_conflicts(), install_bedrock_addon(), install_into_class_dir() (+18 more)

### Community 50 - "mod_loader.rs"
Cohesion: 0.20
Nodes (33): download_to_file(), get_string(), Client, Path, Result, String, download_forge_installer(), download_install_libraries() (+25 more)

### Community 51 - "video/package.json"
Cohesion: 0.09
Nodes (22): react-dom, @remotion/cli, @remotion/google-fonts, @remotion/transitions, @types/react, dependencies, react, react-dom (+14 more)

### Community 52 - "src/horizon_content.rs"
Cohesion: 0.11
Nodes (38): browser_projects(), browser_records(), ContentEntry, ContentKind, copy_dir(), display_name(), ensure_kind_dir(), env_lines_parse_and_reject_bad_names() (+30 more)

### Community 53 - "src/tweaks.rs"
Cohesion: 0.19
Nodes (22): BedrockManifest, BedrockManifestHeader, BedrockManifestModule, BedrockTweaksIndex, build_bedrock_manifest(), builds_manifest_for_single_pack(), flatten_vanilla(), flattens_vanilla_categories_recursively() (+14 more)

### Community 54 - "modpack_transfer.rs"
Cohesion: 0.20
Nodes (20): add_dir_to_zip(), copy_dir_recursive(), detect_multimc_root(), export_instance(), export_modpack(), extract_overrides(), import_modpack(), import_official_minecraft() (+12 more)

### Community 55 - "java_process.rs"
Cohesion: 0.07
Nodes (51): kill_errors_for_untracked_instance(), kill_process_tree(), mark_exited_removes_from_list_and_drops_buffer(), pid_of_reflects_registration_and_removal(), ProcessEntry, ProcessRegistry, push_log_line_is_noop_for_unknown_instance(), register_push_and_read_roundtrip() (+43 more)

### Community 56 - "swr.ts"
Cohesion: 0.06
Nodes (35): applyScreenshots(), closeLightbox(), copyScreenshotToClipboard(), doExportSelected(), exportSelected(), formatSize(), lightboxKeydown(), lightboxNext() (+27 more)

### Community 57 - "collector"
Cohesion: 0.18
Nodes (18): collector(), enough_time_but_not_enough_delta_is_suppressed(), first_update_always_reported(), reports_once_interval_and_delta_both_satisfied(), Duration, F, FnMut, Instant (+10 more)

### Community 58 - "version_service.rs"
Cohesion: 0.21
Nodes (19): annotate_installed(), cache_entries(), CachedVersion, dirs_home(), load_cache_file(), ManifestLatest, ManifestRoot, ManifestVersionEntry (+11 more)

### Community 59 - "jar_inspect.rs"
Cohesion: 0.17
Nodes (22): analyze(), analyze_flags_duplicate_ids_and_missing_deps(), find_toml_string(), is_built_in(), parse_fabric(), parse_forge(), parses_fabric_mod_json_fixture(), parses_forge_mods_toml_fixture_and_extracts_required_deps() (+14 more)

### Community 60 - "DownloadQueue"
Cohesion: 0.16
Nodes (9): DownloadQueue, Duration, Mutex, Result, Sender, String, Semaphore, AppHandle (+1 more)

### Community 61 - "list_jar_names"
Cohesion: 0.60
Nodes (5): list_jar_names(), mod_filenames(), Path, String, Vec

### Community 62 - "paths.rs"
Cohesion: 0.09
Nodes (40): BedrockError, IoContext, Error, Into, PathBuf, Result, String, T (+32 more)

### Community 63 - "src/glacier_client.rs"
Cohesion: 0.17
Nodes (14): fetch_download_counts(), fetch_manifest(), glacier_dir(), installed_size_bytes(), parse_manifest(), parses_manifest_camel_case_fields(), require_installed(), Client (+6 more)

### Community 64 - "gl-download/src/download.rs"
Cohesion: 0.18
Nodes (21): backoff_for(), commit(), content_range_total(), download_file(), download_once(), download_with_retry(), DownloadOutcome, has_real_hash() (+13 more)

### Community 65 - "[]"
Cohesion: 0.06
Nodes (38): t(), [], autoClose, cancelAutoClose(), classify(), clearedBefore, clearQuery(), confirmingStop (+30 more)

### Community 66 - "gl-persistence/src/lib.rs"
Cohesion: 0.18
Nodes (18): append_extension(), Envelope, load(), no_leftover_temp_file_after_write(), PersistError, quarantine_corrupt(), round_trips_through_atomic_write_and_load(), Error (+10 more)

### Community 67 - "commands/bedrock.rs"
Cohesion: 0.15
Nodes (40): ImportOutcome, active_bedrock_instance_id(), apply_bedrock_skin(), backups_dir(), bedrock_auto_backup_interval(), bedrock_backups_dir(), bedrock_marketplace_reminder_dismissed(), bedrock_root() (+32 more)

### Community 68 - "gdk.rs"
Cohesion: 0.19
Nodes (18): a_missing_or_odd_digest_yields_no_hash_rather_than_a_bad_one(), an_error_body_is_an_empty_list_not_a_failure(), fetch_archive_api(), fetch_historical(), is_four_part_numeric(), list_versions(), maps_release_fields_and_skips_drafts(), parse_asset_name() (+10 more)

### Community 69 - "RuntimeDownloadService"
Cohesion: 0.21
Nodes (14): AdoptiumBinary, AdoptiumPackage, AdoptiumRelease, extract_zip(), find_first_named(), Client, FnMut, Option (+6 more)

### Community 70 - "OnboardingModal.svelte"
Cohesion: 0.14
Nodes (10): LanguageOption, LANGUAGES, t(), Table, toggle(), finish(), handleKeydown(), on (+2 more)

### Community 71 - "gl-clients/src/models.rs"
Cohesion: 0.15
Nodes (11): ClientDownloadState, ClientInfo, ClientLibraryPack, ClientType, default_kind(), download_state_lifecycle(), GlacierLauncherMeta, GlacierManifest (+3 more)

### Community 72 - "java_mods.rs"
Cohesion: 0.20
Nodes (39): check_java_mod_updates(), client_mod_prefix(), delete_java_mod(), diff_java_instances(), download_forge_installer(), download_neoforge_installer(), ensure_client_mod_installed(), get_modrinth_project_details() (+31 more)

### Community 73 - "DownloadHandle"
Cohesion: 0.15
Nodes (14): AtomicBool, DownloadEntry, DownloadHandle, DownloadStatus, RegistryEntry, Arc, CancellationToken, Option (+6 more)

### Community 74 - "manifest.rs"
Cohesion: 0.17
Nodes (22): errors_when_manifest_missing(), extract_mrpack_overrides(), extracts_overrides_and_skips_escapes(), is_plain_relative(), loader_profile_id(), parse_curseforge_manifest(), parse_loader_id(), parse_modrinth_index() (+14 more)

### Community 75 - "console.rs"
Cohesion: 0.16
Nodes (31): bedrock_content_log_dir(), bedrock_log_dirs(), bedrock_log_sources(), begin(), console_snapshot(), ConsoleLine, ConsoleSnapshot, current_session() (+23 more)

### Community 76 - "BedrockBackupService"
Cohesion: 0.18
Nodes (16): BackupDiff, BedrockBackupService, BedrockRoot, File, HashMap, Into, Option, Path (+8 more)

### Community 77 - "gl-win32chrome/src/lib.rs"
Cohesion: 0.17
Nodes (12): apply_chrome(), hit_test(), hittest_from_lparam(), hittest_subclass_proc(), HitTestResult, install_resize_hittest(), Option, WinResult (+4 more)

### Community 78 - "commands/java.rs"
Cohesion: 0.15
Nodes (44): JvmPreset, clear_instance_icon(), create_java_instance(), create_java_instance_from_template(), delete_java_instance(), duplicate_java_instance(), export_java_instance(), export_java_modpack() (+36 more)

### Community 79 - "system.rs"
Cohesion: 0.15
Nodes (34): auto_export_settings_if_due(), close_launcher_window(), ConfigProfile, copy_file(), delete_all_data(), delete_config_profile(), export_settings(), exports_dir() (+26 more)

### Community 80 - "launcher.rs"
Cohesion: 0.05
Nodes (83): AuthValues, build_classpath(), build_game_args(), build_jvm_args(), classpath_separator(), collect_args(), detect_java_major(), features_match() (+75 more)

### Community 81 - "tooltip.ts"
Cohesion: 0.23
Nodes (12): app, delayMs(), el(), enter(), find(), hide(), installTooltips(), place() (+4 more)

### Community 82 - "DiscordRpcService"
Cohesion: 0.19
Nodes (10): Activity, DiscordRpcService, now_unix(), Default, Drop, Option, Result, Self (+2 more)

### Community 83 - "mod_provenance.rs"
Cohesion: 0.30
Nodes (18): corrupt_store_falls_back_to_empty_rather_than_panicking(), load(), missing_store_yields_empty_default(), ModProvenance, ModSource, ProvenanceStore, record(), record_load_remove_roundtrip() (+10 more)

### Community 84 - "SyncEngine"
Cohesion: 0.34
Nodes (7): HashMap, Path, PathBuf, Result, Self, String, SyncEngine

### Community 85 - "compilerOptions"
Cohesion: 0.12
Nodes (16): compilerOptions, allowImportingTsExtensions, erasableSyntaxOnly, lib, module, moduleDetection, noEmit, noFallthroughCasesInSwitch (+8 more)

### Community 86 - "processors.rs"
Cohesion: 0.20
Nodes (14): make_jar_with_manifest(), parse_main_class(), ProcessorContext, read_main_class(), reads_main_class_from_manifest(), resolve_token_extracts_installer_relative_data_file(), Option, Path (+6 more)

### Community 87 - "integrations.rs"
Cohesion: 0.13
Nodes (36): NewsPost, cached_news(), decode(), decode_entity(), decode_posts_decodes_exactly_once(), fetch_client_changelog(), get_news(), html_decode() (+28 more)

### Community 88 - "io_err"
Cohesion: 0.22
Nodes (20): io_err(), Error, Fn, Path, PathBuf, String, SyncError, apply() (+12 more)

### Community 89 - "SyncTarget"
Cohesion: 0.21
Nodes (10): AdoptStrategy, MergeFormat, Option, String, Vec, SyncTarget, VersionOverride, resolve() (+2 more)

### Community 90 - "latite.rs"
Cohesion: 0.28
Nodes (14): dll_file_name(), falls_back_to_name_and_date_for_non_standard_tags(), format_display_name(), format_published_at(), LatiteVersion, list_versions(), parse_latite_tag(), parse_versions() (+6 more)

### Community 91 - "throwaway_host.rs"
Cohesion: 0.25
Nodes (12): HostGuard, injecting_into_a_dead_process_fails_cleanly(), injects_a_real_dll_into_a_throwaway_process(), missing_dll_is_reported_before_touching_the_process(), process_lookup_finds_a_spawned_host_and_loses_it_after_exit(), Child, Drop, PathBuf (+4 more)

### Community 92 - "parse_sha256sums"
Cohesion: 0.22
Nodes (8): hashes_equal(), digest_matches(), file_has_sha1(), is_sha256_hex(), parse_sha256sums(), parses_sha256sums_in_both_formats(), sha1_hex_file(), sums_lowercases_and_rejects_short_digests()

### Community 93 - "commands/levilamina_mods.rs"
Cohesion: 0.29
Nodes (15): delete_levilamina_mod(), download_levilamina_mod(), extract_zip(), fetch_levilamina_mods(), levilamina_mod_installed(), mod_install_dir(), mods_root(), open_levilamina_mods_folder() (+7 more)

### Community 94 - "AppState"
Cohesion: 0.12
Nodes (34): AppNotification, JavaInstanceService, JavaVersionService, cancel_download(), clear_finished_downloads(), DownloadEntryDto, list_downloads(), pause_download() (+26 more)

### Community 95 - "assetMap"
Cohesion: 0.11
Nodes (17): assetMap, 16831b32-6b23-40f3-98cd-2f94ccb7b260, 22079469-f41b-4d52-9bcd-fbe96311658f, 305e1a22-1c0f-4e35-9c99-4fb7f930f17d, 3ac4d450-b09f-48ff-9492-561795ce8244, 502663df-0919-4acf-a3db-1cd1957a9751, 55a8ecaa-51e2-42aa-9184-500755bc9bc4, 5d5e7a80-e1a7-4bf7-90e6-ffc2b3cb0cff (+9 more)

### Community 96 - ".new"
Cohesion: 0.15
Nodes (12): build_id(), build_id_is_slugged_and_digest_suffixed(), BuildRecord, InstallState, layout_paths_are_under_root(), normalize_migrates_a_two_slot_state_file(), promote_keeps_previous_and_returns_dropped_build(), rollback_swaps_and_needs_a_previous_build() (+4 more)

### Community 97 - "SyncRegistry"
Cohesion: 0.21
Nodes (9): SyncPack, Mutex, Option, Path, PathBuf, Result, Self, Vec (+1 more)

### Community 98 - "compilerOptions"
Cohesion: 0.13
Nodes (14): compilerOptions, allowArbitraryExtensions, allowJs, checkJs, module, moduleDetection, noEmit, target (+6 more)

### Community 99 - "glacier-launcher"
Cohesion: 0.17
Nodes (16): gl-auth, gl-bedrock, gl-clients, gl-download, gl-injection, gl-integrations, gl-java, gl-launch (+8 more)

### Community 100 - "java_packs.rs"
Cohesion: 0.30
Nodes (23): delete_java_resourcepack(), delete_java_shaderpack(), get_mod_versions(), import_java_resourcepack(), import_java_shaderpack(), install_curseforge_mod(), install_planned_file(), install_resolved_mods() (+15 more)

### Community 101 - "reuse.rs"
Cohesion: 0.18
Nodes (21): candidate_bases(), discover_roots(), Expected, find_matching(), hash_match_reuses_other_launcher_file(), hash_mismatch_falls_back_to_download(), no_hash_or_no_roots_never_reuses(), place() (+13 more)

### Community 102 - "commands/glacier_client.rs"
Cohesion: 0.27
Nodes (14): get_glacier_download_counts(), get_glacier_manifest(), glacier_installed_size_bytes(), install_glacier_client(), launch_glacier_client(), AppHandle, HashMap, Option (+6 more)

### Community 103 - "import.rs"
Cohesion: 0.25
Nodes (20): copy_dir_recursive(), extract_to_temp(), import_content(), import_packs(), import_world(), ImportOutcome, imports_mcaddon_bundle_routes_by_module_type(), imports_mcpack_by_resource_module_type() (+12 more)

### Community 104 - "gl-integrations/src/models.rs"
Cohesion: 0.16
Nodes (17): get_announcement(), Client, Option, Announcement, AppNotification, default_icon(), default_kind(), new_id() (+9 more)

### Community 105 - "atlauncher.rs"
Cohesion: 0.40
Nodes (9): AtInstance, AtLauncherBlock, AtLoaderVersion, read_instance(), Option, Path, String, Vec (+1 more)

### Community 106 - "InstanceDetailView.svelte"
Cohesion: 0.13
Nodes (16): addModFiles(), applyModReport(), bulkDelete(), bulkSetEnabled(), deleteMod(), doAddModFiles(), loadMods(), loadModsInitial() (+8 more)

### Community 107 - "interop.js"
Cohesion: 0.22
Nodes (9): comboFromEvent(), ensureTabCyclers(), matchesAction(), pageSizeFor(), REBINDABLE_DEFAULTS, refreshCyclerButtons(), tabsOf(), tauriWindow (+1 more)

### Community 108 - "commands/skins.rs"
Cohesion: 0.33
Nodes (15): add_skin_from_file(), add_skin_from_username(), apply_skin(), delete_saved_skin(), get_capes(), hide_cape(), list_saved_skins(), reset_skin() (+7 more)

### Community 109 - "oderso.rs"
Cohesion: 0.25
Nodes (13): DllEntry, list_dlls(), parse_dll_list(), parses_and_sorts_dll_entries_newest_first(), raw_url(), Client, Result, String (+5 more)

### Community 110 - "InstallProfile"
Cohesion: 0.15
Nodes (16): DataSides, DataValue, InstallLibrary, InstallProfile, LibraryArtifact, LibraryDownloads, parses_real_shape(), Processor (+8 more)

### Community 111 - ".parse"
Cohesion: 0.21
Nodes (9): MavenCoordinate, parses_basic_coordinate(), parses_classifier_and_extension(), parses_extension_without_classifier(), Option, Result, Self, String (+1 more)

### Community 112 - "DownloadError"
Cohesion: 0.27
Nodes (7): DownloadError, Box, Error, Into, PathBuf, Self, String

### Community 113 - "modrinth_app.rs"
Cohesion: 0.40
Nodes (9): MrLoaderVersion, MrMetadata, MrProfile, read_profile(), Option, Path, String, Vec (+1 more)

### Community 114 - "ImportCandidate"
Cohesion: 0.19
Nodes (14): atlauncher_adapter_parses_neoforge_instance(), curseforge_app_adapter_parses_forge_instance(), DetectedLauncher, ImportCandidate, mmc_adapter_parses_a_fabric_instance(), modrinth_app_adapter_parses_quilt_profile(), pipeline_imports_and_copies_files(), ModLoaderKind (+6 more)

### Community 115 - "compilerOptions"
Cohesion: 0.18
Nodes (10): compilerOptions, esModuleInterop, jsx, module, moduleResolution, noEmit, skipLibCheck, strict (+2 more)

### Community 116 - "OptionsDocument"
Cohesion: 0.22
Nodes (7): OptionsDocument, Option, Path, Result, Self, String, Vec

### Community 117 - "safeTriangle.ts"
Cohesion: 0.47
Nodes (5): inTriangle(), P, safeTriangle(), SafeTriangleOptions, sign()

### Community 118 - ".export_world"
Cohesion: 0.24
Nodes (11): BedrockWorldService, find_icon(), read_world_name(), Into, Option, Path, PathBuf, Result (+3 more)

### Community 119 - "package.json"
Cohesion: 0.25
Nodes (7): description, name, private, scripts, build, dev, version

### Community 120 - "src/skins.rs"
Cohesion: 0.21
Nodes (15): CapeInfo, ApiErrorBody, extract_api_message(), get_capes(), hide_cape(), ProfileResponse, RawCape, reset_skin() (+7 more)

### Community 121 - "setup_tray"
Cohesion: 0.38
Nodes (6): apply_native_window_chrome(), AppHandle, Result, run(), setup_tray(), WebviewWindow

### Community 122 - "parse_version_db"
Cohesion: 0.31
Nodes (9): first_seen_wins_on_duplicate_key(), list_versions(), parse_version_db(), Client, Result, Vec, skips_section_headers_eappx_and_non_x64(), sorts_newest_first() (+1 more)

### Community 123 - "default.json"
Cohesion: 0.33
Nodes (5): description, identifier, permissions, $schema, windows

### Community 124 - "set_settings"
Cohesion: 0.57
Nodes (6): get_settings(), keep_newer_java_token(), LauncherSettings, Result, String, set_settings()

### Community 125 - "JavaInstance"
Cohesion: 0.22
Nodes (9): InstanceSettings, JavaInstance, JavaVersion, ModLoaderKind, InstanceSettings, ModLoaderKind, Option, String (+1 more)

### Community 126 - "ModpackError"
Cohesion: 0.50
Nodes (4): ModpackError, Error, String, ZipError

### Community 127 - "inject_bedrock_client"
Cohesion: 0.40
Nodes (3): inject_bedrock_client(), Result, String

### Community 128 - "ClientsError"
Cohesion: 0.67
Nodes (3): ClientsError, Error, String

### Community 129 - "IntegrationError"
Cohesion: 0.67
Nodes (3): IntegrationError, Error, String

### Community 130 - "horizon_modpacks.rs"
Cohesion: 0.23
Nodes (19): a_pack_with_a_forbidden_file_is_refused(), a_pack_with_overrides_it_may_hold_opens(), check_mod_file(), open_pack(), OpenedPack, override_allowed(), pack_bytes(), PackManifest (+11 more)

### Community 133 - "assetMap"
Cohesion: 0.13
Nodes (14): assetMap, 0065512d-2d54-4f04-9178-1191ad384916, 047cf697-8f73-43a6-ac64-cdee0ce0565a, 329398a1-10b2-4004-9de6-00f6ad30430f, 39856fc1-7863-40fd-9190-5f123f60135a, 41d69137-4312-4671-80e2-72ffbc1af0b7, 4a120f85-6395-400f-801d-45c84cc7f1af, 4be67f6f-30f6-4a9f-906a-a96fcf006472 (+6 more)

### Community 135 - "ai.rs"
Cohesion: 0.27
Nodes (10): Candidate, Candidate, ContentBody, explain_crash_log(), GenerateContentResponse, Part, Result, State (+2 more)

### Community 136 - "svelte.config.js"
Cohesion: 0.40
Nodes (3): iconMap, KEYS, solidIcons

### Community 141 - "pack_preview.rs"
Cohesion: 0.18
Nodes (13): ModLoader, Self, loader_from_value(), PackPreview, preview_pack(), previews_mrpack_without_extracting(), Option, Path (+5 more)

### Community 142 - "commands/tweaks.rs"
Cohesion: 0.33
Nodes (15): BedrockTweaksIndexDto, build_bedrock_tweaks_pack(), build_vanilla_tweaks_pack(), fetch_image_bytes(), list_bedrock_tweaks(), list_vanilla_tweaks(), new_uuid_v4(), HashMap (+7 more)

### Community 145 - "commands/mod.rs"
Cohesion: 0.29
Nodes (8): ensure_direct_child(), ensure_direct_child_accepts_child_and_rejects_outside(), Path, PathBuf, Result, String, safe_file_name(), scratch()

### Community 146 - "queue.rs"
Cohesion: 0.29
Nodes (10): clear_finished_also_drops_queued_entries(), new_entry_starts_queued_with_zero_progress(), now_unix_ms(), pausing_a_download_that_finished_before_the_pause_request_is_a_no_op(), queue_caps_concurrency_at_configured_limit(), remove_and_clear_notify_subscribers(), resume_is_a_no_op_for_an_entry_that_isnt_paused(), Vec (+2 more)

### Community 149 - "Prompt for the next chat"
Cohesion: 0.29
Nodes (6): CSS housekeeping, Established patterns to reuse, not reinvent, Known open issue (not yet verified live), Prompt for the next chat, Suggested next targets, roughly in priority order, Verification

### Community 150 - "SyncReport"
Cohesion: 0.12
Nodes (20): apply(), detach(), Path, Result, preview(), Path, String, apply() (+12 more)

### Community 151 - "update.rs"
Cohesion: 0.25
Nodes (28): build_history(), ChangeCommit, check_launcher_update(), commit_notes(), compare_base(), download_launcher_update(), fetch_range(), github_get() (+20 more)

### Community 152 - "version.rs"
Cohesion: 0.22
Nodes (5): is_newer_version(), normalize_tag(), parse_version(), Option, String

### Community 153 - "String"
Cohesion: 0.26
Nodes (13): attr_value(), blocks_become_lines_and_items_bullets(), decode_entities(), html_tags_to_text(), release_body_becomes_plain_text(), release_notes_text(), replace_html_links(), String (+5 more)

### Community 154 - "gl-modpack/src/models.rs"
Cohesion: 0.25
Nodes (18): CfAddon, CfFile, CfSearchResult, CurseForgeFileRef, ModInfo, ModpackFile, ModpackPlan, ModReport (+10 more)

### Community 155 - "devDependencies"
Cohesion: 0.20
Nodes (10): devDependencies, esbuild, svelte, svelte-check, @sveltejs/vite-plugin-svelte, @tauri-apps/cli, @tsconfig/svelte, @types/node (+2 more)

### Community 156 - "gl-bedrock/src/util.rs"
Cohesion: 0.24
Nodes (17): civil_from_secs(), copy_directory(), directory_size(), iso7_from_systemtime(), iso7_now(), iso_from_systemtime(), Path, PathBuf (+9 more)

### Community 157 - "launchers.rs"
Cohesion: 0.07
Nodes (112): detect(), detects_lunar_exe_at_known_path(), DirectLaunchFiles, find_badlion(), find_lunar(), find_lunar_jre(), list_version_dirs(), lists_offline_versions_sorted_descending() (+104 more)

### Community 158 - "install_service.rs"
Cohesion: 0.16
Nodes (25): AssetJob, collect_libraries(), DownloadJob, extract_native_jar(), InstallProgress, InstallService, library_paths_escaping_libraries_dir_are_skipped(), Arc (+17 more)

### Community 159 - "theme.ts"
Cohesion: 0.16
Nodes (17): clamp, Downloads(), clamp, Editions, chips, clamp, headline, Tools() (+9 more)

### Community 160 - ".list_packs"
Cohesion: 0.19
Nodes (13): BedrockPackService, find_icon(), PackDirs, read_pack_name(), Default, Option, PackKind, Path (+5 more)

### Community 161 - "Release.tsx"
Cohesion: 0.21
Nodes (11): remotion, Release(), scenes, starts, timing, TOTAL, Root(), fade() (+3 more)

### Community 162 - "assetMap"
Cohesion: 0.14
Nodes (13): assetMap, 01b91af0-f2fa-4c31-a85a-c0012727db8a, 04ddca73-d8d7-4afa-bb89-e4212ae9605b, 2e0c14b1-cd57-460b-934a-298cc112e2bd, 56c623ea-549e-4464-b873-3f60d1883676, 921807b8-16be-40b4-af89-c8b7864ad551, 97eb5dac-18b4-43d8-a721-5a33f0417aad, a46aa18f-1abc-43e8-8424-41b816ffa747 (+5 more)

### Community 163 - "Clients.tsx"
Cohesion: 0.20
Nodes (7): BeatProps, bedrockChips, Chip, clamp, Clients(), javaChips, windowStyle

### Community 164 - "assetMap"
Cohesion: 0.22
Nodes (8): assetMap, 1209147a-9360-4e83-8a1d-01256b44c9b4, 6c040be7-7273-4f1a-895a-aad039e6a852, 73f28e9f-98cd-4e52-a77a-c17c24dba0a4, 8eb2cc4f-72ec-446d-8c4b-16ea4d57b066, dab6c8ac-1aa6-48fe-9005-4641c8e675fa, fb9ab3b3-703d-44c4-9e69-f246b47c15ac, pageOrder

### Community 165 - "dependencies"
Cohesion: 0.29
Nodes (7): dependencies, @fortawesome/fontawesome-free, skinview3d, @tauri-apps/api, @tauri-apps/plugin-dialog, @tauri-apps/plugin-log, @tauri-apps/plugin-notification

### Community 166 - "scripts"
Cohesion: 0.29
Nodes (7): scripts, build, check, dev, preview, tauri, if()

### Community 167 - "java_screenshots.rs"
Cohesion: 0.25
Nodes (17): ScreenshotFile, delete_java_screenshot(), entry(), iso_from_systemtime(), java_instance_covers(), list_java_screenshots(), open_java_screenshots_folder(), HashMap (+9 more)

### Community 168 - "effective.rs"
Cohesion: 0.25
Nodes (14): all_none_falls_back_to_defaults(), effective(), EffectiveLaunchConfig, explicit_memory_override_wins(), GlobalJavaDefaults, instance_with_settings(), java_path_override(), legacy_ram_fields_still_override_when_no_new_settings() (+6 more)

### Community 170 - "Speed.tsx"
Cohesion: 0.32
Nodes (7): cards, clamp, icons, rise(), slideIn(), Speed(), ease

### Community 171 - "Intro.tsx"
Cohesion: 0.40
Nodes (4): react, clamp, Intro(), TITLE_WORDS

### Community 172 - ".list_screenshots"
Cohesion: 0.23
Nodes (9): BedrockScreenshotService, Into, Option, Path, PathBuf, Result, Self, Vec (+1 more)

### Community 174 - "ImportLauncherView.svelte"
Cohesion: 0.20
Nodes (11): goToPreview(), openLauncher(), pickCustomRoot(), runDetection(), runImport(), toast(), JavaInstance, hideCape() (+3 more)

### Community 175 - "gl-bedrock/src/model.rs"
Cohesion: 0.29
Nodes (8): BedrockInstance, BedrockPack, BedrockWorld, OptionEntry, OptionKind, PackKind, Option, String

### Community 176 - "SettingsView.svelte"
Cohesion: 0.04
Nodes (27): live, saveFilterPref(), captureShortcutKeydown(), copySettingsSummary(), doReset(), doResetInner(), exportSettings(), exportSettingsInner() (+19 more)

### Community 177 - "run_client_auto_updates"
Cohesion: 0.25
Nodes (8): AppHandle, Option, Result, State, String, Vec, run_client_auto_updates(), update_instance_mods()

### Community 178 - "ModrinthClient"
Cohesion: 0.16
Nodes (19): MrVersion, facets_json(), html_decode(), ModrinthClient, parse_gallery_image(), parse_project(), parse_version(), parse_version_summary() (+11 more)

### Community 179 - "horizon_servers.rs"
Cohesion: 0.08
Nodes (74): IpAddr, S, config_of(), console_args(), copy_world(), create_blocking(), explain_failure(), has_pair() (+66 more)

### Community 180 - "make_art.py"
Cohesion: 0.50
Nodes (4): Image, lerp(), Generates the installer's side artwork (one BMP per DPI step). Run from…, render()

### Community 181 - "Round 2: apply the user's design-term and animation rules"
Cohesion: 0.40
Nodes (4): Ownership (same as round 1, disjoint), Round 2: apply the user's design-term and animation rules, Rules to apply, Tokens (CSS-A adds to :root in app.css, non-color only)

### Community 182 - "UtilitiesView.svelte"
Cohesion: 0.24
Nodes (4): optionIsOn(), optionValue(), setOptionValue(), toggleOption()

### Community 184 - "resolve_modrinth_node"
Cohesion: 0.23
Nodes (17): InstallPlan, PlannedFile, resolve_curseforge_plan(), resolve_modrinth_node(), resolve_modrinth_node_inner(), resolve_modrinth_plan(), Box, HashMap (+9 more)

### Community 185 - "launcher_import.rs"
Cohesion: 0.32
Nodes (11): detect_external_launchers(), import_instances(), ImportOutcome, preview_import(), JavaInstance, Option, Result, State (+3 more)

### Community 186 - "horizon_appearance.rs"
Cohesion: 0.11
Nodes (48): appearance_dir(), AppearanceFile, AppearanceUpdate, blocking(), check_id(), content_plays(), desktop_dir(), escape_exec() (+40 more)

### Community 187 - "horizon_registry.rs"
Cohesion: 0.08
Nodes (80): Map, Candidate, check_size(), check_world(), checksum_matches(), curseforge_candidate(), curseforge_hit(), curseforge_key() (+72 more)

### Community 188 - "DownloadRequest"
Cohesion: 0.36
Nodes (6): DownloadRequest, Into, PathBuf, Self, String, validate_rejects_empty_url()

### Community 189 - "horizon_datapacks.rs"
Cohesion: 0.22
Nodes (28): add_and_remove_roundtrip(), add_datapack(), check_pack_name(), check_zip_has_pack(), copy_dir(), DataPackEntry, disabled_packs(), disabled_packs_read_from_level_dat() (+20 more)

### Community 190 - "read_instance"
Cohesion: 0.39
Nodes (8): CfLoader, CfManifest, read_instance(), Option, Path, String, Vec, scan()

### Community 191 - "Glacier Launcher unslop plan"
Cohesion: 0.33
Nodes (5): After, Agents (disjoint ownership), Glacier Launcher unslop plan, Shared rules (all agents), USER OVERRIDE: NO COLOR CHANGES

### Community 192 - "LauncherRelease"
Cohesion: 0.31
Nodes (8): GitHubAsset, GitHubRelease, LauncherRelease, LauncherUpdateInfo, GitHubAsset, Option, String, Vec

### Community 193 - "src/client_library.rs"
Cohesion: 0.19
Nodes (16): encode_path(), index_url(), media_url(), parse_index(), parses_and_groups_by_version_and_name(), PathEntry, raw_url(), Result (+8 more)

### Community 194 - "assetMap"
Cohesion: 0.22
Nodes (8): assetMap, 33ab10fd-94a3-412b-9ea0-0e6d2639f76d, 349802e0-e54d-4841-a146-c2a4e8bf7db2, 540fe78c-f98d-40e1-be81-ff070bebd08e, 70470f64-cf59-4513-8db7-134e2ce54d25, a2cb97cf-3b32-423a-bf0e-d481f01b2469, b7c4fff3-3c10-4bb7-b938-00c4193c58ae, pageOrder

### Community 195 - "io_err"
Cohesion: 0.19
Nodes (12): io_err(), JavaError, Error, FnOnce, Into, PathBuf, String, ZipError (+4 more)

### Community 196 - "commands/client_library.rs"
Cohesion: 0.31
Nodes (14): ClientLibraryDownload, client_library_site_url(), client_library_versions(), get_client_library_packs(), install_client_library_download(), installed_path(), is_client_library_download_installed(), resource_packs_dir() (+6 more)

### Community 197 - "gl-java/src/util.rs"
Cohesion: 0.22
Nodes (8): http_client(), quote_arg(), Client, Path, Result, String, slug(), write_atomic()

### Community 198 - "GlacierClientVersion"
Cohesion: 0.46
Nodes (3): GlacierClientVersion, Path, PathBuf

### Community 199 - "assetMap"
Cohesion: 0.25
Nodes (7): assetMap, 05e95def-1fb8-4250-8d90-7ecc2dac6fb1, bce41192-e156-4f5d-945d-eb6f70099612, bf5a372f-7d54-4268-bd91-f3e492cdd212, c5aa8b65-530e-4e68-9882-292f6982abd3, dbd2ec0e-f804-40cd-a106-4262baf3a563, pageOrder

### Community 200 - "UnifiedMod"
Cohesion: 0.36
Nodes (10): fetch_versions(), Provider, From, Option, Result, String, Vec, search_mods() (+2 more)

### Community 201 - "DownloadClient"
Cohesion: 0.31
Nodes (4): DownloadClient, Client, Result, Self

### Community 202 - "Glacier Launcher — competitive improvement plan (2026-11-15)"
Cohesion: 0.22
Nodes (8): Glacier Launcher — competitive improvement plan (2026-11-15), Order & sizing, Phase 1 — Quick wins (one build at the end), Phase 2 — Bedrock robustness (LeviLauncher's strengths), Phase 3 — Glacier CLI (LeviLauncher), Phase 4 — Java/social layer (NoRisk's strengths), Phase 5 — Home redesign (CopperGolem), Phase 6 — Content market upgrades (beat all three)

### Community 203 - "detect.rs"
Cohesion: 0.36
Nodes (7): appdata(), detect_all(), instances_dir(), Option, Path, PathBuf, Vec

### Community 204 - "HorizonModsView.svelte"
Cohesion: 0.12
Nodes (12): createHorizonRunState(), refresh(), start(), dropFiles(), #each(), importFiles(), loadAllContent(), loadContent() (+4 more)

### Community 205 - "ModpacksView.svelte"
Cohesion: 0.16
Nodes (8): r(), doInstall(), fetchPacks(), install(), onSearchKey(), search(), setSource(), invalidatePrefix()

### Community 206 - "loader_map.rs"
Cohesion: 0.62
Nodes (6): from_atlauncher_loader_type(), from_curseforge_loader_name(), from_mmc_component_uid(), from_modrinth_loader(), ModLoaderKind, Option

### Community 207 - "Glacier Launcher — Revamp design contract"
Cohesion: 0.33
Nodes (5): Glacier Launcher — Revamp design contract, Rules, Tokens (already defined by revamp.css), Verification, Where the design system lives

### Community 208 - "bisect.cjs"
Cohesion: 0.40
Nodes (3): { compile }, fs, lines

### Community 209 - "bisect2.cjs"
Cohesion: 0.40
Nodes (3): { compile }, fs, lines

### Community 210 - "check-nesting.cjs"
Cohesion: 0.40
Nodes (4): fs, lines, pushTags, stack

### Community 211 - "check-svelte.cjs"
Cohesion: 0.40
Nodes (4): { compile }, files, fs, path

### Community 213 - "try-compile.cjs"
Cohesion: 0.50
Nodes (3): { compile }, fs, src

### Community 218 - "list_bedrock_packs"
Cohesion: 0.27
Nodes (10): dirs_captures_dir(), list_bedrock_packs(), list_bedrock_screenshots(), list_bedrock_worlds(), live_dir(), parse_pack_kind(), parse_pack_kind_pub(), PackKind (+2 more)

### Community 219 - "prewarm.ts"
Cohesion: 0.29
Nodes (4): Loader, loaders, PANEL_TO_VIEW, started

### Community 221 - "gl-bedrock/src/lib.rs"
Cohesion: 0.23
Nodes (14): backup_create_and_restore_roundtrip(), backup_with_nothing_present_errors(), instance_create_list_rename_delete_roundtrip(), instance_ids_deduplicate_on_slug_collision(), instance_switch_swaps_live_folders(), options_service_load_save_and_restore(), pack_service_lists_by_manifest_name(), restore_never_overwrites_without_a_prior_backup_safety_copy() (+6 more)

### Community 222 - ".new"
Cohesion: 0.50
Nodes (3): Result, Self, String

### Community 223 - "flash"
Cohesion: 0.32
Nodes (8): copyLog(), flash(), openLogDir(), saveLog(), shareLog(), stopGame(), textOf(), save()

## Ambiguous Edges - Review These
- `inventory-shell.md` → `scratch.txt (per-file special-character scratch dump)`  [AMBIGUOUS]
  scratch.txt · relation: references
- `PARITY.md (parity ledger)` → `scratch.txt (per-file special-character scratch dump)`  [AMBIGUOUS]
  scratch.txt · relation: references
- `README.md (Glacier Launcher overview)` → `scratch.txt (per-file special-character scratch dump)`  [AMBIGUOUS]
  scratch.txt · relation: references

## Knowledge Gaps
- **370 isolated node(s):** `fs`, `{ compile }`, `lines`, `fs`, `{ compile }` (+365 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1130 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **12 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **What is the exact relationship between `inventory-shell.md` and `scratch.txt (per-file special-character scratch dump)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **What is the exact relationship between `PARITY.md (parity ledger)` and `scratch.txt (per-file special-character scratch dump)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **What is the exact relationship between `README.md (Glacier Launcher overview)` and `scratch.txt (per-file special-character scratch dump)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **Why does `AppState` connect `AppState` to `launch.rs`, `gl-auth/src/lib.rs`, `utilities.rs`, `ai.rs`, `java_loaders.rs`, `BedrockInstanceService`, `themes.rs`, `sync_packs.rs`, `commands/tweaks.rs`, `commands/horizon_content.rs`, `worlds.rs`, `versions.rs`, `update.rs`, `horizon_instances.rs`, `modpack.rs`, `launchers.rs`, `clients.rs`, `src/notifications.rs`, `data_move.rs`, `logs.rs`, `java_screenshots.rs`, `run_client_auto_updates`, `bedrock_addons.rs`, `horizon_servers.rs`, `java_process.rs`, `launcher_import.rs`, `horizon_appearance.rs`, `horizon_registry.rs`, `DownloadQueue`, `horizon_datapacks.rs`, `commands/bedrock.rs`, `commands/client_library.rs`, `java_mods.rs`, `commands/java.rs`, `DiscordRpcService`, `SyncEngine`, `integrations.rs`, `commands/levilamina_mods.rs`, `.new`, `java_packs.rs`, `commands/glacier_client.rs`, `commands/skins.rs`?**
  _High betweenness centrality (0.474) - this node is a cross-community bridge._
- **Why does `BedrockInstanceService` connect `BedrockInstanceService` to `gl-bedrock/src/lib.rs`, `AppState`?**
  _High betweenness centrality (0.067) - this node is a cross-community bridge._
- **Why does `import_instances()` connect `launcher_import.rs` to `ImportCandidate`, `AppState`?**
  _High betweenness centrality (0.052) - this node is a cross-community bridge._
- **Are the 3 inferred relationships involving `[]` (e.g. with `t()` and `clearQuery()`) actually correct?**
  _`[]` has 3 INFERRED edges - model-reasoned connections that need verification._