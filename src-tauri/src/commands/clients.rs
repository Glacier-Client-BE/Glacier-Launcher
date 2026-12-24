use std::path::PathBuf;

use gl_clients::levilamina::LeviLaminaRelease;
use gl_clients::oderso::DllEntry as OderSoDllEntry;
use tauri::State;

use crate::state::AppState;

#[tauri::command]
pub async fn path_exists(path: String) -> bool {
    PathBuf::from(path).exists()
}

/// Windows reports `ACCESS_DENIED` (not a sharing violation) when deleting or
/// overwriting a DLL that's currently mapped into a running process — e.g.
/// the game is open with this client actively injected. The raw OS error
/// ("Access is denied. (os error 5)") gives the user no idea what to do
/// about it; this names the actual, fixable cause instead.
fn friendly_file_error(e: &std::io::Error, file_name: &str) -> String {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        format!(
            "Couldn't access {file_name} — it's likely still loaded by a running Minecraft session. Close the game, then try again."
        )
    } else {
        e.to_string()
    }
}

/// Same idea as [`friendly_file_error`], for errors surfaced through the
/// download queue (`gl_download::DownloadError`) rather than a bare
/// `std::io::Error` — unwraps through `RetriesExhausted` to find the
/// underlying I/O error, if any.
fn friendly_download_error(e: &gl_download::DownloadError, file_name: &str) -> String {
    fn io_source(e: &gl_download::DownloadError) -> Option<&std::io::Error> {
        match e {
            gl_download::DownloadError::Io { source, .. } => Some(source),
            gl_download::DownloadError::RetriesExhausted { source, .. } => io_source(source),
            _ => None,
        }
    }
    match io_source(e) {
        Some(io) if io.kind() == std::io::ErrorKind::PermissionDenied => format!(
            "Couldn't write {file_name} — it's likely still loaded by a running Minecraft session. Close the game, then try again."
        ),
        _ => e.to_string(),
    }
}

#[tauri::command]
pub async fn fetch_levilamina_release(
    state: State<'_, AppState>,
) -> Result<LeviLaminaRelease, String> {
    gl_clients::levilamina::fetch_latest_release(&state.http)
        .await
        .map_err(levilamina_error)
}

#[tauri::command]
pub async fn check_flarial_dll_up_to_date(
    state: State<'_, AppState>,
    dll_path: String,
) -> Result<bool, String> {
    let remote = gl_clients::flarial::fetch_remote_hash(&state.http)
        .await
        .map_err(|e| e.to_string())?;
    let local =
        gl_clients::flarial::local_hash(&PathBuf::from(dll_path)).map_err(|e| e.to_string())?;
    Ok(gl_clients::flarial::is_up_to_date(&local, &remote))
}

#[derive(serde::Serialize)]
pub struct ClientSupport {
    /// `None` when the client's makers don't publish it, or it can't be read.
    supported: Option<bool>,
    /// The Minecraft versions it works with, newest first.
    versions: Vec<String>,
    /// The Minecraft that is installed, for example "1.26.71".
    installed: String,
}

/// Whether a client works with the installed Minecraft, by what its own makers
/// publish. Only Flarial and LeviLamina do; for the rest nothing is claimed.
#[tauri::command]
pub async fn client_support(
    state: State<'_, AppState>,
    client: String,
) -> Result<ClientSupport, String> {
    let package = gl_launch::bedrock::installed_version();
    let short = gl_launch::bedrock::short_version(&package.display_version);
    let mut out = ClientSupport {
        supported: None,
        versions: Vec::new(),
        installed: short.clone().unwrap_or_default(),
    };
    // Clients are made for the release; nobody lists Preview builds.
    if !package.installed || package.is_preview {
        return Ok(out);
    }
    match client.as_str() {
        "flarial" => {
            let url = gl_clients::flarial::SUPPORTED_URL;
            if let Ok(list) = gl_clients::github::get_text_cached(&state.http, url).await {
                out.supported = gl_clients::flarial::supports(&list, &package.display_version);
                out.versions = serde_json::from_str(&list).unwrap_or_default();
                out.versions.reverse();
            }
        }
        "levilamina" => {
            let versions = list_levilamina_versions(state).await?;
            let target = versions
                .into_iter()
                .find(|v| v.installed)
                .and_then(|v| v.minecraft);
            if let (Some(target), Some(short)) = (target, short) {
                out.supported = Some(target == short);
                out.versions = vec![target];
            }
        }
        _ => {}
    }
    Ok(out)
}

fn flarial_path(state: &AppState) -> PathBuf {
    state
        .clients_dir
        .join("Flarial")
        .join(gl_clients::flarial::FILE_NAME)
}

/// Downloads (or re-downloads) the Flarial client DLL, verifying it against
/// the published release hash. Mirrors `FlarialService.DownloadAsync`.
#[tauri::command]
pub async fn download_flarial_client(state: State<'_, AppState>) -> Result<String, String> {
    let remote_hash = gl_clients::flarial::fetch_remote_hash(&state.http)
        .await
        .map_err(|e| e.to_string())?;
    let dest = flarial_path(&state);
    // Download beside the DLL first, so a failed or mismatched download never
    // touches the working copy. Only a verified file gets swapped in.
    let staging = dest.with_file_name(format!("{}.dl", gl_clients::flarial::FILE_NAME));

    let req = gl_download::DownloadRequest::new(gl_clients::flarial::DOWNLOAD_URL, &staging)
        .with_sha256(remote_hash.clone())
        .with_label("Flarial Client");
    let handle = state.downloads.submit(req);
    handle
        .join()
        .await
        .map_err(|e| friendly_download_error(&e, gl_clients::flarial::FILE_NAME))?;

    gl_clients::dll_history::install_keeping_previous(&dest, &staging)
        .map_err(|e| friendly_file_error_client(&e, gl_clients::flarial::FILE_NAME))?;
    let _ = gl_clients::client_updates::record_version(
        &versions_sidecar(&state),
        gl_clients::client_updates::FLARIAL,
        &remote_hash,
    );

    Ok(dest.to_string_lossy().into_owned())
}

/// Where the installed-version sidecar for background update checks lives.
fn versions_sidecar(state: &AppState) -> PathBuf {
    state.clients_dir.join("client-versions.json")
}

fn friendly_file_error_client(e: &gl_clients::ClientsError, file_name: &str) -> String {
    match e {
        gl_clients::ClientsError::Io(io) => friendly_file_error(io, file_name),
        other => other.to_string(),
    }
}

/// Status for every tracked client (Latite, Flarial, OderSo, LeviLamina,
/// Horizon). Each client is checked separately, so one failing source gets
/// its own error row instead of failing the whole list. The frontend polls
/// this in the background; GitHub responses are cached for 5 minutes.
#[tauri::command]
pub async fn check_client_updates(
    state: State<'_, AppState>,
) -> Result<Vec<gl_clients::client_updates::ClientUpdateInfo>, String> {
    let sidecar = versions_sidecar(&state);
    let mut out = Vec::with_capacity(gl_clients::client_updates::ALL_CLIENTS.len());
    for client in gl_clients::client_updates::ALL_CLIENTS {
        out.push(gl_clients::client_updates::check_client(&state.http, &sidecar, client).await);
    }
    Ok(out)
}

/// Swaps a client DLL with its kept previous version (one click undo). Calling
/// it again undoes the rollback. Only Flarial keeps a previous copy so far,
/// since the other installers live in code paths that don't keep one yet.
#[tauri::command]
pub fn rollback_client_dll(state: State<'_, AppState>, client: String) -> Result<(), String> {
    let dll = match client.as_str() {
        gl_clients::client_updates::FLARIAL => flarial_path(&state),
        other => return Err(format!("{other} doesn't keep a previous version yet")),
    };
    gl_clients::dll_history::rollback(&dll).map_err(|e| e.to_string())?;
    // Keep the recorded version in step with the file that is now active.
    let active = gl_clients::flarial::local_hash(&dll).ok();
    if let Some(hash) = active {
        let _ = gl_clients::client_updates::record_version(
            &versions_sidecar(&state),
            gl_clients::client_updates::FLARIAL,
            &hash,
        );
    }
    Ok(())
}

#[tauri::command]
pub async fn flarial_client_path(state: State<'_, AppState>) -> Result<String, String> {
    Ok(flarial_path(&state).to_string_lossy().into_owned())
}

/// Whether the Flarial DLL is actually present on disk. `flarial_client_path`
/// returns the intended path whether or not it exists, so it can't answer
/// this. Mirrors `oderso_client_installed`; together they drive the top-bar
/// Clients badge (`clientsHasBadge` in `Home.razor.cs:363`).
#[tauri::command]
pub fn flarial_client_installed(state: State<'_, AppState>) -> bool {
    flarial_path(&state).is_file()
}

#[tauri::command]
pub async fn delete_flarial_client(state: State<'_, AppState>) -> Result<(), String> {
    let path = flarial_path(&state);
    if path.exists() {
        std::fs::remove_file(&path)
            .map_err(|e| friendly_file_error(&e, gl_clients::flarial::FILE_NAME))?;
    }
    Ok(())
}

fn oderso_dll_path(state: &AppState, entry: &OderSoDllEntry) -> PathBuf {
    state
        .clients_dir
        .join("OderSo")
        .join(format!("OderSo_{}", entry.name))
}

fn oderso_dir(state: &AppState) -> PathBuf {
    state.clients_dir.join("OderSo")
}

/// `OderSo.ver`, holding `<name>|<sha>` for the entry the user last set
/// active. Port of `OderSoService.VerPath` - the same single-line pipe format
/// so an existing install keeps working.
fn oderso_ver_path(state: &AppState) -> PathBuf {
    oderso_dir(state).join("OderSo.ver")
}

/// Port of `GetStoredEntry`: returns `(name, sha)` for the active entry, or
/// `None` when the file is missing or malformed. Never errors - a corrupt
/// marker means "nothing active", exactly as the C# `catch { return null; }`.
fn oderso_stored_entry(state: &AppState) -> Option<(String, String)> {
    let text = std::fs::read_to_string(oderso_ver_path(state)).ok()?;
    let mut parts = text.trim().split('|');
    let name = parts.next()?.to_string();
    let sha = parts.next()?.to_string();
    Some((name, sha))
}

fn oderso_entry_path(state: &AppState, name: &str) -> PathBuf {
    oderso_dir(state).join(format!("OderSo_{name}"))
}

/// Which OderSo DLL is currently marked active, by repo file name. Port of
/// `GetActiveEntry().Name`; the Versions panel draws the `Active` badge and
/// `oderso-active-row` class from this.
#[tauri::command]
pub fn active_oderso_dll(state: State<'_, AppState>) -> Option<String> {
    oderso_stored_entry(&state).map(|(name, _)| name)
}

/// Which of these OderSo files are downloaded.
#[tauri::command(async)]
pub fn installed_oderso_dlls(state: State<'_, AppState>, names: Vec<String>) -> Vec<String> {
    names
        .into_iter()
        .filter(|name| oderso_entry_path(&state, name).is_file())
        .collect()
}

/// Downloads one specific repo entry. Port of `DownloadEntryAsync`.
///
/// Distinct from [`download_oderso_client`], which is
/// `InstallOrUpdateAsync`'s "grab the newest" path: that one ignores which row
/// the user clicked, so the Versions panel needs this to honour the choice.
#[tauri::command]
pub async fn download_oderso_dll(
    state: State<'_, AppState>,
    name: String,
) -> Result<String, String> {
    let entries = gl_clients::oderso::list_dlls(&state.http)
        .await
        .map_err(|e| e.to_string())?;
    let entry = entries
        .into_iter()
        .find(|e| e.name == name)
        .ok_or_else(|| format!("'{name}' is no longer listed in MasonOderSo/oderso-data."))?;

    let dest = oderso_dll_path(&state, &entry);
    let req = gl_download::DownloadRequest::new(gl_clients::oderso::raw_url(&entry), &dest)
        .with_known_total_bytes(entry.size)
        .with_label(format!("OderSo {}", entry.name));
    let handle = state.downloads.submit(req);
    handle
        .join()
        .await
        .map_err(|e| friendly_download_error(&e, &entry.name))?;

    Ok(dest.to_string_lossy().into_owned())
}

/// Marks one entry active and returns its DLL path, ready to inject. Port of
/// `SetActiveEntry` plus `GetEntryFilePath`, which `HandleOderSoEntryLaunch`
/// calls back to back.
#[tauri::command]
pub async fn set_active_oderso_dll(
    state: State<'_, AppState>,
    name: String,
) -> Result<String, String> {
    let path = oderso_entry_path(&state, &name);
    if !path.is_file() {
        return Err(format!("'{name}' is not downloaded."));
    }

    // The sha comes from the live listing so the stored marker stays
    // comparable with `IsUpToDateAsync`; a listing failure must not stop the
    // user launching a DLL they already have, so it degrades to an empty sha.
    let sha = gl_clients::oderso::list_dlls(&state.http)
        .await
        .ok()
        .and_then(|entries| entries.into_iter().find(|e| e.name == name))
        .map(|e| e.sha)
        .unwrap_or_default();

    let dir = oderso_dir(&state);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(oderso_ver_path(&state), format!("{name}|{sha}")).map_err(|e| e.to_string())?;

    Ok(path.to_string_lossy().into_owned())
}

/// Deletes one entry's DLL, and clears the active marker if it pointed at it.
/// Port of `DeleteEntry`. A missing file is not an error - the row just ends
/// up in the state the caller wanted.
#[tauri::command]
pub async fn delete_oderso_dll(state: State<'_, AppState>, name: String) -> Result<(), String> {
    super::safe_file_name(&name)?;
    let path = oderso_entry_path(&state, &name);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| friendly_file_error(&e, &name))?;
    }
    if let Some((stored, _)) = oderso_stored_entry(&state) {
        if stored == name {
            let _ = std::fs::remove_file(oderso_ver_path(&state));
        }
    }
    Ok(())
}

/// Whether the active OderSo entry's sha still matches the newest listed
/// entry. Mirrors `OderSoService.IsUpToDateAsync`: nothing active or nothing
/// downloaded reports not-up-to-date, and a listing failure fails open
/// (reports up-to-date) so a network hiccup doesn't nag the user, exactly
/// like the C# `catch { return true; }`.
#[tauri::command]
pub async fn check_oderso_up_to_date(state: State<'_, AppState>) -> Result<bool, String> {
    let Some((name, sha)) = oderso_stored_entry(&state) else {
        return Ok(false);
    };
    if !oderso_entry_path(&state, &name).is_file() {
        return Ok(false);
    }
    let up_to_date = gl_clients::oderso::list_dlls(&state.http)
        .await
        .ok()
        .and_then(|entries| entries.into_iter().next())
        .map(|latest| latest.sha == sha)
        .unwrap_or(true);
    Ok(up_to_date)
}

/// Lists the `.dll` releases published in the OderSo data repo, newest first.
/// Mirrors `OderSoService.ListDllsAsync`.
#[tauri::command]
pub async fn list_oderso_dlls(state: State<'_, AppState>) -> Result<Vec<OderSoDllEntry>, String> {
    gl_clients::oderso::list_dlls(&state.http)
        .await
        .map_err(|e| e.to_string())
}

/// Downloads the latest OderSo client DLL. Mirrors `OderSoService.DownloadAsync`.
///
/// Must also write the `OderSo.ver` active marker, the same as
/// `set_active_oderso_dll` does — `check_oderso_up_to_date` (the Clients
/// panel's "Update available" badge) reads that marker via
/// `oderso_stored_entry`, and reports "not up to date" whenever it's
/// missing. This is the Clients panel's primary install/update button, so
/// without writing the marker here, using it left the badge permanently
/// stuck on "Update available" even immediately after downloading the
/// newest release - the Versions panel's per-row `set_active_oderso_dll`
/// was the only path that ever wrote it.
#[tauri::command]
pub async fn download_oderso_client(state: State<'_, AppState>) -> Result<String, String> {
    let entries = gl_clients::oderso::list_dlls(&state.http)
        .await
        .map_err(|e| e.to_string())?;
    let entry = entries
        .into_iter()
        .next()
        .ok_or_else(|| "No .dll files found in MasonOderSo/oderso-data.".to_string())?;

    let dest = oderso_dll_path(&state, &entry);
    let req = gl_download::DownloadRequest::new(gl_clients::oderso::raw_url(&entry), &dest)
        .with_known_total_bytes(entry.size)
        .with_label("OderSo Client");
    let handle = state.downloads.submit(req);
    handle
        .join()
        .await
        .map_err(|e| friendly_download_error(&e, &entry.name))?;

    let dir = oderso_dir(&state);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(
        oderso_ver_path(&state),
        format!("{}|{}", entry.name, entry.sha),
    )
    .map_err(|e| e.to_string())?;

    Ok(dest.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn oderso_client_installed(state: State<'_, AppState>) -> bool {
    let dir = state.clients_dir.join("OderSo");
    dir.is_dir()
        && std::fs::read_dir(&dir)
            .map(|mut e| e.next().is_some())
            .unwrap_or(false)
}

/// Returns the on-disk path to the installed OderSo client DLL.
#[tauri::command]
pub async fn oderso_client_path(state: State<'_, AppState>) -> Result<String, String> {
    let dir = state.clients_dir.join("OderSo");
    let entry = std::fs::read_dir(&dir)
        .map_err(|_| "OderSo client is not installed.".to_string())?
        .filter_map(|e| e.ok())
        .find(|e| {
            e.path()
                .extension()
                .map(|ext| ext.eq_ignore_ascii_case("dll"))
                .unwrap_or(false)
        })
        .ok_or_else(|| "OderSo client is not installed.".to_string())?;
    Ok(entry.path().to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn delete_oderso_client(state: State<'_, AppState>) -> Result<(), String> {
    let dir = state.clients_dir.join("OderSo");
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| friendly_file_error(&e, "OderSo"))?;
    }
    Ok(())
}

fn levilamina_dir(state: &AppState) -> PathBuf {
    state.clients_dir.join("LeviLamina")
}

/// The message alone for errors written for the user, without the type prefix.
fn levilamina_error(error: gl_clients::ClientsError) -> String {
    match error {
        gl_clients::ClientsError::InvalidInput(message) => message,
        other => format!("Couldn't get the LeviLamina releases: {other}"),
    }
}

#[derive(serde::Serialize)]
pub struct LeviLaminaVersion {
    version: String,
    published_at: String,
    prerelease: bool,
    installed: bool,
    minecraft: Option<String>,
}

/// Every LeviLamina release that has a client build, newest first.
#[tauri::command]
pub async fn list_levilamina_versions(
    state: State<'_, AppState>,
) -> Result<Vec<LeviLaminaVersion>, String> {
    use gl_clients::levilamina as lamina;

    let releases = lamina::fetch_release_list(&state.http)
        .await
        .map_err(levilamina_error)?;
    // Only the mod registry says which Minecraft a release is for. The list is
    // still useful without it.
    let registry = gl_clients::levilamina_mods::detail_url("LiteLDev", "LeviLamina");
    let targets = gl_clients::github::get_text_cached(&state.http, &registry)
        .await
        .map(|body| lamina::parse_minecraft_targets(&body))
        .unwrap_or_default();
    let installed = lamina::installed_version(&levilamina_dir(&state));

    Ok(releases
        .into_iter()
        .map(|r| LeviLaminaVersion {
            installed: installed
                .as_deref()
                .is_some_and(|tag| tag.eq_ignore_ascii_case(&r.tag)),
            minecraft: targets.get(&lamina::version_key(&r.tag)).cloned(),
            version: r.tag,
            published_at: r.published_at,
            prerelease: r.prerelease,
        })
        .collect())
}

#[derive(serde::Serialize)]
pub struct LeviLaminaVersionStatus {
    installed: Option<String>,
    /// The player picked this version, so updates leave it alone.
    pinned: bool,
}

#[tauri::command]
pub fn levilamina_version_status(state: State<'_, AppState>) -> LeviLaminaVersionStatus {
    let dir = levilamina_dir(&state);
    LeviLaminaVersionStatus {
        installed: gl_clients::levilamina::installed_version(&dir),
        pinned: gl_clients::levilamina::is_pinned(&dir),
    }
}

/// Downloads a LeviLamina release archive (the newest one when `version` is
/// not given) and extracts it in place. Choosing an older version pins it;
/// installing the newest unpins.
/// Mirrors the download half of `LeviLaminaService.InstallOrUpdateAsync`;
/// injection itself is `gl-injection`'s job, invoked separately.
#[tauri::command]
pub async fn download_levilamina_client(
    state: State<'_, AppState>,
    version: Option<String>,
) -> Result<String, String> {
    use gl_clients::levilamina as lamina;

    let (tag, zip_url, pin) = match version {
        Some(wanted) => {
            let releases = lamina::fetch_release_list(&state.http)
                .await
                .map_err(levilamina_error)?;
            let release = releases
                .iter()
                .find(|r| r.tag == wanted)
                .ok_or("That LeviLamina version is not available.")?;
            let pin = !lamina::is_newest(&releases, &release.tag);
            (release.tag.clone(), release.zip_url.clone(), pin)
        }
        None => {
            let release = lamina::fetch_latest_release(&state.http)
                .await
                .map_err(levilamina_error)?;
            (release.tag, release.zip_url, false)
        }
    };
    if zip_url.is_empty() {
        return Err("No Windows release asset found for LeviLamina.".into());
    }

    let dir = levilamina_dir(&state);
    let file_name = format!("{tag}.zip");
    let zip_path = dir.join(super::safe_file_name(&file_name)?);

    let req = gl_download::DownloadRequest::new(&zip_url, &zip_path).with_label("LeviLamina");
    let handle = state.downloads.submit(req);
    handle
        .join()
        .await
        .map_err(|e| friendly_download_error(&e, "LeviLamina"))?;

    let extracted = extract_zip(&zip_path, &dir);
    let _ = std::fs::remove_file(&zip_path);
    extracted.map_err(|e| friendly_file_error(&e, "LeviLamina"))?;
    lamina::record_install(&dir, &tag, pin).map_err(|e| e.to_string())?;

    lamina::find_loader_dll(&dir)
        .map(|p| p.to_string_lossy().into_owned())
        .ok_or_else(|| "LeviLamina archive did not contain a loader DLL.".to_string())
}

#[tauri::command]
pub fn levilamina_client_installed(state: State<'_, AppState>) -> bool {
    levilamina_dir(&state).join(".version").is_file()
}

/// Whether the installed LeviLamina's `.version` tag matches the latest
/// GitHub release tag. Mirrors `LeviLaminaService.IsUpToDateAsync`: not
/// installed reports not-up-to-date, and a failed release fetch fails
/// closed (reports not-up-to-date) exactly like the C# `catch { return
/// false; }` - unlike OderSo's fail-open, this one nags on network errors.
/// A version the player picked counts as up to date.
#[tauri::command]
pub async fn check_levilamina_up_to_date(state: State<'_, AppState>) -> Result<bool, String> {
    let dir = levilamina_dir(&state);
    let Some(local_tag) = gl_clients::levilamina::installed_version(&dir) else {
        return Ok(false);
    };
    let pinned = gl_clients::levilamina::is_pinned(&dir);
    // A pinned version needs no network call.
    let newest = if pinned {
        None
    } else {
        gl_clients::levilamina::fetch_latest_release(&state.http)
            .await
            .ok()
    };
    Ok(gl_clients::levilamina::reports_up_to_date(
        &local_tag,
        newest.as_ref().map(|r| r.tag.as_str()),
        pinned,
    ))
}

/// Returns the on-disk path to the installed LeviLamina loader DLL.
#[tauri::command]
pub async fn levilamina_client_path(state: State<'_, AppState>) -> Result<String, String> {
    let dir = levilamina_dir(&state);
    gl_clients::levilamina::find_loader_dll(&dir)
        .map(|p| p.to_string_lossy().into_owned())
        .ok_or_else(|| "LeviLamina is not installed.".to_string())
}

#[tauri::command]
pub async fn delete_levilamina_client(state: State<'_, AppState>) -> Result<(), String> {
    let dir = levilamina_dir(&state);
    if dir.exists() {
        // The player's mods go to the Recycle Bin, not down with the loader.
        for mods in ["plugins", "plugins_disabled", "old_mods"] {
            let mods = dir.join(mods);
            if std::fs::read_dir(&mods).is_ok_and(|mut entries| entries.next().is_some()) {
                gl_persistence::recycle(&mods)
                    .map_err(|e| format!("Couldn't remove LeviLamina's mods: {e}"))?;
            }
        }
        std::fs::remove_dir_all(&dir).map_err(|e| friendly_file_error(&e, "LeviLamina"))?;
    }
    Ok(())
}

fn extract_zip(zip_path: &std::path::Path, dest_dir: &std::path::Path) -> std::io::Result<()> {
    let file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    // Keeps the I/O kind, so a file the game holds open is reported as such.
    archive.extract(dest_dir).map_err(|e| match e {
        zip::result::ZipError::Io(io) => io,
        other => std::io::Error::new(std::io::ErrorKind::InvalidData, other),
    })
}
