//! Thumbnail command for list views (screenshots, world icons). The frontend
//! never loads a full-size image into a list: it asks for a small cached JPEG
//! and displays that via `convertFileSrc`.

use std::path::{Path, PathBuf};

use gl_bedrock::thumbnail::{ThumbCache, LIST_THUMB_EDGE};

fn thumb_cache() -> ThumbCache {
    ThumbCache::new(gl_settings::launcher_root().join("cache").join("thumbs"))
}

fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg"))
        .unwrap_or(false)
}

/// Returns the path of a small JPEG thumbnail for `path`, generating and
/// caching it on first request.
#[tauri::command]
pub async fn image_thumb(path: String, edge: Option<u32>) -> Result<String, String> {
    let src = PathBuf::from(&path);
    if !is_supported_image(&src) || !src.is_file() {
        return Err(format!("Not a readable image: {path}"));
    }
    let edge = edge.unwrap_or(LIST_THUMB_EDGE).clamp(32, 512);
    let cache = thumb_cache();
    tauri::async_runtime::spawn_blocking(move || cache.thumb_for(&src, edge))
        .await
        .map_err(|e| e.to_string())?
        .map(|p| p.to_string_lossy().into_owned())
        .map_err(|e| format!("Thumbnail failed for {path}: {e}"))
}
