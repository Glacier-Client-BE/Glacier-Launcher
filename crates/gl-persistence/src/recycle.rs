//! Deletes of things the user made or chose go to the Recycle Bin.

use std::io;
use std::path::Path;

/// Moves `path` to the Recycle Bin. A missing path is fine.
///
/// Anything inside the temp folder is deleted for good: nobody looks for it
/// in the bin, and tests work there.
///
/// Never falls back to a permanent delete, because the screens promise the
/// Recycle Bin. A link is removed itself; what it points to stays.
pub fn recycle(path: &Path) -> io::Result<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if is_link(&meta) {
        return std::fs::remove_dir(path).or_else(|_| std::fs::remove_file(path));
    }
    if !in_temp(path) {
        return to_bin(path);
    }
    if meta.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Whether this is a symbolic link or a junction (which Rust does not report
/// as a symlink).
pub fn is_link(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        // Cloud files are reparse points too, but have another tag; treat only
        // directories and real symlinks as links.
        meta.file_type().is_symlink()
            || (meta.is_dir() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

fn in_temp(path: &Path) -> bool {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    real(path).starts_with(real(&std::env::temp_dir()))
}

#[cfg(windows)]
fn to_bin(path: &Path) -> io::Result<()> {
    // Off the caller's thread: the shell needs its own COM apartment there.
    let owned = path.to_path_buf();
    std::thread::spawn(move || trash::delete(&owned).map_err(|e| e.to_string()))
        .join()
        .unwrap_or_else(|_| Err("the shell stopped answering".into()))
        .map_err(|e| {
            tracing::warn!("recycle {} failed: {e}", path.display());
            let name = path.file_name().unwrap_or(path.as_os_str());
            let why = if e.contains("too large") || e.contains("too deep") {
                "It is too big for the bin, so nothing was deleted. Remove it in Explorer instead."
            } else if e.contains("not available") || e.contains("could not be found") {
                "This drive has no Recycle Bin, so nothing was deleted. Remove it in Explorer instead."
            } else {
                "Close programs that use it and try again."
            };
            io::Error::other(format!(
                "Windows could not move \"{}\" to the Recycle Bin. {why}",
                name.to_string_lossy()
            ))
        })
}

#[cfg(not(windows))]
fn to_bin(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_files_and_folders_and_ignores_missing_ones() {
        let dir = std::env::temp_dir().join(format!("gl-recycle-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::write(dir.join("a/x.txt"), "x").unwrap();
        recycle(&dir.join("a/x.txt")).unwrap();
        assert!(!dir.join("a/x.txt").exists());
        recycle(&dir).unwrap();
        assert!(!dir.exists());
        recycle(&dir).unwrap();
    }

    /// `cargo test -p gl-persistence -- --ignored real_bin`: puts a small file
    /// and a folder into the Recycle Bin, finds them there and removes them.
    #[cfg(windows)]
    #[test]
    #[ignore = "uses the real Recycle Bin"]
    fn real_bin_takes_files_and_folders() {
        const PREFIX: &str = "glacier-recycle-test-";
        let home = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let (file, folder) = (
            home.join(format!("{PREFIX}file")),
            home.join(format!("{PREFIX}folder")),
        );
        std::fs::write(&file, "test").unwrap();
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("x"), "test").unwrap();
        recycle(&file).unwrap();
        recycle(&folder).unwrap();
        assert!(!file.exists() && !folder.exists());
        let ours: Vec<_> = trash::os_limited::list()
            .unwrap()
            .into_iter()
            .filter(|i| i.name.to_string_lossy().starts_with(PREFIX))
            .collect();
        let has = |kind: &str| {
            ours.iter()
                .any(|i| i.name.to_string_lossy().ends_with(kind))
        };
        assert!(has("file") && has("folder"), "{ours:?}");
        trash::os_limited::purge_all(ours).unwrap();
    }
}
