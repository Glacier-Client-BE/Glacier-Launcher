//! Reuse of game files other launchers already downloaded.
//!
//! Before a library, asset object or client jar is downloaded, the same
//! relative path is looked up in a few well-known folders of other launchers.
//! A candidate is only used when its SHA-1 equals the hash the version/asset
//! JSON pins, so a stale or modified file is never reused.
//!
// Adapted from Horizon launcher (MIT, horizon-rust/horizon): the approach of
// finding another launcher's copy of a pinned file by its SHA-1 and linking it
// into place instead of downloading it (launcher/src/sources.rs,
// launcher/src/other_launchers.rs).

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

/// File name of the per-launcher-folder index of verified files, stored
/// beside `libraries/`, `assets/` and `versions/` in the Minecraft folder.
pub const INDEX_FILE_NAME: &str = "glacier-file-index.json";

/// A file the version/asset JSON describes: its path relative to a launcher's
/// base folder (`libraries/...`, `assets/objects/xx/...`, `versions/...`) and
/// its SHA-1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    pub rel: String,
    pub sha1: String,
}

impl Expected {
    pub fn new(rel: impl Into<String>, sha1: impl Into<String>) -> Self {
        Self {
            rel: rel.into(),
            sha1: sha1.into(),
        }
    }
}

/// Base folders that other launchers keep `libraries/`, `assets/` and
/// `versions/` in. Only folders that exist are returned, and `mc_dir` itself
/// is left out. Called once per install: it stats a fixed list, never scans.
pub fn discover_roots(mc_dir: &Path) -> Vec<PathBuf> {
    let own = fs::canonicalize(mc_dir).ok();
    candidate_bases()
        .into_iter()
        .filter(|base| base.is_dir())
        .filter(|base| match (&own, fs::canonicalize(base).ok()) {
            (Some(own), Some(base)) => *own != base,
            _ => true,
        })
        .collect()
}

#[cfg(windows)]
fn candidate_bases() -> Vec<PathBuf> {
    let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) else {
        return Vec::new();
    };
    vec![
        // The official launcher.
        appdata.join(".minecraft"),
        // Horizon's own folder.
        appdata.join("horizon-launcher").join("minecraft"),
        // Prism Launcher keeps shared `libraries/` and `assets/` here.
        appdata.join("PrismLauncher"),
        // TLauncher.
        appdata.join(".tlauncher"),
    ]
}

#[cfg(not(windows))]
fn candidate_bases() -> Vec<PathBuf> {
    match std::env::var_os("HOME").map(PathBuf::from) {
        Some(home) => vec![home.join(".minecraft")],
        None => Vec::new(),
    }
}

/// Lowercase hex SHA-1 of a file, read in chunks. `None` if it can't be read.
pub fn sha1_file(path: &Path) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let mut hasher = Sha1::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(format!("{:x}", hasher.finalize()))
}

/// The first of `candidates` that is a file whose SHA-1 equals `sha1`.
pub fn find_matching(candidates: &[PathBuf], sha1: &str) -> Option<PathBuf> {
    if sha1.len() != 40 {
        return None;
    }
    candidates
        .iter()
        .find(|path| {
            path.is_file()
                && sha1_file(path).is_some_and(|actual| actual.eq_ignore_ascii_case(sha1))
        })
        .cloned()
}

/// Looks for a verified copy of `expected` under `roots` and places it at
/// `dest`. Returns `true` only when the file was placed; `false` means the
/// caller should download as usual. Never returns an error, so a bad
/// candidate cannot fail an install.
pub fn reuse_into(roots: &[PathBuf], expected: &Expected, dest: &Path) -> bool {
    if roots.is_empty() {
        return false;
    }
    let candidates: Vec<PathBuf> = roots.iter().map(|r| r.join(&expected.rel)).collect();
    let Some(src) = find_matching(&candidates, &expected.sha1) else {
        return false;
    };
    place(&src, dest).is_ok()
}

/// One verified file: the SHA-1 it was checked against plus the size and
/// modification time seen at that moment. While those two still match, the
/// file is trusted without hashing it again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry {
    pub sha1: String,
    pub size: u64,
    pub mtime_ms: i64,
}

/// Index of verified files, keyed by the relative path from [`Expected::rel`].
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct FileIndex {
    #[serde(default)]
    files: HashMap<String, IndexEntry>,
}

/// Size and mtime (ms since the Unix epoch) of a regular file.
fn stamp(path: &Path) -> Option<(u64, i64)> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis();
    Some((meta.len(), i64::try_from(mtime).ok()?))
}

impl FileIndex {
    /// Loads the index at `path`. A missing or unreadable index is treated as
    /// empty, so the worst case is re-hashing once.
    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Writes the index atomically: temp file, then rename over `path`.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec(self).map_err(io::Error::other)?;
        let tmp = path.with_extension("json.part");
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, path).inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })
    }

    /// `true` when `file` was recorded with this `sha1` and its size and
    /// mtime have not changed since.
    pub fn is_current(&self, rel: &str, sha1: &str, file: &Path) -> bool {
        let Some(entry) = self.files.get(rel) else {
            return false;
        };
        if !entry.sha1.eq_ignore_ascii_case(sha1) {
            return false;
        }
        matches!(stamp(file), Some((size, mtime)) if size == entry.size && mtime == entry.mtime_ms)
    }

    /// Records `file` as verified against `sha1`. The caller must have checked
    /// the hash already; this only captures the current size and mtime.
    pub fn record(&mut self, rel: &str, sha1: &str, file: &Path) {
        match stamp(file) {
            Some((size, mtime_ms)) => {
                self.files.insert(
                    rel.to_string(),
                    IndexEntry {
                        sha1: sha1.to_ascii_lowercase(),
                        size,
                        mtime_ms,
                    },
                );
            }
            None => {
                self.files.remove(rel);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// `true` when `dest` already holds the file `expected` describes. An index
/// hit (same size and mtime) is trusted without reading the file. Otherwise
/// the file is hashed once and, when it matches, recorded in the index.
/// Blocking: call from `spawn_blocking`. Never errors.
pub fn check_existing(index: &Mutex<FileIndex>, expected: &Expected, dest: &Path) -> bool {
    if !dest.is_file() {
        return false;
    }
    if let Ok(guard) = index.lock() {
        if guard.is_current(&expected.rel, &expected.sha1, dest) {
            return true;
        }
    }
    let matches = sha1_file(dest).is_some_and(|actual| actual.eq_ignore_ascii_case(&expected.sha1));
    if matches {
        record_verified(index, expected, dest);
    }
    matches
}

/// Records `dest` in the index as verified against `expected.sha1`. The
/// caller must have checked the hash.
pub fn record_verified(index: &Mutex<FileIndex>, expected: &Expected, dest: &Path) {
    if let Ok(mut guard) = index.lock() {
        guard.record(&expected.rel, &expected.sha1, dest);
    }
}

/// Places `src` at `dest` atomically: hard-link (or copy when linking fails,
/// e.g. across volumes) to a temp sibling, then rename it into place.
fn place(src: &Path, dest: &Path) -> io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = dest.with_extension(match dest.extension() {
        Some(ext) => format!("{}.reuse.part", ext.to_string_lossy()),
        None => "reuse.part".to_string(),
    });
    let _ = fs::remove_file(&tmp);
    if fs::hard_link(src, &tmp).is_err() {
        if let Err(e) = fs::copy(src, &tmp) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
    }
    fs::rename(&tmp, dest).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // SHA-1 of the bytes b"abc".
    const ABC_SHA1: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

    fn write(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn sha1_file_matches_known_vector() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f.bin");
        write(&file, b"abc");
        assert_eq!(sha1_file(&file).as_deref(), Some(ABC_SHA1));
    }

    #[test]
    fn hash_match_reuses_other_launcher_file() {
        let other = tempfile::tempdir().unwrap();
        let mine = tempfile::tempdir().unwrap();
        write(
            &other.path().join("libraries/com/x/y/1.0/y-1.0.jar"),
            b"abc",
        );

        let roots = vec![other.path().to_path_buf()];
        let expected = Expected::new("libraries/com/x/y/1.0/y-1.0.jar", ABC_SHA1);
        let dest = mine.path().join("libraries/com/x/y/1.0/y-1.0.jar");

        assert!(reuse_into(&roots, &expected, &dest));
        assert_eq!(fs::read(&dest).unwrap(), b"abc");
        assert!(!dest.with_extension("jar.reuse.part").exists());
    }

    #[test]
    fn hash_mismatch_falls_back_to_download() {
        let other = tempfile::tempdir().unwrap();
        let mine = tempfile::tempdir().unwrap();
        write(
            &other.path().join("assets/objects/aa/aabbcc"),
            b"not the right bytes",
        );

        let roots = vec![other.path().to_path_buf()];
        let expected = Expected::new("assets/objects/aa/aabbcc", ABC_SHA1);
        let dest = mine.path().join("assets/objects/aa/aabbcc");

        assert!(!reuse_into(&roots, &expected, &dest));
        assert!(!dest.exists());
    }

    #[test]
    fn selection_skips_mismatched_candidate_and_takes_matching_one() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        write(&a.path().join("versions/1.21/1.21.jar"), b"wrong");
        write(&b.path().join("versions/1.21/1.21.jar"), b"abc");
        let candidates = vec![
            a.path().join("versions/1.21/1.21.jar"),
            b.path().join("versions/1.21/1.21.jar"),
        ];
        assert_eq!(
            find_matching(&candidates, ABC_SHA1),
            Some(b.path().join("versions/1.21/1.21.jar"))
        );
    }

    #[test]
    fn no_hash_or_no_roots_never_reuses() {
        let other = tempfile::tempdir().unwrap();
        write(&other.path().join("libraries/a.jar"), b"abc");
        let roots = vec![other.path().to_path_buf()];
        let mine = tempfile::tempdir().unwrap();
        let dest = mine.path().join("libraries/a.jar");

        assert!(!reuse_into(
            &roots,
            &Expected::new("libraries/a.jar", ""),
            &dest
        ));
        assert!(!reuse_into(
            &[],
            &Expected::new("libraries/a.jar", ABC_SHA1),
            &dest
        ));
        assert!(!dest.exists());
    }

    #[test]
    fn discover_roots_excludes_own_folder() {
        let own = tempfile::tempdir().unwrap();
        // Whatever the platform's bases are, the launcher's own folder is never returned.
        assert!(!discover_roots(own.path()).contains(&own.path().to_path_buf()));
    }

    #[test]
    fn index_hit_skips_hashing_when_size_and_mtime_match() {
        let mine = tempfile::tempdir().unwrap();
        let dest = mine.path().join("libraries/a.jar");
        write(&dest, b"abc");
        let original_mtime = fs::metadata(&dest).unwrap().modified().unwrap();
        let index = Mutex::new(FileIndex::default());
        let expected = Expected::new("libraries/a.jar", ABC_SHA1);

        // First check hashes the file and records it.
        assert!(check_existing(&index, &expected, &dest));
        assert_eq!(index.lock().unwrap().len(), 1);

        // Same size and mtime but different bytes: only an index hit can say
        // "valid" here, so this proves the file was not read again.
        write(&dest, b"xyz");
        fs::File::options()
            .write(true)
            .open(&dest)
            .unwrap()
            .set_modified(original_mtime)
            .unwrap();
        assert!(check_existing(&index, &expected, &dest));

        // A size change invalidates the entry; the hash then fails.
        write(&dest, b"abcdef");
        assert!(!check_existing(&index, &expected, &dest));
    }

    #[test]
    fn index_round_trips_through_disk_and_ignores_corrupt_files() {
        let mine = tempfile::tempdir().unwrap();
        let file = mine.path().join("libraries/a.jar");
        write(&file, b"abc");
        let index_path = mine.path().join(INDEX_FILE_NAME);

        let mut index = FileIndex::default();
        index.record("libraries/a.jar", ABC_SHA1, &file);
        index.save(&index_path).unwrap();

        let loaded = FileIndex::load(&index_path);
        assert!(loaded.is_current("libraries/a.jar", ABC_SHA1, &file));
        assert!(!loaded.is_current("libraries/a.jar", &"0".repeat(40), &file));

        fs::write(&index_path, b"{ not json").unwrap();
        assert!(FileIndex::load(&index_path).is_empty());
    }
}
