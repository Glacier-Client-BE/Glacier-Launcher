//! Launcher settings, theming, localization, stats, and notifications, built
//! on gl-persistence.
//!
//! `LauncherSettings` mirrors the C# `Models/LauncherSettings.cs` shape
//! field-for-field (including its default System.Text.Json PascalCase
//! property names) so the legacy flat `glacier-settings.json` file can be
//! read directly during migration, before being re-saved through
//! `gl_persistence`'s versioned envelope.

pub mod notifications;
mod seal;
pub mod themes;
pub mod user_error;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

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
    /// `all`, `game` or `playing`, see `gl_integrations::discord::Mode`.
    pub discord_presence_mode: String,
    pub discord_show_version: bool,
    /// Off unless asked for: others can read the server address.
    pub discord_show_server: bool,
    pub discord_show_time: bool,
    pub discord_show_button: bool,
    pub discord_custom_text: String,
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
            discord_presence_mode: "all".into(),
            discord_show_version: true,
            discord_show_server: false,
            discord_show_time: true,
            discord_show_button: true,
            discord_custom_text: String::new(),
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
/// Every change writes through to disk first and only then updates the copy,
/// so a failed write never leaves the cache ahead of the file. The lock is
/// held across read, change and write: two changes can never overwrite each
/// other.
static CACHE: Mutex<Option<LauncherSettings>> = Mutex::new(None);

type Observer = Box<dyn Fn(&LauncherSettings) + Send + Sync>;
static OBSERVER: OnceLock<Observer> = OnceLock::new();

fn lock_cache() -> MutexGuard<'static, Option<LauncherSettings>> {
    CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Registers the one listener told about every saved change (the app uses it
/// to keep the window's copy current). Later calls are ignored.
pub fn on_change(observer: impl Fn(&LauncherSettings) + Send + Sync + 'static) {
    let _ = OBSERVER.set(Box::new(observer));
}

/// Load settings, migrating from the legacy flat (no-envelope, PascalCase)
/// `glacier-settings.json` on first run if the new envelope-based
/// `settings.json` doesn't exist yet.
pub fn load() -> gl_persistence::Result<LauncherSettings> {
    let mut cache = lock_cache();
    if let Some(settings) = cache.as_ref() {
        return Ok(settings.clone());
    }
    let settings = load_from_disk(&settings_path(), &legacy_settings_path())?;
    *cache = Some(settings.clone());
    Ok(settings)
}

/// Changes settings: reads the current values, applies `change`, saves. This
/// and [`merge_patch`] are the only ways to write settings on purpose. There
/// is no "save this whole object", because an object read earlier silently
/// undoes whatever was saved since.
pub fn update(
    change: impl FnOnce(&mut LauncherSettings),
) -> gl_persistence::Result<LauncherSettings> {
    try_update(|settings| {
        change(settings);
        Ok(())
    })
}

/// Merges the given PascalCase keys into the settings and leaves every other
/// key alone. An unknown key or a value of the wrong type fails the whole
/// patch, so a malformed one can never turn into defaults.
pub fn merge_patch(patch: Map<String, Value>) -> gl_persistence::Result<LauncherSettings> {
    try_update(|settings| {
        *settings = patched(settings, patch, UnknownKeys::Reject)?;
        Ok(())
    })
}

/// The settings with an exported file or a saved profile merged in. Nothing is
/// saved: the caller shows and saves the result, so it can be undone.
///
/// Keys this version doesn't know are skipped. Keys that belong to an account
/// are ignored even when the file has them: files written by older versions
/// carry tokens that have long expired, possibly someone else's.
pub fn with_import(file: Map<String, Value>) -> gl_persistence::Result<LauncherSettings> {
    let file = file
        .into_iter()
        .filter(|(key, _)| !is_account_key(key))
        .collect();
    patched(&load()?, file, UnknownKeys::Skip)
}

/// Default preferences for this user: accounts, keys, saved servers and the
/// selected instances are the user's data, not preferences, so they stay.
/// Nothing is saved, as in [`with_import`].
pub fn with_defaults() -> gl_persistence::Result<LauncherSettings> {
    defaults_for(&load()?)
}

fn defaults_for(current: &LauncherSettings) -> gl_persistence::Result<LauncherSettings> {
    let Value::Object(all) = serde_json::to_value(current)? else {
        unreachable!("settings serialize to an object");
    };
    let keep = all
        .into_iter()
        .filter(|(key, _)| is_account_key(key) || USER_DATA_KEYS.contains(&key.as_str()))
        .collect();
    patched(&LauncherSettings::default(), keep, UnknownKeys::Reject)
}

/// Not account data, but still nothing a reset should throw away.
const USER_DATA_KEYS: &[&str] = &[
    "SavedServers",
    "StarredModIds",
    "BedrockFavoriteScreenshots",
    "JavaActiveInstanceId",
    "BedrockActiveInstanceId",
    "OnboardingCompleted",
];

fn try_update(
    change: impl FnOnce(&mut LauncherSettings) -> gl_persistence::Result<()>,
) -> gl_persistence::Result<LauncherSettings> {
    let next = {
        let mut cache = lock_cache();
        let current = match cache.as_ref() {
            Some(settings) => settings.clone(),
            None => load_from_disk(&settings_path(), &legacy_settings_path())?,
        };
        let mut next = current.clone();
        change(&mut next)?;
        if next == current {
            *cache = Some(current);
            return Ok(next);
        }
        write_to_disk(&settings_path(), &next)?;
        *cache = Some(next.clone());
        next
    };
    // Outside the lock, so a listener may read settings.
    if let Some(observer) = OBSERVER.get() {
        observer(&next);
    }
    Ok(next)
}

#[derive(PartialEq)]
enum UnknownKeys {
    Reject,
    Skip,
}

fn patched(
    current: &LauncherSettings,
    patch: Map<String, Value>,
    unknown: UnknownKeys,
) -> gl_persistence::Result<LauncherSettings> {
    let Value::Object(mut all) = serde_json::to_value(current)? else {
        unreachable!("settings serialize to an object");
    };
    for (key, value) in patch {
        if let Some(slot) = all.get_mut(&key) {
            *slot = value;
        } else if unknown == UnknownKeys::Reject {
            return Err(<serde_json::Error as serde::de::Error>::custom(format!(
                "unknown setting '{key}'"
            ))
            .into());
        }
    }
    Ok(serde_json::from_value(Value::Object(all))?)
}

/// True for a key that holds something a stranger could sign in with. Matches
/// by name, so a secret added later is covered without being listed here.
fn is_secret_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    ["token", "apikey", "secret", "password", "credential"]
        .iter()
        .any(|word| key.contains(word))
}

/// True for every key that says who is signed in, secrets included.
fn is_account_key(key: &str) -> bool {
    is_secret_key(key)
        || ["Xbox", "DiscordUser", "DiscordAvatar", "DiscordLoggedIn"]
            .iter()
            .any(|prefix| key.starts_with(prefix))
        || [
            "JavaAccounts",
            "ActiveJavaAccountId",
            "JavaUsername",
            "JavaUuid",
            "JavaSkinUrl",
        ]
        .contains(&key)
}

/// The settings as a file the user may keep or pass on: preferences only,
/// nothing about who is signed in.
pub fn exportable(settings: &LauncherSettings) -> gl_persistence::Result<Map<String, Value>> {
    let Value::Object(mut all) = serde_json::to_value(settings)? else {
        unreachable!("settings serialize to an object");
    };
    all.retain(|key, _| !is_account_key(key));
    Ok(all)
}

/// Text settings that help reproduce a bug and say nothing about the person.
const SUPPORT_TEXT_KEYS: &[&str] = &[
    "Edition",
    "SelectedClient",
    "LastUsedVersion",
    "AccentColor",
    "ThemePreset",
    "FontFamily",
    "Language",
    "JavaActiveVersion",
    "JavaCustomJvmArgs",
    "ActiveVanillaVersion",
    "LastSeenChangelogVersion",
];

/// The settings for a support bundle that a stranger will read. An allowlist:
/// switches and numbers, the texts above, and only the length of any list. A
/// text setting added later stays out until someone adds it on purpose.
pub fn for_support(settings: &LauncherSettings) -> gl_persistence::Result<Map<String, Value>> {
    let Value::Object(all) = serde_json::to_value(settings)? else {
        unreachable!("settings serialize to an object");
    };
    Ok(all
        .into_iter()
        .filter_map(|(key, value)| {
            if is_account_key(&key) {
                return None;
            }
            match value {
                Value::Bool(_) | Value::Number(_) => Some((key, value)),
                Value::Array(items) => Some((key, Value::String(format!("{} items", items.len())))),
                Value::String(_) if SUPPORT_TEXT_KEYS.contains(&key.as_str()) => Some((key, value)),
                _ => None,
            }
        })
        .collect())
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

fn load_from_disk(path: &Path, legacy_path: &Path) -> gl_persistence::Result<LauncherSettings> {
    let backup = backup_path(path);
    match gl_persistence::load::<LauncherSettings>(path) {
        Ok(Some(envelope)) => {
            let mut in_the_open = false;
            let settings = with_secrets(&envelope.data, |text| {
                in_the_open |= seal::is_open(text);
                seal::open(text)
            })?;
            if in_the_open {
                // Written before secrets were encrypted. The old copy goes too.
                write_to_disk(path, &settings)?;
            } else {
                // Known good, so it becomes the copy to fall back on. Best effort.
                let _ = gl_persistence::save(&backup, SETTINGS_SCHEMA_VERSION, &envelope.data);
            }
            return Ok(settings);
        }
        // Never written yet, or deleted on purpose to start over.
        Ok(None) => {}
        // Unreadable JSON was moved aside as `.corrupt`; use the last good copy.
        Err(gl_persistence::PersistError::Json(_)) => {
            if let Ok(Some(envelope)) = gl_persistence::load::<LauncherSettings>(&backup) {
                let settings = with_secrets(&envelope.data, seal::open)?;
                write_to_disk(path, &settings)?;
                return Ok(settings);
            }
        }
        // A locked file must not look like "no settings", or the next change
        // would overwrite the real ones.
        Err(e) => return Err(e),
    }

    // No new-format file yet - try the legacy flat file written by the
    // C# JsonStore-backed SettingsService.
    match std::fs::read_to_string(legacy_path) {
        Ok(contents) => match serde_json::from_str::<LauncherSettings>(&contents) {
            Ok(settings) => {
                // Persist immediately in the new envelope format; never
                // touch/delete the original legacy file.
                write_to_disk(path, &settings)?;
                Ok(settings)
            }
            Err(e) => {
                gl_persistence::quarantine_corrupt(legacy_path);
                Err(e.into())
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(LauncherSettings::default()),
        Err(e) => Err(e.into()),
    }
}

fn write_to_disk(path: &Path, settings: &LauncherSettings) -> gl_persistence::Result<()> {
    let sealed = &with_secrets(settings, seal::seal)?;
    gl_persistence::save(path, SETTINGS_SCHEMA_VERSION, sealed)?;
    // The copy follows every save: an older one would keep the tokens of an
    // account that has signed out, and could sign it back in. Best effort.
    let _ = gl_persistence::save(&backup_path(path), SETTINGS_SCHEMA_VERSION, sealed);
    Ok(())
}

/// The settings with every token and key passed through `change`, those inside
/// the account list included.
fn with_secrets(
    settings: &LauncherSettings,
    mut change: impl FnMut(&str) -> String,
) -> gl_persistence::Result<LauncherSettings> {
    fn walk(value: &mut Value, secret: bool, change: &mut impl FnMut(&str) -> String) {
        match value {
            Value::String(text) if secret => *text = change(text),
            Value::Array(items) => items.iter_mut().for_each(|v| walk(v, secret, change)),
            Value::Object(map) => {
                for (key, v) in map {
                    walk(v, is_secret_key(key), change);
                }
            }
            _ => {}
        }
    }
    let mut all = serde_json::to_value(settings)?;
    walk(&mut all, false, &mut change);
    Ok(serde_json::from_value(all)?)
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

    fn obj(json: Value) -> Map<String, Value> {
        match json {
            Value::Object(map) => map,
            other => panic!("not an object: {other}"),
        }
    }

    fn signed_in() -> LauncherSettings {
        LauncherSettings {
            java_access_token: "JAVA-SECRET".into(),
            discord_token: "DISCORD-SECRET".into(),
            discord_refresh_token: "DISCORD-REFRESH-SECRET".into(),
            xbox_live_refresh_token: "XBOX-SECRET".into(),
            curse_forge_api_key: "CF-SECRET".into(),
            gemini_api_key: "GEMINI-SECRET".into(),
            xbox_gamertag: "RealPerson".into(),
            java_accounts: vec![JavaAccount {
                refresh_token: "ACCOUNT-SECRET".into(),
                minecraft_access_token: "ACCOUNT-MC-SECRET".into(),
                username: "RealPerson".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn a_patch_changes_only_the_keys_it_names() {
        let before = signed_in();
        let after = patched(
            &before,
            obj(serde_json::json!({ "Edition": "java" })),
            UnknownKeys::Reject,
        )
        .unwrap();
        assert_eq!(after.edition, "java");
        assert_eq!(
            LauncherSettings {
                edition: before.edition.clone(),
                ..after
            },
            before
        );
    }

    #[test]
    fn a_malformed_patch_fails_instead_of_resetting_anything() {
        let before = signed_in();
        for bad in [
            serde_json::json!({ "NoSuchSetting": 1 }),
            serde_json::json!({ "Edition": null }),
            serde_json::json!({ "JavaAccounts": "gone" }),
        ] {
            assert!(patched(&before, obj(bad), UnknownKeys::Reject).is_err());
        }
    }

    #[test]
    fn exports_and_support_bundles_hold_no_secret() {
        let settings = signed_in();
        let export = serde_json::to_string(&exportable(&settings).unwrap()).unwrap();
        let support = serde_json::to_string(&for_support(&settings).unwrap()).unwrap();
        assert!(!export.contains("SECRET"), "{export}");
        assert!(!export.contains("RealPerson"), "{export}");
        assert!(!support.contains("SECRET"), "{support}");
        assert!(!support.contains("RealPerson"), "{support}");
        assert!(support.contains("\"Edition\""));
    }

    #[test]
    fn importing_an_export_keeps_the_accounts_on_this_pc() {
        let here = signed_in();
        let mut file = exportable(&LauncherSettings {
            edition: "java".into(),
            ..Default::default()
        })
        .unwrap();
        file.insert("SettingFromTheFuture".into(), Value::Bool(true));
        file.retain(|key, _| !is_account_key(key));
        let after = patched(&here, file, UnknownKeys::Skip).unwrap();
        assert_eq!(after.edition, "java");
        assert_eq!(after.java_access_token, "JAVA-SECRET");
        assert_eq!(after.java_accounts, here.java_accounts);
    }

    #[test]
    fn a_reset_keeps_accounts_and_servers_and_resets_preferences() {
        let mut before = signed_in();
        before.edition = "java".into();
        before.saved_servers = vec![serde_json::from_value(serde_json::json!({
            "Name": "Friends", "Address": "play.example.net", "Port": 19132
        }))
        .unwrap()];
        let after = defaults_for(&before).unwrap();
        assert_eq!(after.edition, LauncherSettings::default().edition);
        assert_eq!(after.saved_servers, before.saved_servers);
        assert_eq!(after.java_accounts, before.java_accounts);
        assert_eq!(after.discord_refresh_token, before.discord_refresh_token);
        assert_eq!(
            after.xbox_live_refresh_token,
            before.xbox_live_refresh_token
        );
    }

    #[cfg(windows)]
    #[test]
    fn no_token_lies_readable_on_disk_and_old_files_are_sealed_on_first_read() {
        let dir = std::env::temp_dir().join(format!("gl-settings-seal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (path, legacy) = (dir.join("settings.json"), dir.join("legacy.json"));
        let on_disk = || {
            let read = |p: &Path| std::fs::read_to_string(p).unwrap();
            read(&path) + &read(&backup_path(&path))
        };
        // As the versions before wrote it, with a copy beside it.
        for p in [&path, &backup_path(&path)] {
            gl_persistence::save(p, SETTINGS_SCHEMA_VERSION, &signed_in()).unwrap();
        }
        assert!(on_disk().contains("SECRET"));
        assert_eq!(load_from_disk(&path, &legacy).unwrap(), signed_in());
        assert!(!on_disk().contains("SECRET"));
        assert_eq!(load_from_disk(&path, &legacy).unwrap(), signed_in());

        // From another PC: everything but the sign-in still counts.
        let foreign = with_secrets(&signed_in(), |t| {
            if t.is_empty() {
                String::new()
            } else {
                "dpapi:00ff".into()
            }
        });
        gl_persistence::save(&path, SETTINGS_SCHEMA_VERSION, &foreign.unwrap()).unwrap();
        let read = load_from_disk(&path, &legacy).unwrap();
        assert_eq!(read.java_access_token, "");
        assert_eq!(read.edition, signed_in().edition);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_corrupt_file_is_replaced_by_the_last_good_copy() {
        let dir = std::env::temp_dir().join(format!("gl-settings-bak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (path, legacy) = (dir.join("settings.json"), dir.join("legacy.json"));
        write_to_disk(&path, &signed_in()).unwrap();
        assert_eq!(load_from_disk(&path, &legacy).unwrap(), signed_in());

        std::fs::write(&path, "{ \"schema_version\": 1, \"da").unwrap();
        assert_eq!(load_from_disk(&path, &legacy).unwrap(), signed_in());
        // And the repaired file is readable again by itself.
        assert_eq!(load_from_disk(&path, &legacy).unwrap(), signed_in());

        // Signing out must not leave the tokens behind in the copy.
        let out = LauncherSettings::default();
        write_to_disk(&path, &out).unwrap();
        std::fs::write(&path, "{").unwrap();
        assert_eq!(load_from_disk(&path, &legacy).unwrap(), out);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
