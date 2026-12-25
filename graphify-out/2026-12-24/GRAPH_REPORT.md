# Graph Report - MinecraftLauncher  (2026-12-24)

## Corpus Check
- 437 files · ~1,914,480 words
- Verdict: corpus is large enough that graph structure adds value.

## Summary
- 6760 nodes · 18178 edges · 267 communities (243 shown, 15 thin omitted)
- Extraction: 98% EXTRACTED · 2% INFERRED · 0% AMBIGUOUS · INFERRED: 391 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `87b13d88`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- InstanceService
- CurseForgeClient
- launch.rs
- import.rs
- crash_fix.rs
- gl-auth/src/lib.rs
- utilities.rs
- gl-nbt/src/lib.rs
- java_loaders.rs
- lunar_badlion.rs
- backup.rs
- themes.rs
- GitHubApiCache
- sync_packs.rs
- gl-injection/src/lib.rs
- wu.rs
- cli.rs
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
- thumbnail.rs
- manifest.rs
- releases.rs
- frontend/package.json
- clients.rs
- mmc.rs
- src/notifications.rs
- tauri.conf.json
- options.rs
- gl-settings/src/lib.rs
- gl-modpack/src/hash.rs
- logs.rs
- PARITY.md (parity ledger)
- skin_library.rs
- src/bedrock.rs
- horizon.rs
- Footer.svelte
- src/pack_tools.rs
- Path
- LoaderClient
- games.rs
- flarial.rs
- bedrock_addons.rs
- mod_loader.rs
- video/package.json
- src/horizon_content.rs
- src/tweaks.rs
- processors.rs
- BedrockInstanceService
- ServersView.svelte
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
- java_resolve.rs
- OnboardingModal.svelte
- gl-clients/src/models.rs
- java_mods.rs
- TextCache
- mod_snapshot.rs
- console.rs
- Glacier Launcher 2.1: master plan
- gl-win32chrome/src/lib.rs
- commands/java.rs
- system.rs
- launcher.rs
- tooltip.ts
- discord.rs
- mod_provenance.rs
- SyncEngine
- compilerOptions
- ModpacksView.svelte
- integrations.rs
- io_err
- SyncPack
- latite.rs
- throwaway_host.rs
- src/levilamina_mods.rs
- commands/levilamina_mods.rs
- AppState
- assetMap
- Option
- SyncRegistry
- compilerOptions
- glacier-launcher
- GamesModsView.svelte
- gl-java/src/lib.rs
- commands/glacier_client.rs
- gl-games/src/packs.rs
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
- DownloadHandle
- package.json
- src/skins.rs
- build_tray_menu
- parse_version_db
- default.json
- patch_settings
- JavaInstance
- ModpackError
- inject_bedrock_client
- modpack.rs
- IntegrationError
- reachability.mjs
- gl-update/src/error.rs
- tsconfig.json
- assetMap
- interop.d.ts
- ai.rs
- svelte.config.js
- DownloadRequest
- commands/tweaks.rs
- transfer.rs
- client_updates.rs
- Prompt for the next chat
- storage.rs
- update.rs
- version.rs
- String
- gl-modpack/src/models.rs
- devDependencies
- modpack_transfer.rs
- launchers.rs
- install_service.rs
- theme.ts
- dll_history.rs
- Release.tsx
- assetMap
- Clients.tsx
- assetMap
- dependencies
- scripts
- user_error.rs
- ProcessRegistry
- HorizonLayout
- Speed.tsx
- Intro.tsx
- ImportLauncherView.svelte
- music.py
- settings.ts
- auth.rs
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
- effective.rs
- horizon_datapacks.rs
- read_instance
- Glacier Launcher unslop plan
- LauncherRelease
- src/client_library.rs
- assetMap
- onKey
- commands/client_library.rs
- reuse.rs
- GlacierClientVersion
- assetMap
- UnifiedMod
- DownloadClient
- Glacier Launcher — competitive improvement plan (2026-11-15)
- SystemCheckView.svelte
- HorizonModsView.svelte
- bench.mjs
- src/repair.rs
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
- data_move.rs
- src/java.rs
- prewarm.ts
- tauriCoreShim.ts
- runtime_download.rs
- gl-bedrock/src/util.rs
- settingsStore.test.mjs
- store.rs
- check
- zipsafe.rs
- catalog.rs
- java_packs.rs
- gl-clients/src/hash.rs
- Diagnosis
- String
- .export_world
- ModTarget
- news.rs
- mod_fit.rs
- commands/horizon_content.rs
- src/mods.rs
- Result
- java_screenshots.rs
- safe_join
- saves.rs
- CrashFixDialog.svelte
- pull
- io_err
- say
- detect.rs
- OtherHasher
- loader_map.rs
- flash
- patcher.rs
- settingsStore.ts
- get_string
- SyncReport
- vite.config.ts
- release.rs
- write_level_dat_summary
- Result
- safety.rs
- settings_file.rs
- pipeline.rs
- parse_sha256sums
- Writer
- Result
- instance_service.rs
- ClientDownloadState
- pump

## God Nodes (most connected - your core abstractions)
1. `AppState` - 454 edges
2. `[]` - 55 edges
3. `InstanceService` - 47 edges
4. `DownloadQueue` - 39 edges
5. `Paths` - 36 edges
6. `BedrockInstanceService` - 33 edges
7. `DownloadRequest` - 30 edges
8. `io_err()` - 30 edges
9. `horizon_registry_install()` - 29 edges
10. `SyncReport` - 28 edges

## Surprising Connections (you probably didn't know these)
- `frontend/README.md (Svelte+Vite template doc)` --semantically_similar_to--> `Glacier Launcher (product)`  [INFERRED] [semantically similar]
  frontend/README.md → README.md
- `ensure_server_jar()` --calls--> `hashes_equal()`  [INFERRED]
  src-tauri/src/commands/launchers.rs → crates/gl-clients/src/hash.rs
- `parse_new_server()` --calls--> `text()`  [INFERRED]
  src-tauri/src/commands/horizon_servers.rs → crates/gl-games/src/packs.rs
- `check_edit()` --calls--> `within()`  [INFERRED]
  crates/gl-games/src/packs.rs → src-tauri/src/commands/storage.rs
- `backup_then_restore_round_trips_with_a_safety_backup()` --calls--> `backup()`  [INFERRED]
  crates/gl-games/src/saves.rs → src-tauri/src/cli.rs

## Import Cycles
- 2-file cycle: `crates/gl-bedrock/src/instance.rs -> crates/gl-bedrock/src/transfer.rs -> crates/gl-bedrock/src/instance.rs`

## Hyperedges (group relationships)
- **No path to install a current Bedrock build (GdkArchiveService + StoreInstallService + WU cap)** — concept_gdkarchiveservice, concept_storeinstallservice, concept_wu_rs [EXTRACTED 1.00]
- **CI/build verification gates for the cutover commit** — github_workflows_ci, github_workflows_build, concept_cutover_commit [EXTRACTED 1.00]
- **Transcription ledger and its supporting line-range inventories** — parity, docs_inventory_shell, docs_inventory_bedrock_panels, docs_inventory_bedrock_services [EXTRACTED 1.00]

## Communities (267 total, 15 thin omitted)

### Community 0 - "InstanceService"
Cohesion: 0.23
Nodes (8): copy_dir_recursive(), ensure_layout(), InstanceService, JavaInstance, Path, PathBuf, Self, walk_dir()

### Community 1 - "CurseForgeClient"
Cohesion: 0.17
Nodes (18): CurseForgeClient, game_versions_of(), html_decode(), parse_addon(), parse_file(), parses_search_addon_fixture(), Client, Into (+10 more)

### Community 2 - "launch.rs"
Cohesion: 0.08
Nodes (72): a_refresh_also_renews_the_saved_account(), a_refresh_that_ends_after_an_account_switch_leaves_the_new_account_active(), apply_refreshed_tokens(), cancel_launch(), console_stop_game(), emit_java_log_line(), emit_log(), emit_status() (+64 more)

### Community 3 - "import.rs"
Cohesion: 0.06
Nodes (61): copy_dir_recursive(), extract_to_temp(), import_content(), import_packs(), import_world(), ImportOutcome, imports_mcaddon_bundle_routes_by_module_type(), imports_mcpack_by_resource_module_type() (+53 more)

### Community 4 - "crash_fix.rs"
Cohesion: 0.14
Nodes (49): a_failed_swap_leaves_the_mods_folder_as_it_was(), a_replaced_mod_comes_back_with_undo(), apply_crash_fix(), Change, change_settings(), CrashReport, current_max(), diagnose_crash() (+41 more)

### Community 5 - "gl-auth/src/lib.rs"
Cohesion: 0.06
Nodes (56): B, authenticate_with_minecraft(), AuthError, DisplayClaims, exchange_code(), exchange_code_against_live_endpoint(), exchange_code_for_live_token(), exchange_for_xbl_token() (+48 more)

### Community 6 - "utilities.rs"
Cohesion: 0.06
Nodes (81): blank_entry(), decide_update(), decide_update_detects_matching_and_changed_hash(), hash_and_size(), head_matches_recorded_size(), index_path(), kind_for_extension(), library_dir() (+73 more)

### Community 7 - "gl-nbt/src/lib.rs"
Cohesion: 0.11
Nodes (30): apply_summary_to_root(), find_byte(), find_int(), gzip_compress(), gzip_decompress(), gzip_helpers_round_trip(), level_dat_rejects_bad_header(), level_dat_round_trip_with_header() (+22 more)

### Community 8 - "java_loaders.rs"
Cohesion: 0.27
Nodes (19): get_instance_loader(), install_loader(), InstanceLoaderDto, java_root_dir(), list_loader_versions(), LoaderInstallProgress, meta_loader_versions(), parse_loader() (+11 more)

### Community 9 - "lunar_badlion.rs"
Cohesion: 0.21
Nodes (19): detect(), detects_lunar_exe_at_known_path(), DirectLaunchFiles, find_badlion(), find_lunar(), find_lunar_jre(), list_version_dirs(), lists_offline_versions_sorted_descending() (+11 more)

### Community 10 - "backup.rs"
Cohesion: 0.15
Nodes (24): BackupDiff, BedrockBackupService, BedrockRoot, fake_auto_backup(), incremental_mirror(), incremental_mirror_copies_only_changed_files(), IncrementalReport, is_auto_backup() (+16 more)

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
Cohesion: 0.06
Nodes (51): c_void, activate_application(), enable_debug_privilege(), find_process_by_name(), find_processes_by_name(), grant_uwp_access(), inject_dll(), inject_rejects_missing_dll_before_touching_win32() (+43 more)

### Community 15 - "wu.rs"
Cohesion: 0.15
Nodes (28): client(), describe_send_error(), extract_appx(), fetch_updates(), find_text(), generic_version(), get_auth_cookie(), get_download_url() (+20 more)

### Community 16 - "cli.rs"
Cohesion: 0.11
Nodes (43): only_ten_automatic_backups_stay_and_damaged_ones_are_skipped(), absolute_in(), args(), attach_console(), backup(), backup_bedrock(), Cli, created() (+35 more)

### Community 17 - "App.svelte"
Cohesion: 0.07
Nodes (13): i(), [], lang, resetFilters(), setShowUnfit(), busyKeys, Entry, inflight (+5 more)

### Community 18 - "worlds.rs"
Cohesion: 0.08
Nodes (66): copy_dir_recursive(), delete_pack(), dir_size(), import_a_loose_shaderpack_folder(), import_list_delete_a_zip_pack(), import_pack(), importing_a_missing_source_is_an_error(), list_packs() (+58 more)

### Community 19 - "tests.rs"
Cohesion: 0.24
Nodes (15): dir_link_apply_with_keep_existing_then_detach_materialize_round_trips_no_data_loss(), dir_link_conflict_requires_explicit_adopt_strategy(), dry_run_summary_counts_conflicts_and_would_change_without_touching_disk(), file_copy_apply_and_detach_discard(), instance_dirs(), make_pack(), mods_target_reports_missing_and_present(), options_txt_merge_preserves_key_order_and_untouched_local_keys() (+7 more)

### Community 20 - "levilamina.rs"
Cohesion: 0.06
Nodes (60): detects_not_found_payload(), falls_back_to_first_zip_when_no_windows_asset(), get_text_cached(), GitHubAsset, GitHubRelease, mod_asset_prefers_zip_over_other_files(), parse_release(), parses_release_and_picks_windows_zip() (+52 more)

### Community 21 - "versions.rs"
Cohesion: 0.14
Nodes (41): an_unpackable_mirror_entry_does_not_hide_an_installable_build(), available_free_space(), delete_latite_version(), delete_vanilla_bedrock_version(), download_latite_version(), download_vanilla_bedrock_version(), ensure_disk_space(), installed_latite_versions() (+33 more)

### Community 22 - "mod_analyzer.rs"
Cohesion: 0.16
Nodes (30): analyze(), analyze_dir(), analyzes_fabric_mod_json(), analyzes_forge_mods_toml(), built_ins(), capture(), delete_mod(), is_disabled_jar() (+22 more)

### Community 23 - "@tauri-apps/plugin-dialog"
Cohesion: 0.07
Nodes (20): busy, formatBytes(), loadError, message, messageIsError, move(), pickDestination(), refresh() (+12 more)

### Community 24 - "horizon_instances.rs"
Cohesion: 0.11
Nodes (72): active_game_version(), add_instance(), add_pack_instance(), collect(), copy_tree(), CreateArgs, default_instance_cannot_be_removed(), default_record() (+64 more)

### Community 26 - "server_ping.rs"
Cohesion: 0.08
Nodes (51): extract_between(), LanGame, parse_lan_packet(), parses_well_formed_lan_packet(), Option, Result, String, Vec (+43 more)

### Community 27 - "thumbnail.rs"
Cohesion: 0.17
Nodes (18): corrupt_source_is_an_error_not_a_panic(), different_edge_or_changed_source_gets_new_key(), generates_small_jpeg_and_reuses_it(), Into, Path, PathBuf, Result, Self (+10 more)

### Community 28 - "manifest.rs"
Cohesion: 0.17
Nodes (23): a_pack_with_an_escaping_path_or_plain_http_is_refused(), errors_when_manifest_missing(), extract_mrpack_overrides(), extracts_overrides_and_skips_escapes(), is_plain_relative(), loader_profile_id(), parse_curseforge_manifest(), parse_loader_id() (+15 more)

### Community 29 - "releases.rs"
Cohesion: 0.15
Nodes (21): asset_prefers_exe_over_other_files(), fixture(), no_update_when_current_is_latest(), only_a_well_formed_sha256_digest_counts(), pick_asset(), pick_update(), picks_newest_non_draft_with_newer_version(), recent_releases() (+13 more)

### Community 30 - "frontend/package.json"
Cohesion: 0.13
Nodes (14): typescript, name, private, type, version, @fortawesome/fontawesome-free, skinview3d, svelte-check (+6 more)

### Community 31 - "clients.rs"
Cohesion: 0.14
Nodes (53): LeviLaminaRelease, OderSoDllEntry, active_oderso_dll(), check_client_updates(), check_flarial_dll_up_to_date(), check_levilamina_up_to_date(), check_oderso_up_to_date(), client_support() (+45 more)

### Community 32 - "mmc.rs"
Cohesion: 0.38
Nodes (11): MmcComponent, MmcPack, parse_instance_cfg_name(), read_instance(), Option, Path, Result, String (+3 more)

### Community 33 - "src/notifications.rs"
Cohesion: 0.14
Nodes (22): AppNotification, detached(), ids_are_unique_and_guid_n_shaped(), items_come_back_newest_first(), mark_all_read_clears_the_count(), new_id(), note(), notifications_path() (+14 more)

### Community 34 - "tauri.conf.json"
Cohesion: 0.05
Nodes (37): debugApplicationIdSuffix, app, security, trayIcon, windows, enable, scope, build (+29 more)

### Community 35 - "options.rs"
Cohesion: 0.12
Nodes (22): append_ext(), BedrockOptionsService, find_meta(), infer_kind(), known_keys(), Meta, prettify(), quick_settings_accept_unlimited_and_refuse_out_of_range() (+14 more)

### Community 36 - "gl-settings/src/lib.rs"
Cohesion: 0.10
Nodes (51): a_corrupt_file_is_replaced_by_the_last_good_copy(), a_malformed_patch_fails_instead_of_resetting_anything(), a_patch_changes_only_the_keys_it_names(), a_reset_keeps_accounts_and_servers_and_resets_preferences(), backup_path(), cache_dir(), default_backup_keep_last(), default_settings_round_trip_through_persistence() (+43 more)

### Community 37 - "gl-modpack/src/hash.rs"
Cohesion: 0.09
Nodes (43): add_dir_to_zip(), add_file_to_zip(), export_curseforge(), loader_id(), Path, PathBuf, Result, SimpleFileOptions (+35 more)

### Community 38 - "logs.rs"
Cohesion: 0.14
Nodes (39): chrono_like_day(), civil_from_days(), CrashReportInfo, day_to_iso(), days_from_civil(), export_support_bundle(), get_stats_summary(), latest_java_crash_report() (+31 more)

### Community 39 - "PARITY.md (parity ledger)"
Cohesion: 0.13
Nodes (25): Bedrock-first, then Java (order of work), BedrockContentView merged-panels defect (Worlds/Packs/Backups/Screenshots), BedrockTabs (bottom tab strip, Home.BigFeatures.cs:54-75), Missing com.mojang root resolution (highest-risk finding), Console window rendered main app (console.html missing bug), rust-tauri-cutover branch cutover commit, GdkArchiveService (Bedrock GDK version source), gl-injection crate (Win32 DLL injection port) (+17 more)

### Community 40 - "skin_library.rs"
Cohesion: 0.17
Nodes (25): add_from_file(), add_from_username(), base64_decode(), base64_roundtrip_matches_known_vector(), delete_skin(), list_skins(), MojangProfileByName, resolve_skin_texture() (+17 more)

### Community 41 - "src/bedrock.rs"
Cohesion: 0.08
Nodes (49): Command, activate_via_com(), BedrockPackageInfo, connect_external_server(), escape_data_string(), extract_application_id(), find_game_process(), find_game_process_for() (+41 more)

### Community 42 - "horizon.rs"
Cohesion: 0.11
Nodes (24): build_commit(), build_id(), build_id_is_slugged_and_digest_suffixed(), commit_of_release(), HorizonRelease, is_game_release(), is_short_sha(), missing_windows_zip_is_an_error() (+16 more)

### Community 43 - "Footer.svelte"
Cohesion: 0.06
Nodes (31): avatarSrc, clientIconClass, clientImage, clientLabel, discordSignedIn, displayName(), effectiveProfile, errorText() (+23 more)

### Community 44 - "src/pack_tools.rs"
Cohesion: 0.05
Nodes (101): ColorType, bedrock_back_to_java_round_trips_the_textures(), bedrock_name(), ConvertReport, file_names(), file_stem(), has(), invalid() (+93 more)

### Community 45 - "Path"
Cohesion: 0.22
Nodes (18): find_client_root(), find_official_install(), find_official_install_with(), has_prepared_sounds(), has_size(), has_sound_objects(), has_vanilla(), is_built() (+10 more)

### Community 46 - "LoaderClient"
Cohesion: 0.18
Nodes (13): extract_xml_tag_values(), extracts_xml_versions(), is_pre_release(), LoaderClient, Client, Result, Self, String (+5 more)

### Community 47 - "games.rs"
Cohesion: 0.10
Nodes (74): Detail, Installed, blocking(), Busy, cache(), current(), download(), edit_data() (+66 more)

### Community 48 - "flarial.rs"
Cohesion: 0.19
Nodes (11): fetch_remote_hash(), local_hash(), local_hash_matches_known_file_contents(), parse_remote_hash(), parses_release_hash_from_fixture(), Client, Option, Path (+3 more)

### Community 49 - "bedrock_addons.rs"
Cohesion: 0.24
Nodes (28): BedrockAddonInstallResult, check_bedrock_pack_conflicts(), copy_dir_recursive(), default_dir_name_for_class(), extract_to_temp(), find_pack_conflicts(), install_bedrock_addon(), install_into_class_dir() (+20 more)

### Community 50 - "mod_loader.rs"
Cohesion: 0.27
Nodes (27): download_forge_installer(), download_install_libraries(), download_neoforge_installer(), download_via_queue(), install_fabric(), install_forge(), install_from_installer_jar(), install_neoforge() (+19 more)

### Community 51 - "video/package.json"
Cohesion: 0.09
Nodes (22): react-dom, @remotion/cli, @remotion/google-fonts, @remotion/transitions, @types/react, dependencies, react, react-dom (+14 more)

### Community 52 - "src/horizon_content.rs"
Cohesion: 0.11
Nodes (38): browser_projects(), browser_records(), ContentEntry, ContentKind, copy_dir(), display_name(), ensure_kind_dir(), env_lines_parse_and_reject_bad_names() (+30 more)

### Community 53 - "src/tweaks.rs"
Cohesion: 0.19
Nodes (22): BedrockManifest, BedrockManifestHeader, BedrockManifestModule, BedrockTweaksIndex, build_bedrock_manifest(), builds_manifest_for_single_pack(), flatten_vanilla(), flattens_vanilla_categories_recursively() (+14 more)

### Community 54 - "processors.rs"
Cohesion: 0.20
Nodes (14): make_jar_with_manifest(), parse_main_class(), ProcessorContext, read_main_class(), reads_main_class_from_manifest(), resolve_token_extracts_installer_relative_data_file(), Option, Path (+6 more)

### Community 55 - "BedrockInstanceService"
Cohesion: 0.14
Nodes (26): apply_folder_set(), BedrockInstanceService, duplicating_copies_all_data_and_keeps_both_instances_listed(), failed_duplicate_leaves_no_folder_and_no_entry(), failed_index_write_restores_live_and_active_instance(), folder_set_swap_rolls_back_earlier_folders_when_a_later_one_fails(), in_folder(), IndexFile (+18 more)

### Community 56 - "ServersView.svelte"
Cohesion: 0.06
Nodes (30): deleteSelected(), applyScreenshots(), closeLightbox(), copyScreenshotToClipboard(), doExportSelected(), exportSelected(), lightboxKeydown(), lightboxNext() (+22 more)

### Community 57 - "collector"
Cohesion: 0.18
Nodes (18): collector(), enough_time_but_not_enough_delta_is_suppressed(), first_update_always_reported(), reports_once_interval_and_delta_both_satisfied(), Duration, F, FnMut, Instant (+10 more)

### Community 58 - "version_service.rs"
Cohesion: 0.20
Nodes (20): a_version_json_without_its_jar_is_not_listed_as_installed(), annotate_installed(), cache_entries(), CachedVersion, dirs_home(), load_cache_file(), ManifestLatest, ManifestRoot (+12 more)

### Community 59 - "jar_inspect.rs"
Cohesion: 0.17
Nodes (22): analyze(), analyze_flags_duplicate_ids_and_missing_deps(), find_toml_string(), is_built_in(), parse_fabric(), parse_forge(), parses_fabric_mod_json_fixture(), parses_forge_mods_toml_fixture_and_extracts_required_deps() (+14 more)

### Community 60 - "DownloadQueue"
Cohesion: 0.12
Nodes (25): a_history_file_from_before_mirrors_still_loads(), clear_finished_keeps_queued_entries(), DownloadQueue, HistoryStore, load_history(), new_entry_starts_queued_with_zero_progress(), now_unix_ms(), pausing_a_download_that_finished_before_the_pause_request_is_a_no_op() (+17 more)

### Community 61 - "list_jar_names"
Cohesion: 0.60
Nodes (5): list_jar_names(), mod_filenames(), Path, String, Vec

### Community 62 - "paths.rs"
Cohesion: 0.08
Nodes (46): BedrockError, IoContext, Error, Into, PathBuf, Result, String, T (+38 more)

### Community 63 - "src/glacier_client.rs"
Cohesion: 0.17
Nodes (14): fetch_download_counts(), fetch_manifest(), glacier_dir(), installed_size_bytes(), parse_manifest(), parses_manifest_camel_case_fields(), require_installed(), Client (+6 more)

### Community 64 - "gl-download/src/download.rs"
Cohesion: 0.17
Nodes (27): backoff_for(), commit(), content_range_total(), download_file(), download_from_mirrors(), download_once(), download_with_retry(), DownloadOutcome (+19 more)

### Community 65 - "[]"
Cohesion: 0.07
Nodes (24): [], autoClose, clearedBefore, confirmingStop, counts, crashSeen, edition, follow (+16 more)

### Community 66 - "gl-persistence/src/lib.rs"
Cohesion: 0.12
Nodes (27): append_extension(), Envelope, load(), no_leftover_temp_file_after_write(), PersistError, quarantine_corrupt(), round_trips_through_atomic_write_and_load(), Error (+19 more)

### Community 67 - "commands/bedrock.rs"
Cohesion: 0.07
Nodes (75): BedrockBackup, BedrockInstance, BedrockPack, BedrockWorld, OptionEntry, OptionKind, PackKind, Option (+67 more)

### Community 68 - "gdk.rs"
Cohesion: 0.15
Nodes (27): a_missing_or_odd_digest_yields_no_hash_rather_than_a_bad_one(), an_error_body_is_an_empty_list_not_a_failure(), fetch_archive_api(), fetch_historical(), https_is_preferred_and_only_https_addresses_become_mirrors(), install_block(), is_four_part_numeric(), is_https() (+19 more)

### Community 69 - "java_resolve.rs"
Cohesion: 0.17
Nodes (27): a_runtime_in_the_old_location_is_still_found(), a_wrong_java_is_never_picked_so_the_right_one_gets_downloaded(), bundled_javaw(), component_major(), ensure_java(), is_compatible(), java_8_games_need_exactly_8_and_newer_ones_prefer_exact(), JavaSearch (+19 more)

### Community 70 - "OnboardingModal.svelte"
Cohesion: 0.14
Nodes (10): LanguageOption, LANGUAGES, t(), Table, toggle(), finish(), handleKeydown(), on (+2 more)

### Community 71 - "gl-clients/src/models.rs"
Cohesion: 0.23
Nodes (10): ClientInfo, ClientLibraryDownload, ClientLibraryPack, ClientType, default_kind(), GlacierLauncherMeta, GlacierManifest, Option (+2 more)

### Community 72 - "java_mods.rs"
Cohesion: 0.16
Nodes (49): check_java_mod_updates(), client_mod_prefix(), delete_java_mod(), diff_java_instances(), download_forge_installer(), download_neoforge_installer(), ensure_client_mod_installed(), game_in_version_id() (+41 more)

### Community 73 - "TextCache"
Cohesion: 0.19
Nodes (13): overwrite_replaces_previous_body(), Duration, Into, Option, Path, PathBuf, Result, Self (+5 more)

### Community 74 - "mod_snapshot.rs"
Cohesion: 0.26
Nodes (20): create_snapshot(), list_snapshots(), Manifest, mod_jar_names(), new_id(), now_unix(), prune_keeps_newest(), prune_snapshots() (+12 more)

### Community 75 - "console.rs"
Cohesion: 0.16
Nodes (32): bedrock_content_log_dir(), bedrock_log_dirs(), bedrock_log_sources(), begin(), console_snapshot(), ConsoleLine, ConsoleSnapshot, current_edition() (+24 more)

### Community 76 - "Glacier Launcher 2.1: master plan"
Cohesion: 0.10
Nodes (20): 0. Progress, 1. Where things stand (before Phase 1), 2. What is broken, 3. What looks wrong, screen by screen, 3b. Every screen must be reachable, 3c. Backend work that has no button yet, 4. New features, taken from the competition, 5. Phases (+12 more)

### Community 77 - "gl-win32chrome/src/lib.rs"
Cohesion: 0.17
Nodes (12): apply_chrome(), hit_test(), hittest_from_lparam(), hittest_subclass_proc(), HitTestResult, install_resize_hittest(), Option, WinResult (+4 more)

### Community 78 - "commands/java.rs"
Cohesion: 0.15
Nodes (44): JvmPreset, clear_instance_icon(), create_java_instance(), create_java_instance_from_template(), delete_java_instance(), duplicate_java_instance(), export_java_instance(), export_java_modpack() (+36 more)

### Community 79 - "system.rs"
Cohesion: 0.06
Nodes (86): check_one(), CheckId, CheckResult, CheckStatus, ctx(), defender_only_lists_missing_folders(), defender_query_failure_is_warn_not_fix(), developer_mode_off_opens_settings_only() (+78 more)

### Community 80 - "launcher.rs"
Cohesion: 0.10
Nodes (55): a_missing_client_jar_blocks_the_launch_but_a_missing_native_jar_does_not(), an_install_missing_a_jar_or_library_is_not_installed(), broken_version_in_chain(), build_classpath(), build_game_args(), build_jvm_args(), cache_path(), changed_version_json_rebuilds_classpath() (+47 more)

### Community 81 - "tooltip.ts"
Cohesion: 0.25
Nodes (11): app, delayMs(), el(), enter(), find(), hide(), installTooltips(), place() (+3 more)

### Community 82 - "discord.rs"
Cohesion: 0.11
Nodes (32): a_game_started_while_presence_is_off_shows_once_it_is_turned_on(), bedrock_client_name(), Card, closing_one_game_goes_back_to_the_other_with_its_own_time(), Config, connect(), DiscordRpcService, Edition (+24 more)

### Community 83 - "mod_provenance.rs"
Cohesion: 0.30
Nodes (18): corrupt_store_falls_back_to_empty_rather_than_panicking(), load(), missing_store_yields_empty_default(), ModProvenance, ModSource, ProvenanceStore, record(), record_load_remove_roundtrip() (+10 more)

### Community 84 - "SyncEngine"
Cohesion: 0.38
Nodes (7): HashMap, Path, PathBuf, Result, Self, String, SyncEngine

### Community 85 - "compilerOptions"
Cohesion: 0.12
Nodes (16): compilerOptions, allowImportingTsExtensions, erasableSyntaxOnly, lib, module, moduleDetection, noEmit, noFallthroughCasesInSwitch (+8 more)

### Community 86 - "ModpacksView.svelte"
Cohesion: 0.25
Nodes (7): doInstall(), fetchPacks(), install(), onSearchKey(), search(), setSource(), invalidatePrefix()

### Community 87 - "integrations.rs"
Cohesion: 0.17
Nodes (27): accept_oauth_code(), discord_config(), discord_playing_until_exit(), discord_preview(), discord_status(), discord_token_fields(), DiscordPreview, DiscordProfile (+19 more)

### Community 88 - "io_err"
Cohesion: 0.22
Nodes (20): io_err(), Error, Fn, Path, PathBuf, String, SyncError, apply() (+12 more)

### Community 89 - "SyncPack"
Cohesion: 0.20
Nodes (12): AdoptStrategy, MergeFormat, Option, String, Vec, SyncPack, SyncTarget, VersionOverride (+4 more)

### Community 90 - "latite.rs"
Cohesion: 0.28
Nodes (14): dll_file_name(), falls_back_to_name_and_date_for_non_standard_tags(), format_display_name(), format_published_at(), LatiteVersion, list_versions(), parse_latite_tag(), parse_versions() (+6 more)

### Community 91 - "throwaway_host.rs"
Cohesion: 0.25
Nodes (12): HostGuard, injecting_into_a_dead_process_fails_cleanly(), injects_a_real_dll_into_a_throwaway_process(), missing_dll_is_reported_before_touching_the_process(), process_lookup_finds_a_spawned_host_and_loses_it_after_exit(), Child, Drop, PathBuf (+4 more)

### Community 92 - "src/levilamina_mods.rs"
Cohesion: 0.09
Nodes (55): a_bad_import_keeps_the_previous_mod(), a_failed_swap_puts_the_old_mod_back(), base_id(), BuildEntry, check_manifest(), client_asset_url(), copy_folder(), Detail (+47 more)

### Community 93 - "commands/levilamina_mods.rs"
Cohesion: 0.17
Nodes (34): ClientsError, Error, String, levilamina_error(), delete_levilamina_mod(), delete_local_levilamina_mod(), disabled_root(), download_levilamina_mod() (+26 more)

### Community 94 - "AppState"
Cohesion: 0.10
Nodes (37): AppNotification, JavaInstanceService, JavaVersionService, cancel_download(), clear_finished_downloads(), DownloadEntryDto, list_downloads(), pause_download() (+29 more)

### Community 95 - "assetMap"
Cohesion: 0.11
Nodes (17): assetMap, 16831b32-6b23-40f3-98cd-2f94ccb7b260, 22079469-f41b-4d52-9bcd-fbe96311658f, 305e1a22-1c0f-4e35-9c99-4fb7f930f17d, 3ac4d450-b09f-48ff-9492-561795ce8244, 502663df-0919-4acf-a3db-1cd1957a9751, 55a8ecaa-51e2-42aa-9184-500755bc9bc4, 5d5e7a80-e1a7-4bf7-90e6-ffc2b3cb0cff (+9 more)

### Community 96 - "Option"
Cohesion: 0.12
Nodes (19): BuildRecord, decode_entity(), InstallState, java_home_from_javaw(), java_home_is_the_folder_above_bin(), launch_args(), launch_args_match_the_documented_flags(), layout_paths_are_under_root() (+11 more)

### Community 97 - "SyncRegistry"
Cohesion: 0.22
Nodes (7): Mutex, Path, PathBuf, Result, Self, Vec, SyncRegistry

### Community 98 - "compilerOptions"
Cohesion: 0.13
Nodes (14): compilerOptions, allowArbitraryExtensions, allowJs, checkJs, module, moduleDetection, noEmit, target (+6 more)

### Community 99 - "glacier-launcher"
Cohesion: 0.21
Nodes (17): gl-auth, gl-bedrock, gl-clients, gl-download, gl-games, gl-injection, gl-integrations, gl-java (+9 more)

### Community 100 - "GamesModsView.svelte"
Cohesion: 0.04
Nodes (45): ActivePack, asset(), Game, GameMod, gameMods, GamePack, GamePackDetail, gamePacks (+37 more)

### Community 101 - "gl-java/src/lib.rs"
Cohesion: 0.22
Nodes (18): read_version_profile(), build_classpath_excludes_natives_and_dedupes(), build_game_args_fullscreen_takes_priority_over_custom_resolution(), build_game_args_substitutes_and_appends_resolution_and_server(), build_jvm_args_clamps_ram_to_documented_bounds(), build_jvm_args_honors_quoted_values_with_spaces(), build_jvm_args_substitutes_and_filters_classpath_placeholder(), inherited_profile_without_jar_uses_vanilla_root_jar() (+10 more)

### Community 102 - "commands/glacier_client.rs"
Cohesion: 0.27
Nodes (14): get_glacier_download_counts(), get_glacier_manifest(), glacier_installed_size_bytes(), install_glacier_client(), launch_glacier_client(), AppHandle, HashMap, Option (+6 more)

### Community 103 - "gl-games/src/packs.rs"
Cohesion: 0.14
Nodes (57): png(), Vec, Active, check_edit(), check_picture(), check_text(), Clash, create() (+49 more)

### Community 104 - "gl-integrations/src/models.rs"
Cohesion: 0.15
Nodes (18): get_announcement(), Client, Option, Announcement, AppNotification, CapeInfo, default_icon(), default_kind() (+10 more)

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
Nodes (13): DllEntry, list_dlls(), parse_dll_list(), parses_and_sorts_dll_entries_newest_first(), raw_url(), Client, Ordering, Result (+5 more)

### Community 110 - "InstallProfile"
Cohesion: 0.15
Nodes (16): DataSides, DataValue, InstallLibrary, InstallProfile, LibraryArtifact, LibraryDownloads, parses_real_shape(), Processor (+8 more)

### Community 111 - ".parse"
Cohesion: 0.21
Nodes (9): MavenCoordinate, parses_basic_coordinate(), parses_classifier_and_extension(), parses_extension_without_classifier(), Option, Result, Self, String (+1 more)

### Community 112 - "DownloadError"
Cohesion: 0.24
Nodes (8): exhausted(), DownloadError, Box, Error, Into, PathBuf, Self, String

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

### Community 118 - "DownloadHandle"
Cohesion: 0.15
Nodes (15): DownloadEntry, DownloadHandle, DownloadStatus, HistoryRecord, RegistryEntry, Arc, AtomicBool, CancellationToken (+7 more)

### Community 119 - "package.json"
Cohesion: 0.25
Nodes (7): description, name, private, scripts, build, dev, version

### Community 120 - "src/skins.rs"
Cohesion: 0.22
Nodes (14): ApiErrorBody, extract_api_message(), get_capes(), hide_cape(), ProfileResponse, RawCape, reset_skin(), Client (+6 more)

### Community 121 - "build_tray_menu"
Cohesion: 0.24
Nodes (13): Menu, apply_native_window_chrome(), build_tray_menu(), refresh_tray_menu(), AppHandle, Result, String, Vec (+5 more)

### Community 122 - "parse_version_db"
Cohesion: 0.32
Nodes (12): fetch_text(), first_seen_wins_on_duplicate_key(), list_versions(), list_versions_cached(), parse_version_db(), Client, Result, String (+4 more)

### Community 123 - "default.json"
Cohesion: 0.33
Nodes (5): description, identifier, permissions, $schema, windows

### Community 124 - "patch_settings"
Cohesion: 0.29
Nodes (10): for_window(), forward_changes(), get_settings(), patch_settings(), AppHandle, LauncherSettings, Map, Result (+2 more)

### Community 125 - "JavaInstance"
Cohesion: 0.22
Nodes (9): InstanceSettings, JavaInstance, JavaVersion, ModLoaderKind, InstanceSettings, ModLoaderKind, Option, String (+1 more)

### Community 126 - "ModpackError"
Cohesion: 0.50
Nodes (4): ModpackError, Error, String, ZipError

### Community 127 - "inject_bedrock_client"
Cohesion: 0.40
Nodes (3): inject_bedrock_client(), Result, String

### Community 128 - "modpack.rs"
Cohesion: 0.25
Nodes (24): check_modpack_updates(), extract_overrides(), install_curseforge_modpack(), install_modrinth_modpack(), ModpackInstallResult, ModpackUpdateStatus, pack_source_path(), PackManifestIds (+16 more)

### Community 129 - "IntegrationError"
Cohesion: 0.67
Nodes (3): IntegrationError, Error, String

### Community 130 - "reachability.mjs"
Cohesion: 0.15
Nodes (15): args, blocked, crawl(), editions, evaluate(), exceptions, EXPECTED, keepEdition() (+7 more)

### Community 133 - "assetMap"
Cohesion: 0.13
Nodes (14): assetMap, 0065512d-2d54-4f04-9178-1191ad384916, 047cf697-8f73-43a6-ac64-cdee0ce0565a, 329398a1-10b2-4004-9de6-00f6ad30430f, 39856fc1-7863-40fd-9190-5f123f60135a, 41d69137-4312-4671-80e2-72ffbc1af0b7, 4a120f85-6395-400f-801d-45c84cc7f1af, 4be67f6f-30f6-4a9f-906a-a96fcf006472 (+6 more)

### Community 135 - "ai.rs"
Cohesion: 0.23
Nodes (11): Candidate, Candidate, ContentBody, explain_crash_log(), GenerateContentResponse, Part, Part, Result (+3 more)

### Community 136 - "svelte.config.js"
Cohesion: 0.40
Nodes (3): iconMap, KEYS, solidIcons

### Community 141 - "DownloadRequest"
Cohesion: 0.19
Nodes (21): a_hash_mismatch_moves_to_the_next_address_once(), a_partial_of_another_size_is_not_continued(), a_refused_address_fails_over_to_the_next(), an_address_with_another_size_is_dropped(), body(), DownloadRequest, fetch(), mirrors_ignore_blanks_repeats_and_the_main_address() (+13 more)

### Community 142 - "commands/tweaks.rs"
Cohesion: 0.33
Nodes (15): BedrockTweaksIndexDto, build_bedrock_tweaks_pack(), build_vanilla_tweaks_pack(), fetch_image_bytes(), list_bedrock_tweaks(), list_vanilla_tweaks(), new_uuid_v4(), HashMap (+7 more)

### Community 145 - "transfer.rs"
Cohesion: 0.07
Nodes (70): BedrockPackService, find_icon(), is_packed(), manifest_text(), PackDirs, packed_packs_are_listed_named_and_deleted(), read_pack_name(), Default (+62 more)

### Community 146 - "client_updates.rs"
Cohesion: 0.27
Nodes (14): check_client(), ClientUpdateInfo, is_update_available(), latest_version(), read_map(), record_and_read_back_per_client(), record_version(), recorded_version() (+6 more)

### Community 149 - "Prompt for the next chat"
Cohesion: 0.29
Nodes (6): CSS housekeeping, Established patterns to reuse, not reinvent, Known open issue (not yet verified live), Prompt for the next chat, Suggested next targets, roughly in priority order, Verification

### Community 150 - "storage.rs"
Cohesion: 0.08
Nodes (84): Parents, a_junction_is_not_counted_or_deleted_through(), a_removed_runtime_leaves_nothing_behind(), a_running_game_blocks_its_own_files(), active_and_recent_downloads_are_skipped(), all_ids(), bedrock_removable(), clean() (+76 more)

### Community 151 - "update.rs"
Cohesion: 0.21
Nodes (32): build_history(), ChangeCommit, check_launcher_update(), commit_notes(), compare_base(), download_launcher_update(), fetch_range(), github_get() (+24 more)

### Community 152 - "version.rs"
Cohesion: 0.20
Nodes (5): is_newer_version(), normalize_tag(), parse_version(), Option, String

### Community 153 - "String"
Cohesion: 0.23
Nodes (14): attr_value(), blocks_become_lines_and_items_bullets(), decode_entities(), html_tags_to_text(), OfficialBuild, release_body_becomes_plain_text(), release_notes_text(), replace_html_links() (+6 more)

### Community 154 - "gl-modpack/src/models.rs"
Cohesion: 0.20
Nodes (19): CfAddon, CfSearchResult, CurseForgeFileRef, ModInfo, ModLoader, ModpackFile, ModpackPlan, ModReport (+11 more)

### Community 155 - "devDependencies"
Cohesion: 0.20
Nodes (10): devDependencies, esbuild, svelte, svelte-check, @sveltejs/vite-plugin-svelte, @tauri-apps/cli, @tsconfig/svelte, @types/node (+2 more)

### Community 156 - "modpack_transfer.rs"
Cohesion: 0.20
Nodes (20): add_dir_to_zip(), copy_dir_recursive(), detect_multimc_root(), export_instance(), export_modpack(), extract_overrides(), import_modpack(), import_official_minecraft() (+12 more)

### Community 157 - "launchers.rs"
Cohesion: 0.09
Nodes (96): OsString, appdata(), download_tool(), emit(), find_exe(), find_tool(), horizon_native_build(), horizon_native_status() (+88 more)

### Community 158 - "install_service.rs"
Cohesion: 0.15
Nodes (34): AssetJob, bounded_runner_never_exceeds_cap_and_reports_every_item(), bounded_runner_stops_at_first_error(), collect_libraries(), DownloadJob, ensure_file(), extract_native_jar(), for_each_bounded() (+26 more)

### Community 159 - "theme.ts"
Cohesion: 0.16
Nodes (17): clamp, Downloads(), clamp, Editions, chips, clamp, headline, Tools() (+9 more)

### Community 160 - "dll_history.rs"
Cohesion: 0.29
Nodes (15): file_name_lossy(), first_install_keeps_nothing(), has_previous(), install_keeping_previous(), install_keeps_previous_and_rollback_restores_it(), previous_path(), rollback(), rollback_without_previous_is_an_error_and_changes_nothing() (+7 more)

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
Cohesion: 0.25
Nodes (8): scripts, build, check, dev, preview, tauri, test, if()

### Community 167 - "user_error.rs"
Cohesion: 0.23
Nodes (14): access_denied_maps_to_permission_hint(), checksum_maps_to_corrupted_hint(), connection_maps_to_network_hint(), friendly(), hash_maps_to_corrupted_hint(), http_403_maps_to_rate_limit_hint(), http_429_maps_to_rate_limit_hint(), http_5xx_maps_to_server_hint() (+6 more)

### Community 168 - "ProcessRegistry"
Cohesion: 0.09
Nodes (34): a_game_that_ended_by_itself_keeps_its_last_words_until_the_next_launch(), FinishedProcess, kill_errors_for_untracked_instance(), kill_process_tree(), LastRun, mark_exited_removes_from_list_and_drops_buffer(), pid_of_reflects_registration_and_removal(), ProcessEntry (+26 more)

### Community 170 - "Speed.tsx"
Cohesion: 0.32
Nodes (7): cards, clamp, icons, rise(), slideIn(), Speed(), ease

### Community 171 - "Intro.tsx"
Cohesion: 0.40
Nodes (4): react, clamp, Intro(), TITLE_WORDS

### Community 172 - "ImportLauncherView.svelte"
Cohesion: 0.13
Nodes (12): copyPacksTo(), createCopyTarget(), loadCopyTargets(), openCopyPacks(), goToPreview(), openLauncher(), pickCustomRoot(), runDetection() (+4 more)

### Community 174 - "settings.ts"
Cohesion: 0.05
Nodes (26): canAdvance(), create(), next(), describeInstance(), INSTANCE_ACCENTS, InstanceInfo, instanceSummary(), LoaderId (+18 more)

### Community 175 - "auth.rs"
Cohesion: 0.20
Nodes (13): extract_auth_code(), login_url(), login_url_carries_expected_oauth_params(), login_url_forces_the_account_picker(), AppHandle, Option, Result, SignInResult (+5 more)

### Community 176 - "SettingsView.svelte"
Cohesion: 0.04
Nodes (33): accountBusy, accountError, caption, previewKey, refreshStatus(), Settings(), watch(), saveFilterPref() (+25 more)

### Community 177 - "run_client_auto_updates"
Cohesion: 0.25
Nodes (8): AppHandle, Option, Result, State, String, Vec, run_client_auto_updates(), update_instance_mods()

### Community 178 - "ModrinthClient"
Cohesion: 0.15
Nodes (22): MrVersion, facets_json(), html_decode(), ModrinthClient, pack_version_takes_the_hashes_of_the_primary_file(), parse_gallery_image(), parse_pack_version(), parse_project() (+14 more)

### Community 179 - "horizon_servers.rs"
Cohesion: 0.06
Nodes (87): loader_from_value(), PackPreview, preview_pack(), previews_mrpack_without_extracting(), Option, Path, Result, String (+79 more)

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
Cohesion: 0.21
Nodes (17): InstallPlan, PlannedFile, resolve_curseforge_plan(), resolve_modrinth_node(), resolve_modrinth_node_inner(), resolve_modrinth_plan(), Box, HashMap (+9 more)

### Community 185 - "launcher_import.rs"
Cohesion: 0.32
Nodes (11): detect_external_launchers(), import_instances(), ImportOutcome, preview_import(), JavaInstance, Option, Result, State (+3 more)

### Community 186 - "horizon_appearance.rs"
Cohesion: 0.10
Nodes (51): appearance_dir(), AppearanceFile, AppearanceUpdate, blocking(), check_id(), content_plays(), create_shortcut(), desktop_dir() (+43 more)

### Community 187 - "horizon_registry.rs"
Cohesion: 0.05
Nodes (114): a_pack_with_a_forbidden_file_is_refused(), a_pack_with_overrides_it_may_hold_opens(), check_mod_file(), open_pack(), OpenedPack, override_allowed(), pack_bytes(), PackManifest (+106 more)

### Community 188 - "effective.rs"
Cohesion: 0.25
Nodes (15): all_none_falls_back_to_defaults(), effective(), EffectiveLaunchConfig, explicit_memory_override_wins(), GlobalJavaDefaults, instance_with_settings(), java_path_override(), legacy_ram_fields_still_override_when_no_new_settings() (+7 more)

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
Cohesion: 0.33
Nodes (8): GitHubAsset, GitHubRelease, LauncherRelease, LauncherUpdateInfo, GitHubAsset, Option, String, Vec

### Community 193 - "src/client_library.rs"
Cohesion: 0.19
Nodes (16): encode_path(), index_url(), media_url(), parse_index(), parses_and_groups_by_version_and_name(), PathEntry, raw_url(), Result (+8 more)

### Community 194 - "assetMap"
Cohesion: 0.22
Nodes (8): assetMap, 33ab10fd-94a3-412b-9ea0-0e6d2639f76d, 349802e0-e54d-4841-a146-c2a4e8bf7db2, 540fe78c-f98d-40e1-be81-ff070bebd08e, 70470f64-cf59-4513-8db7-134e2ce54d25, a2cb97cf-3b32-423a-bf0e-d481f01b2469, b7c4fff3-3c10-4bb7-b938-00c4193c58ae, pageOrder

### Community 195 - "onKey"
Cohesion: 0.40
Nodes (4): clearQuery(), onKey(), resumeFollow(), toBottom()

### Community 196 - "commands/client_library.rs"
Cohesion: 0.33
Nodes (13): client_library_site_url(), client_library_versions(), get_client_library_packs(), install_client_library_download(), installed_client_library_downloads(), installed_path(), resource_packs_dir(), PathBuf (+5 more)

### Community 197 - "reuse.rs"
Cohesion: 0.13
Nodes (29): candidate_bases(), check_existing(), discover_roots(), FileIndex, find_matching(), hash_match_reuses_other_launcher_file(), hash_mismatch_falls_back_to_download(), index_hit_skips_hashing_when_size_and_mtime_match() (+21 more)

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

### Community 203 - "SystemCheckView.svelte"
Cohesion: 0.17
Nodes (9): CheckResult, runSystemCheck(), systemCheck, facts, headline, notes, repair(), repairs (+1 more)

### Community 204 - "HorizonModsView.svelte"
Cohesion: 0.09
Nodes (10): fileSize(), meta(), horizonGame, createHorizonRunState(), refresh(), start(), #each(), iconSrc() (+2 more)

### Community 205 - "bench.mjs"
Cohesion: 0.29
Nodes (7): COMMANDS, evaluate(), page, send(), targets, waiting, ws

### Community 206 - "src/repair.rs"
Cohesion: 0.14
Nodes (35): a_file_only_the_installer_can_make_asks_for_a_reinstall(), asset_index_job(), asset_jobs(), Check, fetch(), Finding, finds_a_changed_file_even_when_the_index_calls_it_good(), install() (+27 more)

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

### Community 217 - "data_move.rs"
Cohesion: 0.15
Nodes (35): any_server_running(), check_destination(), comparable(), copy_and_verify(), data_move_rejects_bad_destinations(), data_move_start(), data_move_status(), DataMoveResult (+27 more)

### Community 218 - "src/java.rs"
Cohesion: 0.20
Nodes (15): AuthValues, JavaLaunchRequest, launch(), LaunchedJava, ResolvedAuth, Child, FnMut, LaunchOptions (+7 more)

### Community 219 - "prewarm.ts"
Cohesion: 0.29
Nodes (4): Loader, loaders, PANEL_TO_VIEW, started

### Community 221 - "runtime_download.rs"
Cohesion: 0.19
Nodes (20): a_download_with_the_wrong_checksum_is_not_installed(), AdoptiumBinary, AdoptiumPackage, AdoptiumRelease, an_interrupted_extraction_is_not_treated_as_installed(), extract_zip(), find_first_named(), install_archive() (+12 more)

### Community 222 - "gl-bedrock/src/util.rs"
Cohesion: 0.22
Nodes (19): civil_from_secs(), copy_directory(), directory_size(), iso7_from_systemtime(), iso7_now(), iso_from_systemtime(), Path, PathBuf (+11 more)

### Community 224 - "store.rs"
Cohesion: 0.16
Nodes (45): a_failed_or_interrupted_install_leaves_the_old_version(), a_local_file_or_flat_folder_gets_a_version_from_its_program(), check(), current(), damaged_files_are_found_and_repaired(), damaged_older_newer_and_empty_state_and_manifest_files(), folders(), has_info_markers() (+37 more)

### Community 225 - "check"
Cohesion: 0.23
Nodes (12): required_major(), check(), PrelaunchWarning, Into, JavaInstance, Option, Path, PathBuf (+4 more)

### Community 226 - "zipsafe.rs"
Cohesion: 0.17
Nodes (32): a_zip_round_trips_and_its_wrapper_is_found(), Bundle, clean_name(), clean_stem(), copy_folder(), discard(), entries(), Entry (+24 more)

### Community 227 - "catalog.rs"
Cohesion: 0.14
Nodes (26): Achievements, Background, builtin(), Choice, Color, find(), Game, Kind (+18 more)

### Community 228 - "java_packs.rs"
Cohesion: 0.16
Nodes (25): PackVersion, a_chosen_version_is_used_and_only_resource_packs_may_not_fit(), choose_version(), ContentKind, datapacks_skip_the_mod_jars(), has_loader(), has_shader_mod(), install_java_pack() (+17 more)

### Community 229 - "gl-clients/src/hash.rs"
Cohesion: 0.24
Nodes (6): AsRef, Path, Result, String, sha256_hex_bytes(), sha256_hex_file()

### Community 230 - "Diagnosis"
Cohesion: 0.13
Nodes (28): a_failing_mod_is_found_by_entrypoint_mixin_or_stack_trace(), a_missing_mod_is_named(), a_mod_that_is_only_listed_is_never_blamed(), a_silent_crash_points_at_a_mod_for_another_version(), Cause, damaged_files_memory_and_java(), diagnose(), Diagnosis (+20 more)

### Community 231 - "String"
Cohesion: 0.22
Nodes (28): check_project_id(), delete_java_resourcepack(), delete_java_shaderpack(), existing_instance_dir(), get_mod_versions(), import_java_resourcepack(), import_java_shaderpack(), install_curseforge_mod() (+20 more)

### Community 232 - ".export_world"
Cohesion: 0.24
Nodes (11): BedrockWorldService, find_icon(), read_world_name(), Into, Option, Path, PathBuf, Result (+3 more)

### Community 233 - "ModTarget"
Cohesion: 0.19
Nodes (8): list(), ModTarget, Display, Option, Result, String, Vec, Formatter

### Community 234 - "news.rs"
Cohesion: 0.27
Nodes (14): NewsPost, cached_news(), decode(), decode_entity(), decode_posts_decodes_exactly_once(), fetch_client_changelog(), get_news(), html_decode() (+6 more)

### Community 235 - "mod_fit.rs"
Cohesion: 0.25
Nodes (15): one(), check(), compare(), describe(), fits(), one_matching_alternative_is_enough_and_an_unreadable_one_is_never_a_no(), parse(), ranges_accept() (+7 more)

### Community 236 - "commands/horizon_content.rs"
Cohesion: 0.25
Nodes (25): ContentKind, cached_pack_png(), fill_icons(), game_dir(), horizon_backup_world(), horizon_content_folder(), horizon_content_import(), horizon_content_list() (+17 more)

### Community 237 - "src/mods.rs"
Cohesion: 0.26
Nodes (25): valid_id(), Clash, damaged_older_newer_and_empty_mod_files(), dir(), import(), json(), list(), list_file() (+17 more)

### Community 238 - "Result"
Cohesion: 0.24
Nodes (9): format_unix_secs(), load_index(), now_iso(), InstanceSettings, Option, Result, String, Vec (+1 more)

### Community 239 - "java_screenshots.rs"
Cohesion: 0.26
Nodes (16): delete_java_screenshot(), entry(), iso_from_systemtime(), java_instance_covers(), list_java_screenshots(), open_java_screenshots_folder(), HashMap, Option (+8 more)

### Community 240 - "safe_join"
Cohesion: 0.18
Nodes (11): http_client(), quote_arg(), Client, Option, Path, PathBuf, Result, String (+3 more)

### Community 241 - "saves.rs"
Cohesion: 0.28
Nodes (22): AchievementCount, achievements(), Backup, backup_then_restore_round_trips_with_a_safety_backup(), delete(), find(), list(), overview() (+14 more)

### Community 242 - "CrashFixDialog.svelte"
Cohesion: 0.17
Nodes (5): copyLink(), shareLog(), i(), repairable, stageText

### Community 243 - "pull"
Cohesion: 0.22
Nodes (10): cancelAutoClose(), classify(), fmtTime(), pull(), resetBuffer(), savePref(), startAutoClose(), toggleAutoClose() (+2 more)

### Community 244 - "io_err"
Cohesion: 0.19
Nodes (12): io_err(), JavaError, Error, FnOnce, Into, PathBuf, String, ZipError (+4 more)

### Community 245 - "say"
Cohesion: 0.21
Nodes (21): folder_size(), iso(), object_to_rewrite(), parse_object(), read_object(), AsRef, Display, Map (+13 more)

### Community 246 - "detect.rs"
Cohesion: 0.36
Nodes (7): appdata(), detect_all(), instances_dir(), Option, Path, PathBuf, Vec

### Community 247 - "OtherHasher"
Cohesion: 0.38
Nodes (4): OtherHasher, Box, Sha1, Sha512

### Community 248 - "loader_map.rs"
Cohesion: 0.62
Nodes (6): from_atlauncher_loader_type(), from_curseforge_loader_name(), from_mmc_component_uid(), from_modrinth_loader(), ModLoaderKind, Option

### Community 249 - "flash"
Cohesion: 0.38
Nodes (7): copyLog(), flash(), openLogDir(), saveLog(), shareLog(), stopGame(), textOf()

### Community 251 - "settingsStore.ts"
Cohesion: 0.12
Nodes (9): row(), visibleRange(), WindowRange, #each(), LauncherSettings, patchSettings(), SettingsPatch, SettingsSaver (+1 more)

### Community 252 - "get_string"
Cohesion: 0.43
Nodes (6): download_to_file(), get_string(), Client, Path, Result, String

### Community 253 - "SyncReport"
Cohesion: 0.10
Nodes (22): apply(), detach(), Path, Result, preview(), Path, String, apply() (+14 more)

### Community 254 - "vite.config.ts"
Cohesion: 0.40
Nodes (4): devInvokeShim, SHIM, @sveltejs/vite-plugin-svelte, vite

### Community 255 - "release.rs"
Cohesion: 0.25
Nodes (17): a_wrong_size_or_hash_is_refused(), check_source(), file_url(), json(), notes(), number(), older_newer_damaged_and_empty_release_files(), parse() (+9 more)

### Community 256 - "write_level_dat_summary"
Cohesion: 0.22
Nodes (16): read_level_dat(), LevelDatSummary, append_suffix(), backup_path_for(), level_dat_path(), LevelDatSummary, LevelDatSummaryDto, read_level_dat_summary() (+8 more)

### Community 257 - "Result"
Cohesion: 0.38
Nodes (3): read_root_tag(), Reader<'a>, Result

### Community 258 - "safety.rs"
Cohesion: 0.27
Nodes (11): count_files_with_ext(), count_mods(), count_worlds(), dir_size_bytes(), Path, ensure_enough_disk_space(), ensure_no_id_collision(), free_disk_bytes() (+3 more)

### Community 259 - "settings_file.rs"
Cohesion: 0.32
Nodes (10): accept(), other_lines_comments_and_crlf_stay(), pair(), BTreeMap, Option, Path, Result, String (+2 more)

### Community 260 - "pipeline.rs"
Cohesion: 0.35
Nodes (11): copy_dir_recursive(), import_many(), import_one(), rollback(), JavaInstance, Path, PathBuf, Result (+3 more)

### Community 261 - "parse_sha256sums"
Cohesion: 0.18
Nodes (10): hashes_equal(), digest_matches(), expected_sha256(), file_has_sha1(), is_sha256_hex(), parse_sha256sums(), parses_sha256sums_in_both_formats(), HashMap (+2 more)

### Community 263 - "Result"
Cohesion: 0.39
Nodes (8): build_game_version(), BuildGame, declared_game(), read_lock(), resources_dir(), Result, session_json(), session_json_has_msa_user_and_optional_xuid()

### Community 264 - "instance_service.rs"
Cohesion: 0.38
Nodes (4): migrate_legacy_loader_ids(), ModLoaderKind, Mutex, split_loader_profile_id()

### Community 266 - "pump"
Cohesion: 0.50
Nodes (4): pump(), JoinHandle, Read, Send

## Ambiguous Edges - Review These
- `inventory-shell.md` → `scratch.txt (per-file special-character scratch dump)`  [AMBIGUOUS]
  scratch.txt · relation: references
- `PARITY.md (parity ledger)` → `scratch.txt (per-file special-character scratch dump)`  [AMBIGUOUS]
  scratch.txt · relation: references
- `README.md (Glacier Launcher overview)` → `scratch.txt (per-file special-character scratch dump)`  [AMBIGUOUS]
  scratch.txt · relation: references

## Knowledge Gaps
- **439 isolated node(s):** `fs`, `{ compile }`, `lines`, `fs`, `{ compile }` (+434 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1391 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **15 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **What is the exact relationship between `inventory-shell.md` and `scratch.txt (per-file special-character scratch dump)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **What is the exact relationship between `PARITY.md (parity ledger)` and `scratch.txt (per-file special-character scratch dump)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **What is the exact relationship between `README.md (Glacier Launcher overview)` and `scratch.txt (per-file special-character scratch dump)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **Why does `AppState` connect `AppState` to `modpack.rs`, `launch.rs`, `crash_fix.rs`, `utilities.rs`, `ai.rs`, `java_loaders.rs`, `themes.rs`, `sync_packs.rs`, `commands/tweaks.rs`, `worlds.rs`, `versions.rs`, `storage.rs`, `update.rs`, `horizon_instances.rs`, `launchers.rs`, `clients.rs`, `src/notifications.rs`, `logs.rs`, `ProcessRegistry`, `auth.rs`, `games.rs`, `run_client_auto_updates`, `bedrock_addons.rs`, `horizon_servers.rs`, `BedrockInstanceService`, `launcher_import.rs`, `horizon_appearance.rs`, `horizon_registry.rs`, `DownloadQueue`, `horizon_datapacks.rs`, `commands/bedrock.rs`, `commands/client_library.rs`, `java_mods.rs`, `commands/java.rs`, `discord.rs`, `SyncEngine`, `integrations.rs`, `data_move.rs`, `commands/levilamina_mods.rs`, `java_packs.rs`, `commands/glacier_client.rs`, `String`, `commands/horizon_content.rs`, `commands/skins.rs`, `java_screenshots.rs`?**
  _High betweenness centrality (0.589) - this node is a cross-community bridge._
- **Why does `recommended_java_memory()` connect `versions.rs` to `AppState`, `gl-injection/src/lib.rs`?**
  _High betweenness centrality (0.137) - this node is a cross-community bridge._
- **Why does `Recommendation` connect `gl-injection/src/lib.rs` to `versions.rs`?**
  _High betweenness centrality (0.137) - this node is a cross-community bridge._
- **Are the 2 inferred relationships involving `[]` (e.g. with `clearQuery()` and `onQueryInput()`) actually correct?**
  _`[]` has 2 INFERRED edges - model-reasoned connections that need verification._