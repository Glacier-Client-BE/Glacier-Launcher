//! Snapshots of a Java instance's `mods` folder, so a bulk mod update can be
//! undone in one step.
//!
//! Layout: `<snapshots_root>/<id>/` holds copies of every mod jar (enabled or
//! `.disabled`) plus `snapshot.json`. Snapshots are written into a `.tmp-<id>`
//! folder first and renamed into place, so an interrupted snapshot never shows
//! up as a usable one.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{ModpackError, Result};

const MANIFEST_FILE: &str = "snapshot.json";
const TMP_PREFIX: &str = ".tmp-";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SnapshotInfo {
    pub id: String,
    pub label: String,
    pub created_unix: u64,
    pub files: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    label: String,
    created_unix: u64,
    files: Vec<String>,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Mod jars in `mods_dir`, by file name. Only top-level `.jar` and
/// `.jar.disabled` files count, matching how the mod analyzer sees a folder.
fn mod_jar_names(mods_dir: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    if !mods_dir.is_dir() {
        return Ok(names);
    }
    for entry in fs::read_dir(mods_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".jar") || lower.ends_with(".jar.disabled") {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// Ids are the millisecond timestamp, so they are digits only. Rejecting
/// anything else stops a caller-supplied id from escaping `snapshots_root`.
fn validate_id(id: &str) -> Result<()> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(ModpackError::Other(format!("invalid snapshot id: {id:?}")));
    }
    Ok(())
}

fn new_id(snapshots_root: &Path) -> String {
    let mut ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    // Two snapshots in the same millisecond must not collide.
    while snapshots_root.join(ms.to_string()).exists() {
        ms += 1;
    }
    ms.to_string()
}

/// Copies every mod jar in `mods_dir` into a new snapshot under
/// `snapshots_root`. An empty or missing mods folder still yields a snapshot
/// (with no files), so a rollback can restore "no mods".
pub fn create_snapshot(
    mods_dir: &Path,
    snapshots_root: &Path,
    label: &str,
) -> Result<SnapshotInfo> {
    fs::create_dir_all(snapshots_root)?;
    let names = mod_jar_names(mods_dir)?;
    let id = new_id(snapshots_root);
    let tmp = snapshots_root.join(format!("{TMP_PREFIX}{id}"));
    if tmp.exists() {
        fs::remove_dir_all(&tmp)?;
    }
    fs::create_dir_all(&tmp)?;

    let copy_result = (|| -> Result<()> {
        for name in &names {
            fs::copy(mods_dir.join(name), tmp.join(name))?;
        }
        Ok(())
    })();
    if let Err(e) = copy_result {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }

    let manifest = Manifest {
        label: label.to_string(),
        created_unix: now_unix(),
        files: names.clone(),
    };
    fs::write(
        tmp.join(MANIFEST_FILE),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    fs::rename(&tmp, snapshots_root.join(&id))?;

    Ok(SnapshotInfo {
        id,
        label: manifest.label,
        created_unix: manifest.created_unix,
        files: names,
    })
}

/// Newest first. Folders without a readable manifest are ignored, as are
/// half-written `.tmp-` folders.
pub fn list_snapshots(snapshots_root: &Path) -> Vec<SnapshotInfo> {
    let Ok(entries) = fs::read_dir(snapshots_root) else {
        return Vec::new();
    };
    let mut out: Vec<SnapshotInfo> = entries
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            if id.starts_with(TMP_PREFIX) || validate_id(&id).is_err() {
                return None;
            }
            let raw = fs::read(e.path().join(MANIFEST_FILE)).ok()?;
            let m: Manifest = serde_json::from_slice(&raw).ok()?;
            Some(SnapshotInfo {
                id,
                label: m.label,
                created_unix: m.created_unix,
                files: m.files,
            })
        })
        .collect();
    out.sort_by(|a, b| b.created_unix.cmp(&a.created_unix).then(b.id.cmp(&a.id)));
    out
}

/// Replaces the mod jars in `mods_dir` with the contents of snapshot `id`.
///
/// Every file is checked to exist in the snapshot before anything in
/// `mods_dir` is touched. Before the swap, the current state is saved as a
/// new snapshot (label "before rollback"), so a rollback can itself be
/// undone. Restored files are staged as `.restore-*` temp files and renamed
/// into place. Returns the number of jars restored.
pub fn restore_snapshot(mods_dir: &Path, snapshots_root: &Path, id: &str) -> Result<usize> {
    validate_id(id)?;
    let snap_dir = snapshots_root.join(id);
    let raw = fs::read(snap_dir.join(MANIFEST_FILE))?;
    let manifest: Manifest = serde_json::from_slice(&raw)?;

    for name in &manifest.files {
        validate_file_name(name)?;
        if !snap_dir.join(name).is_file() {
            return Err(ModpackError::Other(format!(
                "snapshot {id} is missing {name}; nothing was changed"
            )));
        }
    }

    fs::create_dir_all(mods_dir)?;
    create_snapshot(mods_dir, snapshots_root, "before rollback")?;

    let mut staged = Vec::with_capacity(manifest.files.len());
    for name in &manifest.files {
        let tmp = mods_dir.join(format!(".restore-{name}"));
        fs::copy(snap_dir.join(name), &tmp)?;
        staged.push((tmp, mods_dir.join(name)));
    }
    for (tmp, dest) in &staged {
        fs::rename(tmp, dest)?;
    }

    // Remove jars that were added after the snapshot was taken.
    for current in mod_jar_names(mods_dir)? {
        if !manifest.files.contains(&current) {
            fs::remove_file(mods_dir.join(&current))?;
        }
    }
    Ok(manifest.files.len())
}

fn validate_file_name(name: &str) -> Result<()> {
    if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
        return Err(ModpackError::Other(format!(
            "unsafe file name in snapshot: {name:?}"
        )));
    }
    Ok(())
}

/// Keeps the newest `keep` snapshots and deletes the rest.
pub fn prune_snapshots(snapshots_root: &Path, keep: usize) -> Result<usize> {
    let mut removed = 0;
    for snap in list_snapshots(snapshots_root).into_iter().skip(keep) {
        let dir: PathBuf = snapshots_root.join(&snap.id);
        fs::remove_dir_all(dir)?;
        removed += 1;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, body: &[u8]) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(name), body).unwrap();
    }

    #[test]
    fn snapshot_copies_only_jars() {
        let t = tempfile::tempdir().unwrap();
        let mods = t.path().join("mods");
        write(&mods, "a.jar", b"A");
        write(&mods, "b.jar.disabled", b"B");
        write(&mods, "notes.txt", b"x");
        let root = t.path().join("snaps");

        let snap = create_snapshot(&mods, &root, "test").unwrap();
        assert_eq!(
            snap.files,
            vec!["a.jar".to_string(), "b.jar.disabled".to_string()]
        );
        assert_eq!(fs::read(root.join(&snap.id).join("a.jar")).unwrap(), b"A");
        assert!(!root.join(&snap.id).join("notes.txt").exists());
        assert_eq!(list_snapshots(&root), vec![snap]);
    }

    #[test]
    fn rollback_restores_old_jars_and_removes_new_ones() {
        let t = tempfile::tempdir().unwrap();
        let mods = t.path().join("mods");
        let root = t.path().join("snaps");
        write(&mods, "a.jar", b"old-a");
        let snap = create_snapshot(&mods, &root, "before update").unwrap();

        // Simulate a bulk update: a.jar replaced, c.jar added.
        write(&mods, "a.jar", b"new-a");
        write(&mods, "c.jar", b"new-c");

        let n = restore_snapshot(&mods, &root, &snap.id).unwrap();
        assert_eq!(n, 1);
        assert_eq!(fs::read(mods.join("a.jar")).unwrap(), b"old-a");
        assert!(!mods.join("c.jar").exists());
        // The state we rolled away from is itself kept as a snapshot.
        let labels: Vec<String> = list_snapshots(&root).into_iter().map(|s| s.label).collect();
        assert!(labels.contains(&"before rollback".to_string()));
    }

    #[test]
    fn rollback_with_missing_file_changes_nothing() {
        let t = tempfile::tempdir().unwrap();
        let mods = t.path().join("mods");
        let root = t.path().join("snaps");
        write(&mods, "a.jar", b"A");
        let snap = create_snapshot(&mods, &root, "x").unwrap();
        fs::remove_file(root.join(&snap.id).join("a.jar")).unwrap();
        write(&mods, "a.jar", b"current");

        assert!(restore_snapshot(&mods, &root, &snap.id).is_err());
        assert_eq!(fs::read(mods.join("a.jar")).unwrap(), b"current");
    }

    #[test]
    fn rejects_path_traversal_ids() {
        let t = tempfile::tempdir().unwrap();
        let mods = t.path().join("mods");
        assert!(restore_snapshot(&mods, t.path(), "../etc").is_err());
        assert!(restore_snapshot(&mods, t.path(), "").is_err());
    }

    #[test]
    fn prune_keeps_newest() {
        let t = tempfile::tempdir().unwrap();
        let mods = t.path().join("mods");
        let root = t.path().join("snaps");
        write(&mods, "a.jar", b"A");
        for i in 0..3 {
            create_snapshot(&mods, &root, &format!("s{i}")).unwrap();
        }
        assert_eq!(prune_snapshots(&root, 1).unwrap(), 2);
        assert_eq!(list_snapshots(&root).len(), 1);
    }
}
