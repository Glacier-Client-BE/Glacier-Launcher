//! Launcher settings, theming, localization, stats, and notifications, built
//! on gl-persistence.
//!
//! `LauncherSettings` mirrors the C# `Models/LauncherSettings.cs` shape
//! field-for-field (including its default System.Text.Json PascalCase
//! property names) so the legacy flat `glacier-settings.json` file can be
//! read directly during migration, before being re-saved through
//! `gl_persistence`'s versioned envelope.

pub mod notifications;
pub mod themes;
pub mod user_error;

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

pub use notifications::{AppNotification, NotificationService};
pub use themes::{ThemeDefinition, ThemeService};

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;
const LEGACY_SETTINGS_FILE: &str = "glacier-settings.json";
const SETTINGS_FILE: &str = "settings.json";

/// `%USERPROFILE%\Glacier Launcher` - matches LauncherUtilityService.LauncherRoot,
/// unless a completed data move left a pointer to another folder.
pub fn launcher_root() -> PathBuf {
    if let Some(moved) = moved_root() {
        return moved;
    }
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    home.join("Glacier Launcher")
}

/// The folder a data move switched to, read from `location.json` in the
/// platform config dir (the file the data move writes). Ignored when that
/// folder no longer exists, so a deleted move target falls back to the default.
fn moved_root() -> Option<PathBuf> {
    let config = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?
    };
    let text = std::fs::read_to_string(
        config
            .join("glacier-launcher-location")
            .join("location.json"),
    )
    .ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let root = PathBuf::from(value.get("root")?.as_str()?);
    root.is_dir().then_some(root)
}

pub fn cache_dir() -> PathBuf {
    launcher_root().join("cache")
}

fn legacy_settings_path() -> PathBuf {
    launcher_root().join(LEGACY_SETTINGS_FILE)
}

fn settings_path() -> PathBuf {
    launcher_root().join(SETTINGS_FILE)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct SavedServer {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub address: String,
    #[serde(default = "default_bedrock_port")]
    pub port: i32,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub icon_color: String,
}

fn default_bedrock_port() -> i32 {
    19132
}

fn default_backup_keep_last() -> i32 {
    10
}

fn default_true() -> bool {
    true
}

/// A saved Microsoft/Xbox → Minecraft sign-in, mirroring `Models.JavaAccount`.
/// Lets the Settings panel switch between multiple signed-in accounts
/// without re-authenticating each time (`XboxProfileService.SwitchAccount`/
/// `PersistAccount`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct JavaAccount {
    /// Minecraft UUID when available, else the account's Xbox XUID — matches
    /// `PersistAccount`'s `id = string.IsNullOrWhiteSpace(mcProfile.Uuid) ?
    /// profile.Xuid : mcProfile.Uuid`.
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub gamertag: String,
    #[serde(default)]
    pub xuid: String,
    #[serde(default)]
    pub gamer_picture_url: String,
    #[serde(default)]
    pub minecraft_access_token: String,
    #[serde(default)]
    pub minecraft_access_token_expiry: String,
    #[serde(default)]
    pub minecraft_skin_url: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub last_used_at: String,
}

// Field-by-field port of Models/LauncherSettings.cs. Defaults are wired via
// `#[serde(default)]` + `Default` below rather than the macro above, since
// per-field default-fn plumbing for ~90 fields is not worth a macro; a plain
// struct + Default impl is more readable and just as migration-safe.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase", default)]
pub struct LauncherSettings {
    pub edition: String,
    pub selected_client: String,
    pub discord_rich_presence: bool,
    pub last_used_version: String,
    pub username: String,
    pub user_handle: String,
    pub close_after_launch: bool,
    pub auto_inject: bool,
    pub injection_delay_ms: i32,

    pub accent_color: String,
    pub theme_preset: String,
    pub blur_intensity: i32,
    pub background_opacity: f64,
    pub custom_background_path: String,
    pub compact_mode: bool,
    pub animations_enabled: bool,
    pub animation_speed: f64,
    pub active_theme_id: String,
    pub font_family: String,
    pub ui_scale_pct: i32,
    pub background_fit: String,

    /// Which side of the window panels slide in from/anchor to: "right"
    /// (default, matches the original) or "left".
    pub panel_side: String,
    /// User-dragged panel width in px, from the resize handle beside the
    /// panel's edge. `0.0` means "use the CSS default" (`min(460px, 92vw)`).
    pub panel_width_px: f64,

    pub window_width: f64,
    pub window_height: f64,
    pub remember_window_size: bool,
    pub minimize_to_tray: bool,
    /// Tray: while a Java game is running, closing the main window hides it
    /// to the tray instead of quitting the launcher, so the session survives
    /// the window being closed. Off keeps the normal close behaviour.
    pub tray_keep_running_while_playing: bool,

    /// QOL: auto-remove finished (completed/failed/cancelled) downloads from
    /// the Downloads panel after this many days. `0` disables it - the
    /// panel keeps every finished entry until "Clear finished" is clicked
    /// manually, same as before this existed.
    pub auto_clear_downloads_after_days: i32,

    /// QOL: tooltip hover delay in milliseconds. Some users want tooltips
    /// instant, some want them to basically never pop up while just moving
    /// the mouse across the UI - this was a hardcoded 350ms.
    pub tooltip_delay_ms: i32,

    /// QOL: max simultaneous downloads. Read once at startup when the
    /// download queue is built (`AppState::new`) - changing it takes effect
    /// on the next launch rather than live-resizing the running semaphore,
    /// which tokio doesn't support shrinking safely mid-flight.
    pub max_concurrent_downloads: i32,

    /// QOL: notification categories ("downloads", "updates", "social") the
    /// user doesn't want recorded into the notification bell / toast
    /// history. Category is inferred client-side (see App.svelte's
    /// `notificationCategory`) from the notification's own text, so this is
    /// enforced entirely in the frontend before the record call is made -
    /// nothing backend-side needs to know about categories.
    pub muted_notification_categories: Vec<String>,

    /// QOL: OS-level (system tray/toast) notifications for long operations
    /// finishing while the window isn't focused - separate from the in-app
    /// toast/notification-bell system, which is easy to miss while alt-
    /// tabbed into the game.
    pub desktop_notifications_enabled: bool,

    /// QOL: labels (from the Ctrl+K search index) the user has pinned to
    /// the Home screen's quick-access row. Keyed by label rather than a
    /// dedicated id since every search-index entry's label is already a
    /// fixed, unique string.
    pub pinned_panels: Vec<String>,

    /// QOL: global (works even when the launcher isn't focused/is minimized
    /// to tray) hotkey that launches the game, as a Tauri accelerator string
    /// (e.g. `"CommandOrControl+Shift+L"`). Empty disables it - registering
    /// nothing at startup, same as never having this feature.
    pub quick_launch_hotkey: String,

    /// Unix-ms timestamp of the last automatic (not user-triggered) settings
    /// export, so a periodic check can tell "due" from "already ran today".
    /// A plain timestamp rather than an ISO string specifically to avoid
    /// needing a date-parsing dependency just for this one staleness check.
    pub last_settings_auto_export_unix_ms: i64,

    pub show_recently_launched: bool,
    pub recently_launched: Vec<String>,

    pub total_playtime_seconds: i64,
    pub last_played: String,

    pub pinned_versions: Vec<String>,

    pub version_sort_mode: String,
    pub show_only_downloaded: bool,

    pub active_vanilla_version: String,

    pub java_active_version: String,
    pub java_last_used_version: String,
    pub java_active_instance_id: String,

    pub java_use_dot_minecraft: bool,
    pub java_minecraft_dir: String,

    pub java_runtime_path: String,
    pub java_min_ram_mb: i32,
    pub java_max_ram_mb: i32,

    pub java_custom_jvm_args: String,
    pub java_backup_saves_before_launch: bool,
    pub java_fullscreen: bool,
    pub java_window_width: i32,
    pub java_window_height: i32,
    pub java_use_custom_resolution: bool,
    pub java_server_address: String,
    pub java_server_port: i32,

    pub show_launch_console: bool,

    /// Whether instance group/folder sections in `JavaInstancesView` start
    /// collapsed. Purely a display preference — `false` (expanded, today's
    /// existing behavior) for every setting file that predates this field.
    pub collapse_instance_groups: bool,

    pub java_show_snapshots: bool,
    pub java_show_historical: bool,

    pub java_username: String,
    pub java_uuid: String,
    pub java_access_token: String,

    pub java_offline_mode: bool,
    pub java_offline_username: String,
    pub java_access_token_expiry: String,
    pub java_skin_url: String,

    pub java_skin_slim_model: bool,

    /// Show the player's character above the launch button on Home.
    #[serde(default = "default_home_skin_visible")]
    pub home_skin_visible: bool,
    /// A skin PNG the player picked for the Bedrock home character, used when
    /// the equipped skin is an encrypted Marketplace skin or character-creator outfit.
    pub home_skin_path: String,
    /// Download a newer launcher release in the background and offer a restart.
    #[serde(default = "default_true_setting")]
    pub auto_update_launcher: bool,
    /// Keep Bedrock clients (Flarial, OderSo, LeviLamina, web custom clients) current.
    #[serde(default = "default_true_setting")]
    pub auto_update_clients: bool,
    /// Keep Horizon on the newest nightly (on startup, and while the launcher is open).
    #[serde(default = "default_true_setting")]
    pub auto_update_horizon: bool,
    /// Update an instance's mods to their newest compatible versions before it launches.
    #[serde(default = "default_true_setting")]
    pub auto_update_mods: bool,

    pub skin_viewer_mode: String,
    pub skin_viewer_model: String,
    pub skin_viewer_cape_mode: String,

    pub skin_changed_ticks: i64,

    pub last_applied_skin_path: String,
    pub active_java_account_id: String,
    pub java_accounts: Vec<JavaAccount>,

    pub custom_dll_path: String,

    pub default_custom_client_id: String,

    pub accelerate_loading_ms: i32,

    pub prevent_game_suspend: bool,

    pub verify_injection: bool,

    pub curse_forge_api_key: String,

    /// User-supplied Gemini API key — never shipped with the app, entered by
    /// the user in Settings and used directly from their own machine. Powers
    /// "Explain with AI" on crash logs (see `commands::ai::explain_crash_log`).
    pub gemini_api_key: String,

    pub check_updates_on_startup: bool,
    pub skipped_launcher_version: String,
    pub last_update_check: String,

    pub xbox_gamertag: String,
    pub xbox_xuid: String,
    pub xbox_gamer_picture_url: String,
    pub xbox_gamerscore: String,
    pub xbox_account_tier: String,
    pub xbox_bio: String,

    pub xbox_live_refresh_token: String,

    pub discord_logged_in: bool,
    pub discord_user_id: String,
    pub discord_username: String,
    pub discord_avatar: String,
    pub discord_token: String,
    /// Discord refresh token (identify scope). Discord access tokens expire
    /// after ~7 days, so this is what keeps the avatar/username current.
    #[serde(default)]
    pub discord_refresh_token: String,
    /// RFC 3339 expiry of `discord_token`; empty when unknown.
    #[serde(default)]
    pub discord_token_expiry: String,

    pub profile_display_mode: String,

    pub saved_servers: Vec<SavedServer>,

    pub bedrock_active_instance_id: String,

    pub onboarding_completed: bool,

    pub accessibility_mode: bool,

    /// UI display language — a frontend `i18n.svelte.ts` `LangCode` string
    /// (`"en"`, `"es"`, `"de"`, `"fr"`, `"zh"`, `"hi"`, `"ja"`, `"id"`,
    /// `"fil"`). The backend never interprets this itself, just persists
    /// it; an unrecognized value (e.g. from a downgrade) is handled
    /// frontend-side by falling back to English rather than erroring here.
    pub language: String,

    pub last_dismissed_announcement_id: String,

    /// QOL "What's new": the launcher version the user has already seen the
    /// changelog popup for. Compared against the running version at
    /// startup — a mismatch (and a non-empty value, so this doesn't fire on
    /// someone's very first launch ever) means the app was just updated,
    /// so the changelog for the new version is shown once automatically.
    pub last_seen_changelog_version: String,

    /// Auto-backup-every-N-launches for Bedrock worlds (feature 20). `0`
    /// disables it. Global rather than per-world, matching the scope of the
    /// existing manual "Back up now" action (whole com.mojang snapshot).
    pub bedrock_auto_backup_every_n_launches: i32,
    /// Bedrock launches since the last auto-backup ran. Reset to 0 whenever
    /// an auto-backup fires (manual backups don't reset it).
    pub bedrock_launches_since_backup: i32,

    /// Retention for automatic backups (auto, pre-version-switch,
    /// pre-modpack-update): keep the newest N and delete older ones. `0`
    /// keeps everything. Manual backups are never pruned.
    #[serde(default = "default_backup_keep_last")]
    pub backup_keep_last: i32,
    /// Snapshot the live Bedrock com.mojang folders before switching
    /// instances, so a bad switch can be rolled back from the Backups panel.
    #[serde(default = "default_true")]
    pub backup_before_version_switch: bool,
    /// Snapshot a Java instance's `mods/` and `config/` before a modpack
    /// update overwrites them.
    #[serde(default = "default_true")]
    pub backup_before_modpack_update: bool,

    /// Feature 23: whether the user has dismissed the one-time marketplace
    /// content reminder banner on the Bedrock Worlds/Backups panels.
    pub bedrock_marketplace_reminder_dismissed: bool,

    /// Absolute paths of screenshots the user has starred in the Photos
    /// panel. A plain list rather than a per-file marker because screenshots
    /// live in the live `com.mojang` folder, not launcher-managed storage —
    /// there's nowhere else to persist a per-file flag that survives the
    /// game (or a backup/restore) touching that folder.
    pub bedrock_favorite_screenshots: Vec<String>,

    /// UI polish feature 37: user-rebound keyboard shortcuts, serialized as a
    /// JSON object mapping action name (`"search"`, `"launch"`,
    /// `"fullscreen"`) to a normalized combo string (e.g. `"ctrl+k"`).
    /// `"{}"` (the default) means every action uses its hardcoded default
    /// combo. Kept as an opaque JSON string rather than a typed map since the
    /// set of rebindable actions is a frontend concern (`interop.js`), not
    /// something the Rust side interprets.
    pub keyboard_shortcuts: String,

    /// UI polish feature 42: whether the user has dismissed the first-run
    /// onboarding checklist card shown once after the setup wizard finishes.
    pub onboarding_checklist_dismissed: bool,

    /// Mods & content feature 17: starred/favorited mod project ids
    /// (Modrinth project id, or a CurseForge numeric id as a string) from the
    /// mod browse UI. Local-only, same persistence path as everything else.
    pub starred_mod_ids: Vec<String>,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            edition: "bedrock".into(),
            selected_client: "Latite Client".into(),
            discord_rich_presence: true,
            last_used_version: String::new(),
            username: String::new(),
            user_handle: String::new(),
            close_after_launch: false,
            auto_inject: false,
            injection_delay_ms: 2000,

            accent_color: "#7289da".into(),
            theme_preset: "dark".into(),
            // Defaults to off: backdrop-filter blur is expensive on low-end iGPUs
            // (e.g. Celeron N5100). Users on faster hardware can re-enable it in Settings.
            blur_intensity: 0,
            background_opacity: 0.80,
            custom_background_path: String::new(),
            compact_mode: false,
            animations_enabled: true,
            animation_speed: 1.0,
            active_theme_id: String::new(),
            font_family: String::new(),
            ui_scale_pct: 100,
            background_fit: "cover".into(),

            panel_side: "right".into(),
            panel_width_px: 0.0,

            window_width: 720.0,
            window_height: 480.0,
            remember_window_size: true,
            minimize_to_tray: false,
            tray_keep_running_while_playing: false,
            auto_clear_downloads_after_days: 0,
            tooltip_delay_ms: 350,
            max_concurrent_downloads: 4,
            muted_notification_categories: Vec::new(),
            desktop_notifications_enabled: false,
            pinned_panels: Vec::new(),
            quick_launch_hotkey: String::new(),
            last_settings_auto_export_unix_ms: 0,

            show_recently_launched: true,
            recently_launched: Vec::new(),

            total_playtime_seconds: 0,
            last_played: String::new(),

            pinned_versions: Vec::new(),

            version_sort_mode: "newest".into(),
            show_only_downloaded: false,

            active_vanilla_version: String::new(),

            java_active_version: String::new(),
            java_last_used_version: String::new(),
            java_active_instance_id: String::new(),

            java_use_dot_minecraft: true,
            java_minecraft_dir: String::new(),

            java_runtime_path: String::new(),
            java_min_ram_mb: 512,
            java_max_ram_mb: 2048,

            java_custom_jvm_args: String::new(),
            java_backup_saves_before_launch: false,
            java_fullscreen: false,
            java_window_width: 854,
            java_window_height: 480,
            java_use_custom_resolution: false,
            java_server_address: String::new(),
            java_server_port: 25565,

            show_launch_console: true,

            collapse_instance_groups: false,

            java_show_snapshots: false,
            java_show_historical: false,

            java_username: String::new(),
            java_uuid: String::new(),
            java_access_token: String::new(),

            java_offline_mode: false,
            java_offline_username: "Player".into(),
            java_access_token_expiry: String::new(),
            java_skin_url: String::new(),

            java_skin_slim_model: false,

            home_skin_visible: true,
            home_skin_path: String::new(),
            auto_update_launcher: true,
            auto_update_clients: true,
            auto_update_horizon: true,
            auto_update_mods: true,
            skin_viewer_mode: "2d".into(),
            skin_viewer_model: "default".into(),
            skin_viewer_cape_mode: "cape".into(),

            skin_changed_ticks: 0,

            last_applied_skin_path: String::new(),
            active_java_account_id: String::new(),
            java_accounts: Vec::new(),

            custom_dll_path: String::new(),

            default_custom_client_id: String::new(),

            accelerate_loading_ms: 0,

            prevent_game_suspend: false,

            verify_injection: true,

            curse_forge_api_key: String::new(),

            gemini_api_key: String::new(),

            check_updates_on_startup: true,
            skipped_launcher_version: String::new(),
            last_update_check: String::new(),

            xbox_gamertag: String::new(),
            xbox_xuid: String::new(),
            xbox_gamer_picture_url: String::new(),
            xbox_gamerscore: String::new(),
            xbox_account_tier: String::new(),
            xbox_bio: String::new(),

            xbox_live_refresh_token: String::new(),

            discord_logged_in: false,
            discord_user_id: String::new(),
            discord_username: String::new(),
            discord_avatar: String::new(),
            discord_token: String::new(),
            discord_refresh_token: String::new(),
            discord_token_expiry: String::new(),

            profile_display_mode: "auto".into(),

            saved_servers: Vec::new(),

            bedrock_active_instance_id: String::new(),

            onboarding_completed: false,

            accessibility_mode: false,

            language: "en".into(),

            last_dismissed_announcement_id: String::new(),
            last_seen_changelog_version: String::new(),

            bedrock_auto_backup_every_n_launches: 0,
            bedrock_launches_since_backup: 0,
            backup_keep_last: default_backup_keep_last(),
            backup_before_version_switch: true,
            backup_before_modpack_update: true,

            bedrock_marketplace_reminder_dismissed: false,
            bedrock_favorite_screenshots: Vec::new(),

            keyboard_shortcuts: "{}".into(),
            onboarding_checklist_dismissed: false,

            starred_mod_ids: Vec::new(),
        }
    }
}

/// In-memory copy of the settings file. `load()` is called from many hot
/// paths (skin/token lookups, launch, downloads), so it serves this copy
/// instead of re-reading and re-parsing `settings.json` on every call.
/// `save()` writes through to disk first and only then updates the copy, so
/// a failed write never leaves the cache ahead of the file. The lock is held
/// across the disk read/write so the cache and file cannot diverge under
/// concurrent load/save.
static CACHE: Mutex<Option<LauncherSettings>> = Mutex::new(None);

fn lock_cache() -> MutexGuard<'static, Option<LauncherSettings>> {
    CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Load settings, migrating from the legacy flat (no-envelope, PascalCase)
/// `glacier-settings.json` on first run if the new envelope-based
/// `settings.json` doesn't exist yet.
pub fn load() -> gl_persistence::Result<LauncherSettings> {
    let mut cache = lock_cache();
    if let Some(settings) = cache.as_ref() {
        return Ok(settings.clone());
    }
    let settings = load_from_disk()?;
    *cache = Some(settings.clone());
    Ok(settings)
}

fn load_from_disk() -> gl_persistence::Result<LauncherSettings> {
    if let Some(envelope) = gl_persistence::load::<LauncherSettings>(&settings_path())? {
        return Ok(envelope.data);
    }

    // No new-format file yet - try the legacy flat file written by the
    // C# JsonStore-backed SettingsService.
    let legacy_path = legacy_settings_path();
    match std::fs::read_to_string(&legacy_path) {
        Ok(contents) => match serde_json::from_str::<LauncherSettings>(&contents) {
            Ok(settings) => {
                // Persist immediately in the new envelope format; never
                // touch/delete the original legacy file. Written directly
                // (not via `save`) because the caller already holds the
                // cache lock.
                write_to_disk(&settings)?;
                Ok(settings)
            }
            Err(e) => {
                gl_persistence::quarantine_corrupt(&legacy_path);
                Err(e.into())
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(LauncherSettings::default()),
        Err(e) => Err(e.into()),
    }
}

fn write_to_disk(settings: &LauncherSettings) -> gl_persistence::Result<()> {
    gl_persistence::save(&settings_path(), SETTINGS_SCHEMA_VERSION, settings)
}

pub fn save(settings: &LauncherSettings) -> gl_persistence::Result<()> {
    let mut cache = lock_cache();
    write_to_disk(settings)?;
    *cache = Some(settings.clone());
    Ok(())
}

fn default_true_setting() -> bool {
    true
}

fn default_home_skin_visible() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_round_trip_through_persistence() {
        let dir = std::env::temp_dir().join(format!("gl-settings-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");

        let settings = LauncherSettings::default();
        gl_persistence::save(&path, SETTINGS_SCHEMA_VERSION, &settings).unwrap();
        let loaded = gl_persistence::load::<LauncherSettings>(&path)
            .unwrap()
            .unwrap();
        assert_eq!(loaded.data, settings);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn legacy_flat_pascal_case_json_deserializes() {
        let legacy_json = r#"{
            "Edition": "java",
            "SelectedClient": "Custom",
            "DiscordRichPresence": false,
            "InjectionDelayMs": 5000,
            "WindowWidth": 1024.0,
            "AnimationSpeed": 2.5,
            "RecentlyLaunched": ["1.20.1", "1.19.4"]
        }"#;

        let settings: LauncherSettings = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(settings.edition, "java");
        assert_eq!(settings.selected_client, "Custom");
        assert!(!settings.discord_rich_presence);
        assert_eq!(settings.injection_delay_ms, 5000);
        assert_eq!(settings.window_width, 1024.0);
        assert_eq!(settings.recently_launched, vec!["1.20.1", "1.19.4"]);
        // Fields absent from the legacy JSON fall back to defaults.
        assert_eq!(settings.accent_color, "#7289da");
    }
}
