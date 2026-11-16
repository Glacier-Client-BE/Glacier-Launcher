//! Keeps the previous version of a client DLL when a new one is installed, so
//! a bad update can be undone with one click.
//!
//! For `Foo.dll` the previous copy lives at `Foo.dll.prev`. Rolling back swaps
//! the two files, so a rollback can itself be undone by rolling back again.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{ClientsError, Result};

/// `Foo.dll` -> `Foo.dll.prev`.
pub fn previous_path(dll: &Path) -> PathBuf {
    let mut name = dll.as_os_str().to_owned();
    name.push(".prev");
    PathBuf::from(name)
}

/// `Foo.dll` -> `Foo.dll.swap`, used as the temp name during a swap.
fn swap_path(dll: &Path) -> PathBuf {
    let mut name = dll.as_os_str().to_owned();
    name.push(".swap");
    PathBuf::from(name)
}

pub fn has_previous(dll: &Path) -> bool {
    previous_path(dll).is_file()
}

/// Installs `new_file` as `dll`, keeping the old `dll` as `dll.prev`.
///
/// `new_file` must be a finished download (for example `Foo.dll.dl`) and is
/// consumed. If the old DLL is missing, nothing is kept and the new file is
/// simply installed. On failure the old DLL is put back where it was.
/// Returns the path of the kept previous copy, if there was one.
pub fn install_keeping_previous(dll: &Path, new_file: &Path) -> Result<Option<PathBuf>> {
    if let Some(parent) = dll.parent() {
        fs::create_dir_all(parent)?;
    }
    let prev = previous_path(dll);
    let had_old = dll.is_file();

    if had_old {
        if prev.exists() {
            fs::remove_file(&prev)?;
        }
        fs::rename(dll, &prev)?;
    }

    if let Err(e) = fs::rename(new_file, dll) {
        // Put the old DLL back so the client keeps working.
        if had_old {
            let _ = fs::rename(&prev, dll);
        }
        let _ = fs::remove_file(new_file);
        return Err(e.into());
    }

    Ok(had_old.then_some(prev))
}

/// Swaps `dll` and `dll.prev`. The version being replaced becomes the new
/// `.prev`, so calling this twice returns to where you started.
pub fn rollback(dll: &Path) -> Result<()> {
    let prev = previous_path(dll);
    if !prev.is_file() {
        return Err(ClientsError::NotFound(format!(
            "no previous version of {} to roll back to",
            file_name_lossy(dll)
        )));
    }
    let swap = swap_path(dll);
    if dll.is_file() {
        fs::rename(dll, &swap)?;
    }
    if let Err(e) = fs::rename(&prev, dll) {
        if swap.is_file() {
            let _ = fs::rename(&swap, dll);
        }
        return Err(e.into());
    }
    if swap.is_file() {
        fs::rename(&swap, &prev)?;
    }
    Ok(())
}

fn file_name_lossy(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(dir: &Path, name: &str, body: &[u8]) -> PathBuf {
        let p = dir.join(name);
        fs::write(&p, body).unwrap();
        p
    }

    #[test]
    fn install_keeps_previous_and_rollback_restores_it() {
        let t = tempfile::tempdir().unwrap();
        let dll = setup(t.path(), "Client.dll", b"v1");
        let dl = setup(t.path(), "Client.dll.dl", b"v2");

        let kept = install_keeping_previous(&dll, &dl).unwrap();
        assert_eq!(kept, Some(previous_path(&dll)));
        assert_eq!(fs::read(&dll).unwrap(), b"v2");
        assert_eq!(fs::read(previous_path(&dll)).unwrap(), b"v1");
        assert!(!dl.exists());

        rollback(&dll).unwrap();
        assert_eq!(fs::read(&dll).unwrap(), b"v1");
        assert_eq!(fs::read(previous_path(&dll)).unwrap(), b"v2");

        // Rolling back again undoes the rollback.
        rollback(&dll).unwrap();
        assert_eq!(fs::read(&dll).unwrap(), b"v2");
    }

    #[test]
    fn first_install_keeps_nothing() {
        let t = tempfile::tempdir().unwrap();
        let dll = t.path().join("Client.dll");
        let dl = setup(t.path(), "Client.dll.dl", b"v1");
        assert_eq!(install_keeping_previous(&dll, &dl).unwrap(), None);
        assert!(!has_previous(&dll));
        assert_eq!(fs::read(&dll).unwrap(), b"v1");
    }

    #[test]
    fn rollback_without_previous_is_an_error_and_changes_nothing() {
        let t = tempfile::tempdir().unwrap();
        let dll = setup(t.path(), "Client.dll", b"v1");
        assert!(rollback(&dll).is_err());
        assert_eq!(fs::read(&dll).unwrap(), b"v1");
    }
}
