//! Persistent on-disk text cache for remote lists (version databases, release
//! indexes, mod search results). Keys are hashed with SHA-256 so any URL is a
//! safe file name. Writes go to a sibling temp file first and are renamed into
//! place, so a crash mid-write never leaves a truncated cache entry behind.
//!
//! Freshness is judged from the file's modification time. Callers pick the
//! TTL; [`TextCache::get_stale`] returns the last good copy regardless of age,
//! for offline or failed-fetch fallbacks.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct TextCache {
    dir: PathBuf,
}

impl TextCache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path_for(&self, key: &str) -> PathBuf {
        let digest = Sha256::digest(key.as_bytes());
        self.dir.join(format!("{}.txt", hex::encode(digest)))
    }

    /// The cached body for `key` if it was written within `ttl`.
    pub fn get_fresh(&self, key: &str, ttl: Duration) -> Option<String> {
        let path = self.path_for(key);
        let modified = fs::metadata(&path).ok()?.modified().ok()?;
        let age = modified.elapsed().unwrap_or(Duration::MAX);
        if age > ttl {
            return None;
        }
        fs::read_to_string(path).ok()
    }

    /// The cached body for `key` regardless of age, or `None` if never cached.
    pub fn get_stale(&self, key: &str) -> Option<String> {
        fs::read_to_string(self.path_for(key)).ok()
    }

    /// Stores `body` under `key`, replacing any previous entry atomically.
    pub fn store(&self, key: &str, body: &str) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let final_path = self.path_for(key);
        let tmp_path = final_path.with_extension("txt.tmp");
        fs::write(&tmp_path, body)?;
        if let Err(e) = fs::rename(&tmp_path, &final_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(e);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_cache(name: &str) -> TextCache {
        let dir = std::env::temp_dir().join(format!(
            "gl-text-cache-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        TextCache::new(dir)
    }

    #[test]
    fn store_then_read_fresh_and_stale() {
        let cache = temp_cache("roundtrip");
        assert!(cache.get_stale("k").is_none());
        cache.store("k", "hello").unwrap();
        assert_eq!(cache.get_fresh("k", Duration::from_secs(60)).as_deref(), Some("hello"));
        assert_eq!(cache.get_stale("k").as_deref(), Some("hello"));
        let _ = fs::remove_dir_all(cache.dir());
    }

    #[test]
    fn zero_ttl_is_stale_but_still_readable() {
        let cache = temp_cache("ttl");
        cache.store("k", "body").unwrap();
        std::thread::sleep(Duration::from_millis(20));
        assert!(cache.get_fresh("k", Duration::from_millis(1)).is_none());
        assert_eq!(cache.get_stale("k").as_deref(), Some("body"));
        let _ = fs::remove_dir_all(cache.dir());
    }

    #[test]
    fn overwrite_replaces_previous_body() {
        let cache = temp_cache("overwrite");
        cache.store("k", "one").unwrap();
        cache.store("k", "two").unwrap();
        assert_eq!(cache.get_stale("k").as_deref(), Some("two"));
        let _ = fs::remove_dir_all(cache.dir());
    }
}
