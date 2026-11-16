# Graph Report - MinecraftLauncher  (2026-10-31)

## Corpus Check
- 298 files · ~1,595,047 words
- Verdict: corpus is large enough that graph structure adds value.

## Summary
- 4054 nodes · 9365 edges · 211 communities (160 shown, 41 thin omitted)
- Extraction: 98% EXTRACTED · 2% INFERRED · 0% AMBIGUOUS · INFERRED: 151 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `2dd25721`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- InstanceService
- build_jvm_args
- launch.rs
- ShaderService
- ImportLauncherView.svelte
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
- ImportCandidate
- App.svelte
- worlds.rs
- tests.rs
- levilamina.rs
- BedrockBackupService
- java_worlds.rs
- UtilitiesView.svelte
- modpack.rs
- CLAUDE.md
- server_ping.rs
- gl-clients/src/hash.rs
- lunar_badlion.rs
- releases.rs
- frontend/package.json
- clients.rs
- mmc.rs
- src/notifications.rs
- nsis
- BedrockOptionsService
- theme.rs
- export/curseforge.rs
- logs.rs
- PARITY.md (parity ledger)
- skin_library.rs
- src/bedrock.rs
- horizon.rs
- custom_client_library.rs
- SyncEngine
- CurseForgeClient
- LoaderClient
- JavaInstancesView.svelte
- flarial.rs
- bedrock_addons.rs
- commands/notifications.rs
- video/package.json
- java_packs.rs
- src/tweaks.rs
- modpack_transfer.rs
- ModrinthClient
- ServersView.svelte
- collector
- version_service.rs
- jar_inspect.rs
- LauncherSettings
- manifest.rs
- import.rs
- src/glacier_client.rs
- DownloadQueue
- ClientLibraryView.svelte
- gl-persistence/src/lib.rs
- commands/bedrock.rs
- gdk.rs
- RuntimeDownloadService
- launcher_import.rs
- gl-clients/src/models.rs
- java_mods.rs
- java_screenshots.rs
- Result
- lan.rs
- src/java.rs
- WinResult
- commands/java.rs
- system.rs
- gl-java/src/lib.rs
- collect_args
- DiscordRpcService
- mod_provenance.rs
- SkinViewer.svelte
- compilerOptions
- AppState
- integrations.rs
- dir_link.rs
- SyncTarget
- latite.rs
- throwaway_host.rs
- HorizonRelease
- commands/levilamina_mods.rs
- commands/skins.rs
- commands/tweaks.rs
- .new
- SyncRegistry
- compilerOptions
- glacier-launcher
- GitHubAsset
- BedrockScreenshotsView.svelte
- commands/glacier_client.rs
- ProgressValue
- launcher.rs
- atlauncher.rs
- settings.ts
- interop.js
- BedrockError
- oderso.rs
- OnboardingModal.svelte
- .parse
- DownloadError
- modrinth_app.rs
- paths.rs
- compilerOptions
- WinResult
- check
- String
- package.json
- presets.rs
- setup_tray
- default.json
- set_settings
- JavaInstance
- ModpackError
- inject_bedrock_client
- ClientsError
- IntegrationError
- read_instance
- gl-update/src/error.rs
- tsconfig.json
- detect.rs
- interop.d.ts
- ai.rs
- java_process.rs
- R
- commands/mod.rs
- loader_map.rs
- Prompt for the next chat
- list_jar_names
- update.rs
- version.rs
- GitHubRelease
- UpdateChecker
- ZipArchive
- gl-modpack/src/models.rs
- launchers.rs
- reuse.rs
- theme.ts
- mod_loader.rs
- Release.tsx
- pack_preview.rs
- Clients.tsx
- SyncReport
- Box
- HashSet
- InstallProfile
- ModpacksView.svelte
- HorizonLayout
- Speed.tsx
- Intro.tsx
- HorizonBusy
- music.py
- T
- BedrockInstance
- PackKind
- ModInfo
- io_err
- ModReport
- EffectiveLaunchConfig
- SystemTime
- Child
- EffectiveLaunchConfig
- LauncherSettings
- LauncherSettings
- OptionsDocument
- .list_screenshots
- io_err
- gl-bedrock/src/model.rs
- .list_packs
- src/client_library.rs
- gl-bedrock/src/lib.rs
- export_mrpack
- commands/client_library.rs
- gl-modpack/src/hash.rs
- GlacierClientVersion
- read_mod_provenance
- VersionsView.svelte
- HashMap
- Arc
- Default
- FnMut
- JavaVersion
- SimpleFileOptions
- W
- ZipWriter
- AppState
- CfSearchResult
- MrSearchResult
- State

## God Nodes (most connected - your core abstractions)
1. `AppState` - 90 edges
2. `InstanceService` - 43 edges
3. `DownloadQueue` - 36 edges
4. `BedrockInstanceService` - 26 edges
5. `SyncReport` - 26 edges
6. `ThemeDefinition` - 25 edges
7. `ImportCandidate` - 23 edges
8. `ProcessRegistry` - 22 edges
9. `DownloadRequest` - 20 edges
10. `read_version_profile()` - 20 edges

## Surprising Connections (you probably didn't know these)
- `frontend/README.md (Svelte+Vite template doc)` --semantically_similar_to--> `Glacier Launcher (product)`  [INFERRED] [semantically similar]
  frontend/README.md → README.md
- `ensure_server_jar()` --calls--> `hashes_equal()`  [INFERRED]
  src-tauri/src/commands/launchers.rs → crates/gl-clients/src/hash.rs
- `install_curseforge_modpack()` --calls--> `parse_curseforge_manifest()`  [INFERRED]
  src-tauri/src/commands/modpack.rs → crates/gl-modpack/src/manifest.rs
- `install_modrinth_modpack()` --calls--> `parse_modrinth_index()`  [INFERRED]
  src-tauri/src/commands/modpack.rs → crates/gl-modpack/src/manifest.rs
- `update_modpack()` --calls--> `parse_curseforge_manifest()`  [INFERRED]
  src-tauri/src/commands/modpack.rs → crates/gl-modpack/src/manifest.rs

## Import Cycles
- None detected.

## Hyperedges (group relationships)
- **No path to install a current Bedrock build (GdkArchiveService + StoreInstallService + WU cap)** — concept_gdkarchiveservice, concept_storeinstallservice, concept_wu_rs [EXTRACTED 1.00]
- **CI/build verification gates for the cutover commit** — github_workflows_ci, github_workflows_build, concept_cutover_commit [EXTRACTED 1.00]
- **Transcription ledger and its supporting line-range inventories** — parity, docs_inventory_shell, docs_inventory_bedrock_panels, docs_inventory_bedrock_services [EXTRACTED 1.00]

## Communities (211 total, 41 thin omitted)

### Community 0 - "InstanceService"
Cohesion: 0.07
Nodes (49): count_files_with_ext(), count_mods(), count_worlds(), dir_size_bytes(), Path, copy_dir_recursive(), import_many(), import_one() (+41 more)

### Community 1 - "build_jvm_args"
Cohesion: 0.35
Nodes (12): build_classpath(), build_game_args(), build_jvm_args(), is_jvm_arg_compatible(), LaunchOptions, HashMap, Result, String (+4 more)

### Community 2 - "launch.rs"
Cohesion: 0.07
Nodes (69): Child, cache_dir(), default_settings_round_trip_through_persistence(), JavaAccount, launcher_root(), LauncherSettings, legacy_settings_path(), load() (+61 more)

### Community 3 - "ShaderService"
Cohesion: 0.13
Nodes (28): AppliedShader, Into, Path, PathBuf, Result, Self, String, Vec (+20 more)

### Community 4 - "ImportLauncherView.svelte"
Cohesion: 0.31
Nodes (6): goToPreview(), openLauncher(), pickCustomRoot(), runDetection(), runImport(), toast()

### Community 5 - "gl-auth/src/lib.rs"
Cohesion: 0.05
Nodes (68): B, authenticate_with_minecraft(), AuthError, DisplayClaims, exchange_code(), exchange_code_against_live_endpoint(), exchange_code_for_live_token(), exchange_for_xbl_token() (+60 more)

### Community 6 - "utilities.rs"
Cohesion: 0.11
Nodes (57): CustomClientEntry, add_custom_client_from_file(), add_custom_client_from_url(), backup_path(), bedrock_options_exist(), bedrock_options_has_backup(), delete_custom_client(), disks() (+49 more)

### Community 7 - "gl-nbt/src/lib.rs"
Cohesion: 0.06
Nodes (50): apply_summary_to_root(), find_byte(), find_int(), gzip_compress(), gzip_decompress(), gzip_helpers_round_trip(), level_dat_rejects_bad_header(), level_dat_round_trip_with_header() (+42 more)

### Community 8 - "java_loaders.rs"
Cohesion: 0.31
Nodes (18): get_instance_loader(), install_loader(), InstanceLoaderDto, java_root_dir(), list_loader_versions(), LoaderInstallProgress, parse_loader(), AppHandle (+10 more)

### Community 9 - "resume.rs"
Cohesion: 0.32
Nodes (12): clear_pending_marker(), clear_pending_marker_is_idempotent(), marker_path(), marker_pointing_at_missing_file_is_ignored(), marker_pointing_at_real_file_is_returned_and_consumed(), no_marker_returns_none(), Option, Path (+4 more)

### Community 10 - "BedrockInstanceService"
Cohesion: 0.08
Nodes (41): BedrockInstanceService, IndexFile, BedrockInstance, Into, Option, Path, PathBuf, Result (+33 more)

### Community 11 - "themes.rs"
Cohesion: 0.09
Nodes (31): css_vars_cover_every_variable_the_original_emits(), duplicated_gets_a_fresh_id(), exports_dir(), fmt3(), light_text_uses_subtler_item_overlays(), lighten(), new_id(), overlay_strength_scales_the_overlay_alphas() (+23 more)

### Community 12 - "GitHubApiCache"
Cohesion: 0.22
Nodes (13): CachedResponse, Entry, expires_after_ttl(), GitHubApiCache, hit_after_store(), miss_when_empty(), HashMap, Instant (+5 more)

### Community 13 - "sync_packs.rs"
Cohesion: 0.29
Nodes (24): apply_sync_pack(), clear_sync_conflict_override(), create_sync_pack(), delete_sync_pack(), detach_sync_pack(), get_sync_report(), instance_dir(), instance_dirs() (+16 more)

### Community 14 - "gl-injection/src/lib.rs"
Cohesion: 0.06
Nodes (48): c_void, activate_application(), enable_debug_privilege(), find_process_by_name(), find_processes_by_name(), grant_uwp_access(), inject_dll(), inject_rejects_missing_dll_before_touching_win32() (+40 more)

### Community 15 - "wu.rs"
Cohesion: 0.08
Nodes (64): first_seen_wins_on_duplicate_key(), list_versions(), parse_version_db(), Client, Result, Vec, skips_section_headers_eappx_and_non_x64(), sorts_newest_first() (+56 more)

### Community 16 - "ImportCandidate"
Cohesion: 0.19
Nodes (14): atlauncher_adapter_parses_neoforge_instance(), curseforge_app_adapter_parses_forge_instance(), DetectedLauncher, ImportCandidate, mmc_adapter_parses_a_fabric_instance(), modrinth_app_adapter_parses_quilt_profile(), pipeline_imports_and_copies_files(), ModLoaderKind (+6 more)

### Community 17 - "App.svelte"
Cohesion: 0.12
Nodes (3): i(), [], lang

### Community 18 - "worlds.rs"
Cohesion: 0.14
Nodes (33): add_dir_to_zip(), backup_of_a_missing_world_is_an_error(), backup_then_restore_round_trips_a_world(), backup_world(), datapacks_dir(), datapacks_list_files_and_folders(), delete_backup(), delete_backup_never_panics_on_a_missing_file() (+25 more)

### Community 19 - "tests.rs"
Cohesion: 0.21
Nodes (16): dir_link_apply_with_keep_existing_then_detach_materialize_round_trips_no_data_loss(), dir_link_conflict_requires_explicit_adopt_strategy(), file_copy_apply_and_detach_discard(), instance_dirs(), make_pack(), mods_target_reports_missing_and_present(), options_txt_merge_preserves_key_order_and_untouched_local_keys(), preview_never_touches_the_filesystem() (+8 more)

### Community 20 - "levilamina.rs"
Cohesion: 0.06
Nodes (48): detects_not_found_payload(), falls_back_to_first_zip_when_no_windows_asset(), get_text_cached(), GitHubAsset, GitHubRelease, mod_asset_prefers_zip_over_other_files(), parse_release(), parses_release_and_picks_windows_zip() (+40 more)

### Community 21 - "BedrockBackupService"
Cohesion: 0.17
Nodes (16): BedrockBackup, BackupDiff, BedrockBackupService, BedrockRoot, Into, Option, Path, PathBuf (+8 more)

### Community 22 - "java_worlds.rs"
Cohesion: 0.32
Nodes (21): JavaWorld, active_dir(), backup_active_java_world(), backup_java_world(), delete_java_backup(), delete_java_datapack(), import_java_datapack(), list_java_backups() (+13 more)

### Community 23 - "UtilitiesView.svelte"
Cohesion: 0.09
Nodes (8): LanguageOption, LANGUAGES, t(), Table, optionIsOn(), optionValue(), setOptionValue(), toggleOption()

### Community 24 - "modpack.rs"
Cohesion: 0.22
Nodes (26): AppState, CfSearchResult, MrSearchResult, check_modpack_updates(), extract_overrides(), install_curseforge_modpack(), install_modrinth_modpack(), ModpackInstallResult (+18 more)

### Community 26 - "server_ping.rs"
Cohesion: 0.10
Nodes (43): ServerStatus, build_unconnected_ping_packet(), builds_unconnected_ping_packet_layout(), extract_motd(), parse_unconnected_pong(), parses_unconnected_pong_motd_fields(), ping(), ping_bedrock() (+35 more)

### Community 27 - "gl-clients/src/hash.rs"
Cohesion: 0.24
Nodes (6): AsRef, Path, Result, String, sha256_hex_bytes(), sha256_hex_file()

### Community 28 - "lunar_badlion.rs"
Cohesion: 0.21
Nodes (19): detect(), detects_lunar_exe_at_known_path(), DirectLaunchFiles, find_badlion(), find_lunar(), find_lunar_jre(), list_version_dirs(), lists_offline_versions_sorted_descending() (+11 more)

### Community 29 - "releases.rs"
Cohesion: 0.21
Nodes (14): asset_prefers_exe_over_other_files(), fixture(), no_update_when_current_is_latest(), pick_asset(), pick_update(), picks_newest_non_draft_with_newer_version(), recent_releases(), recent_releases_skips_drafts_and_caps_at_max() (+6 more)

### Community 30 - "frontend/package.json"
Cohesion: 0.05
Nodes (40): dependencies, skinview3d, @tauri-apps/api, @tauri-apps/plugin-dialog, @tauri-apps/plugin-log, @tauri-apps/plugin-notification, devDependencies, esbuild (+32 more)

### Community 31 - "clients.rs"
Cohesion: 0.17
Nodes (45): DownloadError, LeviLaminaRelease, OderSoDllEntry, active_oderso_dll(), check_flarial_dll_up_to_date(), check_levilamina_up_to_date(), check_oderso_up_to_date(), delete_flarial_client() (+37 more)

### Community 32 - "mmc.rs"
Cohesion: 0.38
Nodes (11): MmcComponent, MmcPack, parse_instance_cfg_name(), read_instance(), Option, Path, Result, String (+3 more)

### Community 33 - "src/notifications.rs"
Cohesion: 0.14
Nodes (22): AppNotification, detached(), ids_are_unique_and_guid_n_shaped(), items_come_back_newest_first(), mark_all_read_clears_the_count(), new_id(), note(), notifications_path() (+14 more)

### Community 34 - "nsis"
Cohesion: 0.05
Nodes (38): debugApplicationIdSuffix, app, security, trayIcon, windows, enable, scope, build (+30 more)

### Community 35 - "BedrockOptionsService"
Cohesion: 0.13
Nodes (18): append_ext(), BedrockOptionsService, find_meta(), infer_kind(), known_keys(), Meta, prettify(), HashMap (+10 more)

### Community 36 - "theme.rs"
Cohesion: 0.26
Nodes (17): create_theme(), delete_theme(), duplicate_theme(), export_theme(), get_theme(), import_theme(), list_themes(), BTreeMap (+9 more)

### Community 37 - "export/curseforge.rs"
Cohesion: 0.30
Nodes (14): add_dir_to_zip(), add_file_to_zip(), export_curseforge(), loader_id(), ExportOptions, Path, PathBuf, Result (+6 more)

### Community 38 - "logs.rs"
Cohesion: 0.13
Nodes (39): chrono_like_day(), civil_from_days(), CrashReportInfo, day_to_iso(), days_from_civil(), export_support_bundle(), get_stats_summary(), latest_java_crash_report() (+31 more)

### Community 39 - "PARITY.md (parity ledger)"
Cohesion: 0.13
Nodes (25): Bedrock-first, then Java (order of work), BedrockContentView merged-panels defect (Worlds/Packs/Backups/Screenshots), BedrockTabs (bottom tab strip, Home.BigFeatures.cs:54-75), Missing com.mojang root resolution (highest-risk finding), Console window rendered main app (console.html missing bug), rust-tauri-cutover branch cutover commit, GdkArchiveService (Bedrock GDK version source), gl-injection crate (Win32 DLL injection port) (+17 more)

### Community 40 - "skin_library.rs"
Cohesion: 0.17
Nodes (25): add_from_file(), add_from_username(), base64_decode(), base64_roundtrip_matches_known_vector(), delete_skin(), list_skins(), MojangProfileByName, resolve_skin_texture() (+17 more)

### Community 41 - "src/bedrock.rs"
Cohesion: 0.19
Nodes (25): activate_via_com(), BedrockPackageInfo, connect_external_server(), escape_data_string(), extract_application_id(), find_game_process(), find_game_process_for(), installed_version() (+17 more)

### Community 42 - "horizon.rs"
Cohesion: 0.07
Nodes (57): hashes_equal(), attr_value(), blocks_become_lines_and_items_bullets(), build_commit(), build_id(), build_id_is_slugged_and_digest_suffixed(), BuildRecord, commit_of_release() (+49 more)

### Community 43 - "custom_client_library.rs"
Cohesion: 0.13
Nodes (24): blank_entry(), decide_update(), decide_update_detects_matching_and_changed_hash(), hash_and_size(), head_matches_recorded_size(), index_path(), kind_for_extension(), library_dir() (+16 more)

### Community 44 - "SyncEngine"
Cohesion: 0.28
Nodes (10): DetachMode, HashMap, Path, PathBuf, Result, Self, String, SyncPack (+2 more)

### Community 45 - "CurseForgeClient"
Cohesion: 0.16
Nodes (15): CurseForgeClient, html_decode(), parse_addon(), parse_file(), parses_search_addon_fixture(), Client, Into, Option (+7 more)

### Community 46 - "LoaderClient"
Cohesion: 0.18
Nodes (13): extract_xml_tag_values(), extracts_xml_versions(), is_pre_release(), LoaderClient, Client, Result, Self, String (+5 more)

### Community 47 - "JavaInstancesView.svelte"
Cohesion: 0.12
Nodes (11): cloneJavaInstance(), commitGroup(), commitRenameInstance(), deleteJavaInstance(), importInstanceZip(), importOfficialMinecraft(), newJavaInstance(), onInstancePresetChange() (+3 more)

### Community 48 - "flarial.rs"
Cohesion: 0.26
Nodes (9): fetch_remote_hash(), local_hash(), local_hash_matches_known_file_contents(), parse_remote_hash(), parses_release_hash_from_fixture(), Client, Path, Result (+1 more)

### Community 49 - "bedrock_addons.rs"
Cohesion: 0.23
Nodes (28): BedrockAddonInstallResult, check_bedrock_pack_conflicts(), copy_dir_recursive(), default_dir_name_for_class(), extract_to_temp(), find_pack_conflicts(), install_bedrock_addon(), install_into_class_dir() (+20 more)

### Community 50 - "commands/notifications.rs"
Cohesion: 0.29
Nodes (12): AppNotification, add_notification(), clear_notifications(), list_notifications(), mark_all_notifications_read(), mark_notification_read(), notification_unread_count(), remove_notification() (+4 more)

### Community 51 - "video/package.json"
Cohesion: 0.09
Nodes (22): react-dom, @remotion/cli, @remotion/google-fonts, @remotion/transitions, @types/react, dependencies, react, react-dom (+14 more)

### Community 52 - "java_packs.rs"
Cohesion: 0.30
Nodes (22): delete_java_resourcepack(), delete_java_shaderpack(), get_mod_versions(), import_java_resourcepack(), import_java_shaderpack(), install_curseforge_mod(), install_planned_file(), install_resolved_mods() (+14 more)

### Community 53 - "src/tweaks.rs"
Cohesion: 0.05
Nodes (68): get_announcement(), Client, Option, Announcement, AppNotification, CapeInfo, default_icon(), default_kind() (+60 more)

### Community 54 - "modpack_transfer.rs"
Cohesion: 0.17
Nodes (22): add_dir_to_zip(), copy_dir_recursive(), detect_multimc_root(), err(), export_instance(), export_modpack(), extract_overrides(), import_modpack() (+14 more)

### Community 55 - "ModrinthClient"
Cohesion: 0.07
Nodes (48): Box, CfAddon, InstallPlan, PlannedFile, resolve_curseforge_plan(), resolve_modrinth_node(), resolve_modrinth_node_inner(), resolve_modrinth_plan() (+40 more)

### Community 56 - "ServersView.svelte"
Cohesion: 0.10
Nodes (12): closeServerModal(), deleteServer(), #each(), getServerIconStyle(), isServerIconImage(), openServers(), parseTags(), saveServerModal() (+4 more)

### Community 57 - "collector"
Cohesion: 0.11
Nodes (22): DownloadClient, Client, Result, Self, collector(), enough_time_but_not_enough_delta_is_suppressed(), first_update_always_reported(), reports_once_interval_and_delta_both_satisfied() (+14 more)

### Community 58 - "version_service.rs"
Cohesion: 0.21
Nodes (19): annotate_installed(), cache_entries(), CachedVersion, dirs_home(), load_cache_file(), ManifestLatest, ManifestRoot, ManifestVersionEntry (+11 more)

### Community 59 - "jar_inspect.rs"
Cohesion: 0.17
Nodes (22): analyze(), analyze_flags_duplicate_ids_and_missing_deps(), find_toml_string(), is_built_in(), parse_fabric(), parse_forge(), parses_fabric_mod_json_fixture(), parses_forge_mods_toml_fixture_and_extracts_required_deps() (+14 more)

### Community 61 - "manifest.rs"
Cohesion: 0.22
Nodes (17): errors_when_manifest_missing(), loader_profile_id(), parse_curseforge_manifest(), parse_loader_id(), parse_modrinth_index(), parses_curseforge_manifest_fixture(), parses_modrinth_index_fixture_and_skips_unsupported_client_files(), read_zip_json() (+9 more)

### Community 62 - "import.rs"
Cohesion: 0.25
Nodes (20): copy_dir_recursive(), extract_to_temp(), import_content(), import_packs(), import_world(), ImportOutcome, imports_mcaddon_bundle_routes_by_module_type(), imports_mcpack_by_resource_module_type() (+12 more)

### Community 63 - "src/glacier_client.rs"
Cohesion: 0.17
Nodes (14): fetch_download_counts(), fetch_manifest(), glacier_dir(), installed_size_bytes(), parse_manifest(), parses_manifest_camel_case_fields(), require_installed(), Client (+6 more)

### Community 64 - "DownloadQueue"
Cohesion: 0.05
Nodes (62): AtomicBool, backoff_for(), commit(), content_range_total(), download_file(), download_once(), download_with_retry(), DownloadOutcome (+54 more)

### Community 65 - "ClientLibraryView.svelte"
Cohesion: 0.11
Nodes (13): app, deleteScreenshot(), installClientPack(), isClientPackExpanded(), loadClientLibrary(), packKey(), refreshInstalled(), toggleClientPack() (+5 more)

### Community 66 - "gl-persistence/src/lib.rs"
Cohesion: 0.18
Nodes (18): append_extension(), Envelope, load(), no_leftover_temp_file_after_write(), PersistError, quarantine_corrupt(), round_trips_through_atomic_write_and_load(), Error (+10 more)

### Community 67 - "commands/bedrock.rs"
Cohesion: 0.08
Nodes (70): BackupDiff, BedrockInstance, BedrockPack, BedrockRoot, BedrockWorld, copy_dir_recursive(), delete_pack(), dir_size() (+62 more)

### Community 68 - "gdk.rs"
Cohesion: 0.17
Nodes (14): a_missing_or_odd_digest_yields_no_hash_rather_than_a_bad_one(), an_error_body_is_an_empty_list_not_a_failure(), list_versions(), maps_release_fields_and_skips_drafts(), parse_asset_name(), parse_releases(), Client, Option (+6 more)

### Community 69 - "RuntimeDownloadService"
Cohesion: 0.21
Nodes (14): AdoptiumBinary, AdoptiumPackage, AdoptiumRelease, extract_zip(), find_first_named(), Client, FnMut, Option (+6 more)

### Community 70 - "launcher_import.rs"
Cohesion: 0.32
Nodes (11): detect_external_launchers(), import_instances(), ImportOutcome, preview_import(), JavaInstance, Option, Result, State (+3 more)

### Community 71 - "gl-clients/src/models.rs"
Cohesion: 0.15
Nodes (11): ClientDownloadState, ClientInfo, ClientLibraryPack, ClientType, default_kind(), download_state_lifecycle(), GlacierLauncherMeta, GlacierManifest (+3 more)

### Community 72 - "java_mods.rs"
Cohesion: 0.11
Nodes (67): analyze(), analyze_dir(), analyzes_fabric_mod_json(), analyzes_forge_mods_toml(), built_ins(), capture(), delete_mod(), is_disabled_jar() (+59 more)

### Community 73 - "java_screenshots.rs"
Cohesion: 0.28
Nodes (16): delete_java_screenshot(), entry(), iso_from_systemtime(), list_java_screenshots(), open_java_screenshots_folder(), AppState, Option, Path (+8 more)

### Community 75 - "lan.rs"
Cohesion: 0.30
Nodes (9): extract_between(), LanGame, parse_lan_packet(), parses_well_formed_lan_packet(), Option, Result, String, Vec (+1 more)

### Community 76 - "src/java.rs"
Cohesion: 0.23
Nodes (16): AuthValues, component_matches_major(), find_javaw_under(), JavaLaunchRequest, launch(), LaunchedJava, resolve_java_runtime(), ResolvedAuth (+8 more)

### Community 78 - "commands/java.rs"
Cohesion: 0.12
Nodes (51): all_none_falls_back_to_defaults(), effective(), EffectiveLaunchConfig, explicit_memory_override_wins(), GlobalJavaDefaults, instance_with_settings(), java_path_override(), legacy_ram_fields_still_override_when_no_new_settings() (+43 more)

### Community 79 - "system.rs"
Cohesion: 0.15
Nodes (33): auto_export_settings_if_due(), close_launcher_window(), ConfigProfile, copy_file(), delete_all_data(), delete_config_profile(), export_settings(), exports_dir() (+25 more)

### Community 80 - "gl-java/src/lib.rs"
Cohesion: 0.22
Nodes (18): read_version_profile(), build_classpath_excludes_natives_and_dedupes(), build_game_args_fullscreen_takes_priority_over_custom_resolution(), build_game_args_substitutes_and_appends_resolution_and_server(), build_jvm_args_clamps_ram_to_documented_bounds(), build_jvm_args_honors_quoted_values_with_spaces(), build_jvm_args_substitutes_and_filters_classpath_placeholder(), inherited_profile_without_jar_uses_vanilla_root_jar() (+10 more)

### Community 81 - "collect_args"
Cohesion: 0.70
Nodes (5): collect_args(), features_match(), os_matches(), Value, rules_allow()

### Community 82 - "DiscordRpcService"
Cohesion: 0.23
Nodes (7): DiscordRpcService, now_unix(), Default, Drop, Option, Self, DiscordIpcClient

### Community 83 - "mod_provenance.rs"
Cohesion: 0.30
Nodes (18): corrupt_store_falls_back_to_empty_rather_than_panicking(), load(), missing_store_yields_empty_default(), ModProvenance, ModSource, ProvenanceStore, record(), record_load_remove_roundtrip() (+10 more)

### Community 84 - "SkinViewer.svelte"
Cohesion: 0.09
Nodes (16): bodyRenderUrl, capeLabel, capeMode, cleanUuid, displayName, failed, fallbackRenderUrl, model (+8 more)

### Community 85 - "compilerOptions"
Cohesion: 0.12
Nodes (16): compilerOptions, allowImportingTsExtensions, erasableSyntaxOnly, lib, module, moduleDetection, noEmit, noFallthroughCasesInSwitch (+8 more)

### Community 86 - "AppState"
Cohesion: 0.17
Nodes (23): JavaInstanceService, JavaVersionService, cancel_download(), clear_finished_downloads(), DownloadEntryDto, list_downloads(), pause_download(), remove_download() (+15 more)

### Community 87 - "integrations.rs"
Cohesion: 0.29
Nodes (19): accept_oauth_code(), DiscordProfile, generate_random_url_safe(), get_announcement(), get_news(), login_discord(), logout_discord(), oauth_success_page() (+11 more)

### Community 88 - "dir_link.rs"
Cohesion: 0.33
Nodes (15): apply(), copy_dir_recursive(), create_junction(), detach(), is_junction(), keep_existing_never_loses_instance_files(), remove_junction(), AdoptStrategy (+7 more)

### Community 89 - "SyncTarget"
Cohesion: 0.24
Nodes (11): AdoptStrategy, MergeFormat, Option, String, Vec, SyncPack, SyncTarget, VersionOverride (+3 more)

### Community 90 - "latite.rs"
Cohesion: 0.28
Nodes (14): dll_file_name(), falls_back_to_name_and_date_for_non_standard_tags(), format_display_name(), format_published_at(), LatiteVersion, list_versions(), parse_latite_tag(), parse_versions() (+6 more)

### Community 91 - "throwaway_host.rs"
Cohesion: 0.25
Nodes (12): HostGuard, injecting_into_a_dead_process_fails_cleanly(), injects_a_real_dll_into_a_throwaway_process(), missing_dll_is_reported_before_touching_the_process(), process_lookup_finds_a_spawned_host_and_loses_it_after_exit(), Child, Drop, PathBuf (+4 more)

### Community 92 - "HorizonRelease"
Cohesion: 0.27
Nodes (12): HorizonRelease, missing_windows_zip_is_an_error(), not_found_payload_is_reported(), parse_release(), parse_releases(), pick_sums_asset(), pick_zip_asset(), picks_exact_windows_zip_not_other_platforms() (+4 more)

### Community 93 - "commands/levilamina_mods.rs"
Cohesion: 0.29
Nodes (15): delete_levilamina_mod(), download_levilamina_mod(), extract_zip(), fetch_levilamina_mods(), levilamina_mod_installed(), mod_install_dir(), mods_root(), open_levilamina_mods_folder() (+7 more)

### Community 94 - "commands/skins.rs"
Cohesion: 0.33
Nodes (15): add_skin_from_file(), add_skin_from_username(), apply_skin(), delete_saved_skin(), get_capes(), hide_cape(), list_saved_skins(), reset_skin() (+7 more)

### Community 95 - "commands/tweaks.rs"
Cohesion: 0.28
Nodes (18): BedrockTweaksIndexDto, build_bedrock_tweaks_pack(), build_vanilla_tweaks_pack(), fetch_image_bytes(), list_bedrock_tweaks(), list_vanilla_tweaks(), new_uuid_v4(), AppState (+10 more)

### Community 96 - ".new"
Cohesion: 0.50
Nodes (3): Result, Self, String

### Community 97 - "SyncRegistry"
Cohesion: 0.19
Nodes (10): AdoptStrategy, Mutex, Option, Path, PathBuf, Result, Self, SyncPack (+2 more)

### Community 98 - "compilerOptions"
Cohesion: 0.13
Nodes (14): compilerOptions, allowArbitraryExtensions, allowJs, checkJs, module, moduleDetection, noEmit, target (+6 more)

### Community 99 - "glacier-launcher"
Cohesion: 0.17
Nodes (16): gl-auth, gl-bedrock, gl-clients, gl-download, gl-injection, gl-integrations, gl-java, gl-launch (+8 more)

### Community 101 - "BedrockScreenshotsView.svelte"
Cohesion: 0.11
Nodes (12): formatSize(), closeLightbox(), copyScreenshotToClipboard(), formatSize(), lightboxKeydown(), lightboxNext(), lightboxPrev(), screenshotUrl() (+4 more)

### Community 102 - "commands/glacier_client.rs"
Cohesion: 0.24
Nodes (17): GlacierClientVersion, GlacierManifest, get_glacier_download_counts(), get_glacier_manifest(), glacier_installed_size_bytes(), install_glacier_client(), launch_glacier_client(), AppHandle (+9 more)

### Community 104 - "launcher.rs"
Cohesion: 0.26
Nodes (17): classpath_separator(), detect_java_major(), find_first_javaw_under(), find_javaw_in_registry(), heuristic_major_from_path(), LibraryEntry, maven_coord_to_path(), md5() (+9 more)

### Community 105 - "atlauncher.rs"
Cohesion: 0.40
Nodes (9): AtInstance, AtLauncherBlock, AtLoaderVersion, read_instance(), Option, Path, String, Vec (+1 more)

### Community 106 - "settings.ts"
Cohesion: 0.13
Nodes (16): canAdvance(), create(), ensureVersionInstalled(), loadVersions(), next(), toast(), BedrockInstance, EffectiveLaunchConfig (+8 more)

### Community 107 - "interop.js"
Cohesion: 0.24
Nodes (8): comboFromEvent(), ensureTabCyclers(), matchesAction(), pageSizeFor(), REBINDABLE_DEFAULTS, refreshCyclerButtons(), tabsOf(), tauriWindow

### Community 108 - "BedrockError"
Cohesion: 0.23
Nodes (10): BedrockError, IoContext, Error, Into, PathBuf, Result, String, T (+2 more)

### Community 109 - "oderso.rs"
Cohesion: 0.25
Nodes (13): DllEntry, list_dlls(), parse_dll_list(), parses_and_sorts_dll_entries_newest_first(), raw_url(), Client, Result, String (+5 more)

### Community 110 - "OnboardingModal.svelte"
Cohesion: 0.16
Nodes (9): toggle(), currentStepKey, finish(), handleKeydown(), lastStep, on, selected, skip() (+1 more)

### Community 111 - ".parse"
Cohesion: 0.21
Nodes (9): MavenCoordinate, parses_basic_coordinate(), parses_classifier_and_extension(), parses_extension_without_classifier(), Option, Result, Self, String (+1 more)

### Community 112 - "DownloadError"
Cohesion: 0.27
Nodes (7): DownloadError, Box, Error, Into, PathBuf, Self, String

### Community 113 - "modrinth_app.rs"
Cohesion: 0.40
Nodes (9): MrLoaderVersion, MrMetadata, MrProfile, read_profile(), Option, Path, String, Vec (+1 more)

### Community 114 - "paths.rs"
Cohesion: 0.22
Nodes (22): com_mojang_root(), counts_directories_as_entries(), empty_subfolder_never_wins(), falls_back_to_shared_when_no_account_has_the_subfolder(), falls_back_to_shared_when_users_root_is_absent(), live_dir_for(), live_root_for(), minecraft_pe_dir() (+14 more)

### Community 115 - "compilerOptions"
Cohesion: 0.18
Nodes (10): compilerOptions, esModuleInterop, jsx, module, moduleResolution, noEmit, skipLibCheck, strict (+2 more)

### Community 117 - "check"
Cohesion: 0.33
Nodes (9): check(), PrelaunchWarning, Into, JavaInstance, Option, Path, String, Vec (+1 more)

### Community 119 - "package.json"
Cohesion: 0.25
Nodes (7): description, name, private, scripts, build, dev, version

### Community 120 - "presets.rs"
Cohesion: 0.38
Nodes (6): args_for(), find(), JvmPreset, Option, String, Vec

### Community 121 - "setup_tray"
Cohesion: 0.38
Nodes (6): apply_native_window_chrome(), AppHandle, Result, run(), setup_tray(), WebviewWindow

### Community 123 - "default.json"
Cohesion: 0.33
Nodes (5): description, identifier, permissions, $schema, windows

### Community 124 - "set_settings"
Cohesion: 0.57
Nodes (6): LauncherSettings, Result, get_settings(), keep_newer_java_token(), set_settings(), String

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

### Community 130 - "read_instance"
Cohesion: 0.39
Nodes (8): CfLoader, CfManifest, read_instance(), Option, Path, String, Vec, scan()

### Community 133 - "detect.rs"
Cohesion: 0.36
Nodes (7): appdata(), detect_all(), instances_dir(), Option, Path, PathBuf, Vec

### Community 135 - "ai.rs"
Cohesion: 0.33
Nodes (9): Candidate, ContentBody, explain_crash_log(), GenerateContentResponse, Part, Result, State, String (+1 more)

### Community 141 - "java_process.rs"
Cohesion: 0.07
Nodes (52): kill_errors_for_untracked_instance(), kill_process_tree(), mark_exited_removes_from_list_and_drops_buffer(), pid_of_reflects_registration_and_removal(), ProcessEntry, ProcessRegistry, push_log_line_is_noop_for_unknown_instance(), register_push_and_read_roundtrip() (+44 more)

### Community 145 - "commands/mod.rs"
Cohesion: 0.29
Nodes (8): ensure_direct_child(), ensure_direct_child_accepts_child_and_rejects_outside(), Path, PathBuf, Result, String, safe_file_name(), scratch()

### Community 146 - "loader_map.rs"
Cohesion: 0.62
Nodes (6): from_atlauncher_loader_type(), from_curseforge_loader_name(), from_mmc_component_uid(), from_modrinth_loader(), ModLoaderKind, Option

### Community 149 - "Prompt for the next chat"
Cohesion: 0.29
Nodes (6): CSS housekeeping, Established patterns to reuse, not reinvent, Known open issue (not yet verified live), Prompt for the next chat, Suggested next targets, roughly in priority order, Verification

### Community 150 - "list_jar_names"
Cohesion: 0.60
Nodes (5): list_jar_names(), mod_filenames(), Path, String, Vec

### Community 151 - "update.rs"
Cohesion: 0.31
Nodes (17): LauncherRelease, LauncherUpdateInfo, check_launcher_update(), download_launcher_update(), install_launcher_update(), launcher_version(), list_client_releases(), list_glacier_client_releases() (+9 more)

### Community 152 - "version.rs"
Cohesion: 0.20
Nodes (5): is_newer_version(), normalize_tag(), parse_version(), Option, String

### Community 153 - "GitHubRelease"
Cohesion: 0.31
Nodes (8): GitHubAsset, GitHubRelease, LauncherRelease, LauncherUpdateInfo, GitHubAsset, Option, String, Vec

### Community 154 - "UpdateChecker"
Cohesion: 0.39
Nodes (5): Client, Result, Self, String, UpdateChecker

### Community 156 - "gl-modpack/src/models.rs"
Cohesion: 0.25
Nodes (16): CfAddon, CfSearchResult, CurseForgeFileRef, ModInfo, ModLoader, ModpackFile, ModpackPlan, ModReport (+8 more)

### Community 157 - "launchers.rs"
Cohesion: 0.14
Nodes (53): begin_horizon_op(), build_info(), build_status(), detect_lunar_badlion(), DirectLaunchFilesDto, dirs_local_app_data(), dirs_user_profile(), emit_horizon_progress() (+45 more)

### Community 158 - "reuse.rs"
Cohesion: 0.08
Nodes (47): Arc, AssetJob, collect_libraries(), DownloadJob, extract_native_jar(), InstallProgress, InstallService, library_paths_escaping_libraries_dir_are_skipped() (+39 more)

### Community 159 - "theme.ts"
Cohesion: 0.16
Nodes (17): clamp, Downloads(), clamp, Editions, chips, clamp, headline, Tools() (+9 more)

### Community 160 - "mod_loader.rs"
Cohesion: 0.08
Nodes (52): download_to_file(), get_string(), Client, Path, Result, String, requires_legacy_patching(), Value (+44 more)

### Community 161 - "Release.tsx"
Cohesion: 0.21
Nodes (11): remotion, Release(), scenes, starts, timing, TOTAL, Root(), fade() (+3 more)

### Community 162 - "pack_preview.rs"
Cohesion: 0.23
Nodes (12): loader_from_value(), PackPreview, preview_pack(), previews_mrpack_without_extracting(), Option, Path, Result, String (+4 more)

### Community 163 - "Clients.tsx"
Cohesion: 0.20
Nodes (7): BeatProps, bedrockChips, Chip, clamp, Clients(), javaChips, windowStyle

### Community 164 - "SyncReport"
Cohesion: 0.13
Nodes (17): preview(), Path, String, apply(), detach(), AdoptStrategy, DetachMode, Option (+9 more)

### Community 167 - "InstallProfile"
Cohesion: 0.15
Nodes (16): DataSides, DataValue, InstallLibrary, InstallProfile, LibraryArtifact, LibraryDownloads, parses_real_shape(), Processor (+8 more)

### Community 168 - "ModpacksView.svelte"
Cohesion: 0.22
Nodes (4): r(), onSearchKey(), search(), setSource()

### Community 170 - "Speed.tsx"
Cohesion: 0.32
Nodes (7): cards, clamp, icons, rise(), slideIn(), Speed(), ease

### Community 171 - "Intro.tsx"
Cohesion: 0.40
Nodes (4): react, clamp, Intro(), TITLE_WORDS

### Community 178 - "io_err"
Cohesion: 0.23
Nodes (10): io_err(), JavaError, Error, FnOnce, Into, PathBuf, String, ZipError (+2 more)

### Community 186 - "OptionsDocument"
Cohesion: 0.22
Nodes (7): OptionsDocument, Option, Path, Result, Self, String, Vec

### Community 187 - ".list_screenshots"
Cohesion: 0.23
Nodes (10): ScreenshotFile, BedrockScreenshotService, Into, Option, Path, PathBuf, Result, Self (+2 more)

### Community 188 - "io_err"
Cohesion: 0.22
Nodes (12): io_err(), Error, Path, PathBuf, String, SyncError, apply(), detach() (+4 more)

### Community 189 - "gl-bedrock/src/model.rs"
Cohesion: 0.26
Nodes (10): AppliedShader, BedrockBackup, BedrockInstance, BedrockPack, BedrockWorld, OptionEntry, OptionKind, PackKind (+2 more)

### Community 190 - ".list_packs"
Cohesion: 0.19
Nodes (13): BedrockPackService, find_icon(), PackDirs, read_pack_name(), Default, Option, PackKind, Path (+5 more)

### Community 193 - "src/client_library.rs"
Cohesion: 0.19
Nodes (16): encode_path(), index_url(), media_url(), parse_index(), parses_and_groups_by_version_and_name(), PathEntry, raw_url(), Result (+8 more)

### Community 194 - "gl-bedrock/src/lib.rs"
Cohesion: 0.23
Nodes (14): backup_create_and_restore_roundtrip(), backup_with_nothing_present_errors(), instance_create_list_rename_delete_roundtrip(), instance_ids_deduplicate_on_slug_collision(), instance_switch_swaps_live_folders(), options_service_load_save_and_restore(), pack_service_lists_by_manifest_name(), restore_never_overwrites_without_a_prior_backup_safety_copy() (+6 more)

### Community 195 - "export_mrpack"
Cohesion: 0.29
Nodes (13): add_dir_to_zip(), add_file_to_zip(), export_mrpack(), ExportOptions, Path, PathBuf, Result, SimpleFileOptions (+5 more)

### Community 196 - "commands/client_library.rs"
Cohesion: 0.31
Nodes (14): ClientLibraryDownload, client_library_site_url(), client_library_versions(), get_client_library_packs(), install_client_library_download(), installed_path(), is_client_library_download_installed(), resource_packs_dir() (+6 more)

### Community 197 - "gl-modpack/src/hash.rs"
Cohesion: 0.48
Nodes (11): for_each_chunk(), hex_encode(), known_sha1_of_abc(), AsRef, FnMut, Path, Result, String (+3 more)

### Community 198 - "GlacierClientVersion"
Cohesion: 0.46
Nodes (3): GlacierClientVersion, Path, PathBuf

### Community 199 - "read_mod_provenance"
Cohesion: 0.32
Nodes (7): ExportOptions, ModProvenanceEntry, read_mod_provenance(), Option, Path, String, Vec

### Community 200 - "VersionsView.svelte"
Cohesion: 0.32
Nodes (4): cancelFor(), progressFor(), queueEntry(), ViewMode

## Ambiguous Edges - Review These
- `inventory-shell.md` → `scratch.txt (per-file special-character scratch dump)`  [AMBIGUOUS]
  scratch.txt · relation: references
- `PARITY.md (parity ledger)` → `scratch.txt (per-file special-character scratch dump)`  [AMBIGUOUS]
  scratch.txt · relation: references
- `README.md (Glacier Launcher overview)` → `scratch.txt (per-file special-character scratch dump)`  [AMBIGUOUS]
  scratch.txt · relation: references

## Knowledge Gaps
- **203 isolated node(s):** `BedrockInstance`, `EffectiveLaunchConfig`, `JavaAccount`, `JvmPreset`, `ModLoaderKind` (+198 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 880 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **41 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **What is the exact relationship between `inventory-shell.md` and `scratch.txt (per-file special-character scratch dump)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **What is the exact relationship between `PARITY.md (parity ledger)` and `scratch.txt (per-file special-character scratch dump)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **What is the exact relationship between `README.md (Glacier Launcher overview)` and `scratch.txt (per-file special-character scratch dump)`?**
  _Edge tagged AMBIGUOUS (relation: references) - confidence is low._
- **Why does `AppState` connect `AppState` to `DownloadQueue`, `src/notifications.rs`, `.new`, `commands/client_library.rs`, `gl-auth/src/lib.rs`, `launcher_import.rs`, `ai.rs`, `theme.rs`, `BedrockInstanceService`, `themes.rs`, `SyncEngine`, `java_process.rs`, `commands/notifications.rs`, `DiscordRpcService`, `java_packs.rs`, `integrations.rs`, `commands/levilamina_mods.rs`, `commands/skins.rs`?**
  _High betweenness centrality (0.298) - this node is a cross-community bridge._
- **Why does `BedrockInstanceService` connect `BedrockInstanceService` to `gl-bedrock/src/lib.rs`, `AppState`?**
  _High betweenness centrality (0.084) - this node is a cross-community bridge._
- **Why does `ProcessRegistry` connect `java_process.rs` to `launch.rs`, `AppState`?**
  _High betweenness centrality (0.074) - this node is a cross-community bridge._
- **What connects `BedrockInstance`, `EffectiveLaunchConfig`, `JavaAccount` to the rest of the system?**
  _203 weakly-connected nodes found - possible documentation gaps or missing edges._