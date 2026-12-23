//! Horizon instances: named game folders kept under the Horizon game folder
//! (`instances/<id>/`), their list in `instances.json` in the launcher data
//! folder, export to `.mrpack` or `.zip`, and import of a dropped file.
//!
//! The default instance "Horizon" is the game folder itself and is never
//! deleted. Instance folders are named by a sanitized copy of the name at
//! creation, so renaming (not offered here) would move nothing.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha512};
use zip::write::SimpleFileOptions;

use gl_clients::horizon::{self as hz, InstallState};
use gl_clients::horizon_content::ContentKind;
use gl_modpack::manifest::{extract_mrpack_overrides, is_plain_relative, read_mrpack_plan};
use gl_modpack::models::ModpackPlan;

use super::launchers::horizon_game_dir;
use crate::state::AppState;

pub const DEFAULT_INSTANCE_ID: &str = "horizon";
const DEFAULT_INSTANCE_NAME: &str = "Horizon";
const STORE_FILE: &str = "instances.json";
const INSTANCES_DIR: &str = "instances";
const DELETED_DIR: &str = "_deleted";
const MAX_NAME_CHARS: usize = 64;
const MODRINTH_CDN: &str = "https://cdn.modrinth.com/";

/// Folders a shared instance keeps (besides the settings files at the top).
const PORTABLE_ROOTS: [&str; 4] = ["resourcepacks", "shaderpacks", "horizon-mods", "config"];
/// Folders inside a world that a shared world leaves out.
const WORLD_PLAYER_DIRS: [&str; 3] = ["playerdata", "stats", "advancements"];
/// Folders never copied or exported: logs, caches, screenshots and backups.
const EXCLUDED_DIRS: [&str; 7] = [
    "logs",
    "crash-reports",
    "screenshots",
    "backups",
    "cache",
    "caches",
    ".cache",
];
/// File-name fragments of sign-in sessions, tokens and data-collection state.
const EXCLUDED_NAME_PARTS: [&str; 8] = [
    "account",
    "session",
    "token",
    "credential",
    "auth",
    "telemetry",
    "analytics",
    "collection",
];

// ---------------------------------------------------------------------------
// instances.json
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct InstanceRecord {
    pub id: String,
    pub name: String,
    pub group: String,
    pub icon: String,
    pub play_seconds: u64,
    pub last_played_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct InstanceStore {
    pub instances: Vec<InstanceRecord>,
}

fn default_record() -> InstanceRecord {
    InstanceRecord {
        id: DEFAULT_INSTANCE_ID.into(),
        name: DEFAULT_INSTANCE_NAME.into(),
        ..Default::default()
    }
}

fn is_default(id: &str) -> bool {
    id.eq_ignore_ascii_case(DEFAULT_INSTANCE_ID)
}

/// Reads `instances.json`; a missing file is an empty store. The default
/// instance is always present in the result. A corrupt file is an error, so
/// it is never overwritten.
pub fn load_store(path: &Path) -> Result<InstanceStore, String> {
    let mut store = match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<InstanceStore>(&text).map_err(|e| {
            format!("instances.json is unreadable ({e}). Move it aside to start again.")
        })?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => InstanceStore::default(),
        Err(e) => return Err(format!("Cannot read instances.json: {e}")),
    };
    if !store.instances.iter().any(|r| is_default(&r.id)) {
        store.instances.insert(0, default_record());
    }
    Ok(store)
}

/// Writes `instances.json` atomically (temporary file, then rename).
pub fn save_store(path: &Path, store: &InstanceStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn is_reserved_windows_name(s: &str) -> bool {
    let upper = s.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let b = upper.as_bytes();
    b.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && (b'1'..=b'9').contains(&b[3])
}

/// A folder name derived from an instance name: characters Windows forbids
/// become `_`, and trailing dots and spaces go.
pub fn folder_name_for(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let mut out = cleaned.trim().trim_end_matches('.').trim().to_string();
    if out.is_empty() {
        out = "instance".into();
    }
    if is_reserved_windows_name(&out) {
        out = format!("_{out}");
    }
    out.chars()
        .take(MAX_NAME_CHARS)
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn unique_id(store: &InstanceStore, base: &str, taken: &impl Fn(&str) -> bool) -> String {
    let is_taken = |candidate: &str| {
        is_default(candidate)
            || candidate.eq_ignore_ascii_case(DELETED_DIR)
            || store
                .instances
                .iter()
                .any(|r| r.id.eq_ignore_ascii_case(candidate))
            || taken(candidate)
    };
    let mut candidate = base.to_string();
    let mut n = 2;
    while is_taken(&candidate) {
        candidate = format!("{base} ({n})");
        n += 1;
    }
    candidate
}

/// Adds a record for a new instance named `name` to `store` (not saved).
/// `taken` reports folder ids already used on disk.
pub fn add_instance(
    store: &mut InstanceStore,
    name: &str,
    group: &str,
    icon: &str,
    taken: impl Fn(&str) -> bool,
) -> Result<InstanceRecord, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the instance a name.".into());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(format!(
            "An instance name can have at most {MAX_NAME_CHARS} characters."
        ));
    }
    let id = unique_id(store, &folder_name_for(name), &taken);
    let record = InstanceRecord {
        id,
        name: name.to_string(),
        group: group.trim().to_string(),
        icon: icon.trim().to_string(),
        play_seconds: 0,
        last_played_ms: None,
    };
    store.instances.push(record.clone());
    Ok(record)
}

/// Removes the record for `id` from `store` (not saved). The default instance
/// cannot be removed.
pub fn remove_instance(store: &mut InstanceStore, id: &str) -> Result<InstanceRecord, String> {
    if is_default(id) {
        return Err("The Horizon game folder is not an instance and cannot be deleted.".into());
    }
    let index = store
        .instances
        .iter()
        .position(|r| r.id == id)
        .ok_or_else(|| format!("There is no instance named {id}."))?;
    Ok(store.instances.remove(index))
}

// ---------------------------------------------------------------------------
// Which files travel
// ---------------------------------------------------------------------------

fn is_settings_file(name: &str) -> bool {
    name == "options.txt"
        || name == "servers.dat"
        || (name.starts_with("horizon-") && name.ends_with(".txt"))
}

fn is_safe_name(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && !s.contains(['/', '\\', ':'])
        && !s.chars().any(|c| c.is_control())
}

/// Whether a path (relative, `/`-separated) may be copied into a new instance.
/// Never logs, caches, screenshots, backups, `instances/` itself, or files
/// that hold sign-in sessions, tokens or data-collection state.
pub fn is_copyable(rel: &str, is_dir: bool) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    if parts
        .iter()
        .any(|p| EXCLUDED_DIRS.iter().any(|x| p.eq_ignore_ascii_case(x)))
    {
        return false;
    }
    if parts.first() == Some(&INSTANCES_DIR) {
        return false;
    }
    if !is_dir {
        let name = parts
            .last()
            .copied()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if EXCLUDED_NAME_PARTS.iter().any(|p| name.contains(p)) {
            return false;
        }
    }
    true
}

/// Whether a path is part of what Export and shared instances carry: the
/// settings files, the resource and shader packs, `horizon-mods/`, `config/`
/// and worlds (`worlds` is the selected ones, or every world when `None`),
/// without a world's player data, stats and advancements.
pub fn is_portable(rel: &str, is_dir: bool, worlds: Option<&[String]>) -> bool {
    if !is_copyable(rel, is_dir) {
        return false;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    match parts.as_slice() {
        [name] if is_dir => *name == "saves" || PORTABLE_ROOTS.contains(name),
        [name] => is_settings_file(name),
        ["saves", world, rest @ ..] => {
            if let Some(list) = worlds {
                if !list.iter().any(|w| w.as_str() == *world) {
                    return false;
                }
            }
            !rest.first().is_some_and(|c| WORLD_PLAYER_DIRS.contains(c))
        }
        [root, ..] => PORTABLE_ROOTS.contains(root),
        [] => false,
    }
}

/// Walks `root` and returns each file the predicate keeps, with its path
/// relative to `root` (`/`-separated). Directories the predicate rejects are
/// not entered; symbolic links are skipped.
fn walk_tree(root: &Path, keep: &dyn Fn(&str, bool) -> bool) -> io::Result<Vec<(PathBuf, String)>> {
    let mut out = Vec::new();
    collect(root, "", keep, &mut out)?;
    Ok(out)
}

fn collect(
    dir: &Path,
    prefix: &str,
    keep: &dyn Fn(&str, bool) -> bool,
    out: &mut Vec<(PathBuf, String)>,
) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if file_type.is_dir() {
            if keep(&rel, true) {
                collect(&entry.path(), &rel, keep, out)?;
            }
        } else if file_type.is_file() && keep(&rel, false) {
            out.push((entry.path(), rel));
        }
    }
    Ok(())
}

/// The files Export writes for a game folder, with their relative paths.
fn export_entries(game_base: &Path, worlds: &[String]) -> Result<Vec<(PathBuf, String)>, String> {
    for world in worlds {
        if !is_safe_name(world) {
            return Err(format!("{world} is not a world name."));
        }
        if !game_base.join("saves").join(world).is_dir() {
            return Err(format!("There is no world named {world}."));
        }
    }
    walk_tree(game_base, &|rel, is_dir| {
        is_portable(rel, is_dir, Some(worlds))
    })
    .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

fn store_path(state: &AppState) -> PathBuf {
    let root = state.clients_dir.parent().unwrap_or(&state.clients_dir);
    root.join(STORE_FILE)
}

/// The build Play starts: the Horizon launcher's when it has one, else the
/// one picked or last installed in Glacier.
fn play_build_dir(state: &AppState) -> Option<PathBuf> {
    let official = std::env::var_os("APPDATA").and_then(|appdata| {
        let choice = std::fs::read_to_string(super::launchers::official_choice_file(state)).ok();
        let choice = choice.as_deref().map(str::trim).filter(|c| !c.is_empty());
        hz::find_official_install_with(Path::new(&appdata), choice)
    });
    if let Some(official) = official {
        return Some(official.build_dir);
    }
    let layout = super::launchers::horizon_layout(state);
    let text = std::fs::read_to_string(layout.state_file()).ok()?;
    let mut install: InstallState = serde_json::from_str(&text).ok()?;
    install.normalize();
    install.play_build().map(|b| layout.build_dir(&b.id))
}

/// The Minecraft version mods, packs and shared instances must be made for.
pub fn active_game_version(state: &AppState) -> Result<String, String> {
    match play_build_dir(state) {
        Some(build) => hz::build_game_version(&build).map_err(|e| e.to_string()),
        None => Ok(hz::MINECRAFT_VERSION.to_string()),
    }
}

#[tauri::command]
pub async fn horizon_game_version(state: tauri::State<'_, AppState>) -> Result<String, String> {
    active_game_version(&state)
}

fn instance_dir(game_base: &Path, id: &str) -> PathBuf {
    game_base.join(INSTANCES_DIR).join(id)
}

/// The game folder of `id`: the Horizon folder for the default instance.
fn folder_of(store: &InstanceStore, game_base: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || is_default(id) {
        return Ok(game_base.to_path_buf());
    }
    let record = store
        .instances
        .iter()
        .find(|r| r.id == id)
        .ok_or_else(|| format!("There is no instance named {id}."))?;
    let dir = instance_dir(game_base, &record.id);
    if !dir.is_dir() {
        return Err(format!(
            "The folder of instance {} is missing.",
            record.name
        ));
    }
    Ok(dir)
}

/// The game folder Horizon should run for `instance` (`None` or the default
/// id: the Horizon folder). The launch path uses this in place of
/// `horizon_game_dir` when an instance is chosen.
pub fn horizon_instance_game_dir(
    state: &AppState,
    instance: Option<&str>,
) -> Result<PathBuf, String> {
    horizon_instance_game_dir_at(state, &horizon_game_dir(state), instance)
}

/// Like `horizon_instance_game_dir`, but under `base`: the folder Horizon
/// really runs from, which is Horizon's own install folder when one is found.
pub fn horizon_instance_game_dir_at(
    state: &AppState,
    base: &Path,
    instance: Option<&str>,
) -> Result<PathBuf, String> {
    let store = load_store(&store_path(state))?;
    folder_of(&store, base, instance.unwrap_or(DEFAULT_INSTANCE_ID).trim())
}

/// Adds the instance a registry modpack installs into. Returns its id and folder.
pub fn add_pack_instance(state: &AppState, name: &str) -> Result<(String, PathBuf), String> {
    let base = horizon_game_dir(state);
    let path = store_path(state);
    let mut store = load_store(&path)?;
    let record = add_instance(&mut store, name, "Modpacks", "", |_| false)?;
    let folder = instance_dir(&base, &record.id);
    save_store(&path, &store)?;
    Ok((record.id, folder))
}

/// Takes a modpack's instance off the list. Its folder, worlds included, is kept.
pub fn forget_pack_instance(state: &AppState, id: &str) -> Result<(), String> {
    let path = store_path(state);
    let mut store = load_store(&path)?;
    if store.instances.iter().any(|r| r.id == id) {
        remove_instance(&mut store, id)?;
        save_store(&path, &store)?;
    }
    Ok(())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Seconds played and the last session (ms) of the Horizon launcher's
/// `horizon` instance, from its `instances.json`.
fn official_play_time() -> (u64, Option<u64>) {
    let Some(value) = std::env::var_os("APPDATA")
        .map(|a| {
            std::path::PathBuf::from(a)
                .join("horizon-launcher")
                .join("instances.json")
        })
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return (0, None);
    };
    let inst = &value["instances"]["horizon"];
    (
        inst["played_secs"].as_u64().unwrap_or(0),
        inst["last_played"]
            .as_u64()
            .filter(|s| *s > 0)
            .map(|s| s * 1000),
    )
}

fn record_json(record: &InstanceRecord, game_base: &Path) -> Value {
    let path = if is_default(&record.id) {
        game_base.to_path_buf()
    } else {
        instance_dir(game_base, &record.id)
    };
    // The default instance is the Horizon launcher's own `horizon` instance
    // too: count the play time and last session that launcher recorded.
    let (theirs_secs, theirs_last_ms) = if is_default(&record.id) {
        official_play_time()
    } else {
        (0, None)
    };
    let last_played = match (record.last_played_ms, theirs_last_ms) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    json!({
        "id": record.id,
        "name": record.name,
        "group": record.group,
        "icon": record.icon,
        "playSeconds": record.play_seconds + theirs_secs,
        "lastPlayedMs": last_played,
        "isDefault": is_default(&record.id),
        "exists": path.is_dir(),
        "path": path.to_string_lossy().into_owned(),
    })
}

fn outcome(kind: &str, name: &str, message: impl Into<String>) -> Value {
    json!({ "kind": kind, "name": name, "message": message.into() })
}

fn parse_args<T: DeserializeOwned>(args: Value) -> Result<T, String> {
    let args = if args.is_null() { json!({}) } else { args };
    serde_json::from_value(args).map_err(|e| format!("Bad arguments: {e}"))
}

// ---------------------------------------------------------------------------
// Copying and archives
// ---------------------------------------------------------------------------

fn copy_tree(src: &Path, dst: &Path, keep: &dyn Fn(&str, bool) -> bool) -> Result<(), String> {
    for (path, rel) in walk_tree(src, keep).map_err(|e| e.to_string())? {
        let target = dst.join(&rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(&path, &target).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Removes what a shared instance may not carry from an extracted folder.
fn prune_unportable(dir: &Path, prefix: &str) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            if is_portable(&rel, true, None) {
                prune_unportable(&entry.path(), &rel)?;
            } else {
                std::fs::remove_dir_all(entry.path())?;
            }
        } else if !is_portable(&rel, false, None) || file_type.is_symlink() {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

fn rel_of(p: &Path) -> String {
    let mut parts = Vec::new();
    for component in p.components() {
        match component {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            _ => return String::new(),
        }
    }
    parts.join("/")
}

/// Writes a zip of `entries` (each under `prefix`), with an optional index
/// file at the root. Written to a `.part` file, then renamed.
fn write_archive(
    dest: &Path,
    entries: &[(PathBuf, String)],
    prefix: &str,
    index: Option<&Value>,
) -> Result<(), String> {
    let mut tmp_name = dest.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".part");
    let tmp = dest.with_file_name(tmp_name);
    let file = File::create(&tmp).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    if let Some(index) = index {
        zip.start_file("modrinth.index.json", options)
            .map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(index).map_err(|e| e.to_string())?;
        zip.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    for (path, rel) in entries {
        zip.start_file(format!("{prefix}{rel}"), options)
            .map_err(|e| e.to_string())?;
        let mut src = File::open(path).map_err(|e| e.to_string())?;
        io::copy(&mut src, &mut zip).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
}

/// The relative path and directory flag of every entry of a zip.
fn zip_listing(path: &Path) -> Result<Vec<(String, bool)>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if let Some(p) = entry.enclosed_name() {
            let rel = rel_of(&p);
            if !rel.is_empty() {
                out.push((rel, entry.is_dir()));
            }
        }
    }
    Ok(out)
}

/// Extracts the portable entries of a zip into `dir`.
fn extract_portable(path: &Path, dir: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(p) = entry.enclosed_name() else {
            continue;
        };
        let rel = rel_of(&p);
        let is_dir = entry.is_dir();
        if rel.is_empty() || !is_portable(&rel, is_dir, None) {
            continue;
        }
        let target = dir.join(&p);
        if is_dir {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = File::create(&target).map_err(|e| e.to_string())?;
        io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn horizon_instances_list(
    state: tauri::State<'_, AppState>,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let _ = args;
    let game_base = horizon_game_dir(&state);
    let store = load_store(&store_path(&state))?;
    let instances: Vec<Value> = store
        .instances
        .iter()
        .map(|r| record_json(r, &game_base))
        .collect();
    Ok(json!({ "instances": instances, "defaultId": DEFAULT_INSTANCE_ID }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CreateArgs {
    name: String,
    group: String,
    icon: String,
    /// Instance id to copy (`horizon` for the Horizon folder); none makes an
    /// empty instance holding only the player's options.
    copy_from: Option<String>,
}

#[tauri::command]
pub async fn horizon_instance_create(
    state: tauri::State<'_, AppState>,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let args: CreateArgs = parse_args(args)?;
    let game_base = horizon_game_dir(&state);
    let store_file = store_path(&state);
    let mut store = load_store(&store_file)?;
    let copy_from = match args
        .copy_from
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(id) => Some(folder_of(&store, &game_base, id)?),
        None => None,
    };
    let record = add_instance(&mut store, &args.name, &args.group, &args.icon, |id| {
        instance_dir(&game_base, id).exists()
    })?;
    let dir = instance_dir(&game_base, &record.id);
    let filled = std::fs::create_dir_all(&dir)
        .map_err(|e| e.to_string())
        .and_then(|_| match copy_from {
            Some(src) => copy_tree(&src, &dir, &|rel, is_dir| is_copyable(rel, is_dir)),
            None => {
                let options = game_base.join("options.txt");
                if options.is_file() {
                    std::fs::copy(&options, dir.join("options.txt"))
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                } else {
                    Ok(())
                }
            }
        });
    if let Err(e) = filled {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    if let Err(e) = save_store(&store_file, &store) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(record_json(&record, &game_base))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct DeleteArgs {
    id: String,
}

/// Removes an instance from the list and moves its folder to
/// `instances/_deleted/` (nothing is erased).
#[tauri::command]
pub async fn horizon_instance_delete(
    state: tauri::State<'_, AppState>,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let args: DeleteArgs = parse_args(args)?;
    let game_base = horizon_game_dir(&state);
    let store_file = store_path(&state);
    let mut store = load_store(&store_file)?;
    let record = remove_instance(&mut store, args.id.trim())?;
    let dir = instance_dir(&game_base, &record.id);
    let mut moved_to: Option<PathBuf> = None;
    if dir.exists() {
        let deleted_root = game_base.join(INSTANCES_DIR).join(DELETED_DIR);
        std::fs::create_dir_all(&deleted_root).map_err(|e| e.to_string())?;
        let target = deleted_root.join(format!("{}-{}", record.id, now_ms()));
        std::fs::rename(&dir, &target).map_err(|e| e.to_string())?;
        moved_to = Some(target);
    }
    if let Err(e) = save_store(&store_file, &store) {
        if let Some(target) = &moved_to {
            let _ = std::fs::rename(target, &dir);
        }
        return Err(e);
    }
    Ok(json!({
        "id": record.id,
        "movedTo": moved_to.map(|p| p.to_string_lossy().into_owned()),
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ExportArgs {
    /// Instance id; empty or `horizon` is the Horizon folder.
    instance: String,
    /// `mrpack` or `zip`.
    format: String,
    /// Destination chosen in the save dialog.
    dest: String,
    /// Worlds (folder names under `saves/`) to include.
    worlds: Vec<String>,
}

#[tauri::command]
pub async fn horizon_instance_export(
    state: tauri::State<'_, AppState>,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let args: ExportArgs = parse_args(args)?;
    let game_base = horizon_game_dir(&state);
    let store = load_store(&store_path(&state))?;
    let folder = folder_of(&store, &game_base, args.instance.trim())?;
    let name = store
        .instances
        .iter()
        .find(|r| r.id == args.instance.trim())
        .or_else(|| store.instances.iter().find(|r| is_default(&r.id)))
        .map(|r| r.name.clone())
        .unwrap_or_else(|| DEFAULT_INSTANCE_NAME.into());
    let entries = export_entries(&folder, &args.worlds)?;

    let ext = match args.format.as_str() {
        "mrpack" => "mrpack",
        "zip" => "zip",
        other => return Err(format!("Unknown export format {other}.")),
    };
    let mut dest = PathBuf::from(args.dest.trim());
    if dest.as_os_str().is_empty() {
        return Err("Choose where to save the export.".into());
    }
    if !dest
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    {
        dest.set_extension(ext);
    }

    let files = entries.len();
    if ext == "mrpack" {
        let index = json!({
            "formatVersion": 1,
            "game": "minecraft",
            "versionId": "1.0.0",
            "name": name,
            "dependencies": { "minecraft": active_game_version(&state)? },
            "files": [],
        });
        write_archive(&dest, &entries, "overrides/", Some(&index))?;
    } else {
        write_archive(&dest, &entries, "", None)?;
    }
    Ok(json!({ "path": dest.to_string_lossy().into_owned(), "files": files }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ImportArgs {
    path: String,
    /// The instance a resource or shader pack goes into; default when empty.
    instance: Option<String>,
}

/// Imports a dropped file by what it is: a shared instance (`.mrpack` without a
/// loader, or a game folder `.zip`) becomes a new instance; a resource pack
/// (`.zip` with `pack.mcmeta`) or shader pack (`.hshader`) goes into the
/// selected instance. Java modpacks and data packs are reported, not imported.
#[tauri::command]
pub async fn horizon_import_path(
    state: tauri::State<'_, AppState>,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let args: ImportArgs = parse_args(args)?;
    let path = PathBuf::from(args.path.trim());
    if !path.is_file() {
        return Err("Drop a file, not a folder.".into());
    }
    let game_base = horizon_game_dir(&state);
    let store_file = store_path(&state);
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mrpack" => import_mrpack(&state, &game_base, &store_file, &path).await,
        "zip" => import_zip(
            &state,
            &game_base,
            &store_file,
            &path,
            args.instance.as_deref(),
        ),
        "hshader" => {
            let target = horizon_instance_game_dir(&state, args.instance.as_deref())?;
            let name =
                gl_clients::horizon_content::import_entry(&target, ContentKind::ShaderPack, &path)
                    .map_err(|e| e.to_string())?;
            Ok(outcome(
                "shaderPack",
                &name,
                format!("Added the shader pack {name}."),
            ))
        }
        _ => Ok(outcome(
            "unsupported",
            "",
            "This file is not a Horizon instance, modpack or pack.",
        )),
    }
}

/// Warns that a shared instance was made for another game version.
fn version_note(made_for: &str, plays: &str) -> String {
    if made_for.is_empty() || made_for == plays {
        String::new()
    } else {
        format!(" It was made for Minecraft {made_for}, but Horizon plays {plays}.")
    }
}

async fn import_mrpack(
    state: &AppState,
    game_base: &Path,
    store_file: &Path,
    path: &Path,
) -> Result<Value, String> {
    let plan = read_mrpack_plan(path).map_err(|e| format!("This .mrpack cannot be read: {e}"))?;
    if plan.loader.is_some() {
        return Ok(outcome(
            "javaModpack",
            &plan.name,
            "This is a Java modpack. Import it on the Modpacks page.",
        ));
    }
    let mut store = load_store(store_file)?;
    let record = add_instance(&mut store, &plan.name, "", "", |id| {
        instance_dir(game_base, id).exists()
    })?;
    let dir = instance_dir(game_base, &record.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let skipped = match fill_mrpack(state, &dir, path, &plan).await {
        Ok(skipped) => skipped,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
    };
    if let Err(e) = save_store(store_file, &store) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    let message = if skipped == 0 {
        format!("Created instance {} from the modpack.", record.name)
    } else {
        format!(
            "Created instance {}. {skipped} file(s) were skipped (not kept by an instance, not from Modrinth, or failed the checksum).",
            record.name
        )
    };
    let note = match active_game_version(state) {
        Ok(plays) => version_note(&plan.minecraft_version, &plays),
        Err(_) => String::new(),
    };
    Ok(outcome("instance", &record.name, message + &note))
}

/// Extracts the overrides of a shared `.mrpack` into `dir`, then downloads its
/// kept files from Modrinth, each checked against its SHA-512. Returns how
/// many files were skipped.
async fn fill_mrpack(
    state: &AppState,
    dir: &Path,
    path: &Path,
    plan: &ModpackPlan,
) -> Result<usize, String> {
    extract_mrpack_overrides(path, dir).map_err(|e| e.to_string())?;
    prune_unportable(dir, "").map_err(|e| e.to_string())?;
    let mut skipped = 0;
    for file in &plan.files {
        let rel = file.relative_path.replace('\\', "/");
        if !is_plain_relative(Path::new(&rel))
            || !is_portable(&rel, false, None)
            || file.sha512.trim().is_empty()
            || !file.url.starts_with(MODRINTH_CDN)
        {
            skipped += 1;
            continue;
        }
        match download_verified(&state.http, &file.url, &file.sha512).await {
            Ok(bytes) => {
                let target = dir.join(&rel);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
            }
            Err(_) => skipped += 1,
        }
    }
    Ok(skipped)
}

async fn download_verified(
    http: &reqwest::Client,
    url: &str,
    sha512: &str,
) -> Result<Vec<u8>, String> {
    let response = http
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    let digest = format!("{:x}", Sha512::digest(&bytes));
    if !digest.eq_ignore_ascii_case(sha512.trim()) {
        return Err("checksum mismatch".into());
    }
    Ok(bytes.to_vec())
}

fn import_zip(
    state: &AppState,
    game_base: &Path,
    store_file: &Path,
    path: &Path,
    instance: Option<&str>,
) -> Result<Value, String> {
    let listing = zip_listing(path)?;
    let has = |pred: &dyn Fn(&str) -> bool| listing.iter().any(|(rel, _)| pred(rel));
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    if has(&|rel| rel.starts_with("data/")) {
        return Ok(outcome(
            "dataPack",
            &file_name,
            "Data packs go into a world: open the world's Data packs row and add it there.",
        ));
    }
    if has(&|rel| rel == "pack.mcmeta") {
        let target = horizon_instance_game_dir(state, instance)?.join("resourcepacks");
        std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        let dest = target.join(&file_name);
        if dest.exists() {
            return Err(format!(
                "A resource pack named {file_name} is already there."
            ));
        }
        std::fs::copy(path, &dest).map_err(|e| e.to_string())?;
        return Ok(outcome(
            "resourcePack",
            &file_name,
            format!("Added the resource pack {file_name}."),
        ));
    }
    let is_game = listing
        .iter()
        .any(|(rel, is_dir)| is_portable(rel, *is_dir, None) && !*is_dir);
    if is_game {
        let mut store = load_store(store_file)?;
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let record = add_instance(&mut store, &stem, "", "", |id| {
            instance_dir(game_base, id).exists()
        })?;
        let dir = instance_dir(game_base, &record.id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        if let Err(e) = extract_portable(path, &dir) {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
        if let Err(e) = save_store(store_file, &store) {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
        return Ok(outcome(
            "instance",
            &record.name,
            format!("Created instance {} from the folder.", record.name),
        ));
    }
    Ok(outcome(
        "unsupported",
        &file_name,
        "This .zip is not a Horizon game folder or resource pack.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &str) -> String {
        v.to_string()
    }

    #[test]
    fn missing_store_has_default_only() {
        let dir = std::env::temp_dir().join(format!("glacier-inst-none-{}", now_ms()));
        let store = load_store(&dir.join(STORE_FILE)).unwrap();
        assert_eq!(store.instances.len(), 1);
        assert!(is_default(&store.instances[0].id));
        assert_eq!(store.instances[0].name, DEFAULT_INSTANCE_NAME);
    }

    #[test]
    fn store_round_trips_and_keeps_fields() {
        let dir = std::env::temp_dir().join(format!("glacier-inst-rt-{}", now_ms()));
        let path = dir.join(STORE_FILE);
        let mut store = load_store(&path).unwrap();
        let rec = add_instance(&mut store, "Survival  ", " Packs ", " block:grass ", |_| {
            false
        })
        .unwrap();
        assert_eq!(rec.name, "Survival");
        assert_eq!(rec.group, "Packs");
        assert_eq!(rec.icon, "block:grass");
        store.instances[1].play_seconds = 90;
        store.instances[1].last_played_ms = Some(5);
        save_store(&path, &store).unwrap();
        let back = load_store(&path).unwrap();
        assert_eq!(back, store);
        assert!(!path.with_extension("json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_store_is_an_error_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("glacier-inst-bad-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(STORE_FILE);
        std::fs::write(&path, "{ not json").unwrap();
        assert!(load_store(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_become_safe_unique_folders() {
        assert_eq!(folder_name_for("a/b:c*"), "a_b_c_");
        assert_eq!(folder_name_for("CON"), "_CON");
        assert_eq!(folder_name_for("..."), "instance");
        assert_eq!(folder_name_for("Pack. "), "Pack");
        assert_eq!(
            folder_name_for(&"x".repeat(100)).chars().count(),
            MAX_NAME_CHARS
        );

        let mut store = InstanceStore::default();
        let a = add_instance(&mut store, "Pack", "", "", |_| false).unwrap();
        let b = add_instance(&mut store, "pack", "", "", |_| false).unwrap();
        assert_eq!(a.id, "Pack");
        assert_eq!(b.id, "pack (2)");
        // The default id and the deleted-folder name are never handed out.
        let h = add_instance(&mut store, "horizon", "", "", |_| false).unwrap();
        assert_eq!(h.id, "horizon (2)");
        let d = add_instance(&mut store, "_deleted", "", "", |_| false).unwrap();
        assert_eq!(d.id, "_deleted (2)");
        // A folder that exists on disk but is not in the list is also taken.
        let t = add_instance(&mut store, "Taken", "", "", |id| id == "Taken").unwrap();
        assert_eq!(t.id, "Taken (2)");
    }

    #[test]
    fn add_rejects_empty_and_long_names() {
        let mut store = InstanceStore::default();
        assert!(add_instance(&mut store, "   ", "", "", |_| false).is_err());
        assert!(
            add_instance(&mut store, &"y".repeat(MAX_NAME_CHARS + 1), "", "", |_| {
                false
            })
            .is_err()
        );
        assert!(store.instances.is_empty());
    }

    #[test]
    fn default_instance_cannot_be_removed() {
        let mut store = load_store(Path::new("Z:/does/not/exist/instances.json")).unwrap();
        assert!(remove_instance(&mut store, DEFAULT_INSTANCE_ID).is_err());
        let rec = add_instance(&mut store, "Gone", "", "", |_| false).unwrap();
        assert_eq!(remove_instance(&mut store, &rec.id).unwrap(), rec);
        assert!(remove_instance(&mut store, &rec.id).is_err());
    }

    #[test]
    fn copies_leave_out_logs_sessions_and_data_collection() {
        assert!(!is_copyable("logs/latest.log", false));
        assert!(!is_copyable("crash-reports/a.txt", false));
        assert!(!is_copyable("screenshots/a.png", false));
        assert!(!is_copyable("backups/w.zip", false));
        assert!(!is_copyable("caches", true));
        assert!(!is_copyable("instances", true));
        assert!(!is_copyable("instances/other/options.txt", false));
        assert!(!is_copyable("accounts.json", false));
        assert!(!is_copyable("config/session-state.json", false));
        assert!(!is_copyable("horizon-telemetry-consent.txt", false));
        assert!(is_copyable("options.txt", false));
        assert!(is_copyable("saves/World/level.dat", false));
        assert!(is_copyable("saves/World/playerdata/x.dat", false));
    }

    #[test]
    fn a_pack_for_another_game_version_is_pointed_out() {
        assert_eq!(version_note("26.3", "26.3"), "");
        assert_eq!(version_note("", "26.3"), "");
        assert!(version_note("26.3", "26.4.1").contains("made for Minecraft 26.3"));
    }

    #[test]
    fn export_keeps_settings_packs_mods_config_and_chosen_worlds_only() {
        let worlds = [s("Chosen")];
        let keep = |rel: &str, is_dir: bool| is_portable(rel, is_dir, Some(&worlds));
        assert!(keep("options.txt", false));
        assert!(keep("servers.dat", false));
        assert!(keep("horizon-graphics.txt", false));
        assert!(keep("resourcepacks", true));
        assert!(keep("resourcepacks/pack.zip", false));
        assert!(keep("shaderpacks/s.hshader", false));
        assert!(keep("horizon-mods/a.hmod", false));
        assert!(keep("config/a.toml", false));
        assert!(keep("saves/Chosen", true));
        assert!(keep("saves/Chosen/level.dat", false));
        assert!(keep("saves/Chosen/region/r.0.0.mca", false));

        assert!(!keep("notes.txt", false));
        assert!(!keep("logs", true));
        assert!(!keep("logs/latest.log", false));
        assert!(!keep("screenshots/a.png", false));
        assert!(!keep("backups", true));
        assert!(!keep("instances", true));
        assert!(!keep("saves/Other/level.dat", false));
        assert!(!keep("saves/Chosen/playerdata/u.dat", false));
        assert!(!keep("saves/Chosen/stats/u.json", false));
        assert!(!keep("saves/Chosen/advancements/u.json", false));
        assert!(!keep("config/accounts.json", false));
        assert!(!keep("options.txt/extra", false));
    }

    #[test]
    fn export_walks_only_portable_files_of_a_game_folder() {
        let base = std::env::temp_dir().join(format!("glacier-inst-exp-{}", now_ms()));
        let write = |rel: &str| {
            let p = base.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        };
        for rel in [
            "options.txt",
            "horizon-graphics.txt",
            "notes.txt",
            "resourcepacks/a.zip",
            "config/c.toml",
            "logs/latest.log",
            "screenshots/s.png",
            "saves/Chosen/level.dat",
            "saves/Chosen/playerdata/u.dat",
            "saves/Other/level.dat",
            "instances/Copy/options.txt",
        ] {
            write(rel);
        }
        let entries = export_entries(&base, &[s("Chosen")]).unwrap();
        let mut rels: Vec<String> = entries.into_iter().map(|(_, rel)| rel).collect();
        rels.sort();
        assert_eq!(
            rels,
            vec![
                "config/c.toml".to_string(),
                "horizon-graphics.txt".to_string(),
                "options.txt".to_string(),
                "resourcepacks/a.zip".to_string(),
                "saves/Chosen/level.dat".to_string(),
            ]
        );
        assert!(export_entries(&base, &[s("Missing")]).is_err());
        assert!(export_entries(&base, &[s("../up")]).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn folder_of_default_is_the_game_folder() {
        let store = InstanceStore::default();
        let base = Path::new("C:/game");
        assert_eq!(folder_of(&store, base, "horizon").unwrap(), base);
        assert_eq!(folder_of(&store, base, "").unwrap(), base);
        assert!(folder_of(&store, base, "nope").is_err());
    }
}
