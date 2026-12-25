use std::path::{Path, PathBuf};

use gl_download::DownloadRequest;
use gl_java::JavaInstance;
use gl_modpack::manifest::{parse_curseforge_manifest, parse_modrinth_index};
use gl_modpack::models::{CfFile, CurseForgeFileRef, ModpackFile, ModpackPlan};
use gl_modpack::models::{CfSearchResult, MrSearchResult};
use gl_modpack::pack_update::{
    self, check_path, not_older, pick_build, prepare_work_dir, read_overrides, PackFile,
    SOURCE_FILE,
};
use gl_modpack::{CurseForgeClient, ModrinthClient};
use serde::{Deserialize, Serialize};
use tauri::State;

use super::java_loaders::{install_loader_files, parse_loader};
use crate::state::AppState;

const MINECRAFT_GAME_ID: i32 = 432;
const MODPACK_CLASS_ID: i32 = 4471;

/// Which pack a Java instance was installed from, and which file/version —
/// written next to the instance on install so a later launch can ask "is
/// there a newer file for this same project?" without re-parsing anything.
/// Its absence just means the instance wasn't installed from a modpack (a
/// blank instance, or one built by hand), not an error.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PackSource {
    source: String, // "curseforge" | "modrinth"
    project_id: String,
    file_id: String,
    pack_name: String,
    /// What the pack put into the instance. Empty for installs made before
    /// this was recorded; an update then reads it from the old pack file.
    #[serde(default)]
    files: Vec<PackFile>,
}

fn pack_source_path(instance_root: &Path) -> PathBuf {
    instance_root.join(SOURCE_FILE)
}

fn write_pack_source(instance_root: &Path, src: &PackSource) -> Result<(), String> {
    let json = serde_json::to_string_pretty(src).map_err(|e| e.to_string())?;
    gl_persistence::write_atomic(&pack_source_path(instance_root), &json).map_err(|e| e.to_string())
}

/// The record a fresh install leaves: every pack file that really landed,
/// with the hash it has now.
fn installed_files(
    instance_root: &Path,
    archive: &Path,
    downloaded: Vec<PackFile>,
) -> Vec<PackFile> {
    let mut files = gl_modpack::pack_update::read_overrides(archive, None).unwrap_or_default();
    files.retain(|f| {
        !downloaded
            .iter()
            .any(|d| d.path.eq_ignore_ascii_case(&f.path))
    });
    files.extend(downloaded.into_iter().filter_map(|mut f| {
        let disk = instance_root.join(&f.path);
        f.sha1 = gl_modpack::sha1_hex_file(&disk).ok()?;
        f.size = std::fs::metadata(&disk).ok()?.len();
        Some(f)
    }));
    files
}

fn read_pack_source(instance_root: &Path) -> Option<PackSource> {
    let body = std::fs::read_to_string(pack_source_path(instance_root)).ok()?;
    serde_json::from_str(&body).ok()
}

#[tauri::command]
pub async fn search_curseforge_modpacks(
    state: State<'_, AppState>,
    api_key: String,
    query: String,
    page: u32,
) -> Result<CfSearchResult, String> {
    let client = gl_modpack::CurseForgeClient::new(state.http.clone(), api_key);
    client
        .search(
            MINECRAFT_GAME_ID,
            Some(MODPACK_CLASS_ID),
            &query,
            20,
            page,
            None,
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn search_modrinth_modpacks(
    state: State<'_, AppState>,
    query: String,
    offset: u32,
) -> Result<MrSearchResult, String> {
    let client = gl_modpack::ModrinthClient::new(state.http.clone());
    client
        .search(&query, "project_type:modpack", 20, offset)
        .await
        .map_err(|e| e.to_string())
}

/// Outcome of a modpack install, returned to the frontend so it can jump to
/// the new instance and show how many files landed.
#[derive(Debug, Clone, Serialize)]
pub struct ModpackInstallResult {
    pub instance_id: String,
    pub instance_name: String,
    pub files_installed: usize,
    pub files_failed: usize,
    /// The mod loader the pack was built for (`"fabric"`, `"forge"`, ...),
    /// if any. Installing a loader needs the progress/event plumbing that
    /// lives in `install_loader`, so the frontend chains that command right
    /// after this one instead of the pack silently launching as vanilla.
    pub loader: Option<String>,
    pub loader_version: String,
}

fn scratch_dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "glacier-modpack-{tag}-{}-{}",
        std::process::id(),
        chrono_ish_nonce()
    ))
}

/// Cheap unique-ish suffix so concurrent installs don't collide on the same
/// scratch dir (avoids pulling in a time/uuid crate for one call site).
fn chrono_ish_nonce() -> u128 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Extracts a modpack zip's `overrides/`/`client-overrides/` tree into the
/// instance directory. Entries that would land outside it are skipped.
fn extract_overrides(zip_path: &Path, instance_root: &Path) -> Result<(), String> {
    gl_modpack::manifest::extract_mrpack_overrides(zip_path, instance_root)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Downloads a CurseForge modpack (by mod/addon id) and installs it into a
/// brand-new Java instance: pack zip -> manifest -> overrides extracted ->
/// each mod file resolved via the CurseForge API and downloaded into `mods/`.
///
/// Simplified vs. the C# `ModpackInstallService.InstallCurseForgeAsync`: does
/// not install a mod loader (Fabric/Forge/Quilt/NeoForge) automatically — the
/// instance is created with `minecraft_version` set from the manifest, but
/// the user still needs to install/select the loader themselves via the
/// existing Java mods loader-install commands. Given the pack file list can
/// be large, CurseForge file refs are resolved and downloaded sequentially
/// rather than with a bounded worker pool.
#[tauri::command]
pub async fn install_curseforge_modpack(
    state: State<'_, AppState>,
    api_key: String,
    mod_id: i32,
    pack_name: String,
) -> Result<ModpackInstallResult, String> {
    let cf = gl_modpack::CurseForgeClient::new(state.http.clone(), api_key);
    let files = cf
        .get_files(mod_id, None)
        .await
        .map_err(|e| e.to_string())?;
    let pack_file = files
        .iter()
        .max_by_key(|f| f.file_id)
        .ok_or_else(|| "This modpack has no downloadable files.".to_string())?;

    let scratch = scratch_dir("cf");
    std::fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    let zip_path = scratch.join("pack.zip");

    let req = DownloadRequest::new(pack_file.download_url.clone(), zip_path.clone())
        .with_label("Modpack archive");
    state
        .downloads
        .submit(req)
        .join()
        .await
        .map_err(|e| e.to_string())?;

    let plan = {
        let file = std::fs::File::open(&zip_path).map_err(|e| e.to_string())?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        parse_curseforge_manifest(&mut archive, &pack_name).map_err(|e| e.to_string())?
    };

    let instance = {
        let svc = state
            .java_instances
            .lock()
            .map_err(|_| "java instance service lock poisoned".to_string())?;
        let name = if plan.name.trim().is_empty() {
            &pack_name
        } else {
            &plan.name
        };
        svc.create(name, &plan.minecraft_version)
            .map_err(|e| e.to_string())?
    };
    let instance_root = PathBuf::from(&instance.directory);

    extract_overrides(&zip_path, &instance_root)?;

    let mods_dir = instance_root.join("mods");
    std::fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;

    let mut resolved_failures = 0usize;
    let mut reqs = Vec::new();
    let mut wanted = Vec::new();
    for f in &plan.files {
        let Some(cf_ref) = f.curseforge_ref else {
            continue;
        };
        match cf
            .resolve_manifest_file(cf_ref.project_id, cf_ref.file_id)
            .await
        {
            Ok(Some(resolved)) if super::safe_file_name(&resolved.file_name).is_ok() => {
                let dest = mods_dir.join(&resolved.file_name);
                wanted.push(cf_file(cf_ref, &resolved));
                reqs.push(
                    DownloadRequest::new(resolved.download_url, dest)
                        .with_published_hashes("", &resolved.sha1)
                        .with_label(resolved.file_name),
                );
            }
            _ => resolved_failures += 1,
        }
    }

    let outcomes = state.downloads.download_all(reqs).await;
    let download_failures = outcomes.iter().filter(|o| o.is_err()).count();
    let installed = outcomes.len() - download_failures;

    let wanted = wanted
        .into_iter()
        .zip(&outcomes)
        .filter_map(|(f, o)| o.is_ok().then_some(f))
        .collect();
    let pack_files = installed_files(&instance_root, &zip_path, wanted);
    let _ = std::fs::remove_dir_all(&scratch);

    // A failure here only means updates can't be offered for this instance.
    let _ = write_pack_source(
        &instance_root,
        &PackSource {
            source: "curseforge".into(),
            project_id: mod_id.to_string(),
            file_id: pack_file.file_id.to_string(),
            pack_name: pack_name.clone(),
            files: pack_files,
        },
    );

    Ok(ModpackInstallResult {
        instance_id: instance.id,
        instance_name: instance.name,
        files_installed: installed,
        files_failed: resolved_failures + download_failures,
        loader: plan.loader.map(|l| l.as_str().to_string()),
        loader_version: plan.loader_version.clone(),
    })
}

/// Downloads a Modrinth modpack (by project id) and installs it into a
/// brand-new Java instance: `.mrpack` -> index -> overrides extracted ->
/// every listed file downloaded to its `relative_path`.
///
/// Simplified vs. the C# `ModpackInstallService.InstallModrinthAsync`: does
/// not auto-install a mod loader (same simplification as the CurseForge
/// path above), and picks the project's newest version rather than
/// specifically hunting for a `.mrpack`-formatted one.
#[tauri::command]
pub async fn install_modrinth_modpack(
    state: State<'_, AppState>,
    project_id: String,
    pack_name: String,
) -> Result<ModpackInstallResult, String> {
    let mr = gl_modpack::ModrinthClient::new(state.http.clone());
    let version = mr
        .get_latest_version(&project_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "No downloadable .mrpack version found.".to_string())?;

    let scratch = scratch_dir("mr");
    std::fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    let mrpack_path = scratch.join("pack.mrpack");

    let req = DownloadRequest::new(version.url.clone(), mrpack_path.clone())
        .with_label("Modpack archive");
    state
        .downloads
        .submit(req)
        .join()
        .await
        .map_err(|e| e.to_string())?;

    let plan = {
        let file = std::fs::File::open(&mrpack_path).map_err(|e| e.to_string())?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        parse_modrinth_index(&mut archive, &pack_name).map_err(|e| e.to_string())?
    };

    let instance = {
        let svc = state
            .java_instances
            .lock()
            .map_err(|_| "java instance service lock poisoned".to_string())?;
        let name = if plan.name.trim().is_empty() {
            &pack_name
        } else {
            &plan.name
        };
        svc.create(name, &plan.minecraft_version)
            .map_err(|e| e.to_string())?
    };
    let instance_root = PathBuf::from(&instance.directory);

    extract_overrides(&mrpack_path, &instance_root)?;

    let mut reqs = Vec::new();
    let mut wanted = Vec::new();
    for f in &plan.files {
        if f.url.is_empty() || f.relative_path.is_empty() {
            continue;
        }
        let dest = instance_root.join(&f.relative_path);
        wanted.push(mr_file(f));
        reqs.push(
            DownloadRequest::new(f.url.clone(), dest)
                .with_label(f.relative_path.clone())
                .with_published_hashes(&f.sha512, &f.sha1),
        );
    }

    let outcomes = state.downloads.download_all(reqs).await;
    let failed = outcomes.iter().filter(|o| o.is_err()).count();
    let installed = outcomes.len() - failed;

    let wanted = wanted
        .into_iter()
        .zip(&outcomes)
        .filter_map(|(f, o)| o.is_ok().then_some(f))
        .collect();
    let pack_files = installed_files(&instance_root, &mrpack_path, wanted);
    let _ = std::fs::remove_dir_all(&scratch);

    // A failure here only means updates can't be offered for this instance.
    let _ = write_pack_source(
        &instance_root,
        &PackSource {
            source: "modrinth".into(),
            project_id: project_id.clone(),
            file_id: version.id.clone(),
            pack_name: pack_name.clone(),
            files: pack_files,
        },
    );

    Ok(ModpackInstallResult {
        instance_id: instance.id,
        instance_name: instance.name,
        files_installed: installed,
        files_failed: failed,
        loader: plan.loader.map(|l| l.as_str().to_string()),
        loader_version: plan.loader_version.clone(),
    })
}

/// Zips an instance's `mods/` and `config/` into
/// `Backups/Java/<instance id>/` before a modpack update, then applies the
/// retention limit to that folder. An instance with neither folder yet has
/// nothing to protect and is skipped.
fn snapshot_pack_before_update(
    instance_id: &str,
    instance_root: &std::path::Path,
) -> Result<(), String> {
    let keep = gl_settings::load()
        .map_err(|e| e.to_string())?
        .backup_keep_last
        .max(0) as usize;
    let safe_id: String = instance_id
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let dir = gl_settings::launcher_root()
        .join("Backups")
        .join("Java")
        .join(safe_id);
    let svc = gl_bedrock::BedrockBackupService::new(dir);
    let folders = [
        ("mods", instance_root.join("mods")),
        ("config", instance_root.join("config")),
    ];
    match svc.create_snapshot(&folders, Some("Pre-modpack-update")) {
        Ok(_) | Err(gl_bedrock::BedrockError::NothingToBackUp) => {}
        Err(e) => {
            return Err(format!(
                "couldn't back up the instance before updating: {e}"
            ))
        }
    }
    if let Err(e) = svc.prune_auto_backups(keep) {
        eprintln!("backup retention skipped: {e}");
    }
    Ok(())
}

/// A newer build of the pack an instance came from.
#[derive(Debug, Clone, Serialize)]
pub struct ModpackUpdateStatus {
    pub instance_id: String,
    pub pack_name: String,
    pub version_name: String,
}

struct Latest {
    file_id: String,
    version_name: String,
    url: String,
    sha1: String,
}

fn find_instance(state: &AppState, id: &str) -> Result<JavaInstance, String> {
    let svc = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?;
    svc.get(id).ok_or_else(|| "instance not found".to_string())
}

fn curseforge(state: &AppState, api_key: &str) -> Result<CurseForgeClient, String> {
    if api_key.trim().is_empty() {
        return Err("No CurseForge API key set in Settings.".to_string());
    }
    Ok(CurseForgeClient::new(
        state.http.clone(),
        api_key.to_string(),
    ))
}

fn number(id: &str) -> Result<i32, String> {
    id.parse()
        .map_err(|_| "The record of this modpack is damaged.".to_string())
}

/// The newest build that is newer than the installed one and not made for an
/// older Minecraft than the instance runs. `None` when there is none.
async fn newer_build(
    state: &AppState,
    src: &PackSource,
    inst: &JavaInstance,
    api_key: &str,
) -> Result<Option<Latest>, String> {
    let cant = |e: gl_modpack::ModpackError| format!("Couldn't check for a newer version: {e}");
    match src.source.as_str() {
        "modrinth" => {
            let all = ModrinthClient::new(state.http.clone())
                .list_versions(&src.project_id)
                .await
                .map_err(cant)?;
            let at = all.iter().position(|v| v.id == src.file_id);
            let loaders = match at {
                Some(i) => all[i].loaders.clone(),
                None => inst
                    .loader
                    .map(|l| format!("{l:?}").to_lowercase())
                    .into_iter()
                    .collect(),
            };
            let newer: Vec<_> = all[..at.unwrap_or(all.len())]
                .iter()
                .filter(|v| v.id != src.file_id && not_older(&v.game_versions, &inst.version_id))
                .collect();
            let offered: Vec<&[String]> = newer.iter().map(|v| v.loaders.as_slice()).collect();
            let pick = pick_build(&offered, &loaders).map(|i| newer[i]);
            Ok(pick.map(|v| Latest {
                file_id: v.id.clone(),
                version_name: v.name.clone(),
                url: v.url.clone(),
                sha1: v.sha1.clone(),
            }))
        }
        "curseforge" => {
            let installed = number(&src.file_id)?;
            let files = curseforge(state, api_key)?
                .get_files(number(&src.project_id)?, None)
                .await
                .map_err(cant)?;
            Ok(files
                .into_iter()
                .filter(|f| f.file_id > installed)
                .filter(|f| not_older(&f.game_versions, &inst.version_id))
                .max_by_key(|f| f.file_id)
                .map(|f| Latest {
                    file_id: f.file_id.to_string(),
                    version_name: if f.display_name.is_empty() {
                        f.file_name
                    } else {
                        f.display_name
                    },
                    url: f.download_url,
                    sha1: f.sha1,
                }))
        }
        other => Err(format!("unknown pack source: {other}")),
    }
}

/// Whether the modpack this instance was installed from has a newer build.
/// `None` for other instances. Changes nothing.
#[tauri::command]
pub async fn check_modpack_updates(
    state: State<'_, AppState>,
    instance_id: String,
    curseforge_api_key: String,
) -> Result<Option<ModpackUpdateStatus>, String> {
    let inst = find_instance(&state, &instance_id)?;
    let Some(src) = read_pack_source(Path::new(&inst.directory)) else {
        return Ok(None);
    };
    let latest = newer_build(&state, &src, &inst, &curseforge_api_key).await?;
    Ok(latest.map(|latest| ModpackUpdateStatus {
        instance_id: inst.id,
        pack_name: src.pack_name,
        version_name: latest.version_name,
    }))
}

pub(super) fn is_updating(state: &AppState, id: &str) -> bool {
    state
        .updating_packs
        .lock()
        .is_ok_and(|set| set.contains(id))
}

/// Marks an instance as updating until dropped.
struct Updating<'a> {
    state: &'a AppState,
    id: String,
}

impl<'a> Updating<'a> {
    fn begin(state: &'a AppState, id: &str) -> Result<Self, String> {
        let mut set = state
            .updating_packs
            .lock()
            .map_err(|_| "update lock poisoned".to_string())?;
        if !set.insert(id.to_string()) {
            return Err("This instance is already being updated.".to_string());
        }
        Ok(Self {
            state,
            id: id.to_string(),
        })
    }
}

impl Drop for Updating<'_> {
    fn drop(&mut self) {
        if let Ok(mut set) = self.state.updating_packs.lock() {
            set.remove(&self.id);
        }
    }
}

fn refuse_while_running(state: &AppState, inst: &JavaInstance) -> Result<(), String> {
    if state.java_processes.pid_of(&inst.id).is_some() {
        return Err(format!(
            "Close \"{}\" before updating its modpack.",
            inst.name
        ));
    }
    Ok(())
}

/// The Modrinth project id in a `cdn.modrinth.com/data/<id>/...` address.
fn modrinth_project(url: &str) -> String {
    url.split_once("/data/")
        .and_then(|(_, rest)| rest.split('/').next())
        .unwrap_or_default()
        .to_string()
}

fn mr_file(f: &ModpackFile) -> PackFile {
    PackFile {
        path: f.relative_path.clone(),
        sha1: f.sha1.clone(),
        size: u64::try_from(f.size).unwrap_or(0),
        project: modrinth_project(&f.url),
        file_ref: String::new(),
    }
}

fn cf_file(at: CurseForgeFileRef, file: &CfFile) -> PackFile {
    PackFile {
        path: format!("mods/{}", file.file_name),
        sha1: file.sha1.clone(),
        size: u64::try_from(file.file_length).unwrap_or(0),
        project: at.project_id.to_string(),
        file_ref: format!("{}:{}", at.project_id, at.file_id),
    }
}

async fn fetch(state: &AppState, url: &str, sha1: &str, dest: PathBuf) -> Result<(), String> {
    let req = DownloadRequest::new(url, dest)
        .with_published_hashes("", sha1)
        .with_label("Modpack update");
    state
        .downloads
        .submit(req)
        .join()
        .await
        .map(|_| ())
        .map_err(|e| format!("Couldn't download the modpack: {e}"))
}

fn read_plan(source: &str, archive: &Path, name: &str) -> Result<ModpackPlan, String> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    if source == "modrinth" {
        parse_modrinth_index(&mut zip, name)
    } else {
        parse_curseforge_manifest(&mut zip, name)
    }
    .map_err(|e| e.to_string())
}

/// The installed version's file list, for instances installed before it was
/// recorded. `None` when that version is no longer published.
async fn old_files(
    state: &AppState,
    src: &PackSource,
    api_key: &str,
    work: &Path,
) -> Result<Option<Vec<PackFile>>, String> {
    let cant = |e: gl_modpack::ModpackError| format!("Couldn't read the installed version: {e}");
    let cf = match src.source.as_str() {
        "curseforge" => Some(curseforge(state, api_key)?),
        _ => None,
    };
    let (url, sha1) = match &cf {
        Some(cf) => {
            let found = cf
                .resolve_manifest_file(number(&src.project_id)?, number(&src.file_id)?)
                .await;
            match found {
                Ok(Some(f)) => (f.download_url, f.sha1),
                Ok(None) | Err(gl_modpack::ModpackError::Status { status: 404, .. }) => {
                    return Ok(None)
                }
                Err(e) => return Err(cant(e)),
            }
        }
        None => {
            let mr = ModrinthClient::new(state.http.clone());
            match mr.get_version(&src.file_id).await.map_err(cant)? {
                Some(v) => (v.url, v.sha1),
                None => return Ok(None),
            }
        }
    };
    let archive = work.join("installed.zip");
    fetch(state, &url, &sha1, archive.clone()).await?;
    let plan = read_plan(&src.source, &archive, &src.pack_name)?;
    let mut files = read_overrides(&archive, None).map_err(|e| e.to_string())?;
    for f in &plan.files {
        let file = match (&cf, f.curseforge_ref) {
            (Some(cf), Some(at)) => {
                match cf.resolve_manifest_file(at.project_id, at.file_id).await {
                    Ok(Some(found)) if super::safe_file_name(&found.file_name).is_ok() => {
                        cf_file(at, &found)
                    }
                    Ok(_) | Err(gl_modpack::ModpackError::Status { status: 404, .. }) => continue,
                    Err(e) => return Err(cant(e)),
                }
            }
            (None, _) if !f.relative_path.is_empty() => mr_file(f),
            _ => continue,
        };
        files.retain(|o| !o.path.eq_ignore_ascii_case(&file.path));
        files.push(file);
    }
    Ok(Some(files))
}

/// Downloads everything the new version needs into `staged` and returns its
/// file list and how many files CurseForge wouldn't hand out. Any failed
/// download is an error: nothing may be changed then.
async fn stage(
    state: &AppState,
    root: &Path,
    plan: &ModpackPlan,
    cf: Option<&CurseForgeClient>,
    old: &[PackFile],
    archive: &Path,
    staged: &Path,
) -> Result<(Vec<PackFile>, usize), String> {
    let mut files = read_overrides(archive, Some(staged)).map_err(|e| e.to_string())?;
    let mut reqs = Vec::new();
    let mut blocked = 0usize;
    for f in &plan.files {
        let (file, url, sha512) = match (cf, f.curseforge_ref) {
            (Some(cf), Some(at)) => {
                let file_ref = format!("{}:{}", at.project_id, at.file_id);
                let same = old
                    .iter()
                    .find(|o| o.file_ref == file_ref)
                    .filter(|o| o.on_disk(root).is_some_and(|disk| o.matches(&disk)));
                if let Some(same) = same {
                    files.retain(|o| !o.path.eq_ignore_ascii_case(&same.path));
                    files.push(same.clone());
                    continue;
                }
                let found = cf
                    .resolve_manifest_file(at.project_id, at.file_id)
                    .await
                    .map_err(|e| format!("Couldn't look up a mod of the pack: {e}"))?;
                match found {
                    Some(found) if super::safe_file_name(&found.file_name).is_ok() => (
                        cf_file(at, &found),
                        found.download_url.clone(),
                        String::new(),
                    ),
                    _ => {
                        // Keep whatever stands in for it now.
                        blocked += 1;
                        let project = at.project_id.to_string();
                        files.extend(
                            old.iter()
                                .find(|o| o.project == project)
                                .filter(|o| o.on_disk(root).is_some_and(|d| o.matches(&d)))
                                .cloned(),
                        );
                        continue;
                    }
                }
            }
            (None, _) if !f.relative_path.is_empty() => {
                (mr_file(f), f.url.clone(), f.sha512.clone())
            }
            _ => continue,
        };
        check_path(&file.path).map_err(|e| e.to_string())?;
        files.retain(|o| !o.path.eq_ignore_ascii_case(&file.path));
        let here = !file.sha1.is_empty()
            && file.on_disk(root).is_some_and(|disk| file.matches(&disk))
            && root.join(&file.path).is_file();
        if !here {
            reqs.push(
                DownloadRequest::new(url, staged.join(&file.path))
                    .with_published_hashes(&sha512, &file.sha1)
                    .with_label(file.path.clone()),
            );
        }
        files.push(file);
    }

    let outcomes = state.downloads.download_all(reqs).await;
    let failed = outcomes.iter().filter(|o| o.is_err()).count();
    if failed > 0 {
        return Err(format!(
            "{failed} of the pack's files couldn't be downloaded. Nothing was changed."
        ));
    }
    for file in &mut files {
        let disk = staged.join(&file.path);
        let Ok(size) = std::fs::metadata(&disk).map(|m| m.len()) else {
            continue;
        };
        if file.sha1.is_empty() {
            if file.size > 0 && file.size != size {
                return Err(format!(
                    "\"{}\" arrived incomplete. Nothing was changed.",
                    file.path
                ));
            }
            file.sha1 = gl_modpack::sha1_hex_file(&disk).map_err(|e| e.to_string())?;
        }
        file.size = size;
    }
    Ok((files, blocked))
}

#[derive(Debug, Clone, Serialize)]
pub struct ModpackUpdateResult {
    pub version_name: String,
    /// Set when the instance moved to another Minecraft version.
    pub minecraft_version: Option<String>,
    /// The player's own versions of files the pack replaced, now kept in
    /// `replaced-by-pack-update/`.
    pub saved_files: usize,
    /// Mods CurseForge doesn't hand out to launchers.
    pub blocked_files: usize,
    /// The installed version is gone, so its old mods couldn't be told apart
    /// from the player's and none were removed.
    pub old_files_unknown: bool,
}

/// Brings a modpack instance to the pack's newest build. Everything is
/// downloaded and checked first; the instance is only touched once that has
/// worked, and a failed change is undone.
#[tauri::command]
pub async fn update_modpack(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    instance_id: String,
    curseforge_api_key: String,
) -> Result<ModpackUpdateResult, String> {
    let inst = find_instance(&state, &instance_id)?;
    let root = PathBuf::from(&inst.directory);
    let src = read_pack_source(&root)
        .ok_or_else(|| "This instance wasn't installed from a modpack.".to_string())?;
    let _busy = Updating::begin(&state, &inst.id)?;
    refuse_while_running(&state, &inst)?;
    let latest = newer_build(&state, &src, &inst, &curseforge_api_key)
        .await?
        .ok_or_else(|| "You already have the newest version of this pack.".to_string())?;

    let work = prepare_work_dir(&root).map_err(|e| e.to_string())?;
    let result = update_in(&app, &state, &inst, src, latest, &curseforge_api_key, &work).await;
    // After a failed change `old` may still hold originals; the next update
    // sends those to the Recycle Bin instead of deleting them.
    if result.is_ok() || !work.join("old").exists() {
        let _ = std::fs::remove_dir_all(&work);
    }
    result
}

async fn update_in(
    app: &tauri::AppHandle,
    state: &AppState,
    inst: &JavaInstance,
    src: PackSource,
    latest: Latest,
    api_key: &str,
    work: &Path,
) -> Result<ModpackUpdateResult, String> {
    let root = PathBuf::from(&inst.directory);
    let cf = match src.source.as_str() {
        "curseforge" => Some(curseforge(state, api_key)?),
        _ => None,
    };
    let (old, old_files_unknown) = if src.files.is_empty() {
        match old_files(state, &src, api_key, work).await? {
            Some(files) => (files, false),
            None => (Vec::new(), true),
        }
    } else {
        (src.files.clone(), false)
    };

    let archive = work.join("pack.zip");
    fetch(state, &latest.url, &latest.sha1, archive.clone()).await?;
    let plan = read_plan(&src.source, &archive, &src.pack_name)?;
    let staged = work.join("new");
    let (files, blocked_files) =
        stage(state, &root, &plan, cf.as_ref(), &old, &archive, &staged).await?;

    // The loader goes into the shared tree before the instance changes, so a
    // loader that can't be installed stops the update.
    let minecraft =
        Some(plan.minecraft_version.clone()).filter(|v| !v.is_empty() && *v != inst.version_id);
    let loader = match plan.loader {
        Some(l) => Some(parse_loader(l.as_str())?),
        None => None,
    };
    let wanted = Some(plan.loader_version.clone()).filter(|v| !v.is_empty());
    let mut new_loader = None;
    if let Some(kind) = loader {
        let same = minecraft.is_none()
            && inst.loader == Some(kind)
            && inst.loader_profile_id.is_some()
            && (wanted.is_none() || inst.loader_version == wanted);
        if !same {
            let mc = minecraft.as_deref().unwrap_or(&inst.version_id);
            let profile = install_loader_files(app, state, &inst.id, kind, mc, wanted.as_deref())
                .await
                .map_err(|e| format!("Couldn't install the pack's mod loader: {e}"))?;
            let version = wanted.clone().or_else(|| {
                gl_java::split_loader_profile_id(&profile).map(|(_, version, _)| version)
            });
            new_loader = Some((kind, version, profile));
        }
    }

    refuse_while_running(state, inst)?;
    if gl_settings::load()
        .map_err(|e| e.to_string())?
        .backup_before_modpack_update
    {
        snapshot_pack_before_update(&inst.id, &root)?;
    }
    let changes = pack_update::plan(&root, &old, &files).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        .to_string();
    let saved_files = pack_update::apply(&root, work, &staged, &changes, &stamp)
        .map_err(|e| format!("Couldn't update the pack: {e}"))?;

    {
        let svc = state
            .java_instances
            .lock()
            .map_err(|_| "java instance service lock poisoned".to_string())?;
        if let Some(version) = &minecraft {
            svc.set_instance_version(&inst.id, version)
                .map_err(|e| e.to_string())?;
        }
        match new_loader {
            Some((kind, version, profile)) => svc
                .set_instance_loader(&inst.id, Some(kind), version, Some(profile))
                .map_err(|e| e.to_string())?,
            // A loader is built for one Minecraft version.
            None if minecraft.is_some() => svc
                .set_instance_loader(&inst.id, None, None, None)
                .map_err(|e| e.to_string())?,
            None => {}
        }
    }

    write_pack_source(
        &root,
        &PackSource {
            file_id: latest.file_id,
            files,
            ..src
        },
    )
    .map_err(|e| format!("The pack was updated, but its record couldn't be saved: {e}"))?;

    Ok(ModpackUpdateResult {
        version_name: latest.version_name,
        minecraft_version: minecraft,
        saved_files,
        blocked_files,
        old_files_unknown,
    })
}
