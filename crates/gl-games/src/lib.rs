//! Glacier Games: everything the launcher does for our own games, as plain
//! functions that take paths. The Tauri commands only find the paths.

pub mod catalog;
pub mod mods;
mod originals;
pub mod packs;
pub mod release;
pub mod saves;
pub mod settings_file;
pub mod store;
pub mod zipsafe;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Map, Value};

/// UTC, "2026-12-24T18:00:00Z".
pub fn iso(time: SystemTime) -> String {
    chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn say(what: &str, e: impl std::fmt::Display) -> String {
    format!("Couldn't {what}: {e}")
}

/// A JSON object from a file. `Ok(None)` when there is no file, an error when
/// it is damaged. Editors like to add a byte order mark, so that is skipped.
fn read_object(path: &Path) -> Result<Option<Map<String, Value>>, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(say(&format!("read {name}"), e)),
    };
    parse_object(&text)
        .map(Some)
        .ok_or_else(|| format!("{name} is damaged."))
}

fn parse_object(text: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(map)) => Some(map),
        _ => None,
    }
}

/// Like [`read_object`] for a file about to be rewritten: a damaged one counts
/// as empty and is kept as `.bak`.
fn object_to_rewrite(path: &Path) -> Result<Map<String, Value>, String> {
    match read_object(path) {
        Ok(map) => Ok(map.unwrap_or_default()),
        Err(_) => {
            let mut bak = path.as_os_str().to_owned();
            bak.push(".bak");
            std::fs::copy(path, bak).map_err(|e| say("keep a copy of a damaged file", e))?;
            Ok(Map::new())
        }
    }
}

fn write_json(path: &Path, value: &impl serde::Serialize) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| say("save", e))?;
    gl_persistence::write_atomic(path, &text).map_err(|e| say("save", e))
}

/// Temp file, then rename, for files that aren't text.
fn write_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp-{}", uuid::Uuid::new_v4().simple()));
    let written = std::fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(bytes).and_then(|_| f.sync_all()))
        .and_then(|_| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// A hidden, unused path beside what is being built.
fn staging(dir: &Path) -> PathBuf {
    dir.join(format!(".staging-{}", uuid::Uuid::new_v4().simple()))
}

fn folder_size(dir: &Path) -> u64 {
    zipsafe::walk(dir).map_or(0, |files| files.iter().map(|(_, size)| size).sum())
}

#[cfg(test)]
pub(crate) mod testing {
    use std::io::Write as _;
    use std::path::Path;

    pub fn zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, data) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }

    pub fn write(path: &Path, data: impl AsRef<[u8]>) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, data).unwrap();
    }

    pub fn png(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        let data = vec![0; (width * height * 4) as usize];
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&data)
            .unwrap();
        out
    }
}
