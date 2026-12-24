//! Zip-based backup/restore of the managed com.mojang folder set.
//! Mirrors `Services/BedrockBackupService.cs`.

use std::fs::File;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::{BedrockError, IoContext, Result};
use crate::model::BedrockBackup;
use crate::util::{
    iso_from_systemtime, now_iso, sanitize_file_component, walk_files, write_atomic_from_reader,
};

/// The com.mojang subfolders that make up a "full" Bedrock backup/instance
/// snapshot. Mirrors `BedrockBackupService.ManagedFolders`.
pub const MANAGED_FOLDERS: &[&str] = &[
    "minecraftWorlds",
    "resource_packs",
    "behavior_packs",
    "skin_packs",
    "minecraftpe",
    "development_resource_packs",
    "development_behavior_packs",
    "development_skin_packs",
];

pub struct BedrockBackupService {
    backups_dir: PathBuf,
}

/// Where a backup's managed folders are read from or written to.
///
/// The distinction is load-bearing and mirrors the C# `sourceIsLive` /
/// `targetIsLive` flags in `BedrockBackupService`: a managed *instance* keeps
/// every managed folder directly under one directory, whereas the **live**
/// game install resolves each folder independently via
/// `CurseForgeService.LiveRootFor` — pack folders can legitimately live under
/// a different account root than `minecraftWorlds`. Treating the live install
/// as a single root silently backs up (and restores) the wrong directories.
#[derive(Debug, Clone)]
pub enum BedrockRoot {
    /// A managed instance directory; every managed folder sits under it.
    Instance(PathBuf),
    /// The live game install; each managed folder is resolved on its own.
    Live,
}

impl BedrockRoot {
    /// The root that `folder` lives under. Port of
    /// `sourceIsLive ? CurseForgeService.LiveRootFor(folder) : sourceRoot`.
    pub fn root_for(&self, folder: &str) -> PathBuf {
        match self {
            Self::Instance(dir) => dir.clone(),
            Self::Live => crate::paths::live_root_for(folder),
        }
    }

    /// The directory for `folder` itself, i.e. its root joined with its name.
    pub fn dir_for(&self, folder: &str) -> PathBuf {
        self.root_for(folder).join(folder)
    }
}

impl BedrockBackupService {
    pub fn new(backups_dir: impl Into<PathBuf>) -> Self {
        Self {
            backups_dir: backups_dir.into(),
        }
    }

    pub fn backups_dir(&self) -> &Path {
        &self.backups_dir
    }

    /// Lists `*.zip` backups in the backups directory, newest first.
    pub fn list_backups(&self) -> Result<Vec<BedrockBackup>> {
        let mut result = Vec::new();
        if !self.backups_dir.exists() {
            return Ok(result);
        }

        for entry in std::fs::read_dir(&self.backups_dir).ctx(&self.backups_dir)? {
            let entry = entry.ctx(&self.backups_dir)?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("zip") {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let created = meta
                .created()
                .or_else(|_| meta.modified())
                .map(iso_from_systemtime)
                .unwrap_or_else(|_| now_iso());
            result.push(BedrockBackup {
                name: path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_string(),
                file_path: path.to_string_lossy().into_owned(),
                size_bytes: meta.len(),
                created_at: created,
            });
        }

        result.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(result)
    }

    /// Creates a zip backup of the managed folders under `source_root`,
    /// returning the created archive's path. Errors if none of the managed
    /// folders exist (nothing to back up), mirroring the C# behavior.
    pub fn create_backup_from_folder(
        &self,
        source_root: &Path,
        label: Option<&str>,
    ) -> Result<PathBuf> {
        self.create_backup_from(&BedrockRoot::Instance(source_root.to_path_buf()), label)
    }

    /// Root-aware form of [`Self::create_backup_from_folder`]. Resolves each
    /// managed folder through `source`, so a [`BedrockRoot::Live`] backup
    /// picks up the real per-account directories.
    pub fn create_backup_from(&self, source: &BedrockRoot, label: Option<&str>) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.backups_dir).ctx(&self.backups_dir)?;

        let stamp = timestamp_for_filename();
        let safe_label = match label {
            Some(l) if !l.trim().is_empty() => format!("_{}", sanitize_file_component(l.trim())),
            _ => String::new(),
        };
        let dest_path = unique_path(
            &self.backups_dir,
            &format!("backup_{stamp}{safe_label}"),
            "zip",
        );

        let file = File::create(&dest_path).ctx(&dest_path)?;
        let folders: Vec<(&str, PathBuf)> = MANAGED_FOLDERS
            .iter()
            .map(|f| (*f, source.dir_for(f)))
            .collect();
        if let Err(err) = Self::write_snapshot(file, &folders, &dest_path) {
            let _ = std::fs::remove_file(&dest_path);
            return Err(err);
        }
        Ok(dest_path)
    }

    /// Zips the given `(archive folder name, source directory)` pairs into a
    /// new backup archive in the backups directory. Used by the Java
    /// pre-update snapshot (`mods/`, `config/`) and by Bedrock backups
    /// (managed folders). Errors with [`BedrockError::NothingToBackUp`] when
    /// none of the source directories exist.
    pub fn create_snapshot(
        &self,
        folders: &[(&str, PathBuf)],
        label: Option<&str>,
    ) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.backups_dir).ctx(&self.backups_dir)?;
        let stamp = timestamp_for_filename();
        let safe_label = match label {
            Some(l) if !l.trim().is_empty() => format!("_{}", sanitize_file_component(l.trim())),
            _ => String::new(),
        };
        let dest_path = unique_path(
            &self.backups_dir,
            &format!("backup_{stamp}{safe_label}"),
            "zip",
        );
        let file = File::create(&dest_path).ctx(&dest_path)?;
        if let Err(err) = Self::write_snapshot(file, folders, &dest_path) {
            let _ = std::fs::remove_file(&dest_path);
            return Err(err);
        }
        Ok(dest_path)
    }

    fn write_snapshot(file: File, folders: &[(&str, PathBuf)], dest_path: &Path) -> Result<()> {
        let mut archive = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let mut found_any = false;
        for (folder, src_dir) in folders {
            if !src_dir.is_dir() {
                continue;
            }
            found_any = true;

            for file_path in walk_files(src_dir)? {
                let relative = file_path.strip_prefix(src_dir).unwrap_or(&file_path);
                let entry_name =
                    format!("{folder}/{}", relative.to_string_lossy().replace('\\', "/"));
                // Stream each file into the archive instead of buffering it
                // whole, so one large world file can't spike memory.
                let Ok(mut source) = File::open(&file_path) else {
                    continue;
                };
                archive.start_file(entry_name, options)?;
                std::io::copy(&mut source, &mut archive).ctx(dest_path)?;
            }
        }

        if !found_any {
            return Err(BedrockError::NothingToBackUp);
        }

        archive.finish()?;
        Ok(())
    }

    /// Keeps only the newest `keep` **automatic** backups (those whose label
    /// is one of [`AUTO_BACKUP_LABELS`]) and deletes the rest. Manual backups
    /// are never touched. `keep == 0` means unlimited and deletes nothing.
    /// Returns the paths that were deleted, newest-kept-first ordering is
    /// irrelevant to callers.
    pub fn prune_auto_backups(&self, keep: usize) -> Result<Vec<PathBuf>> {
        if keep == 0 {
            return Ok(Vec::new());
        }
        let mut auto: Vec<PathBuf> = self
            .list_backups()?
            .into_iter()
            .map(|b| PathBuf::from(b.file_path))
            .filter(|p| is_auto_backup(p))
            .collect();
        // Filenames embed a sortable `YYYY-MM-DD_HH-MM-SS` stamp, so name order
        // is creation order and stays deterministic even within one second.
        auto.sort_by(|a, b| b.file_name().cmp(&a.file_name()));

        let mut removed = Vec::new();
        for stale in auto.into_iter().skip(keep) {
            std::fs::remove_file(&stale).ctx(&stale)?;
            removed.push(stale);
        }
        Ok(removed)
    }

    /// Incremental mode for a world (or any managed folder): mirrors
    /// `source_dir` into this service's `mirrors/<folder name>` directory,
    /// copying only files that are new or whose size or modification time
    /// changed, and deleting mirror files that no longer exist in the source.
    pub fn mirror_world(&self, source_dir: &Path) -> Result<IncrementalReport> {
        let name = source_dir
            .file_name()
            .and_then(|n| n.to_str())
            .map(sanitize_file_component)
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "world".to_string());
        incremental_mirror(source_dir, &self.backups_dir.join("mirrors").join(name))
    }

    /// Extracts a backup archive into `target_root`, wiping and replacing
    /// each top-level managed folder found in the archive first (mirrors the
    /// "delete-then-extract" behavior of `RestoreBackupIntoFolderAsync`).
    pub fn restore_backup_into_folder(&self, backup_path: &Path, target_root: &Path) -> Result<()> {
        self.restore_backup_into(
            backup_path,
            &BedrockRoot::Instance(target_root.to_path_buf()),
        )
    }

    /// Root-aware form of [`Self::restore_backup_into_folder`], resolving each
    /// top-level managed folder in the archive through `target`.
    pub fn restore_backup_into(&self, backup_path: &Path, target: &BedrockRoot) -> Result<()> {
        if !backup_path.is_file() {
            return Err(BedrockError::BackupNotFound(backup_path.to_path_buf()));
        }

        let file = File::open(backup_path).ctx(backup_path)?;
        let mut archive = ZipArchive::new(file)?;

        // Only managed folder names are honored: an archive entry naming anything
        // else (e.g. `..`) would otherwise resolve to a directory outside the
        // target and be deleted or overwritten.
        let mut top_level_folders = std::collections::BTreeSet::new();
        for i in 0..archive.len() {
            let entry = archive.by_index(i)?;
            if let Some(top) = entry.name().unwrap_or_default().split('/').next() {
                if MANAGED_FOLDERS.contains(&top) {
                    top_level_folders.insert(top.to_string());
                }
            }
        }

        for folder in &top_level_folders {
            let dir = target.dir_for(folder);
            if dir.is_dir() {
                let _ = std::fs::remove_dir_all(&dir);
            }
        }

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if entry.name().unwrap_or_default().ends_with('/') {
                continue;
            }
            let Some(relative) = entry.enclosed_name() else {
                continue;
            };
            // Entry paths are `<managed folder>/<relative path>`; the managed
            // folder decides which root the entry is written under.
            let Some(top) = relative.iter().next().and_then(|c| c.to_str()) else {
                continue;
            };
            if !MANAGED_FOLDERS.contains(&top) {
                continue;
            }
            let dest_path = target.root_for(top).join(&relative);
            if let Some(parent) = dest_path.parent() {
                std::fs::create_dir_all(parent).ctx(parent)?;
            }
            write_atomic_from_reader(&dest_path, &mut entry)?;
        }

        Ok(())
    }

    pub fn delete_backup(&self, backup_path: &Path) -> Result<()> {
        if backup_path.is_file() {
            gl_persistence::recycle(backup_path).ctx(backup_path)?;
        }
        Ok(())
    }

    /// QOL "backup diff": compares two backup archives entry-by-entry (name
    /// + uncompressed size, read straight from the zip's central directory -
    ///   no extraction needed) and reports what changed between them, newest
    ///   (`b`) relative to oldest (`a`).
    pub fn diff_backups(&self, path_a: &Path, path_b: &Path) -> Result<BackupDiff> {
        let entries_a = Self::zip_entry_sizes(path_a)?;
        let entries_b = Self::zip_entry_sizes(path_b)?;

        let mut added = Vec::new();
        let mut removed = Vec::new();
        let mut changed = Vec::new();
        let mut unchanged_count = 0usize;

        for (name, size_b) in &entries_b {
            match entries_a.get(name) {
                None => added.push(name.clone()),
                Some(size_a) if size_a != size_b => changed.push(name.clone()),
                Some(_) => unchanged_count += 1,
            }
        }
        for name in entries_a.keys() {
            if !entries_b.contains_key(name) {
                removed.push(name.clone());
            }
        }
        added.sort();
        removed.sort();
        changed.sort();

        Ok(BackupDiff {
            added,
            removed,
            changed,
            unchanged_count,
        })
    }

    fn zip_entry_sizes(path: &Path) -> Result<std::collections::HashMap<String, u64>> {
        let file = File::open(path).ctx(path)?;
        let mut archive = ZipArchive::new(file)?;
        let mut out = std::collections::HashMap::with_capacity(archive.len());
        for i in 0..archive.len() {
            let entry = archive.by_index(i)?;
            if entry.name().unwrap_or_default().ends_with('/') {
                continue;
            }
            out.insert(entry.name().unwrap_or_default().to_string(), entry.size());
        }
        Ok(out)
    }
}

/// Result of [`BedrockBackupService::diff_backups`]: file paths (as stored
/// in the archive, `<managed folder>/<relative path>`) added, removed, or
/// changed size between the two backups, plus a count of files identical in
/// both.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct BackupDiff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
    pub unchanged_count: usize,
}

/// `backup_YYYY-MM-DD_HH-MM-SS` style stamp for filenames, derived from the
/// same ISO renderer used elsewhere (avoids a second date-formatting path).
fn timestamp_for_filename() -> String {
    let iso = now_iso(); // e.g. 2026-08-14T12:34:56.789Z
    let date_time = iso.trim_end_matches('Z');
    let (date, time) = date_time.split_once('T').unwrap_or((date_time, "00:00:00"));
    let time = time.split('.').next().unwrap_or(time).replace(':', "-");
    format!("{date}_{time}")
}

/// Labels stamped on backups the launcher creates on its own. Retention
/// (`BedrockBackupService::prune_auto_backups`) only ever deletes archives
/// carrying one of these, so a user's manual backups are never pruned.
pub const AUTO_BACKUP_LABELS: &[&str] =
    &["Auto-backup", "Pre-version-switch", "Pre-modpack-update"];

/// Whether `path` is a launcher-created backup (see [`AUTO_BACKUP_LABELS`]).
pub fn is_auto_backup(path: &Path) -> bool {
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    AUTO_BACKUP_LABELS
        .iter()
        .any(|label| stem.ends_with(&format!("_{label}")))
}

/// `dir/base.ext`, or `dir/base_2.ext`, `base_3.ext`, ... when that name is
/// taken. Two backups created within the same second would otherwise share a
/// stamp and the second `File::create` would silently overwrite the first.
fn unique_path(dir: &Path, base: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{base}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2u32..)
        .map(|n| dir.join(format!("{base}_{n}.{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Result of [`incremental_mirror`].
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct IncrementalReport {
    /// Files written to the mirror (new, or changed since the last run).
    pub copied: usize,
    /// Files already identical in the mirror and skipped.
    pub unchanged: usize,
    /// Mirror files deleted because they no longer exist in the source.
    pub removed: usize,
    /// Total bytes written.
    pub bytes_copied: u64,
}

/// Copies only changed files from `src` into `dst`. A file is "changed" when
/// it is missing from `dst`, its size differs, or it was modified after the
/// mirror copy was made. Files present in `dst` but gone from `src` are
/// removed so the mirror matches the source.
pub fn incremental_mirror(src: &Path, dst: &Path) -> Result<IncrementalReport> {
    if !src.is_dir() {
        return Err(BedrockError::NothingToBackUp);
    }
    std::fs::create_dir_all(dst).ctx(dst)?;

    let mut report = IncrementalReport::default();
    let mut seen = std::collections::HashSet::new();

    for file in walk_files(src)? {
        let relative = file.strip_prefix(src).unwrap_or(&file).to_path_buf();
        seen.insert(relative.clone());
        let target = dst.join(&relative);

        let src_meta = std::fs::metadata(&file).ctx(&file)?;
        let needs_copy = match std::fs::metadata(&target) {
            Err(_) => true,
            Ok(dst_meta) => {
                dst_meta.len() != src_meta.len()
                    || match (src_meta.modified(), dst_meta.modified()) {
                        (Ok(s), Ok(d)) => s > d,
                        _ => true,
                    }
            }
        };

        if needs_copy {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).ctx(parent)?;
            }
            let bytes = std::fs::copy(&file, &target).ctx(&target)?;
            report.copied += 1;
            report.bytes_copied += bytes;
        } else {
            report.unchanged += 1;
        }
    }

    for mirrored in walk_files(dst)? {
        let relative = mirrored
            .strip_prefix(dst)
            .unwrap_or(&mirrored)
            .to_path_buf();
        if !seen.contains(&relative) {
            std::fs::remove_file(&mirrored).ctx(&mirrored)?;
            report.removed += 1;
        }
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_auto_backup(dir: &Path, stamp: &str, label: &str) -> PathBuf {
        let path = dir.join(format!("backup_{stamp}_{label}.zip"));
        std::fs::write(&path, b"zip").unwrap();
        path
    }

    #[test]
    fn retention_keeps_newest_auto_backups_and_never_touches_manual_ones() {
        let tmp = tempfile::tempdir().unwrap();
        let svc = BedrockBackupService::new(tmp.path());
        for i in 0..5 {
            fake_auto_backup(
                tmp.path(),
                &format!("2026-01-0{}_10-00-00", i + 1),
                "Auto-backup",
            );
        }
        let manual = tmp.path().join("backup_2025-01-01_00-00-00_MyWorld.zip");
        std::fs::write(&manual, b"zip").unwrap();

        let removed = svc.prune_auto_backups(2).unwrap();

        assert_eq!(removed.len(), 3);
        let mut left: Vec<String> = std::fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            vec![
                "backup_2025-01-01_00-00-00_MyWorld.zip".to_string(),
                "backup_2026-01-04_10-00-00_Auto-backup.zip".to_string(),
                "backup_2026-01-05_10-00-00_Auto-backup.zip".to_string(),
            ]
        );
    }

    #[test]
    fn retention_zero_means_unlimited() {
        let tmp = tempfile::tempdir().unwrap();
        let svc = BedrockBackupService::new(tmp.path());
        fake_auto_backup(tmp.path(), "2026-01-01_10-00-00", "Pre-version-switch");
        fake_auto_backup(tmp.path(), "2026-01-02_10-00-00", "Pre-modpack-update");
        assert!(svc.prune_auto_backups(0).unwrap().is_empty());
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 2);
    }

    #[test]
    fn same_second_snapshots_do_not_overwrite_each_other() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path().join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(mods.join("a.jar"), b"a").unwrap();
        let svc = BedrockBackupService::new(tmp.path().join("out"));
        let folders = [("mods", mods)];
        let first = svc
            .create_snapshot(&folders, Some("Pre-modpack-update"))
            .unwrap();
        let second = svc
            .create_snapshot(&folders, Some("Pre-modpack-update"))
            .unwrap();
        assert_ne!(first, second);
        assert!(first.is_file() && second.is_file());
    }

    #[test]
    fn incremental_mirror_copies_only_changed_files() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("MyWorld");
        std::fs::create_dir_all(src.join("db")).unwrap();
        std::fs::write(src.join("level.dat"), b"level-v1").unwrap();
        std::fs::write(src.join("db").join("000001.ldb"), b"chunk").unwrap();
        std::fs::write(src.join("gone.txt"), b"bye").unwrap();
        let mirror = tmp.path().join("mirror");

        let first = incremental_mirror(&src, &mirror).unwrap();
        assert_eq!(first.copied, 3);
        assert_eq!(first.unchanged, 0);
        assert_eq!(first.bytes_copied, 8 + 5 + 3);

        let second = incremental_mirror(&src, &mirror).unwrap();
        assert_eq!((second.copied, second.unchanged), (0, 3));

        std::fs::write(src.join("level.dat"), b"level-v2-longer").unwrap();
        std::fs::remove_file(src.join("gone.txt")).unwrap();
        let third = incremental_mirror(&src, &mirror).unwrap();
        assert_eq!(third.copied, 1);
        assert_eq!(third.unchanged, 1);
        assert_eq!(third.removed, 1);
        assert_eq!(
            std::fs::read(mirror.join("level.dat")).unwrap(),
            b"level-v2-longer"
        );
        assert!(!mirror.join("gone.txt").exists());
    }

    #[test]
    fn mirror_world_lives_under_backups_mirrors_and_rejects_missing_source() {
        let tmp = tempfile::tempdir().unwrap();
        let world = tmp.path().join("Survival");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(world.join("level.dat"), b"x").unwrap();
        let svc = BedrockBackupService::new(tmp.path().join("Backups"));
        let report = svc.mirror_world(&world).unwrap();
        assert_eq!(report.copied, 1);
        assert!(tmp
            .path()
            .join("Backups/mirrors/Survival/level.dat")
            .is_file());
        assert!(svc.mirror_world(&tmp.path().join("nope")).is_err());
    }
}
