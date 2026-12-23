//! Converts a resource pack between Java (`.zip`, `pack.mcmeta`) and Bedrock
//! (`.mcpack`, `manifest.json`), the way PacksMC builds a pack for every version.
//!
//! What converts: textures, matched by folder and file name (Java `block/`,
//! `item/`, `gui/`, `entity/`, `environment/`, ... to Bedrock `blocks/`,
//! `items/`, `ui/`, `entity/`, ...), plus the picture and the pack's name.
//! Bedrock also needs `terrain_texture.json` and `item_texture.json` to know
//! which picture belongs to which block and item; they are written from the
//! texture names.
//!
//! What doesn't: models, block states, sounds, translations and fonts use
//! different formats in the two editions, so they are left out and counted in
//! the report. Animated textures keep their pictures but lose their timing.
//! Textures are matched by name, so a block or item that Bedrock names
//! differently keeps its Java name and shows the default look in game.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::Path;

use serde::Serialize;
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::pack_tools::root_prefix;

/// Java texture folder and its Bedrock folder.
const TEXTURE_DIRS: &[(&str, &str)] = &[
    ("block", "blocks"),
    ("item", "items"),
    ("gui", "ui"),
    ("entity", "entity"),
    ("environment", "environment"),
    ("particle", "particle"),
    ("misc", "misc"),
    ("painting", "painting"),
    ("colormap", "colormap"),
];

/// The newest Java `pack_format` seen on current packs (their `max_format`).
pub const DEFAULT_JAVA_PACK_FORMAT: u32 = 97;
const MIN_ENGINE: [u64; 3] = [1, 21, 0];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skipped {
    pub what: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConvertReport {
    pub converted: usize,
    pub skipped: Vec<Skipped>,
    pub notes: Vec<String>,
}

#[derive(Default)]
struct Tally {
    converted: usize,
    skipped: BTreeMap<String, usize>,
}

impl Tally {
    fn skip(&mut self, what: &str) {
        *self.skipped.entry(what.to_string()).or_insert(0) += 1;
    }

    fn into_report(self, notes: Vec<String>) -> ConvertReport {
        ConvertReport {
            converted: self.converted,
            skipped: self
                .skipped
                .into_iter()
                .map(|(what, count)| Skipped { what, count })
                .collect(),
            notes,
        }
    }
}

fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

fn open(path: &Path) -> io::Result<ZipArchive<std::fs::File>> {
    let file = std::fs::File::open(path)?;
    ZipArchive::new(file).map_err(|e| invalid(format!("Not a zip pack: {e}")))
}

/// Every file name in the zip, without folders.
fn file_names(archive: &ZipArchive<std::fs::File>) -> Vec<String> {
    archive
        .file_names()
        .filter_map(|n| n.ok().map(|c| c.into_owned()))
        .filter(|n| !n.ends_with('/'))
        .collect()
}

fn read_entry(archive: &mut ZipArchive<std::fs::File>, name: &str) -> Option<Vec<u8>> {
    let mut entry = archive.by_name(name).ok()?;
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// A name for the pack: the Java description when it is plain text, else the file name.
fn java_description(mcmeta: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(mcmeta).ok()?;
    match &value["pack"]["description"] {
        serde_json::Value::String(s)
            if !s.trim().is_empty() && !s.trim_start().starts_with('{') =>
        {
            Some(s.trim().to_string())
        }
        _ => None,
    }
}

fn bedrock_name(manifest: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(manifest).ok()?;
    value["header"]["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Converted pack".into())
}

/// A stable UUID (version 5 layout) from a seed, so converting the same pack
/// gives the same identity and Bedrock treats a re-conversion as an update.
pub fn stable_uuid(seed: &str) -> String {
    let digest = Sha256::digest(seed.as_bytes());
    let mut b = [0u8; 16];
    b.copy_from_slice(&digest[..16]);
    b[6] = (b[6] & 0x0f) | 0x50;
    b[8] = (b[8] & 0x3f) | 0x80;
    let tail = b[10..16].iter().fold(0u64, |acc, x| (acc << 8) | *x as u64);
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
        u16::from_be_bytes([b[4], b[5]]),
        u16::from_be_bytes([b[6], b[7]]),
        u16::from_be_bytes([b[8], b[9]]),
        tail
    )
}

fn manifest_json(name: &str, seed: &str) -> io::Result<Vec<u8>> {
    let value = serde_json::json!({
        "format_version": 2,
        "header": {
            "name": name,
            "description": "Converted with Glacier Launcher",
            "uuid": stable_uuid(&format!("{seed}:header")),
            "version": [1, 0, 0],
            "min_engine_version": MIN_ENGINE,
        },
        "modules": [{
            "type": "resources",
            "uuid": stable_uuid(&format!("{seed}:module")),
            "version": [1, 0, 0],
        }],
    });
    serde_json::to_vec_pretty(&value).map_err(|e| invalid(e.to_string()))
}

fn texture_list(
    name: &str,
    texture_name: &str,
    entries: &BTreeMap<String, String>,
) -> io::Result<Vec<u8>> {
    let mut data = serde_json::Map::new();
    for (key, path) in entries {
        data.insert(key.clone(), serde_json::json!({ "textures": path }));
    }
    let value = serde_json::json!({
        "resource_pack_name": name,
        "texture_name": texture_name,
        "texture_data": data,
    });
    serde_json::to_vec_pretty(&value).map_err(|e| invalid(e.to_string()))
}

fn options() -> SimpleFileOptions {
    SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(9))
}

/// Writes a new zip at `dst` through `fill`, via a temporary file so `dst` is
/// never left half written. A failed write leaves no file behind.
fn write_output(
    dst: &Path,
    fill: impl FnOnce(&mut ZipWriter<std::fs::File>) -> io::Result<()>,
) -> io::Result<()> {
    let tmp = dst.with_extension("tmp");
    let result = (|| {
        let mut zip = ZipWriter::new(std::fs::File::create(&tmp)?);
        fill(&mut zip)?;
        zip.finish().map_err(|e| invalid(e.to_string()))?;
        std::fs::rename(&tmp, dst)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn put(zip: &mut ZipWriter<std::fs::File>, name: &str, bytes: &[u8]) -> io::Result<()> {
    zip.start_file(name, options())
        .map_err(|e| invalid(e.to_string()))?;
    zip.write_all(bytes)
}

/// Converts a Java pack to a Bedrock `.mcpack` at `dst`.
pub fn to_bedrock(src: &Path, dst: &Path) -> io::Result<ConvertReport> {
    if src == dst {
        return Err(invalid(
            "The output must be a different file from the pack.",
        ));
    }
    let mut archive = open(src)?;
    let names = file_names(&archive);
    let prefix = root_prefix(&names)
        .ok_or_else(|| invalid("This isn't a Java pack: no pack.mcmeta in it."))?;
    if !names.iter().any(|n| n == &format!("{prefix}pack.mcmeta")) {
        return Err(invalid(
            "This is a Bedrock pack already: it has a manifest.json, not a pack.mcmeta.",
        ));
    }
    let name = read_entry(&mut archive, &format!("{prefix}pack.mcmeta"))
        .as_deref()
        .and_then(java_description)
        .unwrap_or_else(|| file_stem(src));
    let seed = format!("{name}:{}", names.len());

    let mut tally = Tally::default();
    let mut terrain: BTreeMap<String, String> = BTreeMap::new();
    let mut items: BTreeMap<String, String> = BTreeMap::new();

    write_output(dst, |zip| {
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| invalid(e.to_string()))?;
            let Ok(raw) = entry.name().map(|n| n.into_owned()) else {
                continue;
            };
            if raw.ends_with('/') {
                continue;
            }
            let Some(rel) = raw.strip_prefix(&prefix).map(str::to_owned) else {
                tally.skip("files outside the pack folder");
                continue;
            };
            if rel == "pack.mcmeta" {
                continue;
            }
            if rel == "pack.png" {
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes)?;
                put(zip, "pack_icon.png", &bytes)?;
                tally.converted += 1;
                continue;
            }
            let Some(tex) = rel.strip_prefix("assets/minecraft/textures/") else {
                if rel.starts_with("assets/") {
                    let what = if rel.contains("/models/") || rel.contains("/blockstates/") {
                        "models and block states (Bedrock uses its own model format)"
                    } else if rel.contains("/sounds/") || rel.ends_with(".ogg") {
                        "sounds (Bedrock needs its own sound list)"
                    } else if rel.contains("/lang/") {
                        "translations"
                    } else if rel.contains("/font/") {
                        "fonts"
                    } else {
                        "other assets"
                    };
                    tally.skip(what);
                } else {
                    tally.skip("files outside assets");
                }
                continue;
            };
            let Some((dir, rest)) = tex.split_once('/') else {
                tally.skip("loose files in the textures folder");
                continue;
            };
            let Some((_, bedrock_dir)) = TEXTURE_DIRS.iter().find(|(j, _)| *j == dir) else {
                tally.skip("textures with no Bedrock folder");
                continue;
            };
            if rest.ends_with(".mcmeta") {
                tally.skip("animated textures (the picture converts, its timing doesn't)");
                // The picture itself is still converted below.
            }
            if !rest.ends_with(".png") {
                if !rest.ends_with(".mcmeta") {
                    tally.skip("texture files that aren't PNG");
                }
                continue;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            put(zip, &format!("textures/{bedrock_dir}/{rest}"), &bytes)?;
            tally.converted += 1;
            if !rest.contains('/') {
                let stem = rest.trim_end_matches(".png").to_string();
                let path = format!("textures/{bedrock_dir}/{stem}");
                match dir {
                    "block" => {
                        terrain.insert(stem, path);
                    }
                    "item" => {
                        items.insert(stem, path);
                    }
                    _ => {}
                }
            }
        }
        put(zip, "manifest.json", &manifest_json(&name, &seed)?)?;
        put(
            zip,
            "terrain_texture.json",
            &texture_list(&name, "atlas.terrain", &terrain)?,
        )?;
        put(
            zip,
            "item_texture.json",
            &texture_list(&name, "atlas.items", &items)?,
        )?;
        Ok(())
    })?;

    let mut notes = vec![
        "Textures are matched by name. A block or item that Bedrock names differently keeps its Java name, so check it in game.".into(),
    ];
    if tally.skipped.keys().any(|k| k.starts_with("animated")) {
        notes.push("Animated textures show their first frame only.".into());
    }
    Ok(tally.into_report(notes))
}

/// Converts a Bedrock `.mcpack` to a Java `.zip` at `dst`, with `pack_format`
/// written into its pack.mcmeta.
pub fn to_java(src: &Path, dst: &Path, pack_format: u32) -> io::Result<ConvertReport> {
    if !(1..=200).contains(&pack_format) {
        return Err(invalid("The Java pack format has to be between 1 and 200."));
    }
    if src == dst {
        return Err(invalid(
            "The output must be a different file from the pack.",
        ));
    }
    let mut archive = open(src)?;
    let names = file_names(&archive);
    let prefix = root_prefix(&names)
        .ok_or_else(|| invalid("This isn't a Bedrock pack: no manifest.json in it."))?;
    let manifest = read_entry(&mut archive, &format!("{prefix}manifest.json"))
        .ok_or_else(|| invalid("This isn't a Bedrock pack: no manifest.json in it."))?;
    let name = bedrock_name(&manifest).unwrap_or_else(|| file_stem(src));

    let mut tally = Tally::default();
    let java_dir_for = |bedrock: &str| {
        TEXTURE_DIRS
            .iter()
            .find(|(_, b)| *b == bedrock)
            .map(|(j, _)| *j)
    };

    write_output(dst, |zip| {
        let mcmeta = serde_json::json!({
            "pack": { "pack_format": pack_format, "description": name }
        });
        put(
            zip,
            "pack.mcmeta",
            &serde_json::to_vec_pretty(&mcmeta).map_err(|e| invalid(e.to_string()))?,
        )?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| invalid(e.to_string()))?;
            let Ok(raw) = entry.name().map(|n| n.into_owned()) else {
                continue;
            };
            if raw.ends_with('/') {
                continue;
            }
            let Some(rel) = raw.strip_prefix(&prefix).map(str::to_owned) else {
                tally.skip("files outside the pack folder");
                continue;
            };
            if rel == "manifest.json" {
                continue;
            }
            if rel == "terrain_texture.json" || rel == "item_texture.json" {
                tally.skip("texture lists (Java finds textures by file name)");
                continue;
            }
            if rel == "pack_icon.png" {
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes)?;
                put(zip, "pack.png", &bytes)?;
                tally.converted += 1;
                continue;
            }
            if let Some(tex) = rel.strip_prefix("textures/") {
                let Some((dir, rest)) = tex.split_once('/') else {
                    if tex.ends_with(".json") {
                        tally.skip("texture lists (Java finds textures by file name)");
                    } else {
                        tally.skip("loose files in the textures folder");
                    }
                    continue;
                };
                let Some(java) = java_dir_for(dir) else {
                    tally.skip("textures with no Java folder");
                    continue;
                };
                if !rest.ends_with(".png") {
                    tally.skip("texture files that aren't PNG");
                    continue;
                }
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes)?;
                put(
                    zip,
                    &format!("assets/minecraft/textures/{java}/{rest}"),
                    &bytes,
                )?;
                tally.converted += 1;
                continue;
            }
            let what = if rel.starts_with("scripts/") || rel.starts_with("animations/") {
                "behaviour scripts and animations (Java has no equivalent)"
            } else if rel.starts_with("models/") {
                "models (Java uses its own model format)"
            } else if rel.starts_with("sounds/") {
                "sounds (Java needs its own sound list)"
            } else if rel.starts_with("texts/") {
                "translations"
            } else if rel.ends_with(".json") {
                "UI and data files (Java draws its own interface)"
            } else {
                "other files"
            };
            tally.skip(what);
        }
        Ok(())
    })?;

    let mut notes = vec![format!(
        "Written as Java pack format {pack_format}. Pick a different format if the game rejects it."
    )];
    notes.push("Textures are matched by name. A texture Java names differently shows the default look in game, so check it.".into());
    Ok(tally.into_report(notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_zip(path: &Path, files: &[(&str, Vec<u8>)]) {
        let mut zip = ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, bytes) in files {
            zip.start_file(*name, options()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    fn read_text(path: &Path, name: &str) -> Option<String> {
        let mut archive = open(path).ok()?;
        read_entry(&mut archive, name).map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    fn has(path: &Path, name: &str) -> bool {
        open(path)
            .map(|a| a.file_names().any(|n| n.ok().as_deref() == Some(name)))
            .unwrap_or(false)
    }

    fn png() -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, 1, 1);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&[1, 2, 3, 255]).unwrap();
        w.finish().unwrap();
        out
    }

    fn java_sample(dir: &Path) -> std::path::PathBuf {
        let src = dir.join("Demo.zip");
        write_zip(
            &src,
            &[
                (
                    "pack.mcmeta",
                    br#"{"pack":{"pack_format":46,"description":"Demo"}}"#.to_vec(),
                ),
                ("pack.png", png()),
                ("assets/minecraft/textures/block/stone.png", png()),
                (
                    "assets/minecraft/textures/block/water_still.png.mcmeta",
                    b"{}".to_vec(),
                ),
                ("assets/minecraft/textures/item/apple.png", png()),
                ("assets/minecraft/textures/gui/title.png", png()),
                ("assets/minecraft/textures/entity/cow/cow.png", png()),
                ("assets/minecraft/models/block/a.json", b"{}".to_vec()),
                ("assets/minecraft/sounds/x.ogg", vec![0]),
                ("assets/minecraft/lang/en_us.json", b"{}".to_vec()),
            ],
        );
        src
    }

    #[test]
    fn stable_uuid_is_deterministic_and_well_formed() {
        let a = stable_uuid("x");
        assert_eq!(a, stable_uuid("x"));
        assert_ne!(a, stable_uuid("y"));
        let parts: Vec<&str> = a.split('-').collect();
        assert_eq!(
            parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
            [8, 4, 4, 4, 12]
        );
        assert!(parts[2].starts_with('5'));
    }

    #[test]
    fn java_to_bedrock_maps_textures_and_reports_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let src = java_sample(dir.path());
        let dst = dir.path().join("Demo (bedrock).mcpack");
        let report = to_bedrock(&src, &dst).unwrap();

        assert!(has(&dst, "textures/blocks/stone.png"));
        assert!(has(&dst, "textures/items/apple.png"));
        assert!(has(&dst, "textures/ui/title.png"));
        assert!(has(&dst, "textures/entity/cow/cow.png"));
        assert!(has(&dst, "pack_icon.png"));
        assert!(!has(&dst, "textures/blocks/water_still.png.mcmeta"));

        let manifest: serde_json::Value =
            serde_json::from_str(&read_text(&dst, "manifest.json").unwrap()).unwrap();
        assert_eq!(manifest["format_version"], 2);
        assert_eq!(manifest["header"]["name"], "Demo");
        assert_eq!(manifest["modules"][0]["type"], "resources");

        let terrain = read_text(&dst, "terrain_texture.json").unwrap();
        assert!(terrain.contains("\"stone\"") && terrain.contains("textures/blocks/stone"));
        let items = read_text(&dst, "item_texture.json").unwrap();
        assert!(items.contains("textures/items/apple"));

        assert_eq!(report.converted, 5, "four textures and the pack picture");
        let count = |what: &str| {
            report
                .skipped
                .iter()
                .find(|s| s.what.starts_with(what))
                .map(|s| s.count)
        };
        assert_eq!(count("animated"), Some(1));
        assert_eq!(count("models"), Some(1));
        assert_eq!(count("sounds"), Some(1));
        assert_eq!(count("translations"), Some(1));
    }

    #[test]
    fn bedrock_back_to_java_round_trips_the_textures() {
        let dir = tempfile::tempdir().unwrap();
        let src = java_sample(dir.path());
        let bedrock = dir.path().join("Demo (bedrock).mcpack");
        to_bedrock(&src, &bedrock).unwrap();

        let java = dir.path().join("Demo (java).zip");
        let report = to_java(&bedrock, &java, 97).unwrap();
        assert!(has(&java, "assets/minecraft/textures/block/stone.png"));
        assert!(has(&java, "assets/minecraft/textures/item/apple.png"));
        assert!(has(&java, "assets/minecraft/textures/gui/title.png"));
        assert!(has(&java, "pack.png"));
        assert!(!has(&java, "manifest.json"));
        assert!(!has(&java, "terrain_texture.json"));

        let mcmeta: serde_json::Value =
            serde_json::from_str(&read_text(&java, "pack.mcmeta").unwrap()).unwrap();
        assert_eq!(mcmeta["pack"]["pack_format"], 97);
        assert_eq!(mcmeta["pack"]["description"], "Demo");
        assert!(report
            .skipped
            .iter()
            .any(|s| s.what.starts_with("texture lists")));
    }

    #[test]
    fn wrong_inputs_are_refused_with_a_reason() {
        let dir = tempfile::tempdir().unwrap();
        let java = java_sample(dir.path());
        let bedrock = dir.path().join("b.mcpack");
        to_bedrock(&java, &bedrock).unwrap();

        // A Bedrock pack is not a Java pack, and the other way round.
        let err = to_bedrock(&bedrock, &dir.path().join("x.mcpack"))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("Bedrock pack already") || err.contains("no pack.mcmeta"),
            "{err}"
        );
        let err = to_java(&java, &dir.path().join("x.zip"), 97)
            .unwrap_err()
            .to_string();
        assert!(err.contains("isn't a Bedrock pack"), "{err}");
        assert!(to_java(&bedrock, &dir.path().join("x.zip"), 0).is_err());
        assert!(
            !dir.path().join("x.zip").exists(),
            "a refused conversion leaves no file"
        );
    }
}
