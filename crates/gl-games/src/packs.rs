//! Texture packs in `<data>/packs`, and `packs.json`, which says which run.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::catalog::{PackSpec, Piece};
use crate::zipsafe::{self, safe_part, Bundle, PACKS};
use crate::{say, write_bytes, write_json};

const MANIFEST: &str = "manifest.json";
const CSS_FILE: &str = "ui/more.css";
/// The game's own pictures, for painting over; only for whoever makes the pack.
const ORIGINALS_DIR: &str = "originals";
/// The part of `ui/more.css` that the editor writes. What stands outside stays.
const CSS_START: &str = "/* Glacier editor ";
const CSS_END: &str = "/* end of the Glacier editor */";
/// The largest picture the game takes; it shrinks what it needs smaller.
const PICTURE_MAX: u32 = 4096;
const TEXT_MAX: u64 = 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Subpack {
    pub folder: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pack {
    pub folder: String,
    pub is_zip: bool,
    pub uuid: String,
    pub name: String,
    pub description: String,
    pub version: [u32; 3],
    pub icon: Option<String>,
    pub subpacks: Vec<Subpack>,
    pub files: Vec<String>,
    pub size_bytes: u64,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Active {
    pub uuid: String,
    #[serde(default)]
    pub version: [u32; 3],
    #[serde(default)]
    pub subpack: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Clash {
    pub file: String,
    pub packs: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct PackList {
    pub packs: Vec<Pack>,
    pub active: Vec<Active>,
    pub clashes: Vec<Clash>,
    pub supported: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub anchor: Option<String>,
    pub offset: Option<[f64; 2]>,
    pub size: Option<f64>,
    pub alpha: Option<f64>,
    pub visible: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct Detail {
    pub folder: String,
    pub name: String,
    pub description: String,
    pub version: [u32; 3],
    pub pieces: BTreeMap<String, String>,
    pub colors: BTreeMap<String, String>,
    pub parts: BTreeMap<String, Place>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Edit {
    pub name: String,
    pub description: String,
    pub colors: BTreeMap<String, String>,
    pub parts: BTreeMap<String, Place>,
}

fn dir(data: &Path) -> PathBuf {
    data.join("packs")
}

fn list_file(data: &Path) -> PathBuf {
    data.join("packs.json")
}

fn json_of(bundle: &Bundle, name: &str) -> Option<Map<String, Value>> {
    let bytes = bundle.read(name, TEXT_MAX)?;
    crate::parse_object(std::str::from_utf8(&bytes).ok()?)
}

/// `texts/en.lang` first, then any other language.
fn text(bundle: &Bundle, key: &str) -> Option<String> {
    let mut files: Vec<&String> = bundle
        .files
        .iter()
        .filter(|f| f.starts_with("texts/") && f.ends_with(".lang"))
        .collect();
    files.sort_by_key(|f| (f.as_str() != "texts/en.lang", f.as_str()));
    files.into_iter().find_map(|file| {
        let bytes = bundle.read(file, TEXT_MAX)?;
        String::from_utf8_lossy(&bytes)
            .trim_start_matches('\u{feff}')
            .lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == key)
            .map(|(_, v)| v.trim().to_string())
    })
}

/// A header text, which may be a key into the pack's language files.
fn resolve(bundle: &Bundle, value: &Value, fallback: &str) -> String {
    let raw = value.as_str().unwrap_or_default();
    text(bundle, raw).unwrap_or_else(|| {
        if raw.is_empty() || raw.starts_with("pack.") {
            fallback.to_string()
        } else {
            raw.to_string()
        }
    })
}

/// Width and height, when it is a PNG.
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let reader = png::Decoder::new(Cursor::new(bytes)).read_info().ok()?;
    Some((reader.info().width, reader.info().height))
}

fn icon(bundle: &Bundle, path: &Path, cache: &Path) -> Option<String> {
    let bytes = bundle.read("pack_icon.png", 4 * TEXT_MAX)?;
    let target = if bundle.is_zip() {
        // Named after its content, so a changed icon gets a new file.
        let digest = Sha256::digest(&bytes);
        let name: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
        let target = cache.join("thumbs").join(format!("pack-{name}.png"));
        if !target.is_file() {
            write_bytes(&target, &bytes).ok()?;
        }
        target
    } else {
        path.join("pack_icon.png")
    };
    Some(target.to_string_lossy().into_owned())
}

/// Never fails: what is wrong with a pack is in its `error` or `warnings`.
fn read_pack(path: &Path, cache: &Path, pack_format: Option<u32>) -> Pack {
    let folder = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut pack = Pack {
        name: folder.clone(),
        folder,
        is_zip: path.is_file(),
        ..Pack::default()
    };
    let bundle = match Bundle::open(path, PACKS) {
        Ok(bundle) => bundle,
        Err(e) => {
            pack.error = Some(e);
            return pack;
        }
    };
    pack.size_bytes = bundle.size;
    pack.files = bundle
        .files
        .iter()
        .filter(|f| f.starts_with("ui/") || f.starts_with("fonts/") || f.starts_with("subpacks/"))
        .cloned()
        .collect();
    let Some(manifest) = json_of(&bundle, MANIFEST) else {
        pack.error = Some("manifest.json is missing or damaged.".into());
        return pack;
    };
    let manifest = Value::Object(manifest);
    let header = &manifest["header"];
    pack.uuid = header["uuid"].as_str().unwrap_or_default().to_string();
    if pack.uuid.is_empty() {
        pack.error = Some("manifest.json has no uuid.".into());
        return pack;
    }
    pack.name = resolve(&bundle, &header["name"], &pack.folder);
    pack.description = resolve(&bundle, &header["description"], "");
    pack.version = serde_json::from_value(header["version"].clone()).unwrap_or_default();
    pack.icon = icon(&bundle, path, cache);
    pack.subpacks = manifest["subpacks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let folder = s["folder_name"].as_str().filter(|f| safe_part(f))?;
            Some(Subpack {
                folder: folder.into(),
                name: resolve(&bundle, &s["name"], folder),
            })
        })
        .collect();
    let newer_format = pack_format.is_some_and(|have| {
        header["min_pack_format"]
            .as_u64()
            .is_some_and(|need| need > u64::from(have))
    });
    if newer_format || manifest["format_version"].as_u64().is_some_and(|v| v > 1) {
        pack.warnings
            .push("Made for a newer version of the game. Parts of it may not show.".into());
    }
    for file in pack.files.iter().filter(|f| f.ends_with(".png")) {
        let size = bundle.read(file, PACKS.bytes).and_then(|b| png_size(&b));
        match size {
            Some((w, h)) if w.max(h) <= PICTURE_MAX => {}
            Some(_) => pack
                .warnings
                .push(format!("{file} is larger than 4096, so the game skips it.")),
            None => pack
                .warnings
                .push(format!("{file} is not a readable picture.")),
        }
    }
    pack
}

fn read_all(data: &Path, cache: &Path, pack_format: Option<u32>) -> Vec<Pack> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir(data))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            let pack = e.path().is_dir() || name.ends_with(".zip") || name.ends_with(".litfpack");
            pack && !name.starts_with('.')
        })
        .map(|e| e.path())
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|p| read_pack(p, cache, pack_format))
        .collect()
}

pub fn active(data: &Path) -> Vec<Active> {
    let map = crate::read_object(&list_file(data)).ok().flatten();
    map.as_ref()
        .and_then(|m| m.get("active")?.as_array())
        .into_iter()
        .flatten()
        .filter_map(|a| serde_json::from_value::<Active>(a.clone()).ok())
        .filter(|a| !a.uuid.is_empty())
        .collect()
}

/// The files a pack changes with its chosen variant.
fn effective(pack: &Pack, subpack: Option<&str>) -> BTreeSet<String> {
    let prefix = subpack.map(|s| format!("subpacks/{s}/"));
    pack.files
        .iter()
        .filter_map(|f| match f.strip_prefix("subpacks/") {
            None => Some(f.clone()),
            Some(_) => f.strip_prefix(prefix.as_deref()?).map(str::to_string),
        })
        .collect()
}

pub fn list(data: &Path, cache: &Path, pack_format: Option<u32>) -> PackList {
    let packs = read_all(data, cache, pack_format);
    let active = active(data);
    let mut files: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for a in &active {
        let found = packs.iter().find(|p| p.error.is_none() && p.uuid == a.uuid);
        if let Some(pack) = found {
            // The game adds up every `more.css`, so these never cover each other.
            for file in effective(pack, a.subpack.as_deref())
                .into_iter()
                .filter(|f| f != CSS_FILE)
            {
                files.entry(file).or_default().push(a.uuid.clone());
            }
        }
    }
    let clashes = files
        .into_iter()
        .filter(|(_, packs)| packs.len() > 1)
        .map(|(file, packs)| Clash { file, packs })
        .collect();
    PackList {
        packs,
        active,
        clashes,
        supported: pack_format.is_some(),
    }
}

/// Writes `packs.json`, first uppermost. Keys Glacier doesn't know are kept.
pub fn set_active(data: &Path, wanted: &[Active]) -> Result<(), String> {
    let path = list_file(data);
    let mut map = crate::object_to_rewrite(&path)?;
    let old = map
        .get("active")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut seen = BTreeSet::new();
    let mut entries = Vec::new();
    for a in wanted {
        if a.uuid.is_empty() || a.subpack.as_deref().is_some_and(|s| !safe_part(s)) {
            return Err("That pack list is not valid.".into());
        }
        if !seen.insert(&a.uuid) {
            continue;
        }
        let mut entry = old
            .iter()
            .find(|o| o["uuid"] == a.uuid.as_str())
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        entry.insert("uuid".into(), json!(a.uuid));
        entry.insert("version".into(), json!(a.version));
        match &a.subpack {
            Some(s) => entry.insert("subpack".into(), json!(s)),
            None => entry.remove("subpack"),
        };
        entries.push(Value::Object(entry));
    }
    map.entry("format_version").or_insert(json!(1));
    map.insert("active".into(), Value::Array(entries));
    write_json(&path, &map)
}

/// The path of a pack, after checking that the name stays inside the folder.
fn find(data: &Path, folder: &str) -> Result<PathBuf, String> {
    let path = dir(data).join(folder);
    let there = safe_part(folder) && !folder.starts_with('.') && path.exists();
    there
        .then_some(path)
        .ok_or_else(|| "That pack is not there any more.".to_string())
}

fn folder_pack(data: &Path, folder: &str) -> Result<PathBuf, String> {
    let path = find(data, folder)?;
    path.is_dir()
        .then_some(path)
        .ok_or_else(|| "A zipped pack can't be edited. Make a new pack instead.".to_string())
}

pub fn import(data: &Path, cache: &Path, source: &Path) -> Result<Pack, String> {
    let parent = dir(data);
    let staged = zipsafe::stage(source, &parent, MANIFEST, PACKS, false)?;
    let new = read_pack(&staged, cache, None);
    if let Some(e) = new.error {
        zipsafe::discard(&staged);
        return Err(e);
    }
    let older: Vec<Pack> = read_all(data, cache, None)
        .into_iter()
        .filter(|p| p.uuid == new.uuid)
        .collect();
    // A newer copy of a pack replaces the one that is there.
    for old in &older {
        if let Err(e) = gl_persistence::recycle(&parent.join(&old.folder)) {
            zipsafe::discard(&staged);
            return Err(e.to_string());
        }
    }
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let folder = zipsafe::settle(&staged, &parent, &zipsafe::clean_stem(&stem))?;
    let added = read_pack(&parent.join(folder), cache, None);
    let mut list = active(data);
    if list.iter().any(|a| a.uuid == added.uuid) {
        for entry in list.iter_mut().filter(|a| a.uuid == added.uuid) {
            entry.version = added.version;
        }
        set_active(data, &list)?;
    }
    Ok(added)
}

pub fn remove(data: &Path, cache: &Path, folder: &str) -> Result<(), String> {
    let path = find(data, folder)?;
    let uuid = read_pack(&path, cache, None).uuid;
    gl_persistence::recycle(&path).map_err(|e| e.to_string())?;
    let mut list = active(data);
    let before = list.len();
    if !read_all(data, cache, None).iter().any(|p| p.uuid == uuid) {
        list.retain(|a| a.uuid != uuid);
    }
    if list.len() < before {
        set_active(data, &list)?;
    }
    Ok(())
}

fn check_text(name: &str, description: &str) -> Result<(), String> {
    if name.trim().is_empty() || name.chars().count() > 80 {
        return Err("Give the pack a name of up to 80 characters.".into());
    }
    if description.chars().count() > 300 {
        return Err("Keep the description under 300 characters.".into());
    }
    Ok(())
}

pub fn create(
    data: &Path,
    cache: &Path,
    name: &str,
    description: &str,
    originals: &[(String, Vec<u8>)],
) -> Result<Pack, String> {
    check_text(name, description)?;
    let parent = dir(data);
    std::fs::create_dir_all(&parent).map_err(|e| say("make the pack", e))?;
    let staged = crate::staging(&parent);
    let fill = || -> Result<(), String> {
        std::fs::create_dir_all(staged.join("ui")).map_err(|e| say("make the pack", e))?;
        let manifest = json!({
            "format_version": 1,
            "header": {
                "name": name.trim(),
                "description": description.trim(),
                "uuid": uuid::Uuid::new_v4().to_string(),
                "version": [1, 0, 0],
                "min_pack_format": 1,
            },
        });
        write_json(&staged.join(MANIFEST), &manifest)?;
        for (piece, bytes) in originals {
            // Beside `ui`: all of them together are more than the game has room for,
            // and a pack should hold only what it changes.
            std::fs::create_dir_all(staged.join(ORIGINALS_DIR))
                .and_then(|_| {
                    std::fs::write(
                        staged.join(ORIGINALS_DIR).join(format!("{piece}.png")),
                        bytes,
                    )
                })
                .map_err(|e| say("make the pack", e))?;
        }
        Ok(())
    };
    let folder = fill().and_then(|_| zipsafe::settle(&staged, &parent, &zipsafe::clean_stem(name)));
    match folder {
        Ok(folder) => Ok(read_pack(&parent.join(folder), cache, None)),
        Err(e) => {
            zipsafe::discard(&staged);
            Err(e)
        }
    }
}

fn hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// The folder of a pack to look into: a zip is unpacked into the cache once.
fn readable(path: &Path, cache: &Path) -> Result<PathBuf, String> {
    if path.is_dir() {
        return Ok(path.to_path_buf());
    }
    let meta = path.metadata().map_err(|e| say("read the pack", e))?;
    let stamp = format!(
        "{}|{}|{:?}",
        path.display(),
        meta.len(),
        meta.modified().ok()
    );
    let digest = Sha256::digest(stamp.as_bytes());
    let name: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
    let parent = cache.join("thumbs");
    let target = parent.join(format!("pack-{name}"));
    // Cleaning the cache deletes files and leaves folders, so a folder alone
    // is not a copy.
    if !target.join(MANIFEST).is_file() {
        let _ = std::fs::remove_dir_all(&target);
        std::fs::create_dir_all(&parent).map_err(|e| say("open the pack", e))?;
        let staged = crate::staging(&parent);
        zipsafe::unpack(path, &staged, PACKS)?;
        let moved = std::fs::rename(&staged, &target);
        if moved.is_err() {
            zipsafe::discard(&staged);
        }
        if !target.join(MANIFEST).is_file() {
            return Err("Couldn't open the pack.".into());
        }
    }
    Ok(target)
}

/// Keys of `over` win; objects are combined key by key.
fn overlay(base: &mut Value, over: Value) {
    match (base, over) {
        (Value::Object(base), Value::Object(over)) => {
            for (key, value) in over {
                overlay(base.entry(key).or_insert(Value::Null), value);
            }
        }
        (base, over) => *base = over,
    }
}

/// What a pack shows, with the chosen variant laid over it.
pub fn get(
    data: &Path,
    cache: &Path,
    folder: &str,
    subpack: Option<&str>,
    spec: &PackSpec,
) -> Result<Detail, String> {
    let path = find(data, folder)?;
    let pack = read_pack(&path, cache, None);
    if let Some(e) = pack.error {
        return Err(e);
    }
    let root = readable(&path, cache)?;
    let mut layers = vec![root.clone()];
    if let Some(sub) = subpack {
        if !safe_part(sub) {
            return Err("That pack has no such variant.".into());
        }
        layers.push(root.join("subpacks").join(sub));
    }
    let mut ui = json!({});
    let mut pieces = BTreeMap::new();
    for layer in layers {
        let file = std::fs::read_to_string(layer.join(CSS_FILE)).ok();
        if let Some(map) = file.as_deref().and_then(css_state) {
            overlay(&mut ui, Value::Object(map));
        }
        for p in &spec.pieces {
            let file = layer.join("ui").join(format!("{}.png", p.name));
            if file.is_file() {
                pieces.insert(p.name.clone(), file.to_string_lossy().into_owned());
            }
        }
    }
    let colors = spec
        .colors
        .iter()
        .filter_map(|c| {
            let value = ui["colors"][&c.key].as_str().filter(|v| hex_color(v))?;
            Some((c.key.clone(), value.to_string()))
        })
        .collect();
    let parts = spec
        .parts
        .iter()
        .filter_map(|p| {
            let value = ui["parts"].get(&p.name)?;
            let place = serde_json::from_value(value.clone()).ok()?;
            Some((p.name.clone(), place))
        })
        .collect();
    Ok(Detail {
        folder: pack.folder,
        name: pack.name,
        description: pack.description,
        version: pack.version,
        pieces,
        colors,
        parts,
    })
}

fn check_edit(edit: &Edit, spec: &PackSpec) -> Result<(), String> {
    check_text(&edit.name, &edit.description)?;
    for (key, value) in &edit.colors {
        if !spec.colors.iter().any(|c| &c.key == key) || !hex_color(value) {
            return Err(format!("{value:?} is not a colour for {key}."));
        }
    }
    for (name, place) in &edit.parts {
        let part = spec
            .parts
            .iter()
            .find(|p| &p.name == name)
            .ok_or_else(|| format!("The game has no part called {name}."))?;
        if !part.can_hide && place.visible == Some(false) {
            return Err(format!("{} can't be hidden.", part.label));
        }
        let within =
            |v: Option<f64>, low: f64, high: f64| v.is_none_or(|v| (low..=high).contains(&v));
        let fits = place
            .anchor
            .as_ref()
            .is_none_or(|a| spec.anchors.contains(a))
            && place
                .offset
                .iter()
                .flatten()
                .all(|v| within(Some(*v), -4000.0, 4000.0))
            && within(place.size, 0.5, 2.0)
            && within(place.alpha, 0.0, 1.0);
        if !fits {
            return Err(format!("{} is placed out of range.", part.label));
        }
    }
    Ok(())
}

/// The object at `key`, made or replaced if it isn't one.
fn object<'a>(map: &'a mut Map<String, Value>, key: &str) -> &'a mut Map<String, Value> {
    let value = map.entry(key).or_insert(Value::Null);
    if !value.is_object() {
        *value = Value::Object(Map::new());
    }
    match value {
        Value::Object(inner) => inner,
        _ => unreachable!("just made an object"),
    }
}

pub fn save(data: &Path, folder: &str, edit: &Edit, spec: &PackSpec) -> Result<(), String> {
    let path = folder_pack(data, folder)?;
    check_edit(edit, spec)?;

    let manifest_file = path.join(MANIFEST);
    let mut manifest = crate::read_object(&manifest_file)?.ok_or("manifest.json is missing.")?;
    let bundle = Bundle::open(&path, PACKS)?;
    let header = object(&mut manifest, "header");
    for (key, new) in [("name", &edit.name), ("description", &edit.description)] {
        let old = header.get(key).cloned().unwrap_or_default();
        // An unchanged text keeps its language key.
        if resolve(&bundle, &old, folder) != new.trim() {
            header.insert(key.into(), json!(new.trim()));
        }
    }
    write_json(&manifest_file, &manifest)?;

    let css_file = path.join(CSS_FILE);
    let old = match std::fs::read_to_string(&css_file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(say("read ui/more.css", e)),
    };
    let (before, after) = css_split(&old).map_or(("", old.as_str()), |(b, _, a)| (b, a));
    let own = css(edit, spec);
    let new = format!("{before}{own}{after}");
    if new.trim().is_empty() {
        return gl_persistence::recycle(&css_file).map_err(|e| e.to_string());
    }
    write_bytes(&css_file, new.as_bytes()).map_err(|e| say("save the look", e))
}

/// Before the editor's part, the part itself, and after it.
fn css_split(text: &str) -> Option<(&str, &str, &str)> {
    let start = text.find(CSS_START)?;
    let end = start + text[start..].find(CSS_END)? + CSS_END.len();
    let end = end + text[end..].len() - text[end..].trim_start_matches(['\r', '\n']).len();
    Some((&text[..start], &text[start..end], &text[end..]))
}

/// What the editor wrote down for itself in the first line of its part.
fn css_state(text: &str) -> Option<Map<String, Value>> {
    let own = css_split(text)?.1.strip_prefix(CSS_START)?;
    crate::parse_object(own.split_once("*/")?.0)
}

/// The rules for the chosen colours and places, in the CSS the game reads.
fn css(edit: &Edit, spec: &PackSpec) -> String {
    let said = |p: &Place| *p != Place::default();
    let parts: BTreeMap<_, _> = edit.parts.iter().filter(|(_, p)| said(p)).collect();
    if edit.colors.is_empty() && parts.is_empty() {
        return String::new();
    }
    // Every value was checked: names from the catalogue, hex colours and numbers.
    let mut out = format!(
        "{CSS_START}{} */\n",
        json!({ "colors": edit.colors, "parts": parts })
    );
    if !edit.colors.is_empty() {
        out += ":root {\n";
        for (key, value) in &edit.colors {
            out += &format!("  --{key}: {value};\n");
        }
        out += "}\n";
    }
    let moved = |p: &crate::catalog::Part| {
        parts
            .get(&p.name)
            .is_some_and(|x| x.anchor.is_some() || x.offset.is_some())
    };
    let mut rows = BTreeSet::new();
    for part in &spec.parts {
        let place = parts.get(&part.name).copied().cloned().unwrap_or_default();
        let shared = part.row.as_ref().filter(|row| {
            spec.parts
                .iter()
                .any(|p| p.row.as_ref() == Some(*row) && moved(p))
        });
        if let Some(row) = shared.filter(|row| rows.insert(row.as_str())) {
            // The box covers the screen, so each part in it can go anywhere.
            out += &format!("#{row} {{ left: 0; right: 0; top: 0; bottom: 0; }}\n");
        }
        let mut rules = Vec::new();
        if moved(part) || shared.is_some() {
            let anchor = place.anchor.as_deref().unwrap_or(&part.anchor);
            let [x, y] = place.offset.unwrap_or(part.offset);
            rules.push("position: absolute".to_string());
            rules.push(match (anchor, part.width) {
                (a, _) if a.contains("left") => format!("left: {x}px; right: auto"),
                (a, _) if a.contains("right") => format!("right: {}px; left: auto", 0.0 - x),
                (_, Some(w)) => {
                    format!("left: 50%; right: auto; margin-left: {}px", x - w / 2.0)
                }
                _ => format!(
                    "left: {x}px; right: {}px; align-items: center; justify-content: center",
                    0.0 - x
                ),
            });
            rules.push(if anchor.starts_with("top") {
                format!("top: {y}px; bottom: auto; margin-top: 0")
            } else if anchor.starts_with("bottom") {
                format!("bottom: {}px; top: auto; margin-top: 0", 0.0 - y)
            } else {
                format!("top: 50%; bottom: auto; margin-top: {y}px")
            });
        }
        if let Some(size) = place.size {
            rules.push(format!("transform: scale({size})"));
        }
        if let Some(alpha) = place.alpha {
            rules.push(format!("opacity: {alpha}"));
        }
        if place.visible == Some(false) {
            rules.push("display: none".into());
        }
        if !rules.is_empty() {
            out += &format!("#{} {{ {}; }}\n", part.name, rules.join("; "));
        }
    }
    out + CSS_END + "\n"
}

fn check_picture(bytes: &[u8], piece: &Piece) -> Result<(), String> {
    let bad = || "That is not a readable PNG picture.".to_string();
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .map_err(|_| bad())?;
    let (w, h) = (reader.info().width, reader.info().height);
    if w > PICTURE_MAX || h > PICTURE_MAX {
        return Err(format!(
            "It is too large: at most {PICTURE_MAX} x {PICTURE_MAX}."
        ));
    }
    let (w, h) = (u64::from(w), u64::from(h));
    let (a, b) = (w * u64::from(piece.h), h * u64::from(piece.w));
    if a.abs_diff(b) * 100 > b {
        return Err(format!(
            "It has the wrong shape: {} needs the same shape as {} x {}.",
            piece.label, piece.w, piece.h
        ));
    }
    let size = reader.output_buffer_size().ok_or_else(bad)?;
    reader.next_frame(&mut vec![0; size]).map_err(|_| bad())?;
    Ok(())
}

/// Puts a picture in for a piece, or with `None` takes it out again.
pub fn set_piece(
    data: &Path,
    folder: &str,
    piece: &str,
    source: Option<&Path>,
    spec: &PackSpec,
) -> Result<(), String> {
    let path = folder_pack(data, folder)?;
    let piece = spec
        .pieces
        .iter()
        .find(|p| p.name == piece)
        .ok_or("The game has no piece by that name.")?;
    let target = path.join("ui").join(format!("{}.png", piece.name));
    let Some(source) = source else {
        return gl_persistence::recycle(&target).map_err(|e| e.to_string());
    };
    let size = std::fs::metadata(source)
        .map_err(|e| say("read the picture", e))?
        .len();
    let old = target.metadata().map_or(0, |m| m.len());
    if crate::folder_size(&path).saturating_sub(old) + size > PACKS.bytes {
        return Err("That would make the pack larger than 64 MB.".into());
    }
    let bytes = std::fs::read(source).map_err(|e| say("read the picture", e))?;
    check_picture(&bytes, piece)?;
    write_bytes(&target, &bytes).map_err(|e| say("save the picture", e))
}

pub fn export(data: &Path, folder: &str, dest: &Path) -> Result<(), String> {
    let path = find(data, folder)?;
    if !dest.is_absolute() || dest.starts_with(dir(data)) {
        return Err("Save the pack outside the packs folder.".into());
    }
    if path.is_dir() {
        zipsafe::zip_folder(&path, dest, ORIGINALS_DIR)
    } else {
        std::fs::copy(&path, dest)
            .map(|_| ())
            .map_err(|e| say("export the pack", e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{png, write, zip};

    fn originals() -> Vec<(String, Vec<u8>)> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../frontend/public/games/lost-in-the-forest/ui");
        spec()
            .pieces
            .iter()
            .map(|p| {
                let file = dir.join(format!("{}.png", p.name));
                (p.name.clone(), std::fs::read(file).unwrap())
            })
            .collect()
    }

    fn spec() -> &'static PackSpec {
        &crate::catalog::builtin()[0].packs
    }

    struct Env {
        _t: tempfile::TempDir,
        data: PathBuf,
        cache: PathBuf,
        out: PathBuf,
    }

    fn env() -> Env {
        let t = tempfile::tempdir().unwrap();
        Env {
            data: t.path().join("data"),
            cache: t.path().join("cache"),
            out: t.path().to_path_buf(),
            _t: t,
        }
    }

    fn manifest(uuid: &str, format: u32) -> String {
        format!(
            r#"{{"format_version":1,"header":{{"name":"pack.name","description":"d","uuid":"{uuid}","version":[1,2,0],"min_pack_format":{format}}},"subpacks":[{{"folder_name":"dark","name":"Dark"}}],"later":1}}"#
        )
    }

    #[test]
    fn create_edit_export_and_import_again() {
        let e = env();
        let pack = create(&e.data, &e.cache, "My: pack", "", &originals()).unwrap();
        assert_eq!((pack.folder.as_str(), pack.version), ("My pack", [1, 0, 0]));
        assert!(pack.files.is_empty());
        assert_eq!(
            zipsafe::walk(&dir(&e.data).join("My pack/originals"))
                .unwrap()
                .len(),
            18
        );
        assert!(pack.warnings.is_empty(), "{:?}", pack.warnings);

        let wrong = e.out.join("wrong.png");
        write(&wrong, png(100, 100));
        let err = set_piece(&e.data, &pack.folder, "plank", Some(&wrong), spec()).unwrap_err();
        assert!(err.contains("shape"), "{err}");
        write(&wrong, png(504, 504));
        assert!(set_piece(&e.data, &pack.folder, "slot", Some(&wrong), spec()).is_ok());
        write(&wrong, png(5000, 1));
        assert!(set_piece(&e.data, &pack.folder, "slot", Some(&wrong), spec()).is_err());
        write(&wrong, &png(126, 126)[..40]);
        assert!(set_piece(&e.data, &pack.folder, "slot", Some(&wrong), spec()).is_err());
        assert!(set_piece(&e.data, &pack.folder, "../x", None, spec()).is_err());
        write(&wrong, png(300, 300));
        set_piece(&e.data, &pack.folder, "stick", Some(&wrong), spec()).unwrap();
        set_piece(&e.data, &pack.folder, "stick", None, spec()).unwrap();

        let ui = dir(&e.data).join("My pack").join(CSS_FILE);
        write(&ui, ".mine { color: red; }\n");
        let mut edit = Edit {
            name: "Night".into(),
            description: "dark".into(),
            ..Edit::default()
        };
        edit.colors.insert("lamp".into(), "#112233".into());
        edit.parts.insert(
            "left".into(),
            Place {
                anchor: Some("top_left".into()),
                offset: Some([3.0, -4.0]),
                size: Some(1.5),
                ..Place::default()
            },
        );
        save(&e.data, &pack.folder, &edit, spec()).unwrap();
        let text = std::fs::read_to_string(&ui).unwrap();
        for rule in [
            ".mine { color: red; }",
            "  --lamp: #112233;",
            "#bottom { left: 0; right: 0; top: 0; bottom: 0; }",
            "#left { position: absolute; left: 3px; right: auto; top: -4px; bottom: auto; margin-top: 0; transform: scale(1.5); }",
            "#middle { position: absolute; left: 0px; right: 0px; align-items: center; justify-content: center; bottom: 24px;",
            "#right { position: absolute; right: 24px; left: auto; bottom: 24px;",
        ] {
            assert!(text.contains(rule), "{rule}: {text}");
        }
        assert!(!text.contains("#goal"));
        // Saving again changes nothing, and does not pile up.
        save(&e.data, &pack.folder, &edit, spec()).unwrap();
        assert_eq!(std::fs::read_to_string(&ui).unwrap(), text);
        for (name, place) in [
            (
                "prompt",
                Place {
                    visible: Some(false),
                    ..Place::default()
                },
            ),
            (
                "goal",
                Place {
                    size: Some(3.0),
                    ..Place::default()
                },
            ),
            (
                "goal",
                Place {
                    offset: Some([4001.0, 0.0]),
                    ..Place::default()
                },
            ),
            ("nothing", Place::default()),
        ] {
            let bad = Edit {
                name: "x".into(),
                parts: BTreeMap::from([(name.to_string(), place)]),
                ..Edit::default()
            };
            assert!(save(&e.data, &pack.folder, &bad, spec()).is_err(), "{name}");
        }
        let got = get(&e.data, &e.cache, &pack.folder, None, spec()).unwrap();
        assert_eq!(got.name, "Night");
        assert_eq!(got.colors["lamp"], "#112233");
        assert_eq!(got.parts["left"].offset, Some([3.0, -4.0]));
        assert_eq!(got.pieces.len(), 1);

        let exported = e.out.join("night.litfpack");
        assert!(export(&e.data, &pack.folder, &dir(&e.data).join("x.zip")).is_err());
        export(&e.data, &pack.folder, &exported).unwrap();
        assert!(!zipsafe::entries(&exported, PACKS)
            .unwrap()
            .iter()
            .any(|f| f.name.starts_with("originals")));
        // A zip that already lies there is listed and can be looked at.
        std::fs::copy(&exported, dir(&e.data).join("lying.zip")).unwrap();
        let zipped = get(&e.data, &e.cache, "lying.zip", None, spec()).unwrap();
        assert_eq!(zipped.pieces.len(), 1);
        // What "Picture cache" leaves behind: the folders without their files.
        for (file, _) in zipsafe::walk(&e.cache.join("thumbs")).unwrap() {
            std::fs::remove_file(e.cache.join("thumbs").join(file)).unwrap();
        }
        let zipped = get(&e.data, &e.cache, "lying.zip", None, spec()).unwrap();
        assert_eq!(zipped.pieces.len(), 1);
        assert!(save(&e.data, "lying.zip", &edit, spec()).is_err());
        // The same pack again replaces the ones that are there, and stays on.
        let on = Active {
            uuid: pack.uuid.clone(),
            version: [0, 0, 1],
            subpack: None,
        };
        set_active(&e.data, &[on]).unwrap();
        let again = import(&e.data, &e.cache, &exported).unwrap();
        assert_eq!((again.folder.as_str(), again.is_zip), ("night", false));
        assert_eq!(active(&e.data)[0].version, [1, 0, 0]);
        assert_eq!((again.uuid, again.name.as_str()), (pack.uuid, "Night"));
        assert_eq!(list(&e.data, &e.cache, Some(1)).packs.len(), 1);
    }

    #[test]
    fn missing_keys_stay_missing_and_a_variant_lies_on_top() {
        let e = env();
        let pack = create(&e.data, &e.cache, "p", "", &[]).unwrap();
        let root = dir(&e.data).join("p");
        write(
            &root.join(CSS_FILE),
            r##"/* Glacier editor {"colors":{"ink":"#000000","chalk":"#111111"},"parts":{"left":{"alpha":0.5},"goal":{"size":1.0}}} */
/* end of the Glacier editor */"##,
        );
        write(
            &root.join("subpacks/dark/ui/more.css"),
            r##"/* Glacier editor {"colors":{"ink":"#222222"},"parts":{"left":{"size":2.0}}} */
/* end of the Glacier editor */"##,
        );
        write(&root.join("subpacks/dark/ui/sign.png"), png(672, 352));

        let base = get(&e.data, &e.cache, &pack.folder, None, spec()).unwrap();
        let json = serde_json::to_value(&base).unwrap();
        assert!(json["parts"]["left"]["offset"].is_null() && base.pieces.is_empty());
        let edit = Edit {
            name: base.name,
            colors: base.colors,
            parts: base.parts,
            ..Edit::default()
        };
        save(&e.data, &pack.folder, &edit, spec()).unwrap();
        let text = std::fs::read_to_string(root.join(CSS_FILE)).unwrap();
        assert!(text.contains("#left { opacity: 0.5; }"), "{text}");
        assert!(!text.contains("position"), "{text}");

        let dark = get(&e.data, &e.cache, &pack.folder, Some("dark"), spec()).unwrap();
        assert_eq!(
            (dark.colors["ink"].as_str(), dark.colors["chalk"].as_str()),
            ("#222222", "#111111")
        );
        assert_eq!(
            (dark.parts["left"].alpha, dark.parts["left"].size),
            (Some(0.5), Some(2.0))
        );
        assert!(dark.pieces.contains_key("sign"));
        assert!(get(&e.data, &e.cache, &pack.folder, Some(".."), spec()).is_err());
    }

    #[test]
    fn order_clashes_names_and_removal() {
        let e = env();
        let a = e.out.join("a.zip");
        zip(
            &a,
            &[
                ("wrap/manifest.json", manifest("A", 1).as_bytes()),
                ("wrap/texts/de.lang", b"pack.name=Deutsch"),
                ("wrap/texts/en.lang", b"\xef\xbb\xbfpack.name=English\n"),
                ("wrap/ui/sign.png", &png(672, 352)),
                ("wrap/subpacks/dark/ui/pick.png", &png(176, 176)),
            ],
        );
        let b = e.out.join("b.zip");
        zip(
            &b,
            &[
                ("manifest.json", manifest("B", 9).as_bytes()),
                ("pack_icon.png", &png(16, 16)),
                ("ui/sign.png", &png(672, 352)),
                ("ui/pick.png", b"broken"),
            ],
        );
        let a = import(&e.data, &e.cache, &a).unwrap();
        assert_eq!(
            (a.folder.as_str(), a.is_zip, a.name.as_str()),
            ("a", false, "English")
        );
        import(&e.data, &e.cache, &b).unwrap();

        let on = |uuid: &str, subpack: Option<&str>| Active {
            uuid: uuid.into(),
            version: [1, 2, 0],
            subpack: subpack.map(str::to_string),
        };
        set_active(&e.data, &[on("B", None), on("A", None), on("B", None)]).unwrap();
        let l = list(&e.data, &e.cache, Some(1));
        assert_eq!(l.active.len(), 2);
        assert_eq!(l.clashes.len(), 1);
        assert_eq!(
            (l.clashes[0].file.as_str(), &l.clashes[0].packs[..]),
            ("ui/sign.png", &["B".to_string(), "A".into()][..])
        );
        let b = &l.packs[1];
        assert_eq!(b.name, "b");
        assert_eq!(b.warnings.len(), 2, "{:?}", b.warnings);
        assert!(b.icon.as_ref().is_some_and(|p| Path::new(p).is_file()));

        set_active(&e.data, &[on("A", Some("dark")), on("B", None)]).unwrap();
        assert_eq!(list(&e.data, &e.cache, Some(1)).clashes.len(), 2);
        assert!(set_active(&e.data, &[on("A", Some(".."))]).is_err());

        remove(&e.data, &e.cache, "a").unwrap();
        assert_eq!(active(&e.data), [on("B", None)]);
        assert!(remove(&e.data, &e.cache, "..").is_err());
    }

    #[test]
    fn damaged_older_newer_and_empty_pack_files() {
        let e = env();
        for (name, text) in [
            ("empty", ""),
            ("damaged", "{"),
            ("older", r#"{"header":{"uuid":"o"}}"#),
            (
                "newer",
                r#"{"format_version":2,"header":{"uuid":"n","more":1},"x":[]}"#,
            ),
        ] {
            write(&dir(&e.data).join(name).join(MANIFEST), text);
        }
        write(&dir(&e.data).join("junk.zip"), "not a zip");
        let l = list(&e.data, &e.cache, Some(1));
        let by = |f: &str| l.packs.iter().find(|p| p.folder == f).unwrap();
        for bad in ["empty", "damaged", "junk.zip"] {
            assert!(by(bad).error.is_some(), "{bad}");
        }
        assert_eq!(
            (by("older").error.as_ref(), by("older").name.as_str()),
            (None, "older")
        );
        assert_eq!(by("newer").warnings.len(), 1);

        for text in ["", "{", "[]"] {
            write(&list_file(&e.data), text);
            assert!(active(&e.data).is_empty());
        }
        set_active(&e.data, &[]).unwrap();
        assert_eq!(
            std::fs::read_to_string(e.data.join("packs.json.bak")).unwrap(),
            "[]"
        );
        write(
            &list_file(&e.data),
            r#"{"format_version":2,"mine":1,"active":[{"uuid":"o","note":"n"},{"bad":1}]}"#,
        );
        set_active(&e.data, &active(&e.data)).unwrap();
        let text = std::fs::read_to_string(list_file(&e.data)).unwrap();
        assert!(text.contains("mine") && text.contains("note") && text.contains(": 2"));
    }
}
