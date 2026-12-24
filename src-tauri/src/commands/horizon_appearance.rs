//! Horizon's appearance: the accent colour and Home background, kept in
//! `<horizon root>/appearance/` (the settings file is `settings.json` there, the
//! picture is copied beside it); the language choice; and desktop shortcuts
//! that play one Horizon instance through a `glacier://` link.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::launchers::horizon_layout;
use crate::state::AppState;

const DEFAULT_ACCENT: &str = "#6b4bff";
const SYSTEM_LANGUAGE: &str = "system";
/// Horizon's language codes. Glacier ships English text only; the choice is stored for later.
const LANGUAGES: [&str; 9] = ["system", "en", "fr", "ru", "de", "zh", "es", "uk", "pl"];
/// Horizon's accent names and their swatches, from its theme source.
const ACCENT_PRESETS: [(&str, &str); 7] = [
    ("violet", "#6b4bff"),
    ("blue", "#2563eb"),
    ("teal", "#0f766e"),
    ("green", "#15803d"),
    ("amber", "#c2410c"),
    ("red", "#dc2626"),
    ("pink", "#be185d"),
];
const BACKGROUND_NAMES: [&str; 3] = ["background.png", "background.jpg", "background.webp"];
const MAX_BACKGROUND_BYTES: u64 = 25 * 1024 * 1024;
const PLAY_URL_PREFIX: &str = "glacier://horizon/play?instance=";
const SHORTCUT_SUFFIX: &str = " (Horizon)";
const MAX_SHORTCUT_NAME_CHARS: usize = 80;
/// Serialises settings writes so two calls cannot interleave their read-modify-write.
static SETTINGS_LOCK: Mutex<()> = Mutex::new(());

/// The stored appearance. `background` is a file name inside the appearance folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct AppearanceFile {
    accent: String,
    background: Option<String>,
    language: String,
}

impl Default for AppearanceFile {
    fn default() -> Self {
        Self {
            accent: DEFAULT_ACCENT.to_string(),
            background: None,
            language: SYSTEM_LANGUAGE.to_string(),
        }
    }
}

/// Arguments of `horizon_settings_set`. Absent fields are left as they are.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceUpdate {
    pub accent: Option<String>,
    /// `"default"` (Landscape) removes the picture; anything else is the path of a PNG, JPEG or WebP to copy in.
    pub background: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutCreate {
    pub id: String,
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutRemove {
    pub id: String,
}

#[tauri::command]
pub async fn horizon_settings_get(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let root = horizon_layout(&state).root;
    let _guard = settings_lock();
    let file = load(&root)?;
    Ok(view(&root, &file))
}

#[tauri::command]
pub async fn horizon_settings_set(
    state: tauri::State<'_, AppState>,
    args: AppearanceUpdate,
) -> Result<Value, String> {
    let root = horizon_layout(&state).root;
    let _guard = settings_lock();
    let mut file = load(&root)?;
    // Validate everything before any picture is copied or the file is written.
    let accent = args.accent.as_deref().map(parse_accent).transpose()?;
    let language = args.language.as_deref().map(parse_language).transpose()?;
    if let Some(accent) = accent {
        file.accent = accent;
    }
    if let Some(language) = language {
        file.language = language;
    }
    if let Some(background) = args.background.as_deref() {
        let text = background.trim();
        if text.is_empty() {
            return Err("No picture was chosen.".into());
        }
        if text.eq_ignore_ascii_case("default") {
            remove_backgrounds(&root)?;
            file.background = None;
        } else {
            file.background = Some(import_background(&root, Path::new(text))?);
        }
    }
    save(&root, &file)?;
    Ok(view(&root, &file))
}

#[tauri::command]
pub async fn horizon_shortcut_create(args: ShortcutCreate) -> Result<Value, String> {
    check_id(&args.id)?;
    let id = args.id;
    let stem = shortcut_stem(args.name.as_deref().unwrap_or(""), &id, SHORTCUT_SUFFIX);
    create_shortcut(horizon_link(&id), stem).await
}

/// A desktop shortcut that plays a Java or Bedrock instance.
#[tauri::command]
pub async fn instance_shortcut_create(
    edition: String,
    id: String,
    name: String,
) -> Result<Value, String> {
    if id.is_empty() || id.chars().count() > 200 {
        return Err("That instance has no id a shortcut can use.".into());
    }
    // Ids can hold letters of any language; a link can't.
    let id = crate::cli::percent_encode(&id);
    let (link, suffix) = match edition.as_str() {
        "java" => (format!("glacier://play/{id}"), " (Minecraft Java)"),
        "bedrock" => (
            format!("glacier://bedrock/play?instance={id}"),
            " (Minecraft Bedrock)",
        ),
        _ => return Err("Unknown edition.".into()),
    };
    let stem = shortcut_stem(&name, &id, suffix);
    create_shortcut(link, stem).await
}

async fn create_shortcut(link: String, stem: String) -> Result<Value, String> {
    blocking(move || {
        let ext = shortcut_ext()?;
        let desktop = desktop_dir()?;
        let path = free_path(&desktop, &stem, ext, &link)?;
        let exe =
            std::env::current_exe().map_err(|e| format!("Could not find the launcher: {e}"))?;
        write_shortcut(&exe, &link, &stem, &path)?;
        Ok(json!({ "path": path.to_string_lossy(), "name": stem }))
    })
    .await
}

fn horizon_link(id: &str) -> String {
    format!("{PLAY_URL_PREFIX}{id}")
}

#[tauri::command]
pub async fn horizon_shortcut_remove(args: ShortcutRemove) -> Result<Value, String> {
    check_id(&args.id)?;
    let link = horizon_link(&args.id);
    blocking(move || {
        let ext = shortcut_ext()?;
        let desktop = desktop_dir()?;
        let entries = std::fs::read_dir(&desktop)
            .map_err(|e| format!("Could not read the desktop folder: {e}"))?;
        let mut removed = 0u32;
        for entry in entries.flatten() {
            let path = entry.path();
            let is_ours = path.extension().and_then(|e| e.to_str()) == Some(ext)
                && path.parent() == Some(desktop.as_path())
                && path.is_file()
                && plays(&path, &link);
            if is_ours {
                std::fs::remove_file(&path)
                    .map_err(|e| format!("Could not remove the shortcut: {e}"))?;
                removed += 1;
            }
        }
        Ok(json!({ "removed": removed }))
    })
    .await
}

// ---- settings ----

fn settings_lock() -> std::sync::MutexGuard<'static, ()> {
    SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn appearance_dir(root: &Path) -> PathBuf {
    root.join("appearance")
}

fn settings_path(root: &Path) -> PathBuf {
    appearance_dir(root).join("settings.json")
}

fn load(root: &Path) -> Result<AppearanceFile, String> {
    match std::fs::read_to_string(settings_path(root)) {
        Ok(text) => parse_settings(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(AppearanceFile::default()),
        Err(e) => Err(format!("Could not read Horizon's appearance settings: {e}")),
    }
}

/// Reads the file, keeping only values this build understands: an unknown accent,
/// language or picture name (which could point outside the folder) falls back to the default.
fn parse_settings(text: &str) -> Result<AppearanceFile, String> {
    let mut file: AppearanceFile = serde_json::from_str(text).map_err(|e| {
        format!("Horizon's appearance settings are unreadable ({e}). Reset them in Settings > Launcher.")
    })?;
    file.accent = parse_accent(&file.accent).unwrap_or_else(|_| DEFAULT_ACCENT.to_string());
    file.language = parse_language(&file.language).unwrap_or_else(|_| SYSTEM_LANGUAGE.to_string());
    if !file.background.as_deref().is_some_and(is_background_name) {
        file.background = None;
    }
    Ok(file)
}

/// Writes through a temporary file, so a crash mid-write cannot leave a truncated file.
fn save(root: &Path, file: &AppearanceFile) -> Result<(), String> {
    let dir = appearance_dir(root);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = settings_path(root);
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(file).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// What the panel needs: the resolved accent, the picture's full path, and the lists.
fn view(root: &Path, file: &AppearanceFile) -> Value {
    let background = file
        .background
        .as_deref()
        .map(|name| appearance_dir(root).join(name))
        .filter(|path| path.is_file())
        .map(|path| path.to_string_lossy().into_owned());
    let presets: Vec<Value> = ACCENT_PRESETS
        .iter()
        .map(|(name, hex)| json!({ "name": name, "hex": hex }))
        .collect();
    json!({
        "accent": file.accent,
        "accentPresets": presets,
        "background": background,
        "language": file.language,
        "languages": LANGUAGES,
    })
}

/// Accepts a preset name (`violet`, ..., `pink`, or `default` for violet), or a six-digit
/// hex colour with or without `#`. Returns the lower-case `#rrggbb` form.
pub fn parse_accent(input: &str) -> Result<String, String> {
    let text = input.trim().to_ascii_lowercase();
    if text == "default" {
        return Ok(DEFAULT_ACCENT.to_string());
    }
    if let Some((_, hex)) = ACCENT_PRESETS.iter().find(|(name, _)| *name == text) {
        return Ok((*hex).to_string());
    }
    let digits = text.strip_prefix('#').unwrap_or(&text);
    if digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(format!("#{digits}"));
    }
    Err(format!(
        "\"{}\" is not an accent. Use violet, blue, teal, green, amber, red, pink, or a colour such as #6b4bff.",
        input.trim()
    ))
}

fn parse_language(input: &str) -> Result<String, String> {
    let code = input.trim();
    if LANGUAGES.contains(&code) {
        Ok(code.to_string())
    } else {
        Err(format!("\"{code}\" is not a language Horizon offers."))
    }
}

fn is_background_name(name: &str) -> bool {
    BACKGROUND_NAMES.contains(&name)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PictureKind {
    Png,
    Jpeg,
    WebP,
}

/// Recognises the picture by its first bytes, not by the file name.
fn picture_kind(bytes: &[u8]) -> Option<PictureKind> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some(PictureKind::Png)
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(PictureKind::Jpeg)
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(PictureKind::WebP)
    } else {
        None
    }
}

/// Copies the chosen picture into the appearance folder under a fixed name and removes any other one.
fn import_background(root: &Path, source: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(source).map_err(|e| format!("Could not read the picture: {e}"))?;
    if !meta.is_file() {
        return Err("Choose a picture file.".into());
    }
    if meta.len() > MAX_BACKGROUND_BYTES {
        return Err("The picture is larger than 25 MB.".into());
    }
    let bytes = std::fs::read(source).map_err(|e| format!("Could not read the picture: {e}"))?;
    let kind = picture_kind(&bytes).ok_or_else(|| {
        "Horizon's Home background takes a PNG, JPEG or WebP picture.".to_string()
    })?;
    let ext = match kind {
        PictureKind::Png => "png",
        PictureKind::Jpeg => "jpg",
        PictureKind::WebP => "webp",
    };
    let name = format!("background.{ext}");
    let dir = appearance_dir(root);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(&name);
    let tmp = dir.join(format!("{name}.tmp"));
    std::fs::write(&tmp, &bytes).map_err(|e| format!("Could not copy the picture: {e}"))?;
    std::fs::rename(&tmp, &dest).map_err(|e| format!("Could not copy the picture: {e}"))?;
    for other in BACKGROUND_NAMES {
        if other != name {
            let _ = std::fs::remove_file(dir.join(other));
        }
    }
    Ok(name)
}

fn remove_backgrounds(root: &Path) -> Result<(), String> {
    for name in BACKGROUND_NAMES {
        match std::fs::remove_file(appearance_dir(root).join(name)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Could not remove the picture: {e}")),
        }
    }
    Ok(())
}

// ---- shortcuts ----

#[cfg(not(any(windows, target_os = "linux")))]
const UNSUPPORTED: &str = "Desktop shortcuts are not available on this system yet.";

fn check_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if ok {
        Ok(())
    } else {
        Err("That instance has no id a shortcut can use.".into())
    }
}

/// The quoted link a shortcut passes to the launcher; removal looks for it inside the file.
fn play_argument(link: &str) -> String {
    format!("\"{link}\"")
}

/// Whether the shortcut file content opens `link`.
fn content_plays(bytes: &[u8], ext: &str, link: &str) -> bool {
    let needle = play_argument(link);
    if ext == "lnk" {
        let wide: Vec<u8> = needle
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        bytes.windows(wide.len()).any(|w| w == wide.as_slice())
    } else {
        let text = String::from_utf8_lossy(bytes);
        text.contains(&needle)
    }
}

fn plays(path: &Path, link: &str) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    std::fs::read(path).is_ok_and(|bytes| content_plays(&bytes, ext, link))
}

/// The file name stem: the instance's name with characters Windows and Linux refuse removed.
fn shortcut_stem(name: &str, id: &str, suffix: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let joined = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed: String = joined
        .trim_matches(|c: char| c == '.' || c == ' ')
        .chars()
        .take(MAX_SHORTCUT_NAME_CHARS)
        .collect();
    let base = if trimmed.is_empty() {
        id
    } else {
        trimmed.as_str()
    };
    format!("{base}{suffix}")
}

/// A path in `desktop` for the shortcut: the plain name, or with a number when another
/// shortcut (for a different instance) already has it.
fn free_path(desktop: &Path, stem: &str, ext: &str, link: &str) -> Result<PathBuf, String> {
    for n in 1..=999 {
        let file = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({n}).{ext}")
        };
        if file.contains(['/', '\\']) {
            return Err("The shortcut name is not usable.".into());
        }
        let path = desktop.join(&file);
        if !path.exists() || plays(&path, link) {
            return Ok(path);
        }
    }
    Err("There are too many shortcuts with this name on the desktop.".into())
}

/// Runs `work` on a blocking thread: resolving the desktop and writing shortcuts may start PowerShell.
async fn blocking<T, F>(work: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    let joined = tauri::async_runtime::spawn_blocking(work).await;
    joined.map_err(|e| e.to_string())?
}

#[cfg(windows)]
fn shortcut_ext() -> Result<&'static str, String> {
    Ok("lnk")
}

#[cfg(target_os = "linux")]
fn shortcut_ext() -> Result<&'static str, String> {
    Ok("desktop")
}

#[cfg(not(any(windows, target_os = "linux")))]
fn shortcut_ext() -> Result<&'static str, String> {
    Err(UNSUPPORTED.into())
}

#[cfg(windows)]
fn run_powershell(script: &str, envs: &[(&str, String)]) -> Result<String, String> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = std::process::Command::new("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW);
    for (key, value) in envs {
        command.env(key, value);
    }
    let output = command
        .output()
        .map_err(|e| format!("Could not run PowerShell: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "Windows could not make the shortcut: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(windows)]
fn desktop_dir() -> Result<PathBuf, String> {
    let text = run_powershell("[Environment]::GetFolderPath('Desktop')", &[])?;
    let path = PathBuf::from(text);
    if path.is_dir() {
        Ok(path)
    } else {
        Err("Windows did not report a desktop folder.".into())
    }
}

/// Creates the `.lnk` through WScript.Shell. The values travel as environment variables,
/// so no part of them is parsed as PowerShell.
#[cfg(windows)]
fn write_shortcut(exe: &Path, link: &str, stem: &str, path: &Path) -> Result<(), String> {
    let workdir = exe.parent().unwrap_or(exe);
    let envs = [
        ("GLACIER_LNK_PATH", path.to_string_lossy().into_owned()),
        ("GLACIER_LNK_TARGET", exe.to_string_lossy().into_owned()),
        ("GLACIER_LNK_ARGS", play_argument(link)),
        (
            "GLACIER_LNK_WORKDIR",
            workdir.to_string_lossy().into_owned(),
        ),
        ("GLACIER_LNK_DESC", format!("Plays {stem}")),
    ];
    run_powershell(
        "$ErrorActionPreference = 'Stop'; \
         $s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:GLACIER_LNK_PATH); \
         $s.TargetPath = $env:GLACIER_LNK_TARGET; \
         $s.Arguments = $env:GLACIER_LNK_ARGS; \
         $s.WorkingDirectory = $env:GLACIER_LNK_WORKDIR; \
         $s.IconLocation = $env:GLACIER_LNK_TARGET + ',0'; \
         $s.Description = $env:GLACIER_LNK_DESC; \
         $s.Save()",
        &envs,
    )?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn desktop_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set.".to_string())?;
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let configured = std::fs::read_to_string(config.join("user-dirs.dirs"))
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("XDG_DESKTOP_DIR="))
                .map(|value| value.trim().trim_matches('"').to_string())
        });
    let path = match configured {
        Some(value) => match value.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(value),
        },
        None => home.join("Desktop"),
    };
    if path.is_dir() {
        Ok(path)
    } else {
        Err(format!(
            "The desktop folder {} does not exist.",
            path.display()
        ))
    }
}

/// Escapes a path for the `Exec=` key of a desktop entry.
#[cfg(target_os = "linux")]
fn escape_exec(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$")
        .replace('%', "%%")
}

#[cfg(target_os = "linux")]
fn write_shortcut(exe: &Path, link: &str, stem: &str, path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt as _;
    let exec = format!(
        "\"{}\" {}",
        escape_exec(&exe.to_string_lossy()),
        play_argument(link)
    );
    let text = format!(
        "[Desktop Entry]\nType=Application\nName={stem}\nComment=Plays one Horizon instance\n\
         Exec={exec}\nTerminal=false\nCategories=Game;\n"
    );
    let tmp = path.with_extension("desktop.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("Could not write the shortcut: {e}"))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("Could not make the shortcut runnable: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Could not write the shortcut: {e}"))?;
    // Marks it trusted where GNOME's gio exists, so the desktop runs it without a prompt.
    let _ = std::process::Command::new("gio")
        .arg("set")
        .arg(path)
        .args(["metadata::trusted", "true"])
        .status();
    Ok(())
}

#[cfg(not(any(windows, target_os = "linux")))]
fn desktop_dir() -> Result<PathBuf, String> {
    Err(UNSUPPORTED.into())
}

#[cfg(not(any(windows, target_os = "linux")))]
fn write_shortcut(_exe: &Path, _link: &str, _stem: &str, _path: &Path) -> Result<(), String> {
    Err(UNSUPPORTED.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_accepts_presets_default_and_hex() {
        assert_eq!(parse_accent("violet").unwrap(), "#6b4bff");
        assert_eq!(parse_accent("  Pink ").unwrap(), "#be185d");
        assert_eq!(parse_accent("default").unwrap(), DEFAULT_ACCENT);
        assert_eq!(parse_accent("#ABCDEF").unwrap(), "#abcdef");
        assert_eq!(parse_accent("12ab34").unwrap(), "#12ab34");
    }

    #[test]
    fn accent_rejects_bad_input() {
        for bad in [
            "",
            "#12345",
            "#1234567",
            "#gggggg",
            "##123456",
            "rgb(1,2,3)",
            "turquoise",
        ] {
            assert!(parse_accent(bad).is_err(), "{bad} should be refused");
        }
    }

    #[test]
    fn settings_round_trip() {
        let file = AppearanceFile {
            accent: "#0f766e".into(),
            background: Some("background.webp".into()),
            language: "de".into(),
        };
        let text = serde_json::to_string_pretty(&file).unwrap();
        assert_eq!(parse_settings(&text).unwrap(), file);
        assert_eq!(parse_settings("{}").unwrap(), AppearanceFile::default());
    }

    #[test]
    fn settings_drop_values_this_build_does_not_understand() {
        let file =
            parse_settings(r#"{"accent":"nope","background":"../../evil.png","language":"xx"}"#)
                .unwrap();
        assert_eq!(file, AppearanceFile::default());
    }

    #[test]
    fn settings_save_and_load_from_disk() {
        let root =
            std::env::temp_dir().join(format!("glacier-hz-appearance-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let file = AppearanceFile {
            accent: "#2563eb".into(),
            background: None,
            language: "fr".into(),
        };
        save(&root, &file).unwrap();
        assert_eq!(load(&root).unwrap(), file);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn picture_kinds_come_from_magic_bytes() {
        assert_eq!(
            picture_kind(b"\x89PNG\r\n\x1a\nxxxx"),
            Some(PictureKind::Png)
        );
        assert_eq!(
            picture_kind(&[0xff, 0xd8, 0xff, 0xe0]),
            Some(PictureKind::Jpeg)
        );
        assert_eq!(
            picture_kind(b"RIFF\x00\x00\x00\x00WEBPVP8 "),
            Some(PictureKind::WebP)
        );
        assert_eq!(picture_kind(b"GIF89a"), None);
        assert_eq!(picture_kind(b"RIFF\x00\x00\x00\x00WAVE"), None);
    }

    #[test]
    fn shortcut_stem_is_a_safe_file_name() {
        assert_eq!(
            shortcut_stem("Bed<wars>: 1/2", "x", SHORTCUT_SUFFIX),
            "Bed wars 1 2 (Horizon)"
        );
        assert_eq!(
            shortcut_stem("", "abc-1", SHORTCUT_SUFFIX),
            "abc-1 (Horizon)"
        );
        assert_eq!(
            shortcut_stem(" .. ", "abc-1", SHORTCUT_SUFFIX),
            "abc-1 (Horizon)"
        );
        let long = "a".repeat(200);
        assert_eq!(
            shortcut_stem(&long, "x", SHORTCUT_SUFFIX).chars().count(),
            80 + SHORTCUT_SUFFIX.len()
        );
    }

    #[test]
    fn shortcut_matches_only_its_own_instance() {
        let desktop_entry = format!("Exec=\"/x/glacier\" {}\n", play_argument("abc"));
        assert!(content_plays(desktop_entry.as_bytes(), "desktop", "abc"));
        assert!(!content_plays(desktop_entry.as_bytes(), "desktop", "ab"));
        assert!(!content_plays(desktop_entry.as_bytes(), "desktop", "abcd"));

        let wide: Vec<u8> = play_argument("abc")
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert!(content_plays(&wide, "lnk", "abc"));
        assert!(!content_plays(&wide, "lnk", "abd"));
    }

    #[test]
    fn check_id_refuses_unsafe_ids() {
        assert!(check_id("inst_1-a").is_ok());
        assert!(check_id("").is_err());
        assert!(check_id("a b").is_err());
        assert!(check_id("..\\x").is_err());
        assert!(check_id("a\"b").is_err());
    }
}
