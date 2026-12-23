//! Resource pack tools, the ones PacksMC offers on its website, run locally on
//! a `.zip` pack:
//!
//! - [`check_pack`]: finds what would stop a pack loading or make it heavy
//!   (missing or misplaced `pack.mcmeta`, broken JSON or PNG files, junk files,
//!   a pack.png of the wrong shape).
//! - [`shrink_pack`]: writes a smaller copy. Junk files are dropped and PNGs
//!   are re-encoded at the best compression. Only plain 8-bit PNGs are touched,
//!   and a re-encode is kept only when it is smaller, so no pixel changes.
//! - [`recolor_pack`]: rotates the hue of every texture (CSS `hue-rotate`),
//!   keeping alpha. The pack's own pack.png is left alone.
//! - [`list_textures`] / [`extract_texture`]: the textures of a pack, for
//!   browsing and for comparing one texture across packs.

use std::io::{self, Cursor, Read, Write};
use std::path::Path;

use serde::Serialize;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Entries that are never part of a pack's game data.
const JUNK_NAMES: &[&str] = &[".DS_Store", "Thumbs.db", "desktop.ini"];
/// Textures larger than this are not decoded (the check still reads their size).
const MAX_RECOLOR_PIXELS: u64 = 4096 * 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PackKind {
    Java,
    Bedrock,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub level: Level,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackReport {
    pub kind: PackKind,
    /// Java's `pack_format` from pack.mcmeta, when present.
    pub pack_format: Option<u64>,
    /// The description from pack.mcmeta, or the Bedrock manifest's name.
    pub description: String,
    /// Width and height of pack.png, when it is a PNG.
    pub icon_size: Option<(u32, u32)>,
    pub textures: usize,
    pub files: usize,
    pub junk_files: usize,
    /// Size of the zip on disk, in bytes.
    pub file_size: u64,
    pub issues: Vec<Issue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShrinkResult {
    pub before: u64,
    pub after: u64,
    pub files_dropped: usize,
    pub pngs_smaller: usize,
}

fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

fn open(path: &Path) -> io::Result<ZipArchive<std::fs::File>> {
    let file = std::fs::File::open(path)?;
    ZipArchive::new(file).map_err(|e| invalid(format!("Not a zip pack: {e}")))
}

/// Whether an entry is junk: macOS metadata or a Windows folder/thumbnail file.
fn is_junk(name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name);
    name.starts_with("__MACOSX/") || JUNK_NAMES.iter().any(|j| base.eq_ignore_ascii_case(j))
}

/// `(width, height)` from a PNG's IHDR chunk, when the bytes are a PNG.
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if bytes.len() < 24 || bytes[..8] != SIG || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((w, h))
}

fn is_texture(name: &str) -> bool {
    name.starts_with("assets/")
        && name.contains("/textures/")
        && name.to_ascii_lowercase().ends_with(".png")
}

/// Finds the pack's root: `pack.mcmeta` (Java) or `manifest.json` (Bedrock)
/// at the top of the zip. Returns the prefix the root sits under, if any.
pub fn root_prefix(names: &[String]) -> Option<String> {
    for marker in ["pack.mcmeta", "manifest.json"] {
        if names.iter().any(|n| n == marker) {
            return Some(String::new());
        }
    }
    // A pack zipped with its folder: everything sits one level down.
    names
        .iter()
        .filter_map(|n| n.split_once('/'))
        .find(|(dir, rest)| {
            let base = format!("{dir}/");
            (*rest == "pack.mcmeta" || *rest == "manifest.json")
                && names.iter().any(|n| n.starts_with(&base))
        })
        .map(|(dir, _)| format!("{dir}/"))
}

/// Checks a pack zip and lists what is wrong with it, most serious first.
pub fn check_pack(path: &Path) -> io::Result<PackReport> {
    let file_size = std::fs::metadata(path)?.len();
    let mut archive = open(path)?;
    let names: Vec<String> = (0..archive.len())
        .filter_map(|i| {
            archive
                .by_index(i)
                .ok()
                .and_then(|e| e.name().ok().map(|n| n.into_owned()))
        })
        .filter(|n| !n.ends_with('/'))
        .collect();
    let mut issues = Vec::new();
    let junk_files = names.iter().filter(|n| is_junk(n)).count();
    if junk_files > 0 {
        issues.push(Issue {
            level: Level::Info,
            message: format!(
                "{junk_files} junk file(s) (system and macOS metadata). Shrink drops them."
            ),
        });
    }

    let prefix = root_prefix(&names);
    // OptiFine packs keep their rules under optifine/ and need OptiFine itself,
    // so the vanilla pack_format and texture warnings don't apply to them.
    let optifine = prefix.as_deref().is_some_and(|p| {
        names
            .iter()
            .any(|n| n.starts_with(&format!("{p}optifine/")))
    });
    let mut kind = PackKind::Unknown;
    let mut pack_format = None;
    let mut description = String::new();
    match prefix.as_deref() {
        None => issues.push(Issue {
            level: Level::Error,
            message: "No pack.mcmeta (Java) or manifest.json (Bedrock) at the top of the zip. The game won't load it.".into(),
        }),
        Some(p) => {
            if !p.is_empty() {
                issues.push(Issue {
                    level: Level::Warning,
                    message: format!("The pack sits in a folder (\"{}\") inside the zip. Zip the folder's contents, not the folder.", p.trim_end_matches('/')),
                });
            }
            let read = |name: &str, archive: &mut ZipArchive<std::fs::File>| -> Option<String> {
                let mut e = archive.by_name(&format!("{p}{name}")).ok()?;
                let mut s = String::new();
                e.read_to_string(&mut s).ok()?;
                Some(s)
            };
            if let Some(text) = read("pack.mcmeta", &mut archive) {
                kind = PackKind::Java;
                match serde_json::from_str::<serde_json::Value>(&text) {
                    Ok(v) => {
                        pack_format = v["pack"]["pack_format"].as_u64();
                        description = match &v["pack"]["description"] {
                            serde_json::Value::String(s) => s.clone(),
                            other => other.to_string(),
                        };
                        if pack_format.is_none() && !optifine {
                            issues.push(Issue {
                                level: Level::Warning,
                                message: "pack.mcmeta has no pack_format number, so the game may call it outdated.".into(),
                            });
                        }
                    }
                    Err(e) => issues.push(Issue {
                        level: Level::Error,
                        message: format!("pack.mcmeta is not valid JSON ({e})."),
                    }),
                }
            } else if let Some(text) = read("manifest.json", &mut archive) {
                kind = PackKind::Bedrock;
                match serde_json::from_str::<serde_json::Value>(&text) {
                    Ok(v) => description = v["header"]["name"].as_str().unwrap_or_default().to_string(),
                    Err(e) => issues.push(Issue {
                        level: Level::Error,
                        message: format!("manifest.json is not valid JSON ({e})."),
                    }),
                }
            }
        }
    }

    let mut icon_size = None;
    let mut textures = 0;
    let mut bad_json = 0;
    let mut bad_png = 0;
    for name in names.iter().filter(|n| !is_junk(n)) {
        let lower = name.to_ascii_lowercase();
        let is_icon = prefix
            .as_deref()
            .is_some_and(|p| name == &format!("{p}pack.png"));
        if lower.ends_with(".png") {
            let mut bytes = Vec::new();
            if let Ok(mut e) = archive.by_name(name) {
                let _ = e.read_to_end(&mut bytes);
            }
            match png_size(&bytes) {
                Some(size) => {
                    if is_icon {
                        icon_size = Some(size);
                    }
                }
                None => bad_png += 1,
            }
            if is_texture(name) {
                textures += 1;
            }
        } else if lower.ends_with(".json") || lower.ends_with(".mcmeta") {
            let mut text = String::new();
            if let Ok(mut e) = archive.by_name(name) {
                let _ = e.read_to_string(&mut text);
            }
            if serde_json::from_str::<serde_json::Value>(&text).is_err() {
                bad_json += 1;
            }
        }
    }
    if bad_json > 0 {
        issues.push(Issue {
            level: Level::Error,
            message: format!(
                "{bad_json} JSON file(s) can't be read; the game skips or rejects them."
            ),
        });
    }
    if bad_png > 0 {
        issues.push(Issue {
            level: Level::Error,
            message: format!("{bad_png} PNG file(s) are not valid images."),
        });
    }
    match icon_size {
        None if prefix.is_some() && kind == PackKind::Java => issues.push(Issue {
            level: Level::Info,
            message: "No pack.png, so the pack shows without a picture in the game's list.".into(),
        }),
        Some((w, h)) if w != h => issues.push(Issue {
            level: Level::Warning,
            message: format!("pack.png is {w}×{h}; the game expects a square picture."),
        }),
        _ => {}
    }
    if textures == 0 && prefix.is_some() {
        if optifine {
            issues.push(Issue {
                level: Level::Info,
                message: "An OptiFine pack: it changes the game only when OptiFine is installed."
                    .into(),
            });
        } else {
            issues.push(Issue {
                level: Level::Warning,
                message: "No textures under assets/…/textures, so the pack changes nothing.".into(),
            });
        }
    }
    if !issues.iter().any(|i| i.level == Level::Error)
        && issues.iter().all(|i| i.level == Level::Info)
        && prefix.is_some()
    {
        issues.insert(
            0,
            Issue {
                level: Level::Info,
                message: "Looks good: the game can load it.".into(),
            },
        );
    }
    issues.sort_by_key(|i| match i.level {
        Level::Error => 0,
        Level::Warning => 1,
        Level::Info => 2,
    });

    Ok(PackReport {
        kind,
        pack_format,
        description,
        icon_size,
        textures,
        files: names.len(),
        junk_files,
        file_size,
        issues,
    })
}

/// The bytes of a PNG re-encoded at the best compression, when that is smaller
/// and the picture is a plain 8-bit image (no palette, no transparency key, no
/// interlacing, no animation). Anything else returns `None` and is kept as it is.
pub fn recompress_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let (pixels, info) = decode_plain(bytes)?;
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, info.width, info.height);
        enc.set_color(info.color_type);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::High);
        enc.set_filter(png::Filter::Adaptive);
        let mut w = enc.write_header().ok()?;
        w.write_image_data(&pixels).ok()?;
        w.finish().ok()?;
    }
    (out.len() < bytes.len()).then_some(out)
}

/// Decodes an 8-bit, non-palette, non-interlaced PNG to raw rows.
fn decode_plain(bytes: &[u8]) -> Option<(Vec<u8>, png::Info<'static>)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::IDENTITY);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info().clone();
    let plain_color = matches!(
        info.color_type,
        png::ColorType::Grayscale
            | png::ColorType::GrayscaleAlpha
            | png::ColorType::Rgb
            | png::ColorType::Rgba
    );
    if !plain_color
        || info.bit_depth != png::BitDepth::Eight
        || info.interlaced
        || info.trns.is_some()
    {
        return None;
    }
    if (info.width as u64) * (info.height as u64) > MAX_RECOLOR_PIXELS {
        return None;
    }
    let mut buf = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut buf).ok()?;
    buf.truncate(frame.buffer_size());
    Some((buf, info))
}

/// A new path next to `src` named `<stem> (<tag>).zip`, not used yet.
pub fn sibling_output(src: &Path, tag: &str) -> std::path::PathBuf {
    sibling_output_ext(src, tag, "zip")
}

/// Like [`sibling_output`], with the extension given (`zip`, `mcpack`).
pub fn sibling_output_ext(src: &Path, tag: &str, ext: &str) -> std::path::PathBuf {
    let dir = src.parent().unwrap_or_else(|| Path::new("."));
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "pack".into());
    let mut n = 0;
    loop {
        let name = if n == 0 {
            format!("{stem} ({tag}).{ext}")
        } else {
            format!("{stem} ({tag} {n}).{ext}")
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

/// Rewrites every entry of `src` into `dst` through `transform`, which may
/// return new bytes for an entry or `None` to keep it. Writes to a temporary
/// file first, so `dst` is never left half written.
fn rewrite_zip(
    src: &Path,
    dst: &Path,
    mut skip: impl FnMut(&str) -> bool,
    mut transform: impl FnMut(&str, Vec<u8>) -> (Vec<u8>, bool),
) -> io::Result<(usize, usize)> {
    if src == dst {
        return Err(invalid(
            "The output must be a different file from the pack.",
        ));
    }
    let mut archive = open(src)?;
    let tmp = dst.with_extension("zip.tmp");
    let (mut dropped, mut changed) = (0, 0);
    {
        let out = std::fs::File::create(&tmp)?;
        let mut zip = ZipWriter::new(out);
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(9));
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| invalid(e.to_string()))?;
            let name = entry
                .name()
                .map_err(|e| invalid(e.to_string()))?
                .into_owned();
            if name.ends_with('/') {
                continue;
            }
            if skip(&name) {
                dropped += 1;
                continue;
            }
            let mut bytes = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut bytes)?;
            drop(entry);
            let (bytes, did_change) = transform(&name, bytes);
            if did_change {
                changed += 1;
            }
            zip.start_file(name, options)
                .map_err(|e| invalid(e.to_string()))?;
            zip.write_all(&bytes)?;
        }
        zip.finish().map_err(|e| invalid(e.to_string()))?;
    }
    std::fs::rename(&tmp, dst)?;
    Ok((dropped, changed))
}

/// Writes a smaller copy of the pack to `dst`: junk dropped, PNGs re-encoded
/// when that is smaller.
pub fn shrink_pack(src: &Path, dst: &Path) -> io::Result<ShrinkResult> {
    let before = std::fs::metadata(src)?.len();
    let (dropped, pngs_smaller) = rewrite_zip(src, dst, is_junk, |name, bytes| {
        if name.to_ascii_lowercase().ends_with(".png") {
            if let Some(smaller) = recompress_png(&bytes) {
                return (smaller, true);
            }
        }
        (bytes, false)
    })?;
    Ok(ShrinkResult {
        before,
        after: std::fs::metadata(dst)?.len(),
        files_dropped: dropped,
        pngs_smaller,
    })
}

/// CSS `hue-rotate(degrees)` applied to one RGB pixel.
fn hue_rotate(rgb: [u8; 3], degrees: f32) -> [u8; 3] {
    let t = degrees.to_radians();
    let (a, b) = (t.cos(), t.sin());
    let m = [
        [
            0.213 + a * 0.787 - b * 0.213,
            0.715 - a * 0.715 - b * 0.715,
            0.072 - a * 0.072 + b * 0.928,
        ],
        [
            0.213 - a * 0.213 + b * 0.143,
            0.715 + a * 0.285 + b * 0.140,
            0.072 - a * 0.072 - b * 0.283,
        ],
        [
            0.213 - a * 0.213 - b * 0.787,
            0.715 - a * 0.715 + b * 0.715,
            0.072 + a * 0.928 + b * 0.072,
        ],
    ];
    let v = [rgb[0] as f32, rgb[1] as f32, rgb[2] as f32];
    let mut out = [0u8; 3];
    for (i, row) in m.iter().enumerate() {
        let x = row[0] * v[0] + row[1] * v[1] + row[2] * v[2];
        out[i] = x.round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// Re-encodes a plain 8-bit PNG with its hue rotated. `None` when the picture
/// is not a plain 8-bit image; such textures are kept as they are.
pub fn recolor_png(bytes: &[u8], degrees: f32) -> Option<Vec<u8>> {
    let (mut pixels, info) = decode_plain(bytes)?;
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        // Greyscale has no hue to turn.
        _ => return None,
    };
    for px in pixels.chunks_exact_mut(channels) {
        let rotated = hue_rotate([px[0], px[1], px[2]], degrees);
        px[..3].copy_from_slice(&rotated);
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, info.width, info.height);
        enc.set_color(info.color_type);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::High);
        let mut w = enc.write_header().ok()?;
        w.write_image_data(&pixels).ok()?;
        w.finish().ok()?;
    }
    Some(out)
}

/// Writes a copy of the pack to `dst` with every texture's hue rotated.
pub fn recolor_pack(src: &Path, dst: &Path, degrees: f32) -> io::Result<usize> {
    let (_, changed) = rewrite_zip(src, dst, is_junk, |name, bytes| {
        if is_texture(name) {
            if let Some(out) = recolor_png(&bytes, degrees) {
                return (out, true);
            }
        }
        (bytes, false)
    })?;
    Ok(changed)
}

/// Every texture of the pack, sorted, at most `limit` of them.
pub fn list_textures(path: &Path, limit: usize) -> io::Result<Vec<String>> {
    let archive = open(path)?;
    let mut names: Vec<String> = archive
        .file_names()
        .filter_map(|n| n.ok().map(|c| c.into_owned()))
        .filter(|n| is_texture(n))
        .collect();
    names.sort();
    names.truncate(limit);
    Ok(names)
}

/// The bytes of one texture of the pack.
pub fn extract_texture(path: &Path, texture: &str) -> io::Result<Vec<u8>> {
    if !is_texture(texture) {
        return Err(invalid("Not a texture in this pack."));
    }
    let mut archive = open(path)?;
    let mut entry = archive
        .by_name(texture)
        .map_err(|_| io::Error::new(io::ErrorKind::NotFound, "The pack has no such texture."))?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_zip(path: &Path, files: &[(&str, Vec<u8>)]) {
        let mut zip = ZipWriter::new(std::fs::File::create(path).unwrap());
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, bytes) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    fn png_bytes(w: u32, h: u32, color: png::ColorType, pixels: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(color);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut writer = enc.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        out
    }

    #[test]
    fn png_size_reads_the_header() {
        let bytes = png_bytes(16, 8, png::ColorType::Rgba, &vec![0; 16 * 8 * 4]);
        assert_eq!(png_size(&bytes), Some((16, 8)));
        assert_eq!(png_size(b"not a png at all, really not"), None);
    }

    #[test]
    fn hue_rotate_zero_is_identity_and_keeps_grey() {
        assert_eq!(hue_rotate([200, 30, 90], 0.0), [200, 30, 90]);
        // A grey stays grey whatever the hue.
        assert_eq!(hue_rotate([128, 128, 128], 120.0), [128, 128, 128]);
    }

    #[test]
    fn check_finds_a_good_pack_and_its_problems() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("good.zip");
        let icon = png_bytes(4, 4, png::ColorType::Rgba, &[255; 4 * 4 * 4]);
        write_zip(
            &good,
            &[
                (
                    "pack.mcmeta",
                    br#"{"pack":{"pack_format":46,"description":"Crisp"}}"#.to_vec(),
                ),
                ("pack.png", icon.clone()),
                ("assets/minecraft/textures/item/stick.png", icon.clone()),
                (".DS_Store", vec![0]),
            ],
        );
        let report = check_pack(&good).unwrap();
        assert_eq!(report.kind, PackKind::Java);
        assert_eq!(report.pack_format, Some(46));
        assert_eq!(report.description, "Crisp");
        assert_eq!(report.icon_size, Some((4, 4)));
        assert_eq!(report.textures, 1);
        assert_eq!(report.junk_files, 1);
        assert!(!report.issues.iter().any(|i| i.level == Level::Error));

        let broken = dir.path().join("broken.zip");
        write_zip(
            &broken,
            &[
                ("inner/pack.mcmeta", b"{ nope".to_vec()),
                ("inner/assets/minecraft/textures/x.png", b"garbage".to_vec()),
            ],
        );
        let report = check_pack(&broken).unwrap();
        let text: Vec<&str> = report.issues.iter().map(|i| i.message.as_str()).collect();
        assert!(text.iter().any(|m| m.contains("sits in a folder")));
        assert!(text.iter().any(|m| m.contains("not valid JSON")));
        assert!(text.iter().any(|m| m.contains("not valid images")));
        assert_eq!(report.issues[0].level, Level::Error);
    }

    #[test]
    fn shrink_drops_junk_and_keeps_pixels() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("pack.zip");
        // A flat image compresses far better at the best level than when stored fast.
        let pixels: Vec<u8> = (0..64 * 64 * 4)
            .map(|i| {
                if i % 4 == 3 {
                    255
                } else {
                    (i / 4 % 3) as u8 * 40
                }
            })
            .collect();
        let texture = png_bytes(64, 64, png::ColorType::Rgba, &pixels);
        write_zip(
            &src,
            &[
                (
                    "pack.mcmeta",
                    b"{\"pack\":{\"pack_format\":1,\"description\":\"x\"}}".to_vec(),
                ),
                ("assets/minecraft/textures/block/a.png", texture.clone()),
                ("__MACOSX/junk", vec![1, 2, 3]),
            ],
        );
        let dst = sibling_output(&src, "shrunk");
        let result = shrink_pack(&src, &dst).unwrap();
        assert_eq!(result.files_dropped, 1);
        assert!(result.after <= result.before);
        let back = extract_texture(&dst, "assets/minecraft/textures/block/a.png").unwrap();
        let (a, _) = decode_plain(&texture).unwrap();
        let (b, _) = decode_plain(&back).unwrap();
        assert_eq!(a, b, "a lossless re-encode must not change a single pixel");
    }

    #[test]
    fn recolor_changes_only_textures() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("pack.zip");
        let red = png_bytes(
            2,
            2,
            png::ColorType::Rgb,
            &[255, 0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0],
        );
        write_zip(
            &src,
            &[
                (
                    "pack.mcmeta",
                    b"{\"pack\":{\"pack_format\":1,\"description\":\"x\"}}".to_vec(),
                ),
                ("pack.png", red.clone()),
                ("assets/minecraft/textures/block/r.png", red.clone()),
            ],
        );
        let dst = sibling_output(&src, "recolored");
        assert_eq!(recolor_pack(&src, &dst, 120.0).unwrap(), 1);
        let texture = extract_texture(&dst, "assets/minecraft/textures/block/r.png").unwrap();
        let (px, _) = decode_plain(&texture).unwrap();
        assert_ne!(
            &px[..3],
            &[255, 0, 0],
            "red should turn green-ish under a 120° rotation"
        );
        let icon = extract_texture(&dst, "pack.png");
        assert!(
            icon.is_err(),
            "pack.png is not a texture and is not listed as one"
        );
    }

    #[test]
    fn optifine_packs_are_not_called_broken() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("grass.zip");
        write_zip(
            &src,
            &[
                (
                    "pack.mcmeta",
                    b"{\"pack\":{\"description\":\"Better grass\"}}".to_vec(),
                ),
                ("optifine/color.properties", b"x".to_vec()),
            ],
        );
        let report = check_pack(&src).unwrap();
        assert!(
            !report.issues.iter().any(|i| i.level == Level::Warning),
            "{:?}",
            report.issues
        );
        assert!(report.issues.iter().any(|i| i.message.contains("OptiFine")));
    }

    #[test]
    fn list_textures_is_sorted_and_limited() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("p.zip");
        let png = png_bytes(1, 1, png::ColorType::Rgb, &[1, 2, 3]);
        write_zip(
            &src,
            &[
                ("assets/minecraft/textures/z.png", png.clone()),
                ("assets/minecraft/textures/a.png", png.clone()),
                ("assets/minecraft/sounds/s.ogg", vec![0]),
            ],
        );
        assert_eq!(
            list_textures(&src, 10).unwrap(),
            [
                "assets/minecraft/textures/a.png",
                "assets/minecraft/textures/z.png"
            ]
        );
        assert_eq!(list_textures(&src, 1).unwrap().len(), 1);
    }
}
