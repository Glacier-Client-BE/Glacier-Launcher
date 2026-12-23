//! Tauri surface for real Forge/NeoForge (and Fabric/Quilt) loader
//! install/uninstall, replacing the old shell-out-to-installer-jar flow.
//! Business logic lives in `gl_java::mod_loader`/`gl_java::loader`; this
//! file only resolves paths from `AppState`, calls into the crate, maps
//! errors to strings, and persists the resulting loader choice on the
//! instance via `InstanceService::set_instance_loader`.

use gl_java::mod_loader;
use gl_java::models::ModLoaderKind;
use gl_modpack::LoaderClient;
use serde::Serialize;
use std::path::PathBuf;
use tauri::State;

use crate::state::AppState;

fn java_root_dir(state: &State<'_, AppState>) -> Result<PathBuf, String> {
    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?;
    Ok(svc.root_dir().to_path_buf())
}

fn runtimes_root(_state: &State<'_, AppState>) -> Result<PathBuf, String> {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .ok_or_else(|| "could not resolve home directory (USERPROFILE)".to_string())?;
    Ok(gl_java::RuntimeDownloadService::default_runtimes_root(
        &home,
    ))
}

fn parse_loader(loader: &str) -> Result<ModLoaderKind, String> {
    match loader.to_ascii_lowercase().as_str() {
        "vanilla" | "none" => Ok(ModLoaderKind::Vanilla),
        "fabric" => Ok(ModLoaderKind::Fabric),
        "quilt" => Ok(ModLoaderKind::Quilt),
        "forge" => Ok(ModLoaderKind::Forge),
        "neoforge" => Ok(ModLoaderKind::NeoForge),
        other => Err(format!("unknown loader '{other}'")),
    }
}

/// Resolves the available loader versions for `loader` against
/// `mc_version`, reusing `gl_modpack::LoaderClient` (already knows Fabric's
/// meta API, Quilt's meta API, Forge's promotions feed, and NeoForge's maven
/// metadata) rather than duplicating any of that HTTP logic here.
#[tauri::command]
pub async fn list_loader_versions(
    state: State<'_, AppState>,
    loader: String,
    mc_version: String,
) -> Result<Vec<String>, String> {
    let kind = parse_loader(&loader)?;
    let client = LoaderClient::new(state.http.clone());
    match kind {
        ModLoaderKind::Vanilla => Ok(Vec::new()),
        ModLoaderKind::Fabric => {
            meta_loader_versions(
                &state.http,
                &format!("https://meta.fabricmc.net/v2/versions/loader/{mc_version}"),
            )
            .await
        }
        ModLoaderKind::Quilt => {
            meta_loader_versions(
                &state.http,
                &format!("https://meta.quiltmc.org/v3/versions/loader/{mc_version}"),
            )
            .await
        }
        ModLoaderKind::Forge => client
            .latest_forge_version(&mc_version)
            .await
            .map(|v| vec![v])
            .map_err(|e| e.to_string()),
        ModLoaderKind::NeoForge => client
            .latest_neoforge_version(&mc_version)
            .await
            .map(|v| vec![v])
            .map_err(|e| e.to_string()),
    }
}

/// Loader builds published for one Minecraft version by a Fabric-style meta
/// API (Fabric and Quilt share the response shape: an array of
/// `{ "loader": { "version": "..." }, ... }`, newest first). An empty array
/// — what both APIs answer for a game version they don't support — comes
/// back as an empty list, which the UI shows as "not available".
async fn meta_loader_versions(http: &reqwest::Client, url: &str) -> Result<Vec<String>, String> {
    let response = http.get(url).send().await.map_err(|e| e.to_string())?;
    // Both APIs answer 400/404 for a game version they have never heard of.
    if response.status().is_client_error() {
        return Ok(Vec::new());
    }
    let entries: Vec<serde_json::Value> = response
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let mut versions = Vec::new();
    for entry in &entries {
        if let Some(v) = entry
            .get("loader")
            .and_then(|l| l.get("version"))
            .and_then(|v| v.as_str())
        {
            if !versions.iter().any(|known| known == v) {
                versions.push(v.to_string());
            }
        }
    }
    versions.truncate(40);
    Ok(versions)
}

#[derive(Serialize, Clone)]
pub struct LoaderInstallProgress {
    pub instance_id: String,
    pub message: String,
}

const LOADER_INSTALL_PROGRESS_EVENT: &str = "loader-install-progress";

/// Installs `loader` (at `version`, or the resolved latest/recommended when
/// empty) into the shared Java libraries/versions tree, then persists the
/// resulting loader + profile id on `instance_id`.
#[tauri::command]
pub async fn install_loader(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    instance_id: String,
    loader: String,
    version: Option<String>,
) -> Result<String, String> {
    use tauri::Emitter;

    let kind = parse_loader(&loader)?;
    let mc_version = {
        let svc = state
            .java_instances
            .lock()
            .map_err(|_| "java instance service lock poisoned".to_string())?;
        svc.get(&instance_id)
            .map(|i| i.version_id.clone())
            .ok_or_else(|| format!("instance not found: {instance_id}"))?
    };

    if kind == ModLoaderKind::Vanilla {
        let svc = state
            .java_instances
            .lock()
            .map_err(|_| "java instance service lock poisoned".to_string())?;
        svc.set_instance_loader(&instance_id, None, None, None)
            .map_err(|e| e.to_string())?;
        return Ok(mc_version);
    }

    let root_dir = java_root_dir(&state)?;
    let runtimes_root = runtimes_root(&state)?;
    let client = state.http.clone();
    let downloads = state.downloads.clone();

    let emit_progress = |msg: &str| {
        let _ = app.emit(
            LOADER_INSTALL_PROGRESS_EVENT,
            LoaderInstallProgress {
                instance_id: instance_id.clone(),
                message: msg.to_string(),
            },
        );
    };

    let profile_id = match kind {
        ModLoaderKind::Fabric => mod_loader::install_fabric(
            &client,
            &root_dir.join("versions"),
            &mc_version,
            version.as_deref(),
        )
        .await
        .map_err(|e| e.to_string())?,
        ModLoaderKind::Quilt => mod_loader::install_quilt(
            &client,
            &root_dir.join("versions"),
            &mc_version,
            version.as_deref(),
        )
        .await
        .map_err(|e| e.to_string())?,
        ModLoaderKind::Forge => mod_loader::install_forge(
            &client,
            &downloads,
            &root_dir,
            &runtimes_root,
            &mc_version,
            version.as_deref(),
            emit_progress,
        )
        .await
        .map_err(|e| e.to_string())?,
        ModLoaderKind::NeoForge => mod_loader::install_neoforge(
            &client,
            &downloads,
            &root_dir,
            &runtimes_root,
            &mc_version,
            version.as_deref(),
            emit_progress,
        )
        .await
        .map_err(|e| e.to_string())?,
        ModLoaderKind::Vanilla => unreachable!("handled above"),
    };

    // Fabric and Quilt profiles only name their libraries. A failure here
    // isn't fatal: the next launch downloads whatever is still missing.
    if matches!(kind, ModLoaderKind::Fabric | ModLoaderKind::Quilt) {
        emit_progress("Downloading loader libraries...");
        if let Err(e) = gl_java::InstallService::new()
            .repair_libraries(&profile_id, &root_dir)
            .await
        {
            emit_progress(&format!("Libraries will be downloaded at launch ({e})."));
        }
    }

    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?;
    // With no explicit version the installer resolved "latest" itself; read
    // what it actually installed back out of the profile id so the UI can
    // show a real loader version instead of a blank.
    let recorded_version = version.clone().or_else(|| {
        gl_java::split_loader_profile_id(&profile_id).map(|(_, loader_version, _)| loader_version)
    });
    svc.set_instance_loader(
        &instance_id,
        Some(kind),
        recorded_version,
        Some(profile_id.clone()),
    )
    .map_err(|e| e.to_string())?;

    Ok(profile_id)
}

/// Clears the instance's loader selection (reverting to vanilla). Does not
/// delete downloaded loader libraries/versions from the shared tree, since
/// other instances may share them.
#[tauri::command]
pub async fn uninstall_loader(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<(), String> {
    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?;
    svc.set_instance_loader(&instance_id, None, None, None)
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct InstanceLoaderDto {
    pub loader: String,
    pub loader_version: Option<String>,
    pub loader_profile_id: Option<String>,
}

#[tauri::command]
pub async fn get_instance_loader(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<InstanceLoaderDto, String> {
    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?;
    let inst = svc
        .get(&instance_id)
        .ok_or_else(|| format!("instance not found: {instance_id}"))?;
    let loader = inst.loader.unwrap_or(ModLoaderKind::Vanilla);
    Ok(InstanceLoaderDto {
        loader: format!("{loader:?}").to_lowercase(),
        loader_version: inst.loader_version.clone(),
        loader_profile_id: inst.loader_profile_id.clone(),
    })
}
