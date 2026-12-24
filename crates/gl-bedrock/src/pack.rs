//! Resource/behavior/skin pack enumeration. Mirrors
//! `Services/BedrockPackService.cs`.

use std::path::{Path, PathBuf};

use crate::error::{IoContext, Result};
use crate::model::{BedrockPack, PackKind};
use crate::util::{directory_size, iso_from_systemtime};

const ICON_NAMES: &[&str] = &["pack_icon.png", "pack_icon.jpg", "pack_icon.jpeg"];

pub struct BedrockPackService;

impl BedrockPackService {
    pub fn new() -> Self {
        Self
    }

    /// Lists the packs found directly under `dir`, tagging each with `kind`.
    /// Sorted by display name (case-insensitive), matching the C# ordering.
    pub fn list_packs(&self, dir: &Path, kind: PackKind) -> Result<Vec<BedrockPack>> {
        let mut result = Vec::new();
        if !dir.is_dir() {
            return Ok(result);
        }

        for entry in std::fs::read_dir(dir).ctx(dir)? {
            let entry = entry.ctx(dir)?;
            let pack_dir = entry.path();
            if !pack_dir.is_dir() && !is_packed(&pack_dir) {
                continue;
            }

            let name = read_pack_name(&pack_dir).unwrap_or_else(|| {
                pack_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
            let modified = std::fs::metadata(&pack_dir)
                .and_then(|m| m.modified())
                .map(iso_from_systemtime)
                .unwrap_or_default();

            result.push(BedrockPack {
                name,
                folder_path: pack_dir.to_string_lossy().into_owned(),
                kind: kind.as_str().to_string(),
                size_bytes: if pack_dir.is_dir() {
                    directory_size(&pack_dir)
                } else {
                    entry.metadata().map_or(0, |m| m.len())
                },
                modified_at: modified,
                icon_path: find_icon(&pack_dir),
            });
        }

        result.sort_by_key(|p| p.name.to_lowercase());
        Ok(result)
    }

    pub fn delete_pack(&self, path: &Path) -> Result<()> {
        gl_persistence::recycle(path).ctx(path)
    }
}

impl Default for BedrockPackService {
    fn default() -> Self {
        Self::new()
    }
}

fn find_icon(pack_dir: &Path) -> Option<String> {
    ICON_NAMES
        .iter()
        .map(|name| pack_dir.join(name))
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
}

/// A pack the game loads without unpacking it: a `.mcpack` or `.zip` file that
/// lies in a packs folder.
pub(crate) fn is_packed(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mcpack") || e.eq_ignore_ascii_case("zip"))
}

/// The manifest of an unpacked or packed pack.
pub(crate) fn manifest_text(pack: &Path) -> Option<String> {
    use std::io::Read;
    const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
    if pack.is_dir() {
        return std::fs::read_to_string(pack.join("manifest.json")).ok();
    }
    let mut zip = zip::ZipArchive::new(std::fs::File::open(pack).ok()?).ok()?;
    // Some archives hold the pack inside one more folder.
    let name = zip
        .file_names()
        .filter_map(|n| n.ok())
        .filter(|n| n.rsplit(['/', '\\']).next() == Some("manifest.json"))
        .min_by_key(|n| n.matches(['/', '\\']).count())?
        .to_string();
    let mut text = String::new();
    zip.by_name(&name)
        .ok()?
        .take(MAX_MANIFEST_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

fn read_pack_name(pack_dir: &Path) -> Option<String> {
    let text = manifest_text(pack_dir)?;
    let json: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let name = json.get("header")?.get("name")?.as_str()?;
    if name.is_empty() || name.to_lowercase().starts_with("pack.") {
        None
    } else {
        Some(name.to_string())
    }
}

/// Well-known pack directory kinds, matching `BedrockPackService.DirFor`.
/// Callers supply the actual root path for each (com.mojang location
/// resolution is out of this crate's scope — see the module docs on
/// [`crate::instance`]).
pub struct PackDirs {
    pub resource: PathBuf,
    pub behavior: PathBuf,
    pub skin: PathBuf,
    pub resource_dev: PathBuf,
    pub behavior_dev: PathBuf,
    pub skin_dev: PathBuf,
}

impl PackDirs {
    pub fn dir_for(&self, kind: PackKind) -> &Path {
        match kind {
            PackKind::Resource => &self.resource,
            PackKind::Behavior => &self.behavior,
            PackKind::Skin => &self.skin,
            PackKind::ResourceDev => &self.resource_dev,
            PackKind::BehaviorDev => &self.behavior_dev,
            PackKind::SkinDev => &self.skin_dev,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn packed_packs_are_listed_named_and_deleted() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("My Pack.mcpack");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
        let options: zip::write::FileOptions<()> = Default::default();
        zip.start_file("inner/manifest.json", options).unwrap();
        zip.write_all(br#"{"header":{"name":"Shiny","uuid":"u","version":[1,0,0]}}"#)
            .unwrap();
        zip.finish().unwrap();
        std::fs::write(tmp.path().join("damaged.mcpack"), "x").unwrap();
        std::fs::write(tmp.path().join("notes.txt"), "x").unwrap();

        let svc = BedrockPackService::new();
        let packs = svc.list_packs(tmp.path(), PackKind::Resource).unwrap();
        let names: Vec<&str> = packs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["damaged.mcpack", "Shiny"]);
        assert!(packs[1].size_bytes > 0);
        svc.delete_pack(&file).unwrap();
        assert!(!file.exists());
    }
}
