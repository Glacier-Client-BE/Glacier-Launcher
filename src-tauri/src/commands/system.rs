//! Thin #[tauri::command] wrappers for miscellaneous "System" settings-tab
//! actions ported from Home.razor's Settings panel (Home.Settings.cs):
//! opening folders in Explorer, and export/import of the settings JSON.
//! The frontend now picks the path via tauri-plugin-dialog's native
//! save/open dialogs and passes it through; when no path is given these
//! fall back to the fixed `exports/` folder under the launcher root.

use gl_settings::LauncherSettings;
use std::path::PathBuf;
use tauri::AppHandle;

#[tauri::command]
pub fn get_launcher_root() -> String {
    gl_settings::launcher_root().display().to_string()
}

/// QOL: the actual "yes, quit anyway" side of the close-with-active-downloads
/// confirm — the `CloseRequested` handler in lib.rs prevents the close and
/// asks the frontend first instead of silently killing in-flight downloads;
/// this is what runs once the user confirms.
#[tauri::command]
pub fn force_quit(app: AppHandle) {
    app.exit(0);
}

#[tauri::command(async)]
pub fn open_folder(path: String) -> Result<(), String> {
    let dir = PathBuf::from(&path);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Opens an existing file with its default handler - port of the original's
/// `OpenUrl(path)` used by `OpenScreenshot`.
///
/// Deliberately distinct from [`open_folder`], which calls `create_dir_all`:
/// that is right for a folder the user asked to browse, but creating a path
/// that was supposed to be an existing file would silently produce an empty
/// directory instead of reporting that the file is gone.
#[tauri::command(async)]
pub fn open_path(path: String) -> Result<(), String> {
    let target = PathBuf::from(&path);
    if !target.exists() {
        return Err(format!("'{path}' no longer exists."));
    }
    // `explorer <file>` launches the file with its default handler, so an
    // executable or script path would run code. Only documents and images
    // are opened here (screenshots, logs, exports).
    let ext = target
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    const EXECUTABLE_EXTS: &[&str] = &[
        "exe", "com", "bat", "cmd", "ps1", "msi", "msix", "scr", "vbs", "vbe", "js", "jse", "wsf",
        "wsh", "lnk", "reg", "dll", "jar", "appx",
    ];
    if EXECUTABLE_EXTS.contains(&ext.as_str()) {
        return Err(format!("Refusing to open executable file '{path}'."));
    }
    std::process::Command::new("explorer")
        .arg(&target)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Opens an external web link in the user's default browser - port of
/// `OpenUrl` (`Home.razor.cs:670`), which was
/// `Process.Start(new ProcessStartInfo { FileName = url, UseShellExecute = true })`.
///
/// The Credits, News, Servers and Settings panels all need this. `window.open`
/// does not work here: inside the WebView2 host there is no browser chrome to
/// open a new tab in, so those links were silently dead.
///
/// Unlike the C# original this refuses anything that isn't `http`/`https`.
/// `UseShellExecute = true` on an arbitrary string will happily launch an
/// executable or a `file:`/custom-scheme handler; every call site passes a
/// hard-coded web URL, so restricting the scheme costs nothing and keeps the
/// command from becoming a general "run this" primitive reachable from the
/// frontend.
#[tauri::command(async)]
pub fn open_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    // Matches the original's `if (!string.IsNullOrEmpty(url))` guard: an empty
    // URL is a no-op, not an error.
    if trimmed.is_empty() {
        return Ok(());
    }
    let lowered = trimmed.to_ascii_lowercase();
    if !(lowered.starts_with("http://") || lowered.starts_with("https://")) {
        return Err(format!(
            "Refusing to open '{trimmed}': only http and https links are allowed."
        ));
    }

    // `rundll32 url.dll,FileProtocolHandler <url>` is a robust way to open URLs
    // on Windows, behaving like `Process.Start` with `UseShellExecute = true`.
    // It properly handles percent-encoded characters and ampersands without
    // the escaping issues of `cmd /c start` or the File Explorer bug of `explorer.exe`.
    let status = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", trimmed])
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("start command exited with {status}"))
    }
}

#[cfg(test)]
mod tests {
    use super::open_url;

    #[test]
    fn empty_url_is_a_no_op_like_the_original() {
        assert!(open_url(String::new()).is_ok());
        assert!(open_url("   ".into()).is_ok());
    }

    #[test]
    fn open_path_refuses_executables_before_spawning() {
        let dir = std::env::temp_dir().join(format!("gl-open-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("payload.EXE");
        std::fs::write(&exe, b"not really").unwrap();
        let err = super::open_path(exe.display().to_string()).unwrap_err();
        assert!(err.contains("Refusing to open executable"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_non_web_schemes() {
        for bad in [
            "file:///C:/Windows/System32/cmd.exe",
            r"C:\Windows\System32\cmd.exe",
            "javascript:alert(1)",
            "ms-settings:",
        ] {
            let err = open_url(bad.into()).unwrap_err();
            assert!(err.contains("only http and https"), "{bad} -> {err}");
        }
    }
}

fn exports_dir() -> PathBuf {
    gl_settings::launcher_root().join("exports")
}

/// (Re)registers the global quick-launch hotkey, unregistering whatever was
/// registered before (there is only ever at most one - a second call always
/// replaces the first rather than stacking). An empty `combo` just clears
/// the existing binding, leaving the hotkey disabled. Also persists the
/// choice to settings so it's restored at the next startup.
#[tauri::command]
pub fn set_quick_launch_hotkey(app: AppHandle, combo: String) -> Result<(), String> {
    #[cfg(desktop)]
    {
        use tauri_plugin_global_shortcut::GlobalShortcutExt;

        let manager = app.global_shortcut();
        manager.unregister_all().map_err(|e| e.to_string())?;
        if !combo.is_empty() {
            manager
                .register(combo.as_str())
                .map_err(|e| format!("couldn't register '{combo}': {e}"))?;
        }
    }
    #[cfg(mobile)]
    let _ = app;

    gl_settings::update(|s| s.quick_launch_hotkey = combo)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Copies one file to a destination path (creating parent directories as
/// needed) - QOL bulk-export flows (screenshots, etc.) that need "put a
/// copy of this file where the user picked" without a dedicated command per
/// export type. Overwrites an existing file at `dest`.
#[tauri::command(async)]
pub fn copy_file(src: String, dest: String) -> Result<(), String> {
    if let Some(parent) = std::path::Path::new(&dest).parent() {
        std::fs::create_dir_all(parent).ok();
    }
    std::fs::copy(&src, &dest).map_err(|e| e.to_string())?;
    Ok(())
}

/// Writes arbitrary text to a path the frontend already picked (e.g. via
/// the native save dialog) - QOL exports (mod lists, etc.) that just need
/// "dump this string to a file the user chose" without a dedicated command
/// per export type.
#[tauri::command(async)]
pub fn write_text_file(path: String, contents: String) -> Result<(), String> {
    if let Some(parent) = std::path::Path::new(&path).parent() {
        std::fs::create_dir_all(parent).ok();
    }
    std::fs::write(&path, contents).map_err(|e| e.to_string())
}

fn write_settings_export(path: Option<String>) -> Result<(PathBuf, bool), String> {
    let settings = gl_settings::load().map_err(|e| e.to_string())?;
    // No tokens or accounts: people send these files to each other, and ten
    // daily copies of every login do not belong on disk either.
    let shareable = gl_settings::exportable(&settings).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&shareable).map_err(|e| e.to_string())?;

    let explicit_path = path.filter(|p| !p.is_empty());
    let file = if let Some(p) = &explicit_path {
        PathBuf::from(p)
    } else {
        let dir = exports_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        dir.join(format!("glacier-settings-{stamp}.json"))
    };

    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    std::fs::write(&file, json).map_err(|e| e.to_string())?;
    Ok((file, explicit_path.is_none()))
}

#[tauri::command(async)]
pub fn export_settings(path: Option<String>) -> Result<String, String> {
    let (file, was_auto_path) = write_settings_export(path)?;
    if was_auto_path {
        std::process::Command::new("explorer")
            .arg("/select,")
            .arg(&file)
            .spawn()
            .ok();
    }
    Ok(file.display().to_string())
}

/// QOL: periodic rolling settings backup, separate from the user-triggered
/// "Export settings" button. Called by the frontend on an interval; a no-op
/// (does not touch disk or the timestamp) unless more than 24h have passed
/// since `last_settings_auto_export_unix_ms`, and never opens Explorer the way the
/// manual export does - popping a file-explorer window on an unattended
/// background timer would be jarring. Also prunes the `exports/` folder to
/// the 10 most recent auto-exports so this can't grow unbounded over weeks
/// of use; user-named exports (an explicit path) are never touched by this.
#[tauri::command(async)]
pub fn auto_export_settings_if_due() -> Result<(), String> {
    let settings = gl_settings::load().map_err(|e| e.to_string())?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let due = (now - settings.last_settings_auto_export_unix_ms) > 24 * 60 * 60 * 1000;
    if !due {
        return Ok(());
    }

    write_settings_export(None)?;
    gl_settings::update(|s| s.last_settings_auto_export_unix_ms = now)
        .map_err(|e| e.to_string())?;

    // Prune to the 10 newest exports so this can't grow unbounded over weeks
    // of use; user-named exports (an explicit path) are never touched here.
    let dir = exports_dir();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
            .flatten()
            .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
            .filter_map(|e| {
                e.metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .map(|t| (t, e.path()))
            })
            .collect();
        files.sort_by_key(|f| std::cmp::Reverse(f.0));
        for (_, path) in files.into_iter().skip(10) {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

/// Imports settings from a JSON file. When `path` is given (from the native
/// open dialog) it's read directly; otherwise falls back to the most
/// recently exported file in the fixed `exports/` folder.
#[tauri::command(async)]
pub fn import_latest_settings(path: Option<String>) -> Result<LauncherSettings, String> {
    if let Some(p) = path.filter(|p| !p.is_empty()) {
        return import_settings_file(std::path::Path::new(&p));
    }

    let dir = exports_dir();
    let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
    let entries = std::fs::read_dir(&dir).map_err(|_| "No exported settings found.".to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if let Ok(modified) = meta.modified() {
                if newest.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
                    newest = Some((modified, path));
                }
            }
        }
    }
    let (_, path) = newest.ok_or_else(|| "No exported settings found.".to_string())?;
    import_settings_file(&path)
}

/// The current settings with an exported file or profile merged in. Returned,
/// not saved: the window saves the difference, which also makes it undoable.
fn import_settings_file(path: &std::path::Path) -> Result<LauncherSettings, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let file = serde_json::from_str(&text)
        .map_err(|e| format!("This is not a Glacier settings file: {e}"))?;
    gl_settings::with_import(file).map_err(|e| e.to_string())
}

/// Default preferences, with accounts, keys and saved servers kept. Returned,
/// not saved: the window saves the difference, which also makes it undoable.
#[tauri::command(async)]
pub fn reset_settings() -> Result<LauncherSettings, String> {
    gl_settings::with_defaults().map_err(|e| e.to_string())
}

/// Recursively removes every file/directory under `dir`, best-effort: one
/// locked or permission-denied entry (a log file still open, an antivirus
/// scan, a running injected client's DLL) does not stop the rest from being
/// deleted, unlike `std::fs::remove_dir_all` which aborts the whole walk on
/// the first error. Returns the paths that could not be removed so the
/// caller can report a partial failure instead of a silent one.
fn force_delete_dir_contents(dir: &std::path::Path) -> Vec<String> {
    let mut failures = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return failures;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_dir = entry
            .file_type()
            .map(|t| t.is_dir())
            .unwrap_or_else(|_| path.is_dir());
        if is_dir {
            failures.extend(force_delete_dir_contents(&path));
            if std::fs::remove_dir(&path).is_err() {
                // Non-empty because some child failed above, or a fresh
                // permission error - either way, note it and move on.
                if path
                    .read_dir()
                    .map(|mut d| d.next().is_some())
                    .unwrap_or(true)
                {
                    failures.push(path.display().to_string());
                }
            }
        } else if let Err(e) = std::fs::remove_file(&path) {
            log::warn!("delete_all_data: couldn't remove {}: {e}", path.display());
            failures.push(path.display().to_string());
        }
    }
    failures
}

/// QOL "copy panel link": a `glacier://...` URL the process was cold-started
/// with, if any, set once in `lib.rs`'s `setup` before any frontend
/// listener could exist to catch an emitted event instead. `take_pending_deep_link`
/// (called once by the frontend at its own startup) is the only consumer.
pub static PENDING_DEEP_LINK: std::sync::OnceLock<std::sync::Mutex<Option<String>>> =
    std::sync::OnceLock::new();

#[tauri::command]
pub fn take_pending_deep_link() -> Option<String> {
    PENDING_DEEP_LINK.get()?.lock().ok()?.take()
}

fn profiles_dir() -> PathBuf {
    gl_settings::launcher_root().join("profiles")
}

/// QOL "config profiles": named settings snapshots the user can save and
/// switch between (e.g. "streaming setup" vs "solo play"), distinct from
/// the single rolling `exports/` folder the manual/auto export use. A thin
/// layer over the same settings JSON shape - `load_config_profile` returns
/// a `LauncherSettings` the frontend applies via the normal save path,
/// exactly like importing an export.
#[derive(serde::Serialize)]
pub struct ConfigProfile {
    pub name: String,
    pub path: String,
    pub modified_at: String,
}

#[tauri::command(async)]
pub fn list_config_profiles() -> Vec<ConfigProfile> {
    let dir = profiles_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<ConfigProfile> = entries
        .flatten()
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_stem()?.to_string_lossy().into_owned();
            let modified_at = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs().to_string())
                .unwrap_or_default();
            Some(ConfigProfile {
                name,
                path: path.display().to_string(),
                modified_at,
            })
        })
        .collect();
    out.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
    out
}

/// Saves the current settings as a named profile. Overwrites a profile with
/// the same name - saving under an existing name is how you'd update it.
#[tauri::command(async)]
pub fn save_config_profile(name: String) -> Result<String, String> {
    let dir = profiles_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Sanitize to a safe filename - profile names come from free-text input.
    let safe_name: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe_name = safe_name.trim();
    if safe_name.is_empty() {
        return Err("Profile name can't be empty.".to_string());
    }
    let path = dir.join(format!("{safe_name}.json"));
    let settings = gl_settings::load().map_err(|e| e.to_string())?;
    let shareable = gl_settings::exportable(&settings).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&shareable).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

#[tauri::command(async)]
pub fn load_config_profile(path: String) -> Result<LauncherSettings, String> {
    import_settings_file(std::path::Path::new(&path))
}

#[tauri::command(async)]
pub fn delete_config_profile(path: String) -> Result<(), String> {
    // Only profiles written by `save_config_profile` may be deleted; the
    // frontend passes an arbitrary string here.
    let target = super::ensure_direct_child(&profiles_dir(), std::path::Path::new(&path))?;
    std::fs::remove_file(&target).map_err(|e| e.to_string())
}

/// Deletes everything under the launcher's data root (`%USERPROFILE%\Glacier
/// Launcher` - settings, cache, downloads, instances, backups, skins,
/// themes, notifications, everything `gl_settings::launcher_root()` and its
/// subsystems write into), then relaunches the launcher into a clean state.
///
/// This is the nuclear "Delete all data" option: unlike `reset_settings`, it
/// does not preserve connected-account state, and unlike a normal uninstall
/// it does not touch the installed application files - only this user's
/// data. It always attempts the delete regardless of partial failures (see
/// `force_delete_dir_contents`); it only returns `Err` when it could not
/// remove *anything* on a locked/denied root, so the caller can tell "wiped
/// clean" from "the folder is entirely inaccessible" apart from "wiped
/// almost everything, a few files were in use."
#[tauri::command(async)]
pub fn delete_all_data(app: AppHandle) -> Result<(), String> {
    let root = gl_settings::launcher_root();
    if !root.exists() {
        app.restart();
    }

    let failures = force_delete_dir_contents(&root);
    let _ = std::fs::remove_dir(&root);

    if root.exists()
        && root
            .read_dir()
            .map(|mut d| d.next().is_none())
            .unwrap_or(false)
    {
        // Directory itself survives (Windows sometimes needs a beat to
        // release a just-emptied directory handle) but is empty - fine.
    }

    if !failures.is_empty() && root.exists() {
        return Err(format!(
            "Deleted most data, but {} item(s) were locked and skipped: {}",
            failures.len(),
            failures.join(", ")
        ));
    }

    // Nothing left to run on - relaunch fresh rather than continuing with
    // an AppState built from data that no longer exists on disk.
    app.restart();
}

// ---------------------------------------------------------------------------
// System doctor (Tier 1.2). The pure model and checks live in
// gl_launch::doctor. This section is the Windows probe and the repair runner.
// The frontend only ever sends a CheckId. Repairs are rebuilt here from the
// fixed constants in gl_launch::doctor, so no URL, path or command comes from
// the frontend.
// ---------------------------------------------------------------------------

use gl_launch::doctor::{self, CheckId, CheckResult, DoctorContext, FixAction, SystemProbe};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Runs a PowerShell snippet hidden and returns stdout. Err carries stderr.
fn ps_output(script: &str) -> Result<String, String> {
    use gl_persistence::CommandExt;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(windows)]
fn reg_u32(hive: &winreg::RegKey, path: &str, name: &str) -> Option<u32> {
    hive.open_subkey(path).ok()?.get_value::<u32, _>(name).ok()
}

#[cfg(windows)]
fn reg_string(hive: &winreg::RegKey, path: &str, name: &str) -> Option<String> {
    hive.open_subkey(path)
        .ok()?
        .get_value::<String, _>(name)
        .ok()
}

const WEBVIEW2_CLIENT_KEY: &str =
    r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

/// Windows Developer Mode, which registering a Bedrock build from a folder needs.
pub(crate) fn developer_mode_on() -> bool {
    WindowsProbe.developer_mode_enabled()
}

struct WindowsProbe;

#[cfg(windows)]
impl SystemProbe for WindowsProbe {
    fn vc_runtime_x64_installed(&self) -> bool {
        let hklm = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
        reg_u32(
            &hklm,
            r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\X64",
            "Installed",
        ) == Some(1)
    }

    fn appx_installed(&self, package_name: &str) -> bool {
        // Windows also ships GameInput as a plain installer, which registers a
        // service and never shows up as a Store package.
        if package_name == doctor::PKG_GAMEINPUT {
            let hklm = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
            if hklm
                .open_subkey(r"SYSTEM\CurrentControlSet\Services\GameInputSvc")
                .is_ok()
            {
                return true;
            }
        }
        // Microsoft's own packages all share this publisher id.
        if gl_launch::bedrock::find_package(&format!("{package_name}_8wekyb3d8bbwe")).is_some() {
            return true;
        }
        // Only a constant name from gl_launch::doctor reaches this, so no escaping is needed.
        ps_output(&format!(
            "(Get-AppxPackage -Name '{package_name}' -ErrorAction SilentlyContinue | Measure-Object).Count"
        ))
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .is_some_and(|n| n > 0)
    }

    fn webview2_installed(&self) -> bool {
        let hklm = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let machine = reg_string(
            &hklm,
            &format!(r"SOFTWARE\WOW6432Node\{WEBVIEW2_CLIENT_KEY}"),
            "pv",
        );
        let user = reg_string(&hkcu, &format!(r"Software\{WEBVIEW2_CLIENT_KEY}"), "pv");
        [machine, user]
            .into_iter()
            .flatten()
            .any(|pv| !pv.trim().is_empty() && pv != "0.0.0.0")
    }

    fn developer_mode_enabled(&self) -> bool {
        let hklm = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
        reg_u32(
            &hklm,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock",
            "AllowDevelopmentWithoutDevLicense",
        ) == Some(1)
    }

    fn is_elevated(&self) -> bool {
        use gl_persistence::CommandExt;
        // `net session` succeeds only for an elevated token.
        std::process::Command::new("net")
            .arg("session")
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn defender_exclusion_paths(&self) -> Result<Vec<String>, String> {
        let out = ps_output("Get-MpPreference | Select-Object -ExpandProperty ExclusionPath")?;
        Ok(out
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect())
    }
}

#[cfg(not(windows))]
impl SystemProbe for WindowsProbe {
    fn vc_runtime_x64_installed(&self) -> bool {
        false
    }

    fn appx_installed(&self, _package_name: &str) -> bool {
        false
    }

    fn webview2_installed(&self) -> bool {
        false
    }

    fn developer_mode_enabled(&self) -> bool {
        false
    }

    fn is_elevated(&self) -> bool {
        false
    }

    fn defender_exclusion_paths(&self) -> Result<Vec<String>, String> {
        Err("This only works on Windows.".into())
    }
}

fn doctor_context() -> DoctorContext {
    DoctorContext {
        // Only the client DLLs, which antivirus tools flag for injecting. The
        // rest of the launcher folder holds downloaded mods and packs, and
        // those must stay scanned.
        client_dll_dirs: vec![std::path::Path::new(&get_launcher_root())
            .join("clients")
            .to_string_lossy()
            .into_owned()],
    }
}

/// PowerShell single-quoted literal: doubles any embedded quote.
fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Encodes a script for PowerShell's `-EncodedCommand` (base64 of UTF-16LE).
fn ps_encoded(script: &str) -> String {
    use base64::Engine as _;
    let bytes: Vec<u8> = script
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Runs `script` in one elevated PowerShell (one UAC prompt). The script
/// travels on the command line, never through a file: another program running
/// as this user could swap a temp file before the elevated process reads it.
fn run_elevated_ps(script: &str) -> Result<(), String> {
    use gl_persistence::CommandExt;
    let outer = format!(
        "$p = Start-Process powershell -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList @('-NoProfile','-NonInteractive','-EncodedCommand','{}'); exit $p.ExitCode",
        ps_encoded(script)
    );
    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &outer])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| e.to_string());
    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => Err(
            "The administrator step did not finish. It may have been cancelled at the UAC prompt."
                .into(),
        ),
        Err(e) => Err(e),
    }
}

/// Opens the Windows page that holds the Developer Mode switch.
#[tauri::command(async)]
pub fn open_developer_settings() -> Result<(), String> {
    open_with_shell(gl_launch::doctor::DEVELOPER_SETTINGS_URI)
}

/// Opens Minecraft's own page in the Microsoft Store app, which installs it.
#[tauri::command(async)]
pub fn open_minecraft_store_page(preview: bool) -> Result<(), String> {
    let family = if preview {
        "Microsoft.MinecraftWindowsBeta_8wekyb3d8bbwe"
    } else {
        "Microsoft.MinecraftUWP_8wekyb3d8bbwe"
    };
    open_with_shell(&format!("ms-windows-store://pdp/?PFN={family}"))
}

fn open_with_shell(target: &str) -> Result<(), String> {
    use gl_persistence::CommandExt;
    std::process::Command::new("explorer.exe")
        .arg(target)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn execute_fix(action: &FixAction) -> Result<(), String> {
    match action {
        FixAction::InstallVcRuntime { url } => run_elevated_ps(&format!(
            "$ErrorActionPreference = 'Stop'\n\
             try {{\n\
               $p = Join-Path $env:SystemRoot ('Temp\\glacier_vc_' + [guid]::NewGuid() + '.exe')\n\
               Invoke-WebRequest -Uri {url} -OutFile $p -UseBasicParsing\n\
               $sig = Get-AuthenticodeSignature $p\n\
               if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') {{ Remove-Item $p; throw 'not signed by Microsoft' }}\n\
               $r = Start-Process -FilePath $p -ArgumentList '/install','/quiet','/norestart' -Wait -PassThru\n\
               Remove-Item $p -ErrorAction SilentlyContinue\n\
               if ($r.ExitCode -eq 0 -or $r.ExitCode -eq 3010) {{ exit 0 }} else {{ exit $r.ExitCode }}\n\
             }} catch {{ Write-Error $_; exit 1 }}",
            url = ps_quote(url)
        )),
        FixAction::AddDefenderExclusions { paths } => {
            let list = paths.iter().map(|p| ps_quote(p)).collect::<Vec<_>>().join(",");
            run_elevated_ps(&format!(
                "try {{ Add-MpPreference -ExclusionPath @({list}); exit 0 }} catch {{ Write-Error $_; exit 1 }}"
            ))
        }
        FixAction::OpenStore { uri } | FixAction::OpenSettings { uri } => open_with_shell(uri),
        FixAction::OpenUrl { url } => open_with_shell(url),
    }
}

/// Probes every requirement and returns one result per check.
#[tauri::command]
pub async fn run_system_doctor() -> Result<Vec<CheckResult>, String> {
    tauri::async_runtime::spawn_blocking(|| doctor::run_checks(&WindowsProbe, &doctor_context()))
        .await
        .map_err(|e| e.to_string())
}

/// Applies the repair for one check. The UI must confirm before calling this.
/// The plan is rebuilt from a fresh probe, so a stale or forged request cannot run anything else.
#[tauri::command]
pub async fn apply_system_fix(check: CheckId) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let plan = doctor::plan_fix(check, &WindowsProbe, &doctor_context())
            .ok_or_else(|| "Nothing to repair for this check.".to_string())?;
        execute_fix(&plan.action)?;
        Ok(format!(
            "Done: {}. Run the check again to confirm.",
            plan.description
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod doctor_tests {
    use super::*;

    #[test]
    fn encoded_script_is_utf16le_base64_without_quotes() {
        // "A" is 0x41 0x00 in UTF-16LE.
        assert_eq!(ps_encoded("A"), "QQA=");
        assert!(!ps_encoded("try { 'x' } catch { \"y\" }").contains(['\'', '"', ' ']));
    }

    #[test]
    fn defender_exclusion_covers_only_the_clients_folder() {
        let dirs = doctor_context().client_dll_dirs;
        assert_eq!(dirs.len(), 1);
        assert!(std::path::Path::new(&dirs[0]).ends_with("clients"));
    }
}
