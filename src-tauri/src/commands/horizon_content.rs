//! Horizon's mods, native mods and shader packs, as the Horizon panel shows
//! them. The logic lives in `gl_clients::horizon_content`; these commands only
//! resolve the game folder and check that Horizon is not running before a
//! switch changes.

use gl_clients::horizon as hz;
use gl_clients::horizon_content::{self as hc, ContentEntry, ContentKind, LaunchOptions};
use gl_java::worlds::{self, JavaWorld};
use std::path::PathBuf;
use tauri::State;

use super::launchers::horizon_game_dir;
use crate::state::AppState;

fn kind_of(key: &str) -> Result<ContentKind, String> {
    ContentKind::parse(key).ok_or_else(|| format!("Unknown Horizon content kind: {key}"))
}

fn game_dir(state: &AppState) -> PathBuf {
    horizon_game_dir(state)
}

/// Horizon's worlds, newest first, from its game folder's `saves`.
#[tauri::command]
pub async fn horizon_worlds(state: State<'_, AppState>) -> Result<Vec<JavaWorld>, String> {
    worlds::list_worlds(&game_dir(&state)).map_err(|e| e.to_string())
}

/// Zips one of Horizon's worlds into the game folder's `backups`. Refused
/// while Horizon runs, since the world is still being written.
#[tauri::command]
pub async fn horizon_backup_world(
    state: State<'_, AppState>,
    path: String,
) -> Result<String, String> {
    if state.java_processes.pid_of(hz::PROCESS_KEY).is_some() {
        return Err("Close Horizon before backing up its worlds.".into());
    }
    let game = game_dir(&state);
    let world = PathBuf::from(&path);
    if world.parent() != Some(game.join("saves").as_path()) {
        return Err("That is not a world in Horizon's saves folder.".into());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string());
    let zip = worlds::backup_world(&game, &world, &stamp).map_err(|e| e.to_string())?;
    Ok(zip.to_string_lossy().into_owned())
}

fn launch_options_file(state: &AppState) -> PathBuf {
    super::launchers::horizon_layout(state)
        .root
        .join("launch-options.json")
}

/// The saved launch options; defaults when none were saved or the file is damaged.
pub(super) fn load_launch_options(state: &AppState) -> LaunchOptions {
    std::fs::read_to_string(launch_options_file(state))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

#[tauri::command]
pub async fn horizon_get_launch_options(
    state: State<'_, AppState>,
) -> Result<LaunchOptions, String> {
    Ok(load_launch_options(&state))
}

/// Saves the launch options after checking the environment lines parse.
#[tauri::command]
pub async fn horizon_set_launch_options(
    state: State<'_, AppState>,
    options: LaunchOptions,
) -> Result<(), String> {
    if state.java_processes.pid_of(hz::PROCESS_KEY).is_some() {
        return Err("Close Horizon before changing its launch options.".into());
    }
    hc::parse_env(&options.env)?;
    let file = launch_options_file(&state);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&options).map_err(|e| e.to_string())?;
    std::fs::write(&file, text).map_err(|e| e.to_string())
}

/// Lists the packs of one kind: `mod`, `native` or `shader`.
#[tauri::command]
pub async fn horizon_content_list(
    state: State<'_, AppState>,
    kind: String,
) -> Result<Vec<ContentEntry>, String> {
    let kind = kind_of(&kind)?;
    let game = game_dir(&state);
    let mut entries = hc::list_entries(&game, kind).map_err(|e| e.to_string())?;
    let cache = super::launchers::horizon_layout(&state)
        .root
        .join("icon-cache");
    fill_icons(&game, &cache, kind, &mut entries);
    Ok(entries)
}

/// The biggest `pack.png` shown from the pack itself; larger ones use the store's icon.
const MAX_PACK_PNG: u64 = 1024 * 1024;

/// Gives each entry an icon: a resource pack's own `pack.png` (copied once
/// into Glacier's icon cache), else the store icon its project has (Modrinth
/// icons the Horizon launcher cached, Horizon registry icons by id).
fn fill_icons(
    game: &std::path::Path,
    cache: &std::path::Path,
    kind: ContentKind,
    entries: &mut [ContentEntry],
) {
    let read_json = |p: PathBuf| {
        std::fs::read_to_string(p)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    };
    let modrinth_icons = std::env::var_os("APPDATA")
        .map(|a| {
            PathBuf::from(a)
                .join("horizon-launcher")
                .join("mod-browser")
                .join("project-icons.json")
        })
        .and_then(read_json)
        .unwrap_or_default();
    let mut registry_icons = std::collections::HashMap::new();
    if let Some(index) = read_json(game.join("mod-browser").join("horizon-index.json")) {
        for p in index
            .get("projects")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            if let (Some(id), Some(icon)) = (
                p.get("id").and_then(|v| v.as_str()),
                p.get("icon").and_then(|v| v.as_str()),
            ) {
                if icon.starts_with("https://") {
                    registry_icons.insert(id.to_string(), icon.to_string());
                }
            }
        }
    }
    let projects = hc::browser_projects(game);
    for entry in entries.iter_mut() {
        if kind == ContentKind::ResourcePack {
            if let Some(local) = cached_pack_png(cache, std::path::Path::new(&entry.path)) {
                entry.icon = local;
                continue;
            }
        }
        let project = projects.get(&format!("{}/{}", kind.folder(), entry.file_name));
        let from_store = project.and_then(|(source, id)| match source.as_str() {
            "modrinth" => modrinth_icons
                .get(id)
                .and_then(|v| v.as_str())
                .map(str::to_owned),
            "horizon" => registry_icons.get(id).cloned(),
            _ => None,
        });
        entry.icon = from_store
            .or_else(|| registry_icons.get(&entry.id).cloned())
            .filter(|u| u.starts_with("https://"))
            .unwrap_or_default();
    }
}

/// A resource pack's `pack.png` as a file in the icon cache, named by the
/// pack's path, size and change time so an updated pack gets a new picture.
fn cached_pack_png(cache: &std::path::Path, pack: &std::path::Path) -> Option<String> {
    use std::hash::{Hash, Hasher};
    let meta = std::fs::metadata(pack).ok()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    pack.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    meta.modified().ok().hash(&mut hasher);
    let file = cache.join(format!("{:016x}.png", hasher.finish()));
    if !file.is_file() {
        let bytes = hc::pack_png(pack, MAX_PACK_PNG)?;
        std::fs::create_dir_all(cache).ok()?;
        let tmp = file.with_extension("png.tmp");
        std::fs::write(&tmp, bytes).ok()?;
        std::fs::rename(&tmp, &file).ok()?;
    }
    Some(file.to_string_lossy().into_owned())
}

/// Copies a chosen pack file or folder into the matching Horizon folder.
/// Returns the copied name.
#[tauri::command]
pub async fn horizon_content_import(
    state: State<'_, AppState>,
    kind: String,
    source: String,
) -> Result<String, String> {
    let kind = kind_of(&kind)?;
    hc::import_entry(&game_dir(&state), kind, std::path::Path::new(&source))
        .map_err(|e| e.to_string())
}

/// The folder for one kind, created if missing, so the UI can open it.
#[tauri::command]
pub async fn horizon_content_folder(
    state: State<'_, AppState>,
    kind: String,
) -> Result<String, String> {
    let kind = kind_of(&kind)?;
    let dir = hc::ensure_kind_dir(&game_dir(&state), kind).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

/// Turns a resource pack on or off in the game's `options.txt`
/// (`resourcePacks`), as the game's Resource Packs screen does.
#[tauri::command]
pub async fn horizon_set_pack_switch(
    state: State<'_, AppState>,
    name: String,
    enabled: bool,
) -> Result<(), String> {
    if name.is_empty() || name.contains(['/', '\\', '"']) {
        return Err(format!("Not a resource pack name: {name}"));
    }
    if state.java_processes.pid_of(hz::PROCESS_KEY).is_some() {
        return Err("Close Horizon before changing its resource packs.".into());
    }
    let dir = game_dir(&state);
    if !dir.join("resourcepacks").join(&name).exists() {
        return Err(format!("{name} isn't in Horizon's resource packs."));
    }
    let file = dir.join("options.txt");
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    std::fs::write(&file, hc::set_resource_pack(&text, &name, enabled)).map_err(|e| e.to_string())
}

/// Deletes an installed pack of one kind (its file or folder), with its mod
/// browser record. Refused while Horizon runs.
#[tauri::command]
pub async fn horizon_content_remove(
    state: State<'_, AppState>,
    kind: String,
    path: String,
) -> Result<(), String> {
    let kind = kind_of(&kind)?;
    if state.java_processes.pid_of(hz::PROCESS_KEY).is_some() {
        return Err("Close Horizon before removing its packs.".into());
    }
    hc::remove_entry(&game_dir(&state), kind, std::path::Path::new(&path))
        .map_err(|e| e.to_string())
}

/// Turns a content mod on or off in `horizon-mods.txt`. Refused while Horizon
/// runs: the game reads that file at start and would overwrite the change.
#[tauri::command]
pub async fn horizon_set_mod_switch(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    if !hc::valid_id(&id) {
        return Err(format!("Not a valid Horizon mod id: {id}"));
    }
    if state.java_processes.pid_of(hz::PROCESS_KEY).is_some() {
        return Err("Close Horizon before changing its mods.".into());
    }
    let dir = game_dir(&state);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(hc::SWITCH_FILE);
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    std::fs::write(&file, hc::set_switch(&text, &id, enabled)).map_err(|e| e.to_string())
}
