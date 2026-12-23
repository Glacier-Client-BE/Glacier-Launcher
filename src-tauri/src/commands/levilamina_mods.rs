//! Thin wrappers around `gl_clients::levilamina_mods` for the "LeviLamina
//! Mods" panel (Bedrock-side LeviLamina mod-loader mod browser, distinct
//! from the Java Fabric/Forge mods panel in `java_mods.rs`). Mirrors
//! `Services/LeviLaminaModsService.cs`.
//!
//! Installs pick a release that fits the installed loader, download its client
//! archive through the shared queue, unpack it beside the mod folders and only
//! then replace the old copy.

use std::path::{Path, PathBuf};
use tauri::State;

use gl_clients::error::ClientsError;
use gl_clients::levilamina_mods::{self, LeviLaminaMod};

use crate::state::AppState;

const LIST_FAILED: &str =
    "Could not load the LeviLamina mod list. Check your internet connection and try again.";

/// The catalog, with each mod marked against the installed LeviLamina.
#[tauri::command]
pub async fn fetch_levilamina_mods(
    state: State<'_, AppState>,
) -> Result<Vec<LeviLaminaMod>, String> {
    let body = gl_clients::github::get_text_cached(&state.http, levilamina_mods::INDEX_URL)
        .await
        .map_err(|_| LIST_FAILED.to_string())?;
    let mut mods = levilamina_mods::parse_registry(&body).map_err(|_| LIST_FAILED.to_string())?;
    if let Some(loader) = installed_loader(&state) {
        for m in &mut mods {
            m.compatible = Some(levilamina_mods::version_satisfies(&loader, &m.levilamina));
        }
    }
    Ok(mods)
}

/// The installed LeviLamina's release tag, if any.
fn installed_loader(state: &AppState) -> Option<String> {
    let tag =
        std::fs::read_to_string(state.clients_dir.join("LeviLamina").join(".version")).ok()?;
    let tag = tag.trim();
    (!tag.is_empty()).then(|| tag.to_string())
}

/// Port of `LeviLaminaModsService.ModsDirectory` (:17-18). Unverified: package
/// manifests place mods in `mods/` beside the game, so the loader may not scan
/// this folder.
fn mods_root(state: &AppState) -> PathBuf {
    state.clients_dir.join("LeviLamina").join("plugins")
}

/// Holding area for disabled mods. It sits beside `plugins` rather than inside
/// it, so the loader never scans a disabled mod and no rename trick is needed.
fn disabled_root(state: &AppState) -> PathBuf {
    state
        .clients_dir
        .join("LeviLamina")
        .join("plugins_disabled")
}

/// Validates the sanitized folder name as a single plain path component and
/// returns it. Shared by the commands that delete or move a mod folder.
fn validated_folder(repo_name: &str) -> Result<String, String> {
    let folder = levilamina_mods::sanitize_folder_name(repo_name);
    if folder.trim_end_matches('.').is_empty() {
        return Err(format!("Refusing unsafe mod folder name: {repo_name:?}"));
    }
    super::safe_file_name(&folder)?;
    Ok(folder)
}

/// Written into each installed folder, which is named after the mod's manifest,
/// so it can be found again from the catalog's repo name.
const MARKER: &str = ".glacier-repo";

/// The folder under `root` holding this repo's mod. Folders installed before
/// the marker existed are named after the repo.
fn find_mod_dir(root: &Path, repo_name: &str) -> Option<PathBuf> {
    let folder = validated_folder(repo_name).ok()?;
    let marked = std::fs::read_dir(root)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .find(|dir| std::fs::read_to_string(dir.join(MARKER)).is_ok_and(|repo| repo == repo_name));
    marked.or_else(|| {
        let legacy = root.join(folder);
        (legacy.is_dir() && !legacy.join(MARKER).exists()).then_some(legacy)
    })
}

/// `"enabled"`, `"disabled"` or `"missing"` for each repo name, in the same
/// order. Enabled means the folder sits in `plugins`, disabled means it sits in
/// `plugins_disabled`.
#[tauri::command(async)]
pub fn levilamina_mod_statuses(state: State<'_, AppState>, repo_names: Vec<String>) -> Vec<String> {
    repo_names
        .iter()
        .map(|name| {
            if find_mod_dir(&mods_root(&state), name).is_some() {
                "enabled".into()
            } else if find_mod_dir(&disabled_root(&state), name).is_some() {
                "disabled".into()
            } else {
                "missing".into()
            }
        })
        .collect()
}

/// Moves an installed mod between `plugins` and `plugins_disabled`. Moving a
/// folder on the same volume is a rename, so nothing is copied or rewritten.
#[tauri::command(async)]
pub fn set_levilamina_mod_enabled(
    state: State<'_, AppState>,
    repo_owner: String,
    repo_name: String,
    enabled: bool,
) -> Result<(), String> {
    let _ = repo_owner;
    let (from_root, to_root) = if enabled {
        (disabled_root(&state), mods_root(&state))
    } else {
        (mods_root(&state), disabled_root(&state))
    };

    let Some(from) = find_mod_dir(&from_root, &repo_name) else {
        // Already in the requested state.
        if find_mod_dir(&to_root, &repo_name).is_some() {
            return Ok(());
        }
        return Err(format!("{repo_name} is not installed."));
    };
    // The folder keeps its name: the loader requires it.
    let to = to_root.join(from.file_name().ok_or("Invalid mod folder.")?);
    if to.exists() {
        return Err("Another installed mod already uses this folder name.".into());
    }
    std::fs::create_dir_all(&to_root).map_err(|e| e.to_string())?;
    std::fs::rename(from, to).map_err(|e| e.to_string())
}

/// Port of `LeviLaminaModsService.IsInstalled` (:41) — a plain
/// `Directory.Exists`. The rewrite additionally required the folder to be
/// non-empty, which would report a mod as missing after a partial extract
/// where the original reports it as present.
///
/// `repo_owner` is accepted but unused: the install path is repo-name-only,
/// matching the original. Keeping the parameter avoids a frontend change and
/// leaves room to disambiguate later without another signature break.
#[tauri::command(async)]
pub fn levilamina_mod_installed(
    state: State<'_, AppState>,
    repo_owner: String,
    repo_name: String,
) -> bool {
    let _ = repo_owner;
    find_mod_dir(&mods_root(&state), &repo_name).is_some()
}

async fn fetch_text(state: &AppState, url: &str) -> Result<String, String> {
    gl_clients::github::get_text_cached(&state.http, url)
        .await
        .map_err(|_| "Could not reach the mod catalog. Check your internet connection.".to_string())
}

/// The message alone for the errors written for the user, without the type prefix.
fn plain(error: ClientsError) -> String {
    match error {
        ClientsError::NoAssetFound(message) | ClientsError::InvalidInput(message) => message,
        ClientsError::Json(_) => "Could not read this mod's release list.".into(),
        other => other.to_string(),
    }
}

/// `lip.toml` or `tooth.json`, as one generic value.
fn parse_manifest(url: &str, body: &str) -> Result<serde_json::Value, String> {
    let parsed = if url.ends_with(".toml") {
        toml::from_str(body).map_err(|e| e.to_string())
    } else {
        serde_json::from_str(body).map_err(|e| e.to_string())
    };
    parsed.map_err(|_| "Could not read this mod's package file.".to_string())
}

/// Installs the newest release of a mod that fits the installed LeviLamina.
/// `mod_name` is the display name, used as the download-queue label.
#[tauri::command]
pub async fn download_levilamina_mod(
    state: State<'_, AppState>,
    repo_owner: String,
    repo_name: String,
    mod_name: Option<String>,
) -> Result<String, String> {
    if !levilamina_mods::is_repo_part(&repo_owner) || !levilamina_mods::is_repo_part(&repo_name) {
        return Err("This mod has an invalid name.".into());
    }
    let folder = validated_folder(&repo_name)?;

    let detail = fetch_text(
        &state,
        &levilamina_mods::detail_url(&repo_owner, &repo_name),
    )
    .await?;
    let picked = levilamina_mods::pick_version(&detail, installed_loader(&state).as_deref())
        .map_err(plain)?;
    let body = fetch_text(&state, &picked.manifest_url).await?;
    let manifest = parse_manifest(&picked.manifest_url, &body)?;
    let asset_url =
        levilamina_mods::client_asset_url(&manifest, &repo_owner, &repo_name, &picked.version)
            .map_err(plain)?;

    let tmp = std::env::temp_dir().join(format!(
        "glacier_levimod_{}_{folder}.zip",
        std::process::id()
    ));
    let label = mod_name.unwrap_or_else(|| repo_name.clone());
    let req = gl_download::DownloadRequest::new(&asset_url, &tmp).with_label(label);
    let download_result = state.downloads.submit(req).join().await;

    // Unpacked outside `plugins`, so a failure leaves the old copy untouched.
    let staging = state
        .clients_dir
        .join("LeviLamina")
        .join(format!("staging_{folder}"));
    let install = (|| -> Result<String, String> {
        download_result.map_err(|e| format!("The mod's file could not be downloaded: {e}"))?;

        let _ = std::fs::remove_dir_all(&staging);
        let file = std::fs::File::open(&tmp).map_err(|e| e.to_string())?;
        levilamina_mods::extract_mod(file, &staging).map_err(plain)?;

        let name = levilamina_mods::mod_folder_name(&staging).map_err(plain)?;
        std::fs::write(staging.join(MARKER), &repo_name).map_err(|e| e.to_string())?;

        let dest_dir = mods_root(&state).join(&name);
        let previous = find_mod_dir(&mods_root(&state), &repo_name);
        if dest_dir.exists() && previous.as_ref() != Some(&dest_dir) {
            return Err(format!(
                "Another installed mod already uses the folder {name}."
            ));
        }
        // A fresh install is enabled, so drop any disabled copy of this mod.
        for old in [previous, find_mod_dir(&disabled_root(&state), &repo_name)]
            .into_iter()
            .flatten()
        {
            std::fs::remove_dir_all(old).map_err(|e| e.to_string())?;
        }
        std::fs::create_dir_all(mods_root(&state)).map_err(|e| e.to_string())?;
        std::fs::rename(&staging, &dest_dir).map_err(|e| e.to_string())?;
        Ok(dest_dir.to_string_lossy().into_owned())
    })();

    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::remove_dir_all(&staging);
    install
}

#[tauri::command(async)]
pub fn delete_levilamina_mod(
    state: State<'_, AppState>,
    repo_owner: String,
    repo_name: String,
) -> Result<(), String> {
    let _ = repo_owner;
    // find_mod_dir only returns direct children and refuses names like `..`.
    for root in [mods_root(&state), disabled_root(&state)] {
        if let Some(dir) = find_mod_dir(&root, &repo_name) {
            std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command(async)]
pub fn open_levilamina_mods_folder(state: State<'_, AppState>) -> Result<(), String> {
    let dir = mods_root(&state);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::{find_mod_dir, parse_manifest, MARKER};

    #[test]
    fn finds_a_mod_folder_by_marker_or_legacy_name() {
        let root = std::env::temp_dir().join(format!("gl_levimods_{}", std::process::id()));
        std::fs::create_dir_all(root.join("SkinLayers3D")).unwrap();
        std::fs::create_dir_all(root.join("OldMod")).unwrap();
        std::fs::write(root.join("SkinLayers3D").join(MARKER), "3DSkinLayers").unwrap();

        assert_eq!(
            find_mod_dir(&root, "3DSkinLayers"),
            Some(root.join("SkinLayers3D"))
        );
        assert_eq!(find_mod_dir(&root, "OldMod"), Some(root.join("OldMod")));
        // A marked folder belongs to its repo only.
        assert_eq!(find_mod_dir(&root, "SkinLayers3D"), None);
        assert_eq!(find_mod_dir(&root, ".."), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reads_both_manifest_formats() {
        let toml = "format = 4\n[[variants.\"\"]]\nside = \"client\"\n";
        let value = parse_manifest("https://x/lip.toml", toml).unwrap();
        assert_eq!(value["variants"][""][0]["side"], "client");
        let value = parse_manifest("https://x/tooth.json", r#"{"variants":[]}"#).unwrap();
        assert!(value["variants"].is_array());
        assert!(parse_manifest("https://x/lip.toml", "404: Not Found").is_err());
    }
}
