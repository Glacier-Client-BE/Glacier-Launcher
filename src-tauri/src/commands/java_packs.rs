//! New in Phase 3: Java resourcepacks/shaderpacks management (`gl_java::packs`),
//! plus the unified mod search/dependency-resolve/install commands
//! (`gl_modpack::{unified,dependencies}`) and CurseForge mod install. Kept out
//! of `java_mods.rs` to reduce merge conflicts with concurrent phase work on
//! that file.

use std::path::{Path, PathBuf};

use gl_download::DownloadRequest;
use gl_java::packs::{self, PackKind};
use gl_java::worlds::JavaInstanceFile;
use gl_java::{mod_analyzer, mod_provenance, ModProvenance, ModSource};
use gl_modpack::modrinth::PackVersion;
use gl_modpack::{
    dependencies, unified, CurseForgeClient, InstallPlan, ModrinthClient, PlannedFile, Provider,
    UnifiedMod,
};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, State};

use crate::state::AppState;

fn instance_mc_dir(state: &State<'_, AppState>, instance_id: &str) -> Result<PathBuf, String> {
    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?;
    Ok(svc.path_for_instance(instance_id, ""))
}

fn instance_mods_dir(state: &State<'_, AppState>, instance_id: &str) -> Result<PathBuf, String> {
    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?;
    Ok(svc.path_for_instance(instance_id, "mods"))
}

// ── Schematics ──────────────────────────────────────────────────────────────

/// Files in the instance's `schematics` folder (Litematica and similar). A
/// missing folder is an empty list. `modified_at` is left empty because the
/// panel only counts these files.
#[tauri::command]
pub async fn list_java_schematics(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Vec<JavaInstanceFile>, String> {
    let dir = instance_mc_dir(&state, &instance_id)?.join("schematics");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        out.push(JavaInstanceFile {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: path.to_string_lossy().into_owned(),
            kind: "schematic".to_string(),
            size_bytes,
            modified_at: String::new(),
            is_disabled: false,
        });
    }
    Ok(out)
}

// ── Resource packs / shader packs ───────────────────────────────────────────

#[tauri::command]
pub async fn list_java_resourcepacks(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Vec<JavaInstanceFile>, String> {
    let dir = instance_mc_dir(&state, &instance_id)?;
    packs::list_packs(&dir, PackKind::ResourcePack).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn import_java_resourcepack(
    state: State<'_, AppState>,
    instance_id: String,
    source_path: String,
) -> Result<String, String> {
    let dir = instance_mc_dir(&state, &instance_id)?;
    let dest = packs::import_pack(&dir, PackKind::ResourcePack, &PathBuf::from(source_path))
        .map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn delete_java_resourcepack(path: String) -> Result<(), String> {
    packs::delete_pack(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_java_shaderpacks(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Vec<JavaInstanceFile>, String> {
    let dir = instance_mc_dir(&state, &instance_id)?;
    packs::list_packs(&dir, PackKind::ShaderPack).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn import_java_shaderpack(
    state: State<'_, AppState>,
    instance_id: String,
    source_path: String,
) -> Result<String, String> {
    let dir = instance_mc_dir(&state, &instance_id)?;
    let dest = packs::import_pack(&dir, PackKind::ShaderPack, &PathBuf::from(source_path))
        .map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn delete_java_shaderpack(path: String) -> Result<(), String> {
    packs::delete_pack(&PathBuf::from(path)).map_err(|e| e.to_string())
}

// ── Unified mod search ──────────────────────────────────────────────────────

/// Searches either provider for mods. `curseforge_api_key` may be empty when
/// `provider` is "modrinth"; passing it empty for "curseforge" fails with a
/// clear "API key not set" error rather than a confusing HTTP failure.
/// With `instance_id`, CurseForge lists only mods that instance can load.
#[tauri::command]
pub async fn search_mods(
    state: State<'_, AppState>,
    provider: String,
    query: String,
    curseforge_api_key: Option<String>,
    offset: u32,
    instance_id: Option<String>,
) -> Result<Vec<UnifiedMod>, String> {
    let target = instance_id
        .map(|id| super::java_mods::mod_target(&state, &id))
        .transpose()?;
    let provider = match provider.as_str() {
        "modrinth" => Provider::Modrinth,
        "curseforge" => Provider::CurseForge,
        other => return Err(format!("unknown provider: {other}")),
    };
    let modrinth = ModrinthClient::new(state.http.clone());
    let cf = curseforge_api_key
        .filter(|k| !k.trim().is_empty())
        .map(|k| CurseForgeClient::new(state.http.clone(), k));

    unified::search_mods(
        &modrinth,
        cf.as_ref(),
        provider,
        &query,
        20,
        offset,
        target.as_ref(),
    )
    .await
    .map_err(|e| e.to_string())
}

// ── Dependency resolution + install ─────────────────────────────────────────

/// Resolves a Modrinth project's transitive required-dependency plan. Does
/// NOT install anything — the frontend shows this plan in a confirm modal
/// first, then calls `install_resolved_mods`.
#[tauri::command]
pub async fn resolve_mod_dependencies(
    state: State<'_, AppState>,
    provider: String,
    instance_id: String,
    project_id: String,
    version_id: Option<String>,
) -> Result<InstallPlan, String> {
    match provider.as_str() {
        "modrinth" => {
            let client = ModrinthClient::new(state.http.clone());
            let target = super::java_mods::mod_target(&state, &instance_id)?;
            dependencies::resolve_modrinth_plan(
                &client,
                &project_id,
                version_id.as_deref(),
                &target,
            )
            .await
            .map_err(|e| e.to_string())
        }
        "curseforge" => Err(
            "Dependency resolution for CurseForge mods is not available (no public dependency \
             metadata endpoint); install directly with install_curseforge_mod instead."
                .to_string(),
        ),
        other => Err(format!("unknown provider: {other}")),
    }
}

/// Downloads every file in a previously-resolved plan into an instance's
/// `mods/` folder via the shared `DownloadQueue` (same progress-event path as
/// every other download in the app), recording provenance for each.
#[tauri::command]
pub async fn install_resolved_mods(
    state: State<'_, AppState>,
    instance_id: String,
    plan: InstallPlan,
) -> Result<Vec<String>, String> {
    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    std::fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;

    let mut installed = Vec::new();
    for file in &plan.files {
        install_planned_file(&state, &mods_dir, file).await?;
        installed.push(file.filename.clone());
    }
    Ok(installed)
}

async fn install_planned_file(
    state: &State<'_, AppState>,
    mods_dir: &std::path::Path,
    file: &PlannedFile,
) -> Result<(), String> {
    let dest = mods_dir.join(super::safe_file_name(&file.filename)?);
    let req = DownloadRequest::new(file.file_url.clone(), dest).with_label(file.filename.clone());
    state
        .downloads
        .submit(req)
        .join()
        .await
        .map_err(|e| e.to_string())?;

    let source = match file.provider {
        Provider::Modrinth => ModSource::Modrinth,
        Provider::CurseForge => ModSource::CurseForge,
    };
    mod_provenance::record(
        mods_dir,
        ModProvenance {
            filename: file.filename.clone(),
            source,
            project_id: file.project_id.clone(),
            version_id: file.version_id.clone(),
            sha1: file.sha1.clone(),
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Installs a single CurseForge mod file directly (no dependency walk — see
/// `resolve_mod_dependencies`'s documented gap for CurseForge).
#[tauri::command]
pub async fn install_curseforge_mod(
    state: State<'_, AppState>,
    instance_id: String,
    curseforge_api_key: String,
    mod_id: i32,
    file_id: i32,
) -> Result<String, String> {
    let client = CurseForgeClient::new(state.http.clone(), curseforge_api_key);
    let plan = dependencies::resolve_curseforge_plan(&client, mod_id, file_id)
        .await
        .map_err(|e| e.to_string())?;
    let Some(file) = plan.files.first() else {
        return Err(plan
            .conflicts
            .into_iter()
            .next()
            .unwrap_or_else(|| "CurseForge file could not be resolved.".to_string()));
    };
    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    std::fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    install_planned_file(&state, &mods_dir, file).await?;
    Ok(file.filename.clone())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModVersionsResult {
    pub versions: Vec<gl_modpack::UnifiedVersion>,
}

/// Fetches downloadable versions/files for a single unified mod (used by the
/// UI to populate a version picker before resolving dependencies).
#[tauri::command]
pub async fn get_mod_versions(
    state: State<'_, AppState>,
    provider: String,
    project_id: String,
    curseforge_api_key: Option<String>,
    // Lists only what this instance can load.
    instance_id: String,
) -> Result<ModVersionsResult, String> {
    let target = super::java_mods::mod_target(&state, &instance_id)?;
    let provider = match provider.as_str() {
        "modrinth" => Provider::Modrinth,
        "curseforge" => Provider::CurseForge,
        other => return Err(format!("unknown provider: {other}")),
    };
    let modrinth = ModrinthClient::new(state.http.clone());
    let cf = curseforge_api_key
        .filter(|k| !k.trim().is_empty())
        .map(|k| CurseForgeClient::new(state.http.clone(), k));

    let versions =
        unified::fetch_versions(&modrinth, cf.as_ref(), provider, &project_id, Some(&target))
            .await
            .map_err(|e| e.to_string())?;
    if versions.is_empty() {
        return Err(format!("There is no version for {target}."));
    }
    Ok(ModVersionsResult { versions })
}

// ── Resource packs, shaders and datapacks from Modrinth ─────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContentKind {
    ResourcePack,
    Shader,
    Datapack,
}

impl ContentKind {
    fn parse(kind: &str) -> Result<Self, String> {
        match kind {
            "resourcepack" => Ok(Self::ResourcePack),
            "shader" => Ok(Self::Shader),
            "datapack" => Ok(Self::Datapack),
            other => Err(format!("Couldn't install: unknown content type {other:?}.")),
        }
    }

    /// Modrinth's "loaders" for this kind. A datapack project often ships mod
    /// jars too, which must not be picked.
    fn loaders(self) -> &'static [&'static str] {
        match self {
            Self::ResourcePack => &["minecraft"],
            Self::Shader => &["iris", "optifine", "canvas", "vanilla"],
            Self::Datapack => &["datapack"],
        }
    }
}

fn has_loader(version: &PackVersion, loaders: &[&str]) -> bool {
    version
        .loaders
        .iter()
        .any(|l| loaders.contains(&l.as_str()))
}

/// Shaders for Iris or OptiFine go in `shaderpacks`; core shaders are
/// resource packs.
fn is_shader_pack(version: &PackVersion) -> bool {
    has_loader(version, &["iris", "optifine"])
}

/// The releases the usable versions support, newest first, for an error message.
fn supported_releases(versions: &[&PackVersion]) -> String {
    let mut seen: Vec<&str> = Vec::new();
    for version in versions {
        for game in version.game_versions.iter().rev() {
            let release = game.chars().all(|c| c.is_ascii_digit() || c == '.');
            if release && !seen.contains(&game.as_str()) {
                seen.push(game);
            }
        }
    }
    if seen.is_empty() {
        return "only snapshots".to_string();
    }
    let more = if seen.len() > 8 {
        " and older ones"
    } else {
        ""
    };
    seen.truncate(8);
    format!("{}{more}", seen.join(", "))
}

/// The version to install: the chosen one, or the newest that lists the
/// instance's Minecraft version. Only a resource pack may be chosen although it
/// doesn't list it, since those often still work.
fn choose_version<'a>(
    kind: ContentKind,
    versions: &'a [PackVersion],
    game: Option<&str>,
    chosen: Option<&str>,
) -> Result<&'a PackVersion, String> {
    let usable: Vec<&PackVersion> = versions
        .iter()
        .filter(|v| has_loader(v, kind.loaders()))
        .collect();
    if usable.is_empty() {
        return Err("Couldn't install: this project has no file of this type.".to_string());
    }
    let fits =
        |v: &PackVersion| game.is_some_and(|g| v.game_versions.iter().any(|listed| listed == g));
    let no_fit = || match game {
        Some(game) => format!(
            "No version for Minecraft {game}. It supports {}.",
            supported_releases(&usable)
        ),
        None => "Choose a Minecraft version for this instance first.".to_string(),
    };
    if let Some(id) = chosen {
        let version = usable
            .iter()
            .copied()
            .find(|v| v.id == id)
            .ok_or("Couldn't install: that version is no longer available.")?;
        if kind != ContentKind::ResourcePack && !fits(version) {
            return Err(no_fit());
        }
        return Ok(version);
    }
    let mut fitting = usable.iter().copied().filter(|v| fits(v));
    let newest = fitting.clone().next();
    let preferred = if kind == ContentKind::Shader {
        fitting.find(|v| is_shader_pack(v))
    } else {
        None
    };
    preferred.or(newest).ok_or_else(no_fit)
}

/// Where this launcher remembers what it installed, inside the instance folder
/// so nothing extra lands in a world.
const INSTALLED_FILE: &str = "installed-packs.json";
static INSTALLED_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstalledPack {
    pub project_id: String,
    /// Relative to the instance: "resourcepacks", "shaderpacks" or
    /// "saves/<world>/datapacks".
    pub folder: String,
    pub file_name: String,
}

fn load_installed(instance: &Path) -> Vec<InstalledPack> {
    gl_persistence::load::<Vec<InstalledPack>>(&instance.join(INSTALLED_FILE))
        .ok()
        .flatten()
        .map(|envelope| envelope.data)
        .unwrap_or_default()
}

/// The records whose file is still there.
fn installed_packs(instance: &Path) -> Vec<InstalledPack> {
    load_installed(instance)
        .into_iter()
        .filter(|p| instance.join(&p.folder).join(&p.file_name).is_file())
        .collect()
}

/// Remembers an install. An older file of the same project in the same folder
/// goes to the Recycle Bin, so the game doesn't get both. Returns whether one did.
fn record_install(instance: &Path, new: InstalledPack) -> Result<bool, String> {
    let _guard = INSTALLED_LOCK
        .lock()
        .map_err(|_| "installed packs lock poisoned".to_string())?;
    let mut records = load_installed(instance);
    let mut replaced = false;
    for old in &records {
        if old.project_id != new.project_id
            || old.folder != new.folder
            || old.file_name.eq_ignore_ascii_case(&new.file_name)
            || super::safe_file_name(&old.file_name).is_err()
        {
            continue;
        }
        let path = instance.join(&old.folder).join(&old.file_name);
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
            gl_persistence::recycle(&path)
                .map_err(|e| format!("Couldn't remove the old version: {e}"))?;
            replaced = true;
        }
    }
    records.retain(|old| {
        old.folder != new.folder
            || (old.project_id != new.project_id && old.file_name != new.file_name)
    });
    records.push(new);
    gl_persistence::save(&instance.join(INSTALLED_FILE), 1, &records)
        .map_err(|e| format!("Couldn't remember the install: {e}"))?;
    Ok(replaced)
}

/// A world folder that really is inside `saves`, not a link to somewhere else.
fn world_dir(instance: &Path, world: &str) -> Result<PathBuf, String> {
    let saves = instance.join("saves");
    let path = saves.join(super::safe_file_name(world)?);
    let real =
        std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir() && !gl_persistence::is_link(&m));
    if !real {
        return Err(format!("Couldn't find the world {world:?}."));
    }
    super::ensure_direct_child(&saves, &path)?;
    Ok(path)
}

/// `path_for_instance` falls back to another instance for an unknown id, so
/// check the id first.
fn existing_instance_dir(
    state: &State<'_, AppState>,
    instance_id: &str,
) -> Result<PathBuf, String> {
    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?;
    if svc.get(instance_id).is_none() {
        return Err("Couldn't find that instance.".to_string());
    }
    Ok(svc.path_for_instance(instance_id, ""))
}

fn check_project_id(project_id: &str) -> Result<(), String> {
    let ok = !project_id.is_empty()
        && project_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    ok.then_some(())
        .ok_or_else(|| "Couldn't install: that project id isn't valid.".to_string())
}

fn has_shader_mod(mods_dir: &Path) -> bool {
    mod_analyzer::analyze_dir(mods_dir)
        .mods
        .iter()
        .filter(|m| !m.disabled)
        .any(|m| {
            ["iris", "oculus", "optifine"].iter().any(|id| {
                m.mod_id.eq_ignore_ascii_case(id)
                    || m.provides.iter().any(|p| p.eq_ignore_ascii_case(id))
            }) || m.file_name.to_ascii_lowercase().starts_with("optifine")
        })
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallPackResult {
    pub file_name: String,
    pub replaced: bool,
    pub note: Option<String>,
}

/// Tells the window which entry in the downloads list is this install.
#[derive(Clone, Serialize)]
struct PackDownload {
    project_id: String,
    file_name: String,
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn install_java_pack(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    instance_id: String,
    project_id: String,
    kind: String,
    version_id: Option<String>,
    world: Option<String>,
) -> Result<InstallPackResult, String> {
    let kind = ContentKind::parse(&kind)?;
    check_project_id(&project_id)?;
    let instance = existing_instance_dir(&state, &instance_id)?;
    // Checked before anything is downloaded.
    let world = match (kind, world) {
        (ContentKind::Datapack, Some(world)) => {
            world_dir(&instance, &world)?;
            Some(world)
        }
        (ContentKind::Datapack, None) => return Err("Choose a world first.".to_string()),
        _ => None,
    };
    let versions = ModrinthClient::new(state.http.clone())
        .pack_versions(&project_id)
        .await
        .map_err(|e| format!("Couldn't get the versions: {e}"))?;
    let game = super::java_mods::game_version(&state, &instance_id);
    let version = choose_version(kind, &versions, game.as_deref(), version_id.as_deref())?;
    let file_name = super::safe_file_name(&version.file_name)?.to_string();
    if !file_name.to_ascii_lowercase().ends_with(".zip") {
        return Err(format!("Couldn't install: {file_name} isn't a zip file."));
    }

    let folder = match world {
        Some(world) => format!("saves/{world}/datapacks"),
        None if kind == ContentKind::ResourcePack || !is_shader_pack(version) => {
            "resourcepacks".to_string()
        }
        None => "shaderpacks".to_string(),
    };
    let dir = instance.join(&folder);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create the folder: {e}"))?;
    let dest = dir.join(&file_name);
    if dest.is_dir() {
        return Err(format!(
            "Couldn't install: a folder called {file_name} is in the way."
        ));
    }

    let existed = dest.exists();
    let same = existed
        && !version.sha1.is_empty()
        && gl_modpack::sha1_hex_file(&dest)
            .is_ok_and(|hash| hash.eq_ignore_ascii_case(&version.sha1));
    if !same {
        // A file already there is only given up once the new one has arrived.
        let target = if existed {
            dir.join(format!("{file_name}.new"))
        } else {
            dest.clone()
        };
        let _ = app.emit(
            "java-pack-download",
            PackDownload {
                project_id: project_id.clone(),
                file_name: file_name.clone(),
            },
        );
        let req = DownloadRequest::new(version.url.clone(), target.clone())
            .with_label(file_name.clone())
            .with_published_hashes(&version.sha512, &version.sha1);
        state
            .downloads
            .submit(req)
            .join()
            .await
            .map_err(|e| format!("Couldn't download {file_name}: {e}"))?;
        if existed {
            gl_persistence::recycle(&dest)
                .map_err(|e| format!("Couldn't replace {file_name}: {e}"))?;
            std::fs::rename(&target, &dest)
                .map_err(|e| format!("Couldn't replace {file_name}: {e}"))?;
        }
    }

    let removed_old = record_install(
        &instance,
        InstalledPack {
            project_id,
            folder: folder.clone(),
            file_name: file_name.clone(),
        },
    )?;

    let note = if kind != ContentKind::Shader {
        None
    } else if folder == "shaderpacks" {
        let mods_dir = instance.join("mods");
        let found = tauri::async_runtime::spawn_blocking(move || has_shader_mod(&mods_dir))
            .await
            .map_err(|e| e.to_string())?;
        (!found).then(|| "Shaders need Iris, which this instance doesn't have.".to_string())
    } else if has_loader(version, &["canvas"]) {
        Some("This shader needs the Canvas mod. Turn it on under Resource Packs.".to_string())
    } else {
        Some("This shader is a resource pack. Turn it on under Resource Packs.".to_string())
    };

    Ok(InstallPackResult {
        file_name,
        replaced: (existed && !same) || removed_old,
        note,
    })
}

/// The newest version of this type whatever Minecraft it lists, for "Install
/// anyway".
#[tauri::command]
pub async fn latest_java_pack_version(
    state: State<'_, AppState>,
    project_id: String,
    kind: String,
) -> Result<String, String> {
    let kind = ContentKind::parse(&kind)?;
    check_project_id(&project_id)?;
    ModrinthClient::new(state.http.clone())
        .pack_versions(&project_id)
        .await
        .map_err(|e| format!("Couldn't get the versions: {e}"))?
        .into_iter()
        .find(|v| has_loader(v, kind.loaders()))
        .map(|v| v.id)
        .ok_or_else(|| "Couldn't install: this project has no file of this type.".to_string())
}

/// What this launcher installed into an instance and is still there.
#[tauri::command]
pub async fn list_installed_java_packs(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Vec<InstalledPack>, String> {
    Ok(installed_packs(&existing_instance_dir(
        &state,
        &instance_id,
    )?))
}

/// World folder names of one instance. `list_java_worlds` only knows the
/// active instance.
#[tauri::command]
pub async fn list_java_pack_worlds(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Vec<String>, String> {
    let instance = existing_instance_dir(&state, &instance_id)?;
    let Ok(entries) = std::fs::read_dir(instance.join("saves")) else {
        return Ok(Vec::new());
    };
    let mut worlds: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| world_dir(&instance, name).is_ok())
        .collect();
    worlds.sort_by_key(|name| name.to_lowercase());
    Ok(worlds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(id: &str, games: &[&str], loaders: &[&str]) -> PackVersion {
        PackVersion {
            id: id.to_string(),
            game_versions: games.iter().map(|g| g.to_string()).collect(),
            loaders: loaders.iter().map(|l| l.to_string()).collect(),
            ..Default::default()
        }
    }

    fn picked(
        kind: ContentKind,
        versions: &[PackVersion],
        game: &str,
        chosen: Option<&str>,
    ) -> Result<String, String> {
        choose_version(kind, versions, Some(game), chosen).map(|v| v.id.clone())
    }

    #[test]
    fn picks_the_newest_version_that_fits() {
        let versions = [
            version("new", &["26.4"], &["minecraft"]),
            version("fit", &["1.21", "1.21.1"], &["minecraft"]),
            version("older", &["1.21.1"], &["minecraft"]),
        ];
        let kind = ContentKind::ResourcePack;
        assert_eq!(picked(kind, &versions, "1.21.1", None).unwrap(), "fit");
    }

    #[test]
    fn nothing_fits_names_the_supported_releases() {
        let versions = [
            version("b", &["26.4-rc-1", "26.4"], &["minecraft"]),
            version("a", &["1.20", "1.20.1"], &["minecraft"]),
        ];
        let err = picked(ContentKind::ResourcePack, &versions, "1.21.1", None).unwrap_err();
        assert_eq!(
            err,
            "No version for Minecraft 1.21.1. It supports 26.4, 1.20.1, 1.20."
        );
    }

    #[test]
    fn a_chosen_version_is_used_and_only_resource_packs_may_not_fit() {
        let packs = [
            version("new", &["26.4"], &["minecraft"]),
            version("fit", &["1.21.1"], &["minecraft"]),
        ];
        let kind = ContentKind::ResourcePack;
        assert_eq!(picked(kind, &packs, "1.21.1", Some("new")).unwrap(), "new");
        assert!(picked(kind, &packs, "1.21.1", Some("gone")).is_err());
        let data = [version("new", &["26.4"], &["datapack"])];
        assert!(picked(ContentKind::Datapack, &data, "1.21.1", Some("new")).is_err());
    }

    #[test]
    fn datapacks_skip_the_mod_jars() {
        let versions = [
            version("jar", &["1.21.1"], &["neoforge"]),
            version("zip", &["1.21.1"], &["datapack"]),
        ];
        let kind = ContentKind::Datapack;
        assert_eq!(picked(kind, &versions, "1.21.1", None).unwrap(), "zip");
        assert!(picked(kind, &versions[..1], "1.21.1", None).is_err());
    }

    #[test]
    fn shaders_prefer_iris_or_optifine_over_core_shaders() {
        let versions = [
            version("core", &["1.21.1"], &["vanilla"]),
            version("iris", &["1.21.1"], &["iris", "optifine"]),
        ];
        let kind = ContentKind::Shader;
        assert_eq!(picked(kind, &versions, "1.21.1", None).unwrap(), "iris");
        assert_eq!(
            picked(kind, &versions[..1], "1.21.1", None).unwrap(),
            "core"
        );
        assert!(!is_shader_pack(&versions[0]));
        assert!(is_shader_pack(&versions[1]));
    }

    fn record(file_name: &str, folder: &str) -> InstalledPack {
        InstalledPack {
            project_id: "p".to_string(),
            folder: folder.to_string(),
            file_name: file_name.to_string(),
        }
    }

    #[test]
    fn a_newer_file_replaces_the_old_one_of_the_same_project_and_folder() {
        let dir = tempfile::tempdir().unwrap();
        let packs = dir.path().join("resourcepacks");
        std::fs::create_dir_all(&packs).unwrap();
        for name in ["old.zip", "new.zip", "mine.zip"] {
            std::fs::write(packs.join(name), name).unwrap();
        }
        assert!(!record_install(dir.path(), record("old.zip", "resourcepacks")).unwrap());
        assert!(record_install(dir.path(), record("new.zip", "resourcepacks")).unwrap());
        assert!(!packs.join("old.zip").exists());
        assert!(packs.join("new.zip").exists() && packs.join("mine.zip").exists());
        assert_eq!(
            installed_packs(dir.path()),
            vec![record("new.zip", "resourcepacks")]
        );
        std::fs::remove_file(packs.join("new.zip")).unwrap();
        assert!(installed_packs(dir.path()).is_empty());
    }

    #[test]
    fn a_world_must_be_a_folder_inside_saves() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("saves").join("World")).unwrap();
        assert!(world_dir(dir.path(), "World").is_ok());
        for bad in ["..", "Missing", "World/..", ""] {
            assert!(world_dir(dir.path(), bad).is_err(), "{bad:?}");
        }
    }
}
