//! "Move data to another drive" (Horizon parity). Status reports the current
//! launcher data folder and whether a destination is usable. Start copies the
//! whole folder, verifies every file (size + SHA-256), then writes the location
//! pointer and asks for a restart. The original folder is never deleted, so it
//! stays as a recovery copy.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager, State};

use crate::state::AppState;

use super::launch::is_bedrock_game_running;

/// Pointer file lives in the platform config dir: `<config>/glacier-launcher-location/location.json`.
const POINTER_DIR: &str = "glacier-launcher-location";
const POINTER_FILE: &str = "location.json";
/// FILE_ATTRIBUTE_REPARSE_POINT: set on junctions and symlinks.
#[cfg(windows)]
const REPARSE_POINT: u32 = 0x400;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocationPointer {
    root: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataMoveStatus {
    /// Folder the launcher uses now (`gl_settings::launcher_root`).
    current_root: String,
    /// Folder the pointer file names, if a pointer exists.
    pointer_root: Option<String>,
    pointer_file: Option<String>,
    /// Validated destination, when one was passed in.
    destination: Option<String>,
    destination_error: Option<String>,
    /// True while any game or server runs; Move is refused then.
    game_running: bool,
    can_move: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataMoveResult {
    new_root: String,
    files: usize,
    bytes: u64,
    restart_required: bool,
}

/// What the destination folder looks like on disk.
struct DestFacts {
    exists: bool,
    is_dir: bool,
    is_link: bool,
    is_empty: bool,
}

/// Pure destination rules. `source` and `dest` should be canonical paths.
fn check_destination(source: &Path, dest: &Path, facts: &DestFacts) -> Result<(), String> {
    if !facts.exists {
        return Err(
            "The destination folder does not exist. Create it first, then choose it.".into(),
        );
    }
    if facts.is_link {
        return Err("The destination is a link or junction. Choose a real folder.".into());
    }
    if !facts.is_dir {
        return Err("The destination is not a folder.".into());
    }
    if !facts.is_empty {
        return Err("The destination folder is not empty. Choose an empty folder.".into());
    }
    if overlaps(source, dest) {
        return Err("The destination overlaps the current data folder.".into());
    }
    Ok(())
}

/// True when one path is the other or sits inside it (case-insensitive on Windows).
fn overlaps(a: &Path, b: &Path) -> bool {
    let (a, b) = (comparable(a), comparable(b));
    a.starts_with(&b) || b.starts_with(&a)
}

fn comparable(p: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let lower = p.to_string_lossy().to_lowercase();
        PathBuf::from(lower.trim_end_matches(&['\\', '/'][..]))
    }
    #[cfg(not(windows))]
    {
        p.to_path_buf()
    }
}

fn is_link(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    false
}

fn destination_facts(dest: &Path) -> DestFacts {
    match fs::symlink_metadata(dest) {
        Err(_) => DestFacts {
            exists: false,
            is_dir: false,
            is_link: false,
            is_empty: false,
        },
        Ok(meta) => DestFacts {
            exists: true,
            is_dir: meta.is_dir(),
            is_link: is_link(&meta),
            is_empty: fs::read_dir(dest)
                .map(|mut d| d.next().is_none())
                .unwrap_or(false),
        },
    }
}

/// Strips the `\\?\` prefix canonicalize adds on Windows, for display and storage.
fn display(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s)
}

/// Checks a raw destination string from the UI. Returns the canonical destination.
fn validate_destination(source: &Path, raw: &str) -> Result<PathBuf, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("Choose a destination folder.".into());
    }
    let dest = PathBuf::from(raw);
    if !dest.is_absolute() {
        return Err("The destination must be an absolute folder path.".into());
    }
    let facts = destination_facts(&dest);
    // Canonicalize only what exists; a missing folder is reported by check_destination.
    let dest_canon = if facts.exists {
        fs::canonicalize(&dest).map_err(|e| format!("Cannot open destination: {e}"))?
    } else {
        dest.clone()
    };
    check_destination(source, &dest_canon, &facts)?;
    Ok(dest_canon)
}

fn pointer_path(app: &AppHandle) -> Result<PathBuf, String> {
    let config = app
        .path()
        .config_dir()
        .map_err(|e| format!("No config directory: {e}"))?;
    Ok(config.join(POINTER_DIR).join(POINTER_FILE))
}

fn read_pointer(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<LocationPointer>(&text)
        .ok()
        .map(|p| p.root)
}

/// Writes the pointer through a temp file so a crash never leaves it half-written.
fn write_pointer(path: &Path, root: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Cannot create pointer folder: {e}"))?;
    }
    let body = serde_json::to_string_pretty(&LocationPointer {
        root: root.to_string(),
    })
    .map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, body).map_err(|e| format!("Cannot write pointer: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("Cannot switch pointer: {e}"))
}

fn game_running(state: &AppState) -> bool {
    !state.java_processes.list().is_empty() || is_bedrock_game_running()
}

/// Horizon servers run on their own, outside the launcher's process list.
async fn horizon_server_running(state: &State<'_, AppState>) -> Result<bool, String> {
    let list = super::horizon_servers::horizon_servers_list(state.clone(), Value::Null).await?;
    Ok(any_server_running(&list))
}

fn any_server_running(list: &Value) -> bool {
    list["servers"]
        .as_array()
        .is_some_and(|all| all.iter().any(|s| s["running"].as_bool() == Some(true)))
}

/// Collects directories and files under `base/rel`. Links and special files are refused.
fn walk(
    base: &Path,
    rel: &Path,
    dirs: &mut Vec<PathBuf>,
    files: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let entries =
        fs::read_dir(base.join(rel)).map_err(|e| format!("Cannot read {}: {e}", rel.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let child = rel.join(entry.file_name());
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_dir() {
            dirs.push(child.clone());
            walk(base, &child, dirs, files)?;
        } else if ft.is_file() {
            files.push(child);
        } else {
            return Err(format!(
                "Refusing to move link or special item {}",
                child.display()
            ));
        }
    }
    Ok(())
}

fn sha256(path: &Path) -> Result<Vec<u8>, String> {
    let mut file =
        fs::File::open(path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_vec())
}

/// Copies every file, then checks size and SHA-256 of each copy against its source.
/// On any failure, removes what was copied into the (previously empty) destination.
fn copy_and_verify(src: &Path, dst: &Path) -> Result<(usize, u64), String> {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    walk(src, Path::new(""), &mut dirs, &mut files)?;

    let result = (|| -> Result<u64, String> {
        for rel in &dirs {
            fs::create_dir_all(dst.join(rel))
                .map_err(|e| format!("Cannot create {}: {e}", rel.display()))?;
        }
        let mut bytes = 0u64;
        for rel in &files {
            let from = src.join(rel);
            let to = dst.join(rel);
            fs::copy(&from, &to).map_err(|e| format!("Copy failed for {}: {e}", rel.display()))?;
            let want = fs::metadata(&from).map_err(|e| e.to_string())?.len();
            let got = fs::metadata(&to).map_err(|e| e.to_string())?.len();
            if want != got || sha256(&from)? != sha256(&to)? {
                return Err(format!("Verification failed for {}", rel.display()));
            }
            bytes += got;
        }
        Ok(bytes)
    })();

    match result {
        Ok(bytes) => Ok((files.len(), bytes)),
        Err(e) => {
            // Best effort: the destination was empty, so everything here is our copy.
            if let Ok(entries) = fs::read_dir(dst) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    let _ = if p.is_dir() {
                        fs::remove_dir_all(&p)
                    } else {
                        fs::remove_file(&p)
                    };
                }
            }
            Err(e)
        }
    }
}

#[tauri::command]
pub async fn data_move_status(
    app: AppHandle,
    state: State<'_, AppState>,
    destination: Option<String>,
) -> Result<DataMoveStatus, String> {
    let root = gl_settings::launcher_root();
    let pointer_file = pointer_path(&app).ok();
    let pointer_root = pointer_file.as_deref().and_then(read_pointer);
    let running = game_running(&state) || horizon_server_running(&state).await?;

    let mut status = DataMoveStatus {
        current_root: display(&root),
        pointer_root,
        pointer_file: pointer_file.as_deref().map(display),
        destination: None,
        destination_error: None,
        game_running: running,
        can_move: false,
    };

    let Ok(source) = fs::canonicalize(&root).and_then(|p| {
        if p.is_dir() {
            Ok(p)
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "not a folder",
            ))
        }
    }) else {
        status.destination_error =
            Some("The current data folder does not exist; nothing to move.".into());
        return Ok(status);
    };

    if let Some(raw) = destination.as_deref().filter(|s| !s.trim().is_empty()) {
        match validate_destination(&source, raw) {
            Ok(dest) => status.destination = Some(display(&dest)),
            Err(e) => status.destination_error = Some(e),
        }
    }
    status.can_move = status.destination.is_some() && !running;
    Ok(status)
}

#[tauri::command]
pub async fn data_move_start(
    app: AppHandle,
    state: State<'_, AppState>,
    destination: String,
) -> Result<DataMoveResult, String> {
    if game_running(&state) || horizon_server_running(&state).await? {
        return Err("Close all games and servers before moving data.".into());
    }
    let root = gl_settings::launcher_root();
    let source = fs::canonicalize(&root)
        .map_err(|_| "The current data folder does not exist.".to_string())?;
    let dest = validate_destination(&source, &destination)?;
    let pointer = pointer_path(&app)?;

    let (src, dst) = (source.clone(), dest.clone());
    let (files, bytes) = tokio::task::spawn_blocking(move || copy_and_verify(&src, &dst))
        .await
        .map_err(|e| format!("Copy task failed: {e}"))??;

    // Only switch the pointer after every file verified.
    let new_root = display(&dest);
    write_pointer(&pointer, &new_root)?;
    Ok(DataMoveResult {
        new_root,
        files,
        bytes,
        restart_required: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_dir() -> DestFacts {
        DestFacts {
            exists: true,
            is_dir: true,
            is_link: false,
            is_empty: true,
        }
    }

    #[test]
    fn data_move_accepts_empty_separate_folder() {
        let src = Path::new("/data/Glacier Launcher");
        let dst = Path::new("/mnt/drive/Glacier");
        assert!(check_destination(src, dst, &empty_dir()).is_ok());
    }

    #[test]
    fn data_move_rejects_bad_destinations() {
        let src = Path::new("/data/Glacier Launcher");
        let missing = DestFacts {
            exists: false,
            is_dir: false,
            is_link: false,
            is_empty: false,
        };
        assert!(check_destination(src, Path::new("/mnt/x"), &missing).is_err());

        let full = DestFacts {
            is_empty: false,
            ..empty_dir()
        };
        assert!(check_destination(src, Path::new("/mnt/x"), &full).is_err());

        let link = DestFacts {
            is_link: true,
            ..empty_dir()
        };
        assert!(check_destination(src, Path::new("/mnt/x"), &link).is_err());

        // Same folder, a folder inside the source, and a parent of the source all overlap.
        assert!(check_destination(src, src, &empty_dir()).is_err());
        assert!(
            check_destination(src, Path::new("/data/Glacier Launcher/inner"), &empty_dir())
                .is_err()
        );
        assert!(check_destination(src, Path::new("/data"), &empty_dir()).is_err());
    }

    #[test]
    fn data_move_sees_a_running_horizon_server() {
        let list = |running: bool| serde_json::json!({ "servers": [{ "running": false }, { "running": running }] });
        assert!(any_server_running(&list(true)));
        assert!(!any_server_running(&list(false)));
        assert!(!any_server_running(&Value::Null));
    }

    #[test]
    fn data_move_display_strips_verbatim_prefix() {
        assert_eq!(display(Path::new(r"\\?\D:\Glacier")), r"D:\Glacier");
        assert_eq!(display(Path::new("/mnt/x")), "/mnt/x");
    }
}
