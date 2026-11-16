//! Small, cached JPEG thumbnails for screenshot and world-icon lists.
//!
//! The list views used to load every full-size PNG/JPEG straight into the
//! WebView, which is slow on the N5100 target. A thumbnail is generated once
//! per (source path, mtime, size, edge) and stored under the launcher cache
//! directory; the key changes when the source changes, so stale thumbnails are
//! never served. Writes go to a temp file and are renamed into place, so a
//! crash never leaves a half-written thumbnail behind.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Longest edge of a list thumbnail, in pixels.
pub const LIST_THUMB_EDGE: u32 = 320;

const JPEG_QUALITY: u8 = 80;

#[derive(Debug, Clone)]
pub struct ThumbCache {
    dir: PathBuf,
}

impl ThumbCache {
    /// `dir` is created on first use, e.g. `<launcher_root>/cache/thumbs`.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Returns the path to a JPEG thumbnail of `src` whose longest edge is at
    /// most `edge` pixels, generating it if no up-to-date copy exists.
    pub fn thumb_for(&self, src: &Path, edge: u32) -> io::Result<PathBuf> {
        let meta = std::fs::metadata(src)?;
        let mtime_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or_default();

        let mut hasher = DefaultHasher::new();
        src.to_string_lossy().hash(&mut hasher);
        mtime_ns.hash(&mut hasher);
        meta.len().hash(&mut hasher);
        edge.hash(&mut hasher);
        let out = self.dir.join(format!("{:016x}.jpg", hasher.finish()));

        if out.is_file() {
            return Ok(out);
        }

        std::fs::create_dir_all(&self.dir)?;
        let img = image::open(src).map_err(|e| io::Error::other(e.to_string()))?;
        let rgb = img.thumbnail(edge, edge).to_rgb8();

        let tmp = out.with_extension("jpg.tmp");
        {
            let file = std::fs::File::create(&tmp)?;
            let mut writer = io::BufWriter::new(file);
            let encoder =
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut writer, JPEG_QUALITY);
            rgb.write_with_encoder(encoder)
                .map_err(|e| io::Error::other(e.to_string()))?;
        }
        std::fs::rename(&tmp, &out)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "gl-thumb-test-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write_png(path: &Path, w: u32, h: u32) {
        image::RgbImage::from_pixel(w, h, image::Rgb([10, 200, 30]))
            .save(path)
            .unwrap();
    }

    #[test]
    fn generates_small_jpeg_and_reuses_it() {
        let d = scratch("reuse");
        let src = d.join("shot.png");
        write_png(&src, 1920, 1080);
        let cache = ThumbCache::new(d.join("thumbs"));

        let first = cache.thumb_for(&src, 128).unwrap();
        assert!(first.extension().unwrap() == "jpg");
        let (w, h) = image::image_dimensions(&first).unwrap();
        assert!(w.max(h) <= 128, "thumb was {w}x{h}");
        assert_eq!(w, 128);

        let mtime = std::fs::metadata(&first).unwrap().modified().unwrap();
        let second = cache.thumb_for(&src, 128).unwrap();
        assert_eq!(first, second);
        assert_eq!(std::fs::metadata(&second).unwrap().modified().unwrap(), mtime);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn different_edge_or_changed_source_gets_new_key() {
        let d = scratch("key");
        let src = d.join("shot.png");
        write_png(&src, 640, 480);
        let cache = ThumbCache::new(d.join("thumbs"));

        let small = cache.thumb_for(&src, 64).unwrap();
        let big = cache.thumb_for(&src, 200).unwrap();
        assert_ne!(small, big);

        // Rewriting the source with a different size changes the key.
        std::thread::sleep(std::time::Duration::from_millis(20));
        write_png(&src, 300, 300);
        let after = cache.thumb_for(&src, 64).unwrap();
        assert_ne!(small, after);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn corrupt_source_is_an_error_not_a_panic() {
        let d = scratch("bad");
        let src = d.join("broken.png");
        std::fs::write(&src, b"not an image").unwrap();
        let cache = ThumbCache::new(d.join("thumbs"));
        assert!(cache.thumb_for(&src, 64).is_err());
        assert!(cache.thumb_for(&d.join("missing.png"), 64).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
