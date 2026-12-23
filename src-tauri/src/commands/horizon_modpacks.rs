//! Horizon modpacks (`.hpack`): reading a pack and writing the instance it
//! becomes. The registry side (finding each mod, downloading and checking it)
//! lives in `horizon_registry`; this file only deals with the bytes.
//!
//! A pack is a zip holding `horizon-modpack.toml` and, optionally,
//! `overrides/`. Unknown keys and any file a pack may not hold refuse the
//! whole pack, so nothing is half installed.

use std::io::{Cursor, Read};
use std::path::{Component, Path};

use gl_clients::horizon_content as hc;
use serde::Deserialize;

use super::horizon_registry::write_atomic;

const MANIFEST: &str = "horizon-modpack.toml";
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
const MAX_OVERRIDE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_OVERRIDES_TOTAL: u64 = 256 * 1024 * 1024;
const OVERRIDE_FILES: [&str; 3] = ["options.txt", "horizon-graphics.txt", "horizon-extras.txt"];

// `description` and `authors` are read by the format check only; they are
// kept so an unknown key still refuses the pack.
#[allow(dead_code)]
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct PackManifest {
    pub format: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub authors: Vec<String>,
    pub game: String,
    #[serde(default)]
    pub mods: Vec<PackMod>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct PackMod {
    pub id: String,
    pub version: String,
    pub sha256: String,
    #[serde(default = "turned_on")]
    pub on: bool,
}

fn turned_on() -> bool {
    true
}

/// A pack read and checked, with the override files it carries.
pub struct OpenedPack {
    pub manifest: PackManifest,
    pub overrides: Vec<(String, Vec<u8>)>,
}

fn plain_relative(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.contains('\\')
        && Path::new(rel)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

fn read_entry(
    zip: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, String> {
    let file = zip
        .by_name(name)
        .map_err(|_| format!("The modpack has no {name}."))?;
    if file.size() > limit {
        return Err(format!("{name} in the modpack is too large."));
    }
    let mut buf = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Could not read {name} from the modpack: {e}"))?;
    if buf.len() as u64 > limit {
        return Err(format!("{name} in the modpack is too large."));
    }
    Ok(buf)
}

fn validate_manifest(m: &PackManifest, game: &str) -> Result<(), String> {
    if m.format != 1 {
        return Err(format!(
            "This modpack's format ({}) isn't one this Horizon reads.",
            m.format
        ));
    }
    if !hc::valid_id(&m.id) {
        return Err("The modpack's id isn't valid.".into());
    }
    if m.name.trim().is_empty() {
        return Err("The modpack has no name.".into());
    }
    if m.game != game {
        return Err(format!(
            "This modpack is made for Minecraft {}, not {game}.",
            m.game
        ));
    }
    for (i, a) in m.mods.iter().enumerate() {
        if !hc::valid_id(&a.id) {
            return Err(format!(
                "The modpack lists a mod with an invalid id: {}",
                a.id
            ));
        }
        if m.mods[..i].iter().any(|b| b.id == a.id) {
            return Err(format!("The modpack lists {} twice.", a.id));
        }
    }
    Ok(())
}

/// Whether an override file (path relative to `overrides/`) is one a pack may hold.
fn override_allowed(rel: &str, mods: &[PackMod]) -> bool {
    if !plain_relative(rel) {
        return false;
    }
    if OVERRIDE_FILES.contains(&rel) {
        return true;
    }
    if let Some(name) = rel.strip_prefix("resourcepacks/") {
        return !name.contains('/') && name.ends_with(".zip") && name.len() > 4;
    }
    if let Some(rest) = rel.strip_prefix("horizon-mods/.horizon-mod-data/") {
        let mut parts = rest.splitn(2, '/');
        let id = parts.next().unwrap_or("");
        return parts.next().is_some_and(|tail| !tail.is_empty())
            && mods.iter().any(|m| m.id == id);
    }
    false
}

/// Reads and checks a `.hpack`. Refuses anything the format doesn't allow.
pub fn open_pack(bytes: &[u8], game: &str) -> Result<OpenedPack, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| "This modpack isn't a zip file, so nothing was installed.".to_string())?;
    let text = read_entry(&mut zip, MANIFEST, MAX_MANIFEST_BYTES)?;
    let text = String::from_utf8(text)
        .map_err(|_| "The modpack's manifest isn't UTF-8 text.".to_string())?;
    let manifest: PackManifest =
        toml::from_str(&text).map_err(|e| format!("The modpack's manifest can't be read: {e}"))?;
    validate_manifest(&manifest, game)?;

    let mut overrides = Vec::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let file = zip
            .by_index(i)
            .map_err(|e| format!("The modpack can't be read: {e}"))?;
        let name = file
            .name()
            .map_err(|e| format!("The modpack can't be read: {e}"))?
            .to_string();
        if file.is_dir() || name == MANIFEST {
            continue;
        }
        let Some(rel) = name.strip_prefix("overrides/") else {
            return Err(format!(
                "The modpack holds {name}, which a pack may not hold. Nothing was installed."
            ));
        };
        if !override_allowed(rel, &manifest.mods) {
            return Err(format!(
                "The modpack's overrides may not hold {rel}. Nothing was installed."
            ));
        }
        if file.size() > MAX_OVERRIDE_BYTES {
            return Err(format!(
                "{rel} in the modpack is too large. Nothing was installed."
            ));
        }
        total += file.size();
        if total > MAX_OVERRIDES_TOTAL {
            return Err("The modpack's overrides are too large. Nothing was installed.".into());
        }
        let rel = rel.to_string();
        drop(file);
        let body = read_entry(&mut zip, &name, MAX_OVERRIDE_BYTES)?;
        overrides.push((rel, body));
    }
    Ok(OpenedPack {
        manifest,
        overrides,
    })
}

/// Checks a downloaded `.hmod` against the pack's entry: its `horizon-mod.toml`
/// must name the same id and version.
pub fn check_mod_file(bytes: &[u8], id: &str, version: &str) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| format!("{id} {version} isn't a valid Horizon mod file."))?;
    let text = read_entry(&mut zip, "horizon-mod.toml", MAX_MANIFEST_BYTES)
        .map_err(|_| format!("{id} {version} has no horizon-mod.toml."))?;
    let table: toml::Table = std::str::from_utf8(&text)
        .map_err(|_| format!("{id}'s horizon-mod.toml isn't UTF-8."))?
        .parse()
        .map_err(|e| format!("{id}'s horizon-mod.toml can't be read: {e}"))?;
    let got_id = table.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let got_version = table.get("version").and_then(|v| v.as_str()).unwrap_or("");
    if got_id != id || got_version != version {
        return Err(format!(
            "The file for {id} {version} says it is {got_id} {got_version}, so it was not installed."
        ));
    }
    Ok(())
}

/// Writes a pack's mods, switches and overrides into its instance folder.
/// Each mod is `(entry, checked file bytes)`.
pub fn write_pack(
    instance: &Path,
    pack: &OpenedPack,
    mods: &[(PackMod, Vec<u8>)],
) -> Result<(), String> {
    std::fs::create_dir_all(instance).map_err(|e| e.to_string())?;
    let switches = instance.join(hc::SWITCH_FILE);
    let mut text = std::fs::read_to_string(&switches).unwrap_or_default();
    for (entry, bytes) in mods {
        write_atomic(
            &instance
                .join("horizon-mods")
                .join(format!("{}.hmod", entry.id)),
            bytes,
        )?;
        text = hc::set_switch(&text, &entry.id, entry.on);
    }
    write_atomic(&switches, text.as_bytes())?;
    for (rel, body) in &pack.overrides {
        write_atomic(&instance.join(rel), body)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut out = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut out);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, body) in files {
                zip.start_file(*name, opts).unwrap();
                zip.write_all(body).unwrap();
            }
            zip.finish().unwrap();
        }
        out.into_inner()
    }

    const MANIFEST_TEXT: &str = r#"
format = 1
id = "cozy"
name = "Cozy"
version = "1.0.0"
game = "26.3"

[[mods]]
id = "coords_hud"
version = "0.1.0"
sha256 = "e113"
"#;

    #[test]
    fn a_pack_with_overrides_it_may_hold_opens() {
        let bytes = pack_bytes(&[
            ("horizon-modpack.toml", MANIFEST_TEXT.as_bytes()),
            ("overrides/options.txt", b"fov:70"),
            (
                "overrides/horizon-mods/.horizon-mod-data/coords_hud/a.json",
                b"{}",
            ),
        ]);
        let pack = open_pack(&bytes, "26.3").unwrap();
        assert_eq!(pack.manifest.mods.len(), 1);
        assert!(pack.manifest.mods[0].on, "on defaults to true");
        assert_eq!(pack.overrides.len(), 2);
    }

    #[test]
    fn a_pack_with_a_forbidden_file_is_refused() {
        let bytes = pack_bytes(&[
            ("horizon-modpack.toml", MANIFEST_TEXT.as_bytes()),
            ("overrides/../evil.txt", b"x"),
        ]);
        assert!(open_pack(&bytes, "26.3").is_err());
        let bytes = pack_bytes(&[
            ("horizon-modpack.toml", MANIFEST_TEXT.as_bytes()),
            (
                "overrides/horizon-mods/.horizon-mod-data/other/x.json",
                b"x",
            ),
        ]);
        assert!(open_pack(&bytes, "26.3").is_err());
        let bytes = pack_bytes(&[
            ("horizon-modpack.toml", MANIFEST_TEXT.as_bytes()),
            ("readme.txt", b"x"),
        ]);
        assert!(open_pack(&bytes, "26.3").is_err());
    }

    #[test]
    fn unknown_keys_and_wrong_game_are_refused() {
        let extra = format!("{MANIFEST_TEXT}\nsecret = 1\n");
        assert!(open_pack(
            &pack_bytes(&[("horizon-modpack.toml", extra.as_bytes())]),
            "26.3"
        )
        .is_err());
        let other = MANIFEST_TEXT.replace("game = \"26.3\"", "game = \"1.21\"");
        assert!(open_pack(
            &pack_bytes(&[("horizon-modpack.toml", other.as_bytes())]),
            "26.3"
        )
        .is_err());
    }
}
