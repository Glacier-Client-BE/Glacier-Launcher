//! Java Edition mod-loader install + installed-mod-jar management. Ports the
//! UI-facing surface of `Services/JavaModLoaderService.cs` and
//! `Services/JavaModAnalyzer.cs`.
//!
//! Also carries several "Mods & content" additions that reuse this same
//! mods-dir plumbing: the Modrinth browse/install commands (feature 12
//! dependency warnings), the update checker (feature 11 + changelog viewer,
//! feature 16), disable-all/bisect mode (feature 14), instance diffing
//! (feature 13), and local-jar drag/drop install (feature 19).

use gl_download::DownloadRequest;
use gl_java::mod_analyzer::{self, ModInfo, ModReport};
use gl_java::mod_loader;
use gl_java::{mod_provenance, ModProvenance, ModSource};
use gl_modpack::models::MrVersion;
use gl_modpack::ModrinthClient;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::State;

use crate::state::AppState;

fn instance_mods_dir(state: &State<'_, AppState>, instance_id: &str) -> Result<PathBuf, String> {
    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?;
    Ok(svc.path_for_instance(instance_id, "mods"))
}

fn instance_versions_dir(state: &State<'_, AppState>) -> Result<PathBuf, String> {
    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?;
    Ok(svc.root_dir().join("versions"))
}

fn java_root_dir(state: &State<'_, AppState>) -> Result<PathBuf, String> {
    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?;
    Ok(svc.root_dir().to_path_buf())
}

fn instance_dir(state: &State<'_, AppState>, instance_id: &str) -> Result<PathBuf, String> {
    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?;
    Ok(svc.path_for_instance(instance_id, ""))
}

/// The version `instance_id` launches, and the Minecraft version behind it
/// (empty when that can't be told).
fn launched_version(
    state: &AppState,
    instance_id: &str,
) -> Result<(gl_java::JavaInstance, String, String), String> {
    let (instance, root) = {
        let svc = state
            .java_instances
            .lock()
            .map_err(|_| "java instance service lock poisoned".to_string())?;
        let instance = svc
            .instances()
            .iter()
            .find(|i| i.id == instance_id)
            .cloned()
            .ok_or("This instance no longer exists.")?;
        (instance, svc.root_dir().to_path_buf())
    };
    let default = gl_settings::load()
        .map(|s| s.java_active_version)
        .unwrap_or_default();
    let version = [
        instance.loader_profile_id.clone().unwrap_or_default(),
        instance.version_id.clone(),
        default,
    ]
    .into_iter()
    .map(|v| v.trim().to_string())
    .find(|v| !v.is_empty())
    .unwrap_or_default();
    let game = gl_java::launcher::read_version_profile(&version, &root)
        .map(|p| p.jar_version_id)
        .unwrap_or_else(|_| game_in_version_id(&version));
    Ok((instance, version, game))
}

/// The Minecraft version `instance_id` runs.
pub(super) fn game_version(state: &AppState, instance_id: &str) -> Option<String> {
    let (_, _, game) = launched_version(state, instance_id).ok()?;
    (!game.is_empty()).then_some(game)
}

/// The Minecraft version and loader `instance_id` runs, read from the version
/// it launches. An error for an instance without a loader: mods can't load there.
pub(super) fn mod_target(
    state: &AppState,
    instance_id: &str,
) -> Result<gl_modpack::ModTarget, String> {
    let (instance, version, game) = launched_version(state, instance_id)?;
    let loader = instance
        .loader
        .filter(|l| *l != gl_java::models::ModLoaderKind::Vanilla)
        .map(|l| l.as_str().to_lowercase())
        .or_else(|| loader_in_version_id(&version).map(str::to_string))
        .ok_or(
            "This instance has no mod loader, so mods can't load. Choose one under Loaders first.",
        )?;
    if game.is_empty() {
        return Err("Choose a Minecraft version for this instance first.".into());
    }
    Ok(gl_modpack::ModTarget { game, loader })
}

fn loader_in_version_id(id: &str) -> Option<&'static str> {
    // "neoforge" contains "forge", so it has to come first.
    ["fabric", "quilt", "neoforge", "forge"]
        .into_iter()
        .find(|l| id.to_lowercase().contains(l))
}

/// For a version whose files aren't there yet: "fabric-loader-0.19.3-1.21.11"
/// is 1.21.11, "1.20.1-forge-47.2.0" is 1.20.1.
fn game_in_version_id(id: &str) -> String {
    if id.contains("-loader-") {
        return id.splitn(4, '-').nth(3).unwrap_or_default().to_string();
    }
    if id.starts_with("neoforge-") {
        return String::new();
    }
    id.split("-forge").next().unwrap_or(id).to_string()
}

fn runtimes_root(_state: &State<'_, AppState>) -> Result<PathBuf, String> {
    Ok(super::runtimes_dir())
}

#[tauri::command]
pub async fn list_java_mods(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<ModReport, String> {
    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    let mut report = mod_analyzer::analyze_dir(&mods_dir);
    if let Some(game) = game_version(&state, &instance_id) {
        mod_analyzer::mark_misfits(&mut report, &game);
    }
    Ok(report)
}

#[tauri::command]
pub async fn set_java_mod_enabled(
    state: State<'_, AppState>,
    instance_id: String,
    file_name: String,
    enabled: bool,
) -> Result<String, String> {
    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    mod_analyzer::set_mod_enabled(&mods_dir, &file_name, enabled).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_java_mod(
    state: State<'_, AppState>,
    instance_id: String,
    file_name: String,
) -> Result<(), String> {
    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    mod_analyzer::delete_mod(&mods_dir, &file_name).map_err(|e| e.to_string())?;
    let _ = mod_provenance::remove(&mods_dir, &file_name);
    Ok(())
}

#[tauri::command]
pub async fn open_java_mods_folder(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<(), String> {
    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    std::fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer")
        .arg(&mods_dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_fabric_loader(
    state: State<'_, AppState>,
    minecraft_version: String,
    loader_version: Option<String>,
) -> Result<String, String> {
    let versions_dir = instance_versions_dir(&state)?;
    let client = state.http.clone();
    mod_loader::install_fabric(
        &client,
        &versions_dir,
        &minecraft_version,
        loader_version.as_deref(),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_quilt_loader(
    state: State<'_, AppState>,
    minecraft_version: String,
    loader_version: Option<String>,
) -> Result<String, String> {
    let versions_dir = instance_versions_dir(&state)?;
    let client = state.http.clone();
    mod_loader::install_quilt(
        &client,
        &versions_dir,
        &minecraft_version,
        loader_version.as_deref(),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn download_forge_installer(
    state: State<'_, AppState>,
    minecraft_version: String,
    forge_version: Option<String>,
    instance_id: Option<String>,
) -> Result<String, String> {
    let root_dir = java_root_dir(&state)?;
    let client = state.http.clone();
    let path = mod_loader::download_forge_installer(
        &client,
        &root_dir,
        &minecraft_version,
        forge_version.as_deref(),
    )
    .await
    .map_err(|e| e.to_string())?;

    if let Some(instance_id) = instance_id {
        let target_dir = instance_dir(&state, &instance_id)?;
        let runtimes_root = runtimes_root(&state)?;
        mod_loader::run_loader_installer(&path, &target_dir, &runtimes_root)
            .await
            .map_err(|e| e.to_string())?;
    }

    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn download_neoforge_installer(
    state: State<'_, AppState>,
    minecraft_version: String,
    instance_id: Option<String>,
) -> Result<String, String> {
    let root_dir = java_root_dir(&state)?;
    let client = state.http.clone();
    let path = mod_loader::download_neoforge_installer(&client, &root_dir, &minecraft_version)
        .await
        .map_err(|e| e.to_string())?;

    if let Some(instance_id) = instance_id {
        let target_dir = instance_dir(&state, &instance_id)?;
        let runtimes_root = runtimes_root(&state)?;
        mod_loader::run_loader_installer(&path, &target_dir, &runtimes_root)
            .await
            .map_err(|e| e.to_string())?;
    }

    Ok(path.to_string_lossy().into_owned())
}

// ── Modrinth browse/install (feature 12: dependency warnings) ─────────────

/// Searches Modrinth projects of any type. `project_type` defaults to "mod"
/// (the Java "Mods & content" browse tab), but a caller can pass e.g.
/// "resourcepack" or "shader" to reuse the same search for other content.
#[tauri::command]
pub async fn search_modrinth_projects(
    state: State<'_, AppState>,
    query: String,
    project_type: Option<String>,
    offset: u32,
    loaders: Option<Vec<String>>,
    game_version: Option<String>,
    category: Option<String>,
    sort: Option<String>,
) -> Result<gl_modpack::models::MrSearchResult, String> {
    let client = ModrinthClient::new(state.http.clone());
    let facet = project_type.unwrap_or_else(|| "mod".to_string());
    let filters = gl_modpack::modrinth::SearchFilters {
        loaders: loaders.unwrap_or_default(),
        game_version: game_version.unwrap_or_default(),
        category: category.unwrap_or_default(),
        sort: sort.unwrap_or_default(),
    };
    client
        .search_filtered(&query, &facet, &filters, 20, offset)
        .await
        .map_err(|e| e.to_string())
}

/// Gallery and full version list for the project detail view.
#[tauri::command]
pub async fn get_modrinth_project(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<gl_modpack::models::MrProject, String> {
    let ok = !project_id.is_empty()
        && project_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!@$().+-_".contains(&b));
    if !ok {
        return Err("That is not a Modrinth project.".into());
    }
    ModrinthClient::new(state.http.clone())
        .get_project(&project_id)
        .await
        .map_err(|e| format!("Couldn't open {project_id} from Modrinth: {e}"))
}

#[tauri::command]
pub async fn get_modrinth_project_details(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<gl_modpack::models::MrProjectDetails, String> {
    let client = ModrinthClient::new(state.http.clone());
    client
        .project_details(&project_id)
        .await
        .map_err(|e| e.to_string())
}

/// One dependency the mod being installed declares as required, with a
/// best-effort guess at whether it's already present in the instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModDependencyWarning {
    pub project_id: String,
    pub title: String,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallModrinthModResult {
    pub file_name: String,
    /// Required dependencies the API reports that don't look installed yet.
    /// The frontend shows these as a warning; nothing is auto-installed.
    pub dependency_warnings: Vec<ModDependencyWarning>,
}

/// Downloads a Modrinth project's newest version into an instance's `mods/`
/// folder, then reports any required dependencies that don't appear to
/// already be installed (feature 12). Does not install the dependencies.
#[tauri::command]
pub async fn install_modrinth_mod(
    state: State<'_, AppState>,
    instance_id: String,
    project_id: String,
) -> Result<InstallModrinthModResult, String> {
    let client = ModrinthClient::new(state.http.clone());
    let target = mod_target(&state, &instance_id)?;
    let version = client
        .versions_for(&project_id, &target)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .next()
        .ok_or_else(|| format!("There is no version for {target}."))?;

    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    std::fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    let dest = mods_dir.join(super::safe_file_name(&version.file_name)?);
    let req = DownloadRequest::new(version.url.clone(), dest).with_label(version.file_name.clone());
    state
        .downloads
        .submit(req)
        .join()
        .await
        .map_err(|e| e.to_string())?;

    let _ = mod_provenance::record(
        &mods_dir,
        ModProvenance {
            filename: version.file_name.clone(),
            source: ModSource::Modrinth,
            project_id: project_id.clone(),
            version_id: version.id.clone(),
            sha1: version.sha1.clone(),
        },
    );

    let installed = mod_analyzer::analyze_dir(&mods_dir);
    let mut warnings = Vec::new();
    for dep in &version.dependencies {
        if dep.dependency_type != "required" {
            continue;
        }
        let Some(dep_project_id) = &dep.project_id else {
            continue;
        };
        let title = client
            .get_project_title(dep_project_id)
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| dep_project_id.clone());
        let title_lower = title.to_lowercase();
        let already_installed = installed.mods.iter().any(|m| {
            !m.disabled
                && (m.name.to_lowercase().contains(&title_lower)
                    || title_lower.contains(&m.mod_id.to_lowercase()) && !m.mod_id.is_empty())
        });
        warnings.push(ModDependencyWarning {
            project_id: dep_project_id.clone(),
            title,
            installed: already_installed,
        });
    }

    Ok(InstallModrinthModResult {
        file_name: version.file_name,
        dependency_warnings: warnings,
    })
}

/// The Java clients Glacier installs itself as a mod into the active
/// instance, so picking one in the client menu "just works". Each value is
/// the jar-name prefix used to tell whether it's already installed.
fn client_mod_prefix(client: &str) -> Option<&'static str> {
    match client {
        "Essential" => Some("essential"),
        "NoRisk" => Some("nrc-standalone"),
        "Dawn" => Some("dawn-standalone"),
        _ => None,
    }
}

/// Resolves where a client's standalone mod for this game version and
/// loader comes from: `(download url, file name, modrinth version)`.
async fn resolve_client_mod(
    state: &State<'_, AppState>,
    client: &str,
    game_version: &str,
    loader: &str,
) -> Result<(String, String, Option<MrVersion>), String> {
    let unavailable = || format!("{client} isn't available for {game_version} ({loader}) yet.");
    match client {
        "Essential" => {
            let version = ModrinthClient::new(state.http.clone())
                .get_latest_version_for("essential", game_version, loader)
                .await
                .map_err(|e| e.to_string())?
                .ok_or_else(unavailable)?;
            Ok((
                version.url.clone(),
                version.file_name.clone(),
                Some(version),
            ))
        }
        // NoRisk publishes a standalone mod per game version and loader; its
        // website reads the list from this endpoint.
        "NoRisk" => {
            let list: serde_json::Value = state
                .http
                .get("https://norisk.gg/api/downloads")
                .send()
                .await
                .map_err(|e| e.to_string())?
                .json()
                .await
                .map_err(|e| e.to_string())?;
            let href = list["mods"]
                .as_array()
                .and_then(|mods| {
                    mods.iter().find(|m| {
                        m["mcVersion"].as_str() == Some(game_version)
                            && m["loader"].as_str() == Some(loader)
                    })
                })
                .and_then(|m| m["href"].as_str())
                .ok_or_else(unavailable)?;
            Ok((
                href.to_string(),
                format!("nrc-standalone-{game_version}-{loader}.jar"),
                None,
            ))
        }
        // Dawn's standalone mod is a small Fabric loader (1.17.1+) that
        // fetches the client itself at startup.
        "Dawn" => {
            if loader != "fabric" {
                return Err("Dawn's standalone mod needs a Fabric instance.".into());
            }
            Ok((
                "https://cdn.dawn.gg/files/standalone/libraries/dawn-standalone.jar".into(),
                "dawn-standalone.jar".into(),
                None,
            ))
        }
        _ => Err(format!("{client} isn't a client Glacier can install.")),
    }
}

/// Makes sure a client's standalone mod is in an instance before it
/// launches. Returns `true` when it downloaded the jar, `false` when one was
/// already there.
#[tauri::command]
pub async fn ensure_client_mod_installed(
    state: State<'_, AppState>,
    instance_id: String,
    client: String,
    game_version: String,
    loader: String,
) -> Result<bool, String> {
    let prefix = client_mod_prefix(&client)
        .ok_or_else(|| format!("{client} isn't a client Glacier can install."))?;
    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    let already = std::fs::read_dir(&mods_dir)
        .map(|entries| {
            entries.flatten().any(|e| {
                let name = e.file_name().to_string_lossy().to_lowercase();
                name.starts_with(prefix) && name.ends_with(".jar")
            })
        })
        .unwrap_or(false);
    if already {
        return Ok(false);
    }

    let (url, file_name, version) =
        resolve_client_mod(&state, &client, &game_version, &loader).await?;
    std::fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    let dest = mods_dir.join(super::safe_file_name(&file_name)?);
    let req = DownloadRequest::new(url, dest).with_label(file_name.clone());
    state
        .downloads
        .submit(req)
        .join()
        .await
        .map_err(|e| e.to_string())?;
    if let Some(version) = version {
        let _ = mod_provenance::record(
            &mods_dir,
            ModProvenance {
                filename: version.file_name.clone(),
                source: ModSource::Modrinth,
                project_id: "essential".into(),
                version_id: version.id.clone(),
                sha1: version.sha1.clone(),
            },
        );
    }
    Ok(true)
}

// ── Update checker + changelog viewer (features 11 & 16) ───────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModUpdateInfo {
    pub file_name: String,
    pub mod_id: String,
    pub name: String,
    pub available: MrVersion,
}

/// Batch-checks every enabled mod jar in an instance against Modrinth by
/// content hash, returning the ones with a newer matching version. Mods not
/// published on Modrinth (or CurseForge-only mods, since CurseForge's hash
/// lookup requires an API key/isn't part of the public endpoint set) are
/// silently skipped rather than reported as errors.
#[tauri::command]
pub async fn check_java_mod_updates(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Vec<ModUpdateInfo>, String> {
    let target = mod_target(&state, &instance_id)?;
    let loaders: Vec<String> = target.loaders().into_iter().map(str::to_string).collect();
    let game_versions = vec![target.game.clone()];
    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    let report = mod_analyzer::analyze_dir(&mods_dir);
    let client = ModrinthClient::new(state.http.clone());
    let provenance = mod_provenance::load(&mods_dir);

    let mut updates = Vec::new();
    for m in report.mods.iter().filter(|m| !m.disabled) {
        // Prefer provenance (project_id -> latest version) over the
        // filename-guessing hash lookup: it survives a mod being renamed on
        // disk and doesn't depend on Modrinth's hash-lookup endpoint having
        // indexed this exact file. Falls back to the hash-based approach for
        // mods with no provenance record (locally dropped jars), preserving
        // the pre-existing behaviour for that path.
        let prov = provenance
            .mods
            .get(&m.file_name)
            .filter(|p| matches!(p.source, ModSource::Modrinth) && !p.project_id.is_empty());

        let latest = if let Some(prov) = prov {
            client
                .versions_for(&prov.project_id, &target)
                .await
                .ok()
                .and_then(|versions| versions.into_iter().next())
                .filter(|v| v.id != prov.version_id)
        } else {
            let path = mods_dir.join(&m.file_name);
            let Ok(hash) = gl_modpack::sha1_hex_file(&path) else {
                continue;
            };
            match client
                .get_update_for_hash(&hash, &loaders, &game_versions)
                .await
            {
                Ok(Some(v))
                    if v.file_name != m.file_name
                        && gl_modpack::hash::is_real_update(&hash, &v.sha1) =>
                {
                    Some(v)
                }
                Ok(_) => None,
                // Modrinth rate-limited us: stop here and say so, instead of
                // quietly reporting "no updates" for the rest of the folder.
                Err(gl_modpack::ModpackError::Status { status: 429, .. }) => {
                    return Err(
                        "Modrinth is rate-limiting update checks. Try again in a minute."
                            .to_string(),
                    );
                }
                Err(_) => None,
            }
        };

        if let Some(latest) = latest {
            updates.push(ModUpdateInfo {
                file_name: m.file_name.clone(),
                mod_id: m.mod_id.clone(),
                name: m.name.clone(),
                available: latest,
            });
        }
    }
    Ok(updates)
}

/// Downloads a mod's newer version and replaces the old jar. The changelog
/// shown before calling this comes straight from `ModUpdateInfo.available`
/// (feature 16) — no separate fetch is needed.
#[tauri::command]
pub async fn update_java_mod(
    state: State<'_, AppState>,
    instance_id: String,
    old_file_name: String,
    version: MrVersion,
) -> Result<String, String> {
    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    let dest = mods_dir.join(super::safe_file_name(&version.file_name)?);
    let req = DownloadRequest::new(version.url.clone(), dest).with_label(version.file_name.clone());
    state
        .downloads
        .submit(req)
        .join()
        .await
        .map_err(|e| e.to_string())?;

    if old_file_name != version.file_name {
        let old_path = mods_dir.join(super::safe_file_name(&old_file_name)?);
        if old_path.exists() {
            std::fs::remove_file(old_path).map_err(|e| e.to_string())?;
        }
    }

    // A prior provenance record (from install_modrinth_mod or a previous
    // update) may exist under the old filename; find its project id (if
    // any) so the new record stays a Modrinth-sourced entry rather than
    // being silently dropped.
    let existing_project_id = mod_provenance::load(&mods_dir)
        .mods
        .get(&old_file_name)
        .map(|p| p.project_id.clone())
        .unwrap_or_default();
    let _ = mod_provenance::remove(&mods_dir, &old_file_name);
    let _ = mod_provenance::record(
        &mods_dir,
        ModProvenance {
            filename: version.file_name.clone(),
            source: ModSource::Modrinth,
            project_id: existing_project_id,
            version_id: version.id.clone(),
            sha1: version.sha1.clone(),
        },
    );

    Ok(version.file_name)
}

/// One (old jar, new version) pair for "update all".
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingModUpdate {
    pub old_file_name: String,
    pub version: MrVersion,
}

/// Where mod snapshots for an instance are kept (outside `mods/`, so they
/// are never loaded as mods).
fn mod_snapshots_root(state: &State<'_, AppState>, instance_id: &str) -> Result<PathBuf, String> {
    Ok(instance_dir(state, instance_id)?.join("mod-snapshots"))
}

/// How many automatic "before update" snapshots to keep per instance.
const KEEP_MOD_SNAPSHOTS: usize = 5;

#[tauri::command]
pub async fn update_all_java_mods(
    state: State<'_, AppState>,
    instance_id: String,
    updates: Vec<PendingModUpdate>,
) -> Result<Vec<String>, String> {
    // Snapshot first, so the whole batch can be rolled back in one step.
    // If the snapshot fails, nothing is changed.
    if !updates.is_empty() {
        let mods_dir = instance_mods_dir(&state, &instance_id)?;
        let root = mod_snapshots_root(&state, &instance_id)?;
        let label = format!("before updating {} mod(s)", updates.len());
        gl_modpack::mod_snapshot::create_snapshot(&mods_dir, &root, &label)
            .map_err(|e| format!("couldn't snapshot mods before updating: {e}"))?;
        let _ = gl_modpack::mod_snapshot::prune_snapshots(&root, KEEP_MOD_SNAPSHOTS);
    }

    let mut installed = Vec::new();
    for u in updates {
        let name = update_java_mod(
            state.clone(),
            instance_id.clone(),
            u.old_file_name,
            u.version,
        )
        .await?;
        installed.push(name);
    }
    Ok(installed)
}

/// Mod snapshots for an instance, newest first (for the rollback list).
#[tauri::command]
pub fn list_mod_snapshots(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Vec<gl_modpack::mod_snapshot::SnapshotInfo>, String> {
    let root = mod_snapshots_root(&state, &instance_id)?;
    Ok(gl_modpack::mod_snapshot::list_snapshots(&root))
}

/// Restores the mods folder to a snapshot. The current state is saved first
/// as "before rollback", so this can be undone too.
#[tauri::command]
pub fn rollback_mod_snapshot(
    state: State<'_, AppState>,
    instance_id: String,
    snapshot_id: String,
) -> Result<usize, String> {
    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    let root = mod_snapshots_root(&state, &instance_id)?;
    gl_modpack::mod_snapshot::restore_snapshot(&mods_dir, &root, &snapshot_id)
        .map_err(|e| e.to_string())
}

// ── Disable-all / bisect mode (feature 14) ─────────────────────────────────

/// Toggles every mod jar in an instance between enabled/disabled at once,
/// for crash troubleshooting (bisecting which mod causes a crash). Reuses
/// `mod_analyzer::set_mod_enabled`'s idiot-proof rename logic per file, so a
/// partially-renamed folder from a previous crash is left alone rather than
/// overwritten.
#[tauri::command]
pub async fn set_all_java_mods_enabled(
    state: State<'_, AppState>,
    instance_id: String,
    enabled: bool,
) -> Result<usize, String> {
    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    let report = mod_analyzer::analyze_dir(&mods_dir);
    let mut toggled = 0usize;
    for m in &report.mods {
        if m.disabled != enabled {
            // Already in the requested state.
            continue;
        }
        match mod_analyzer::set_mod_enabled(&mods_dir, &m.file_name, enabled) {
            Ok(_) => toggled += 1,
            Err(e) => return Err(format!("failed on {}: {e}", m.file_name)),
        }
    }
    Ok(toggled)
}

// ── Modpack diffing (feature 13) ────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModDiffPair {
    pub a: ModInfo,
    pub b: ModInfo,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstanceModDiff {
    pub only_a: Vec<ModInfo>,
    pub only_b: Vec<ModInfo>,
    /// Present (by mod id) in both instances but the jar file name differs -
    /// a proxy for "different version" since jar file names conventionally
    /// embed the mod version.
    pub different_version: Vec<ModDiffPair>,
    pub same: Vec<ModInfo>,
}

/// Compares the installed mods of two instances, keyed by loader mod id
/// (falling back to the jar file stem for mods without readable metadata).
#[tauri::command]
pub async fn diff_java_instances(
    state: State<'_, AppState>,
    instance_a: String,
    instance_b: String,
) -> Result<InstanceModDiff, String> {
    let dir_a = instance_mods_dir(&state, &instance_a)?;
    let dir_b = instance_mods_dir(&state, &instance_b)?;
    let report_a = mod_analyzer::analyze_dir(&dir_a);
    let report_b = mod_analyzer::analyze_dir(&dir_b);

    fn key(m: &ModInfo) -> String {
        if !m.mod_id.is_empty() {
            m.mod_id.to_lowercase()
        } else {
            m.file_name.to_lowercase()
        }
    }

    let mut diff = InstanceModDiff::default();
    let map_b: std::collections::HashMap<String, &ModInfo> =
        report_b.mods.iter().map(|m| (key(m), m)).collect();
    let mut seen_b_keys = std::collections::HashSet::new();

    for m in &report_a.mods {
        let k = key(m);
        match map_b.get(&k) {
            Some(other) => {
                seen_b_keys.insert(k);
                if other.file_name == m.file_name {
                    diff.same.push(m.clone());
                } else {
                    diff.different_version.push(ModDiffPair {
                        a: m.clone(),
                        b: (*other).clone(),
                    });
                }
            }
            None => diff.only_a.push(m.clone()),
        }
    }
    for m in &report_b.mods {
        if !seen_b_keys.contains(&key(m)) {
            diff.only_b.push(m.clone());
        }
    }
    Ok(diff)
}

// ── Local jar drag-and-drop install (feature 19) ────────────────────────────

/// Copies a jar file already on disk (dropped onto the launcher window via
/// Tauri's native `onDragDropEvent`, which — unlike the raw browser
/// `DragEvent` — carries a real filesystem path) into an instance's `mods/`
/// folder.
#[tauri::command]
pub async fn install_local_mod_jar(
    state: State<'_, AppState>,
    instance_id: String,
    source_path: String,
) -> Result<String, String> {
    let source = PathBuf::from(&source_path);
    if source.extension().and_then(|e| e.to_str()) != Some("jar") {
        return Err("Only .jar files can be installed as mods.".to_string());
    }
    let file_name = source
        .file_name()
        .ok_or_else(|| "Invalid file path.".to_string())?
        .to_string_lossy()
        .into_owned();

    let mods_dir = instance_mods_dir(&state, &instance_id)?;
    std::fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    let dest = mods_dir.join(&file_name);
    if dest.exists() {
        return Err(format!(
            "{file_name} is already installed in this instance."
        ));
    }
    std::fs::copy(&source, &dest).map_err(|e| e.to_string())?;
    Ok(file_name)
}

#[cfg(test)]
mod target_tests {
    use super::{game_in_version_id, loader_in_version_id};

    #[test]
    fn version_ids_name_their_game_and_loader() {
        for (id, game, loader) in [
            ("fabric-loader-0.19.3-1.21.11", "1.21.11", Some("fabric")),
            ("quilt-loader-0.27.1-1.21.1", "1.21.1", Some("quilt")),
            ("1.20.1-forge-47.2.0", "1.20.1", Some("forge")),
            ("neoforge-21.1.77", "", Some("neoforge")),
            (
                "fabric-loader-0.19.3-26.1-snapshot-2",
                "26.1-snapshot-2",
                Some("fabric"),
            ),
            ("26.3", "26.3", None),
        ] {
            assert_eq!(game_in_version_id(id), game, "{id}");
            assert_eq!(loader_in_version_id(id), loader, "{id}");
        }
    }
}
