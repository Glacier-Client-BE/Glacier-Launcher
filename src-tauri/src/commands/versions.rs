//! Commands backing the "Versions" panel: Latite's versioned GitHub
//! releases, and the vanilla Bedrock version browser (installable builds
//! resolved through the Windows Update SOAP protocol — see
//! `gl_bedrock::wu`, ported from `Services/VanillaVersionService.cs`'s
//! WU-facing methods).

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use gl_bedrock::wu::WuVersion;
use gl_clients::latite::LatiteVersion;
use tauri::State;

use crate::state::AppState;

fn vanilla_bedrock_versions_dir() -> PathBuf {
    gl_settings::launcher_root().join("mc-bedrock-versions")
}

pub fn vanilla_bedrock_version_dir(version: &str) -> PathBuf {
    vanilla_bedrock_versions_dir().join(version)
}

fn latite_dir(state: &AppState) -> PathBuf {
    state.clients_dir.join("Latite")
}

fn latite_dll_path(state: &AppState, tag: &str) -> PathBuf {
    latite_dir(state).join(gl_clients::latite::dll_file_name(tag))
}

/// Lists Latite's versioned GitHub releases, newest first as returned by
/// the API. Mirrors `GameLauncher.GetVersionsAsync`.
#[tauri::command]
pub async fn list_latite_versions(
    state: State<'_, AppState>,
) -> Result<Vec<LatiteVersion>, String> {
    gl_clients::latite::list_versions(&state.http)
        .await
        .map_err(|e| e.to_string())
}

/// Which of these Latite releases are downloaded.
#[tauri::command(async)]
pub fn installed_latite_versions(state: State<'_, AppState>, tags: Vec<String>) -> Vec<String> {
    tags.into_iter()
        .filter(|tag| latite_dll_path(&state, tag).is_file())
        .collect()
}

/// Downloads a specific Latite release's `.dll` asset. Mirrors
/// `GameLauncher.DownloadVersionAsync`. Returns the local DLL path so the
/// frontend can hand it straight to `inject_bedrock_client`.
#[tauri::command]
pub async fn download_latite_version(
    state: State<'_, AppState>,
    tag: String,
    download_url: String,
) -> Result<String, String> {
    if download_url.is_empty() {
        return Err(
            "This version has no download URL. Refresh the versions list and try again.".into(),
        );
    }

    let dest = latite_dll_path(&state, &tag);
    let req =
        gl_download::DownloadRequest::new(&download_url, &dest).with_label(format!("Latite {tag}"));
    let handle = state.downloads.submit(req);
    handle.join().await.map_err(|e| e.to_string())?;

    Ok(dest.to_string_lossy().into_owned())
}

/// Deletes a downloaded Latite release DLL. Mirrors `GameLauncher.DeleteVersion`.
#[tauri::command(async)]
pub fn delete_latite_version(state: State<'_, AppState>, tag: String) -> Result<(), String> {
    super::safe_file_name(&gl_clients::latite::dll_file_name(&tag))?;
    let path = latite_dll_path(&state, &tag);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The Latite to play with: the one downloaded last. `None` when there is none.
#[tauri::command(async)]
pub fn latite_client_path(state: State<'_, AppState>) -> Option<String> {
    std::fs::read_dir(latite_dir(&state))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dll")))
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
        .map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command(async)]
pub fn latite_version_dll_path(state: State<'_, AppState>, tag: String) -> String {
    latite_dll_path(&state, &tag).to_string_lossy().into_owned()
}

/// Mirrors `VanillaVersionService.EnsureDiskSpace`: requires 4x the download
/// size free (room for the temp `.appx` plus its extracted contents plus
/// slack), erroring out before the download starts rather than partway
/// through. `download_bytes <= 0` (unknown size) is a no-op, same as C#.
fn ensure_disk_space(path: &std::path::Path, download_bytes: i64) -> Result<(), String> {
    if download_bytes <= 0 {
        return Ok(());
    }
    let Some(free) = available_free_space(path) else {
        // Matches the C#'s `catch { }` around the whole check: if we can't
        // determine free space, don't block the download over it.
        return Ok(());
    };
    let required = (download_bytes as u64).saturating_mul(4);
    if free < required {
        let gb = |b: u64| b as f64 / 1_073_741_824.0;
        return Err(format!(
            "Not enough free space — about {:.1} GB is needed and {:.1} GB is available.",
            gb(required),
            gb(free)
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn available_free_space(path: &std::path::Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            dir_name: *const u16,
            free_bytes_avail: *mut u64,
            total_bytes: *mut u64,
            total_free_bytes: *mut u64,
        ) -> i32;
    }

    let absolute = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let wide: Vec<u16> = absolute
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut free = 0u64;
    let mut total = 0u64;
    let mut total_free = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut total_free) };
    if ok != 0 {
        Some(free)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn available_free_space(_path: &std::path::Path) -> Option<u64> {
    None
}

fn version_cache_path() -> PathBuf {
    gl_settings::launcher_root()
        .join("cache")
        .join("mc-versions.json")
}

/// Persists the merged version list so a total fetch failure (offline, all
/// three sources unreachable) can still show the last-known list instead of
/// an empty one. Mirrors `SaveVersionCache` — best-effort, errors ignored.
fn save_version_cache(versions: &[WuVersion]) {
    let path = version_cache_path();
    let Some(dir) = path.parent() else { return };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    if let Ok(json) = serde_json::to_string_pretty(versions) {
        let _ = std::fs::write(&path, json);
    }
}

/// Mirrors `LoadVersionCache` — a missing/corrupt cache file is not an
/// error, it just means "nothing to fall back to".
fn load_version_cache() -> Vec<WuVersion> {
    let Ok(text) = std::fs::read_to_string(version_cache_path()) else {
        return Vec::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

/// Lists installable vanilla Bedrock builds from all three sources, merged.
/// Mirrors `VanillaVersionService.GetVersionsAsync` (:49-99).
///
/// Windows Update alone stops at 1.21.120 — after the GDK move newer builds
/// were never published there — and WU's live sync only returns *currently
/// offered* updates, dropping builds it has stopped offering. The community
/// version-ID database (`community_db`) and the community GDK archive
/// (`gdk`) each fill in a different gap. Merge key is `version|channel`,
/// matching the C# `MergeKey`; sources are merged in the same order the C#
/// applies them (community DB, then Store/WU, then GDK archive), so a later
/// source wins a tie exactly as `merged[MergeKey(v)] = v` does.
///
/// Any subset of sources failing is survivable: whatever the others returned
/// is still shown. If *all three* fail (or all return empty), the last
/// successfully merged list is loaded from disk instead of showing nothing.
#[tauri::command]
pub async fn list_vanilla_bedrock_versions(
    state: State<'_, AppState>,
) -> Result<Vec<ListedVersion>, String> {
    use std::collections::HashMap;

    let cache = gl_download::TextCache::new(gl_settings::launcher_root().join("cache"));
    let community = gl_bedrock::community_db::list_versions_cached(&state.http, &cache).await;
    let wu = match gl_bedrock::wu::client() {
        Ok(client) => gl_bedrock::wu::list_versions(&client).await,
        Err(e) => Err(gl_bedrock::BedrockError::Wu(format!(
            "TLS setup failed: {e}"
        ))),
    };
    let gdk = gl_bedrock::gdk::list_versions(&state.http).await;

    let mut errors = Vec::new();
    if let Err(e) = &community {
        errors.push(format!("Community DB failed: {e}"));
    }
    if let Err(e) = &wu {
        errors.push(e.to_string());
    }
    if let Err(e) = &gdk {
        errors.push(format!("GDK archive failed: {e}"));
    }

    let mut merged: HashMap<String, WuVersion> = HashMap::new();
    for v in community
        .unwrap_or_default()
        .into_iter()
        .chain(wu.unwrap_or_default())
        .chain(gdk.unwrap_or_default())
    {
        merge_version(&mut merged, v);
    }

    let mut versions: Vec<WuVersion> = merged.into_values().collect();
    versions.sort_by_key(|v| std::cmp::Reverse(gl_bedrock::wu::version_key(&v.version)));

    if !versions.is_empty() {
        save_version_cache(&versions);
        Ok(versions.into_iter().map(ListedVersion::from).collect())
    } else {
        let cached = load_version_cache();
        if !cached.is_empty() {
            Ok(cached.into_iter().map(ListedVersion::from).collect())
        } else if !errors.is_empty() {
            Err(errors.join(" | "))
        } else {
            Ok(Vec::new())
        }
    }
}

/// A build as listed: the version's own fields plus whether it can be installed.
#[derive(serde::Serialize)]
pub struct ListedVersion {
    #[serde(flatten)]
    version: WuVersion,
    installable: bool,
    reason: &'static str,
}

impl From<WuVersion> for ListedVersion {
    fn from(version: WuVersion) -> Self {
        let block = gl_bedrock::gdk::install_block(&version);
        Self {
            installable: block.is_none(),
            reason: block.unwrap_or_default(),
            version,
        }
    }
}

/// A later source wins a tie, except that it may not replace an installable
/// build with one that cannot be installed.
fn merge_version(merged: &mut std::collections::HashMap<String, WuVersion>, v: WuVersion) {
    let key = merge_key(&v);
    let worse = gl_bedrock::gdk::install_block(&v).is_some()
        && merged
            .get(&key)
            .is_some_and(|old| gl_bedrock::gdk::install_block(old).is_none());
    if !worse {
        merged.insert(key, v);
    }
}

/// Port of `VanillaVersionService.MergeKey` (:119) — `Version|Channel`,
/// compared case-insensitively as the C# dictionary is.
fn merge_key(v: &WuVersion) -> String {
    format!("{}|{}", v.version.to_lowercase(), v.channel.to_lowercase())
}

/// The vanilla Bedrock builds that are downloaded and extracted. One call for
/// the whole list: asking per version took 830 calls to open one screen.
#[tauri::command(async)]
pub fn installed_vanilla_bedrock_versions() -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(vanilla_bedrock_versions_dir()) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.path().join("AppxManifest.xml").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// Downloads and extracts a vanilla Bedrock build's `.appx` package.
/// Mirrors `VanillaVersionService.DownloadVersionAsync`. Returns the local
/// extracted directory (containing `AppxManifest.xml`) so the frontend can
/// hand it to `switch_vanilla_bedrock_version`.
#[tauri::command]
pub async fn download_vanilla_bedrock_version(
    state: State<'_, AppState>,
    version: WuVersion,
) -> Result<String, String> {
    // Port of the `IsGdk` branch in `DownloadVersionAsync` (:204-218): archive
    // entries carry a direct URL and a published hash; Windows Update entries
    // resolve theirs from the update id and have nothing to verify against.
    // GDK entries fail closed: no usable published digest means no install.
    if let Some(reason) = gl_bedrock::gdk::install_block(&version) {
        return Err(reason.to_string());
    }
    let is_gdk = version.source.eq_ignore_ascii_case(gl_bedrock::gdk::SOURCE);
    let (url, gdk_sha) = if is_gdk {
        let sha = gl_bedrock::gdk::require_sha256(&version).map_err(|e| e.to_string())?;
        (version.download_url.clone(), Some(sha))
    } else {
        let wu_client = gl_bedrock::wu::client().map_err(|e| e.to_string())?;
        let resolved = gl_bedrock::wu::get_download_url(&wu_client, &version.update_id)
            .await
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Could not resolve a download URL for this version.".to_string())?;
        (resolved, None)
    };

    let versions_dir = vanilla_bedrock_versions_dir();
    std::fs::create_dir_all(&versions_dir).map_err(|e| e.to_string())?;

    ensure_disk_space(&versions_dir, version.size_bytes as i64)?;

    let temp_file = versions_dir.join(format!("{}.appx.tmp", version.version));
    let version_dir = vanilla_bedrock_version_dir(super::safe_file_name(&version.version)?);

    let mut req = gl_download::DownloadRequest::new(&url, &temp_file)
        .with_label(format!("Bedrock {}", version.version));
    if version.size_bytes > 0 {
        req = req.with_known_total_bytes(version.size_bytes);
    }
    if let Some(sha) = &gdk_sha {
        // The archive is a third-party mirror, so its published hash is the
        // only integrity check available; the C# passes it the same way.
        req = req.with_sha256(sha.clone());
    }
    if is_gdk {
        req = req.with_mirrors(gl_bedrock::gdk::mirror_addresses(&version));
    }
    let handle = state.downloads.submit(req);
    handle.join().await.map_err(|e| e.to_string())?;

    let staging_dir = versions_dir.join(format!("{}.staging", version.version));
    if staging_dir.exists() {
        let _ = std::fs::remove_dir_all(&staging_dir);
    }

    // A GDK archive is hashed again here, independently of the download queue
    // (which skips some digests), and is unpacked only on an exact match.
    let extract_result = match &gdk_sha {
        Some(sha) => gl_bedrock::gdk::verify_and_extract(&temp_file, sha, &staging_dir),
        None => gl_bedrock::wu::extract_appx(&temp_file, &staging_dir),
    };
    let _ = std::fs::remove_file(&temp_file);
    extract_result.map_err(|e| e.to_string())?;

    if version_dir.exists() {
        std::fs::remove_dir_all(&version_dir).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&staging_dir, &version_dir).map_err(|e| e.to_string())?;

    Ok(version_dir.to_string_lossy().into_owned())
}

/// Deletes a downloaded vanilla Bedrock build's extracted files. Mirrors
/// `VanillaVersionService.DeleteVersion`.
#[tauri::command(async)]
pub fn delete_vanilla_bedrock_version(version: String) -> Result<(), String> {
    let dir = vanilla_bedrock_version_dir(super::safe_file_name(&version)?);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Makes a downloaded Bedrock build the installed one. The window saves
/// `ActiveVanillaVersion` afterwards.
#[tauri::command(async)]
pub fn switch_vanilla_bedrock_version(version: String) -> Result<(), String> {
    let manifest =
        vanilla_bedrock_version_dir(super::safe_file_name(&version)?).join("AppxManifest.xml");
    if !manifest.is_file() {
        return Err("Version not downloaded. Download it first.".into());
    }
    if gl_settings::load()
        .map_err(|e| e.to_string())?
        .backup_before_version_switch
    {
        super::bedrock::snapshot_live_before("Pre-version-switch")?;
    }
    switch_installed_build(&manifest)
}

/// Checks everything Windows would refuse later, then switches. The installed
/// game is removed on the way, so no check may come after that.
pub(crate) fn switch_installed_build(manifest: &std::path::Path) -> Result<(), String> {
    if super::launch::is_bedrock_game_running() {
        return Err("Close Minecraft first, then switch versions.".into());
    }
    if !super::system::developer_mode_on() {
        return Err("Windows needs Developer Mode for this. Turn it on in Windows Settings > System > For developers, then try again. Nothing was changed.".into());
    }
    gl_bedrock::wu::switch_to_build(manifest).map_err(|e| e.to_string())
}

/// The installed Minecraft Bedrock build for the footer's version chip.
#[tauri::command(async)]
pub fn installed_bedrock_version() -> gl_launch::bedrock::InstalledBedrockVersion {
    gl_launch::bedrock::installed_version()
}

/// The memory suggested for an instance on this PC. It changes nothing.
#[tauri::command(async)]
pub fn recommended_java_memory(
    state: State<'_, AppState>,
    id: String,
) -> Result<gl_java::memory::Recommendation, String> {
    let instance = state
        .java_instances
        .lock()
        .map_err(|_| "java instance service lock poisoned".to_string())?
        .get(&id)
        .ok_or_else(|| format!("Java instance not found: {id}"))?;
    let version = if instance.version_id.is_empty() {
        gl_settings::load()
            .map_err(|e| e.to_string())?
            .java_active_version
    } else {
        instance.version_id.clone()
    };
    let modded = !matches!(
        instance.loader,
        None | Some(gl_java::ModLoaderKind::Vanilla)
    );
    let mods = gl_java::memory::count_mods(&PathBuf::from(&instance.directory).join("mods"));
    let total_ram = super::launch::ram_mb().map_or(0, |(total, _)| total);
    Ok(gl_java::memory::recommend(
        total_ram, &version, modded, mods,
    ))
}

/// Remote changelog text file. Sections are `[bedrock]`, `[java]` or
/// `[latite]`; each `## <version>` line starts an entry whose following lines
/// are its notes.
const RELEASE_NOTES_URL: &str =
    "https://raw.githubusercontent.com/PepeOnGithub/MinecraftLauncher/main/release-notes.txt";
const RELEASE_NOTES_TTL: Duration = Duration::from_secs(6 * 60 * 60);

/// Release notes keyed `<section>:<version>` (for example `java:1.21.4`).
/// Notes are optional, so a failed fetch with no cached copy yields an empty
/// map rather than an error that would block the version lists.
#[tauri::command]
pub async fn list_version_release_notes(
    state: State<'_, AppState>,
) -> Result<HashMap<String, String>, String> {
    Ok(load_release_notes(state.http.clone()).await)
}

async fn load_release_notes(http: reqwest::Client) -> HashMap<String, String> {
    let cache = gl_download::TextCache::new(gl_settings::launcher_root().join("cache"));
    if let Some(body) = cache.get_fresh(RELEASE_NOTES_URL, RELEASE_NOTES_TTL) {
        return parse_release_notes(&body);
    }
    let fetched = match http.get(RELEASE_NOTES_URL).send().await {
        Ok(resp) => resp.error_for_status().ok(),
        Err(_) => None,
    };
    let body = match fetched {
        Some(resp) => resp.text().await.ok(),
        None => None,
    };
    match body {
        Some(text) => {
            let _ = cache.store(RELEASE_NOTES_URL, &text);
            parse_release_notes(&text)
        }
        None => cache
            .get_stale(RELEASE_NOTES_URL)
            .map(|b| parse_release_notes(&b))
            .unwrap_or_default(),
    }
}

/// Parses the release-notes text format described on [`RELEASE_NOTES_URL`].
/// Entries with empty bodies are dropped.
pub fn parse_release_notes(text: &str) -> HashMap<String, String> {
    fn finish(current: Option<(String, Vec<&str>)>, out: &mut HashMap<String, String>) {
        if let Some((key, lines)) = current {
            let body = lines.join("\n").trim().to_string();
            if !body.is_empty() {
                out.insert(key, body);
            }
        }
    }

    let mut out = HashMap::new();
    let mut section = String::new();
    let mut current: Option<(String, Vec<&str>)> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            finish(current.take(), &mut out);
            section = name.trim().to_ascii_lowercase();
        } else if let Some(id) = trimmed.strip_prefix("## ") {
            finish(current.take(), &mut out);
            current = Some((format!("{section}:{}", id.trim()), Vec::new()));
        } else if let Some((_, lines)) = current.as_mut() {
            lines.push(line.trim_end());
        }
    }
    finish(current.take(), &mut out);
    out
}

#[cfg(test)]
mod listing_tests {
    use super::{merge_version, ListedVersion, WuVersion};

    #[test]
    fn an_unpackable_mirror_entry_does_not_hide_an_installable_build() {
        let update = WuVersion {
            version: "1.21.100.0".into(),
            channel: "Release".into(),
            update_id: "abc".into(),
            ..Default::default()
        };
        let mirror = WuVersion {
            source: "gdk".into(),
            update_id: String::new(),
            download_url: "http://x/a.msixvc".into(),
            ..update.clone()
        };
        let mut merged = std::collections::HashMap::new();
        merge_version(&mut merged, update);
        merge_version(&mut merged, mirror.clone());
        assert_eq!(merged.values().next().unwrap().update_id, "abc");

        let json = serde_json::to_value(ListedVersion::from(mirror)).unwrap();
        assert_eq!(json["installable"], false);
        assert_eq!(json["version"], "1.21.100.0");
        assert!(!json["reason"].as_str().unwrap().is_empty());
    }
}

#[cfg(test)]
mod release_notes_tests {
    use super::parse_release_notes;

    #[test]
    fn parses_sections_and_entries() {
        let text = "[java]\n## 1.21.4\nFixed crash\n\nMore detail\n## 1.21.5\n\n[bedrock]\n## 1.26.0\nNew stuff\n";
        let map = parse_release_notes(text);
        assert_eq!(
            map.get("java:1.21.4").map(String::as_str),
            Some("Fixed crash\n\nMore detail")
        );
        assert!(!map.contains_key("java:1.21.5"));
        assert_eq!(
            map.get("bedrock:1.26.0").map(String::as_str),
            Some("New stuff")
        );
    }
}
