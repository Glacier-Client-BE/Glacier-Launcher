//! Thin #[tauri::command] wrappers. Business logic lives in the gl-* crates;
//! commands here only deserialize args, call into a crate, and map errors.

use gl_settings::LauncherSettings;

/// CurseForge key baked in by the release workflow (repo secret), used when
/// the user hasn't entered their own — as the C# launcher shipped it.
const BUILTIN_CURSEFORGE_KEY: Option<&str> = option_env!("GLACIER_CURSEFORGE_API_KEY");

/// Sent to the window after every saved change, whoever made it.
pub const SETTINGS_CHANGED_EVENT: &str = "settings-changed";

/// The settings as the window sees them: with the built-in CurseForge key
/// filled in when the user has none of their own.
fn for_window(mut settings: LauncherSettings) -> LauncherSettings {
    if settings.curse_forge_api_key.trim().is_empty() {
        if let Some(key) = BUILTIN_CURSEFORGE_KEY {
            settings.curse_forge_api_key = key.to_string();
        }
    }
    settings
}

/// Keeps the window's copy current when the backend changes settings itself
/// (token refreshes, window size, login), and Discord presence in step with
/// its switch.
pub fn forward_changes(app: tauri::AppHandle) {
    use tauri::{Emitter, Manager};
    let discord = |app: &tauri::AppHandle, settings: &LauncherSettings| {
        if let Some(state) = app.try_state::<crate::state::AppState>() {
            state
                .discord
                .configure(super::integrations::discord_config(settings));
        }
    };
    if let Ok(settings) = gl_settings::load() {
        discord(&app, &settings);
    }
    gl_settings::on_change(move |settings| {
        discord(&app, settings);
        let _ = app.emit(SETTINGS_CHANGED_EVENT, for_window(settings.clone()));
    });
}

#[tauri::command(async)]
pub fn get_settings() -> Result<LauncherSettings, String> {
    gl_settings::load()
        .map(for_window)
        .map_err(|e| e.to_string())
}

/// Saves only the keys in `patch` and returns the settings after the merge.
/// The window never sends a whole settings object: its copy can be older than
/// the file, and saving it whole is how accounts were lost once.
#[tauri::command(async)]
pub fn patch_settings(
    mut patch: serde_json::Map<String, serde_json::Value>,
) -> Result<LauncherSettings, String> {
    // Never write the built-in key to the user's settings file.
    if let (Some(builtin), Some(sent)) = (BUILTIN_CURSEFORGE_KEY, patch.get("CurseForgeApiKey")) {
        if sent == builtin {
            patch.remove("CurseForgeApiKey");
        }
    }
    gl_settings::merge_patch(patch)
        .map(for_window)
        .map_err(|e| e.to_string())
}
