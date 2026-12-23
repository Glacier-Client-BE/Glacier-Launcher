//! Horizon's own content, kept in its game folder (the one `--game-dir` points
//! at, which holds `options.txt`):
//!
//! - content mods (`.hmod`) in `horizon-mods/`, switched on and off in
//!   `horizon-mods.txt` with one `mod.<id>:true` or `mod.<id>:false` line each;
//! - native mods (`.hnmod`) in `horizon-native-mods/`, compiled into the game
//!   by a native build and switched in `horizon-mods.txt` too (on by default);
//! - shader packs (`.hshader`) in `shaderpacks/`, picked in the game itself.
//!
//! A pack is either a file (a zip) or a folder holding its manifest. Only the
//! manifest's top-level `id` is read; the rest of the manifest is left alone.

use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The switch file for content mods, in the game folder.
pub const SWITCH_FILE: &str = "horizon-mods.txt";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentKind {
    ContentMod,
    NativeMod,
    ShaderPack,
    /// Java resource packs in `resourcepacks/`, turned on in `options.txt`.
    ResourcePack,
}

impl ContentKind {
    /// The key the UI sends: `mod`, `native` or `shader`.
    pub fn parse(key: &str) -> Option<Self> {
        match key {
            "mod" => Some(Self::ContentMod),
            "native" => Some(Self::NativeMod),
            "shader" => Some(Self::ShaderPack),
            "resource" => Some(Self::ResourcePack),
            _ => None,
        }
    }

    /// The folder under the game folder that holds this kind.
    pub fn folder(self) -> &'static str {
        match self {
            Self::ContentMod => "horizon-mods",
            Self::NativeMod => "horizon-native-mods",
            Self::ShaderPack => "shaderpacks",
            Self::ResourcePack => "resourcepacks",
        }
    }

    /// File extensions a pack of this kind may have, without the dot.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::ContentMod => &["hmod"],
            Self::NativeMod => &["hnmod"],
            Self::ShaderPack => &["hshader"],
            Self::ResourcePack => &["zip"],
        }
    }

    /// Manifest names a pack of this kind may carry, in the order they are tried.
    fn manifest_names(self) -> &'static [&'static str] {
        match self {
            Self::ContentMod => &["horizon-mod.toml"],
            Self::NativeMod => &["horizon-mixin.toml", "horizon-mod.toml"],
            Self::ShaderPack => &["horizon-shaders.toml"],
            Self::ResourcePack => &["pack.mcmeta"],
        }
    }

    /// Whether Horizon keeps an on/off switch for this kind in
    /// `horizon-mods.txt`: content mods and native mods (the game's Options >
    /// Mods turns a built native mod on and off there too).
    pub fn has_switch(self) -> bool {
        matches!(
            self,
            Self::ContentMod | Self::NativeMod | Self::ResourcePack
        )
    }

    /// The switch value when `horizon-mods.txt` has no line: content mods
    /// start off, native mods are built in and start on.
    pub fn default_on(self) -> bool {
        matches!(self, Self::NativeMod)
    }
}

/// One installed pack, as the Horizon panel lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentEntry {
    /// The manifest id; empty when the manifest could not be read.
    pub id: String,
    pub file_name: String,
    pub path: String,
    /// `Some` only for kinds with a switch: whether it is on. Mods start off.
    pub enabled: Option<bool>,
    /// A display name: the mod browser's title, else one made from the id or file.
    #[serde(default)]
    pub title: String,
    /// The pack's version, from its manifest or the mod browser's record.
    #[serde(default)]
    pub version: String,
    /// The pack's store page, when a mod browser installed it.
    #[serde(default)]
    pub page: String,
    /// Its icon: an `https` link or a local picture file; empty for none.
    #[serde(default)]
    pub icon: String,
}

/// `coords_hud` gives `Coords Hud`; `§6§lLumin §b16x.zip` gives `Lumin 16x`.
pub fn display_name(raw: &str) -> String {
    let stem = raw
        .strip_suffix(".zip")
        .or_else(|| {
            raw.rsplit_once('.')
                .filter(|(_, ext)| ext.len() <= 7 && !ext.contains(' '))
                .map(|(s, _)| s)
        })
        .unwrap_or(raw);
    // Minecraft formatting codes: `§` and the character after it.
    let mut clean = String::with_capacity(stem.len());
    let mut chars = stem.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            clean.push(c);
        }
    }
    let spaced = clean.replace('_', " ");
    let mut out = String::with_capacity(spaced.len());
    let mut start = true;
    for c in spaced.trim().chars() {
        if start {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        start = c == ' ';
    }
    out
}

/// The manifest's `version`, read like [`manifest_id`].
pub fn manifest_version(toml: &str) -> Option<String> {
    let mut in_table = true;
    for line in toml.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_table = line == "[mod]";
            continue;
        }
        if !in_table {
            continue;
        }
        let Some(rest) = line.strip_prefix("version") else {
            continue;
        };
        let Some(value) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

/// What the mod browsers recorded for each installed file (the Horizon
/// launcher's `entries` and Glacier's `installed` in `mod-browser.json`) as
/// (title, version, page), keyed by the path under the game folder with `/`.
pub fn browser_records(game_dir: &Path) -> BTreeMap<String, (String, String, String)> {
    let mut out = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(game_dir.join("mod-browser.json")) else {
        return out;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return out;
    };
    let field = |v: &serde_json::Value, k: &str| {
        v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
    };
    for e in value
        .get("entries")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
    {
        let file = field(e, "file").replace('\\', "/");
        if !file.is_empty() {
            out.insert(
                file,
                (field(e, "title"), field(e, "number"), field(e, "page")),
            );
        }
    }
    for e in value
        .get("installed")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
    {
        let file = field(e, "target").replace('\\', "/");
        if !file.is_empty() {
            out.entry(file)
                .or_insert((field(e, "name"), field(e, "version"), String::new()));
        }
    }
    out
}

/// A resource pack's own `pack.png` (zip or folder), when it is at most
/// `max_bytes`; bigger pictures are left to the store's icon.
pub fn pack_png(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    if path.is_dir() {
        let png = path.join("pack.png");
        let len = std::fs::metadata(&png).ok()?.len();
        return (len <= max_bytes)
            .then(|| std::fs::read(&png).ok())
            .flatten();
    }
    let file = std::fs::File::open(path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    let mut entry = archive.by_name("pack.png").ok()?;
    if entry.size() > max_bytes {
        return None;
    }
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// (source, project) of each file the mod browsers installed, keyed like
/// [`browser_records`].
pub fn browser_projects(game_dir: &Path) -> BTreeMap<String, (String, String)> {
    let mut out = BTreeMap::new();
    let Some(value) = std::fs::read_to_string(game_dir.join("mod-browser.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return out;
    };
    let field = |v: &serde_json::Value, k: &str| {
        v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
    };
    for (list, key) in [("entries", "file"), ("installed", "target")] {
        for e in value
            .get(list)
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            let file = field(e, key).replace('\\', "/");
            if !file.is_empty() {
                out.entry(file)
                    .or_insert((field(e, "source"), field(e, "project")));
            }
        }
    }
    out
}

/// The `resourcePacks` list of an `options.txt`: names such as `vanilla` and `file/x.zip`.
pub fn resource_pack_list(options: &str) -> Vec<String> {
    options
        .lines()
        .find_map(|l| l.strip_prefix("resourcePacks:"))
        .and_then(|v| serde_json::from_str::<Vec<String>>(v.trim()).ok())
        .unwrap_or_default()
}

/// `options` with `file/<name>` turned on (added last, so it wins over the
/// others, as the game's own screen does) or off. Every other line is kept.
pub fn set_resource_pack(options: &str, name: &str, enabled: bool) -> String {
    let entry = format!("file/{name}");
    let mut list = resource_pack_list(options);
    list.retain(|p| p != &entry);
    if list.is_empty() {
        list.push("vanilla".into());
    }
    if enabled {
        list.push(entry);
    }
    let line = format!(
        "resourcePacks:{}",
        serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
    );
    let mut found = false;
    let mut lines: Vec<String> = options
        .lines()
        .map(|l| {
            if l.starts_with("resourcePacks:") {
                found = true;
                line.clone()
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        lines.push(line);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Deletes an installed pack of `kind` (only inside that kind's folder), turns
/// a resource pack off, and drops the mod browsers' records of it.
pub fn remove_entry(game_dir: &Path, kind: ContentKind, path: &Path) -> io::Result<()> {
    let dir = kind_dir(game_dir, kind);
    if path.parent() != Some(dir.as_path()) || !path.exists() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "That pack isn't in Horizon's folder.",
        ));
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if path.is_dir() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }
    if kind == ContentKind::ResourcePack {
        let options = game_dir.join("options.txt");
        if let Ok(text) = std::fs::read_to_string(&options) {
            std::fs::write(&options, set_resource_pack(&text, &name, false))?;
        }
    }
    let records = game_dir.join("mod-browser.json");
    if let Ok(text) = std::fs::read_to_string(&records) {
        if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) {
            let rel = format!("{}/{name}", kind.folder());
            for (list, key) in [("entries", "file"), ("installed", "target")] {
                if let Some(arr) = value.get_mut(list).and_then(|v| v.as_array_mut()) {
                    arr.retain(|e| {
                        e.get(key)
                            .and_then(|f| f.as_str())
                            .map(|f| f.replace('\\', "/"))
                            .as_deref()
                            != Some(rel.as_str())
                    });
                }
            }
            if let Ok(text) = serde_json::to_string_pretty(&value) {
                std::fs::write(&records, text)?;
            }
        }
    }
    Ok(())
}

/// Mod ids are `[a-z0-9_]{1,64}`, as Horizon's manifests require.
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// The `mod.<id>:true|false` lines of the switch file.
pub fn parse_switches(text: &str) -> BTreeMap<String, bool> {
    text.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("mod.")?;
            let (id, value) = rest.split_once(':')?;
            match value.trim() {
                "true" => Some((id.to_string(), true)),
                "false" => Some((id.to_string(), false)),
                _ => None,
            }
        })
        .collect()
}

/// `text` with `mod.<id>` set to `enabled`. An existing line is replaced, a new
/// one is appended, and every other line is kept as it was.
pub fn set_switch(text: &str, id: &str, enabled: bool) -> String {
    let line = format!("mod.{id}:{enabled}");
    let prefix = format!("mod.{id}:");
    let mut found = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|existing| {
            if existing.trim().starts_with(&prefix) {
                found = true;
                line.clone()
            } else {
                existing.to_string()
            }
        })
        .collect();
    if !found {
        lines.push(line);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// The manifest's `id`: in its top-level table, or in its `[mod]` table as
/// native mixin bundles write it. Other tables (`[[module]]`, ...) are ignored.
pub fn manifest_id(toml: &str) -> Option<String> {
    let mut in_id_table = true;
    for line in toml.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_id_table = line == "[mod]";
            continue;
        }
        if !in_id_table {
            continue;
        }
        let Some(rest) = line.strip_prefix("id") else {
            continue;
        };
        let Some(value) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

fn kind_dir(game_dir: &Path, kind: ContentKind) -> PathBuf {
    game_dir.join(kind.folder())
}

/// The folder for `kind`, creating it when missing.
pub fn ensure_kind_dir(game_dir: &Path, kind: ContentKind) -> io::Result<PathBuf> {
    let dir = kind_dir(game_dir, kind);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The text of the first manifest name found inside a zip, if any.
fn zip_manifest_text(path: &Path, names: &[&str]) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    for name in names {
        if let Ok(mut entry) = archive.by_name(name) {
            let mut text = String::new();
            entry.read_to_string(&mut text).ok()?;
            return Some(text);
        }
    }
    // A native `.hnmod` keeps its bundle in a folder (`mixins/<id>/horizon-mixin.toml`):
    // take the shallowest manifest of a known name.
    let nested = names.iter().find_map(|name| {
        let suffix = format!("/{name}");
        archive
            .file_names()
            .filter_map(|n| n.ok().map(|n| n.into_owned()))
            .filter(|n| n.ends_with(&suffix))
            .min_by_key(|n| n.matches('/').count())
    })?;
    let mut entry = archive.by_name(&nested).ok()?;
    let mut text = String::new();
    entry.read_to_string(&mut text).ok()?;
    Some(text)
}

/// The manifest text of a pack: a folder's manifest file, or a zip's entry.
fn pack_manifest_text(path: &Path, kind: ContentKind) -> Option<String> {
    if path.is_dir() {
        kind.manifest_names()
            .iter()
            .find_map(|name| std::fs::read_to_string(path.join(name)).ok())
    } else {
        zip_manifest_text(path, kind.manifest_names())
    }
}

/// Every pack of `kind` in the game folder, sorted by file name. A missing
/// folder is an empty list.
pub fn list_entries(game_dir: &Path, kind: ContentKind) -> io::Result<Vec<ContentEntry>> {
    let records = browser_records(game_dir);
    let packs_on = if kind == ContentKind::ResourcePack {
        resource_pack_list(
            &std::fs::read_to_string(game_dir.join("options.txt")).unwrap_or_default(),
        )
    } else {
        Vec::new()
    };
    let switches = if kind.has_switch() {
        parse_switches(&std::fs::read_to_string(game_dir.join(SWITCH_FILE)).unwrap_or_default())
    } else {
        BTreeMap::new()
    };
    let Ok(dir) = std::fs::read_dir(kind_dir(game_dir, kind)) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    for entry in dir.flatten() {
        let path = entry.path();
        // Dot folders such as `.horizon-mod-data` hold the mods' own saved
        // settings; they are not packs.
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let is_pack = if path.is_dir() {
            true
        } else {
            path.extension()
                .map(|e| kind.extensions().iter().any(|x| e.eq_ignore_ascii_case(x)))
                .unwrap_or(false)
        };
        if !is_pack {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let (id, version_in_manifest) = if kind == ContentKind::ResourcePack {
            (file_name.clone(), None)
        } else {
            let text = pack_manifest_text(&path, kind);
            (
                text.as_deref().and_then(manifest_id).unwrap_or_default(),
                text.as_deref().and_then(manifest_version),
            )
        };
        let enabled = if kind == ContentKind::ResourcePack {
            Some(packs_on.iter().any(|p| *p == format!("file/{file_name}")))
        } else {
            kind.has_switch()
                .then(|| switches.get(&id).copied().unwrap_or(kind.default_on()))
        };
        let record = records.get(&format!("{}/{file_name}", kind.folder()));
        let title = record
            .map(|r| r.0.clone())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| display_name(if id.is_empty() { &file_name } else { &id }));
        let version = version_in_manifest
            .or_else(|| record.map(|r| r.1.clone()))
            .unwrap_or_default();
        out.push(ContentEntry {
            id,
            path: path.to_string_lossy().into_owned(),
            enabled,
            title,
            version,
            page: record.map(|r| r.2.clone()).unwrap_or_default(),
            icon: String::new(),
            file_name,
        });
    }
    out.sort_by_key(|e| e.title.to_lowercase());
    Ok(out)
}

/// Copies a pack file or folder into the game folder for `kind`. A file must
/// have the kind's extension and a readable manifest; a folder must hold one.
/// Returns the copied name.
pub fn import_entry(game_dir: &Path, kind: ContentKind, source: &Path) -> io::Result<String> {
    let invalid = |msg: String| io::Error::new(io::ErrorKind::InvalidInput, msg);
    let name = source
        .file_name()
        .ok_or_else(|| invalid("The chosen item has no file name.".into()))?
        .to_os_string();
    let dir = ensure_kind_dir(game_dir, kind)?;
    let target = dir.join(&name);

    if source.is_file() {
        let ext_ok = source
            .extension()
            .map(|e| kind.extensions().iter().any(|x| e.eq_ignore_ascii_case(x)))
            .unwrap_or(false);
        if !ext_ok {
            return Err(invalid(format!(
                "Expected a .{} file.",
                kind.extensions()[0]
            )));
        }
        if pack_manifest_text(source, kind).is_none() {
            return Err(invalid(
                "This file has no readable Horizon manifest.".into(),
            ));
        }
        std::fs::copy(source, &target)?;
    } else if source.is_dir() {
        if pack_manifest_text(source, kind).is_none() {
            return Err(invalid("This folder has no Horizon manifest.".into()));
        }
        copy_dir(source, &target)?;
    } else {
        return Err(invalid("The chosen item does not exist.".into()));
    }
    Ok(name.to_string_lossy().into_owned())
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)?.flatten() {
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// Launch options the player sets for Horizon, kept in the Horizon folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchOptions {
    /// A shell command run before the game; Horizon starts only if it succeeds.
    #[serde(default)]
    pub pre_launch: String,
    /// A program the game runs through, such as `nice -n 5`. Empty for none.
    #[serde(default)]
    pub wrapper: String,
    /// Environment variables, one `NAME=value` per line. `#` starts a comment.
    #[serde(default)]
    pub env: String,
}

/// Splits a command line into words. Double quotes group words with spaces.
pub fn split_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_word = false;
    for ch in text.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                has_word = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_word {
                    words.push(std::mem::take(&mut current));
                    has_word = false;
                }
            }
            c => {
                current.push(c);
                has_word = true;
            }
        }
    }
    if has_word {
        words.push(current);
    }
    words
}

/// Parses the environment lines into pairs. Names must be shell-style
/// identifiers; a line without `=` is an error that names the line.
pub fn parse_env(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut pairs = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            return Err(format!("Environment line needs NAME=value: {line}"));
        };
        let name = name.trim();
        let valid = name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            return Err(format!("Not a valid variable name: {name}"));
        }
        pairs.push((name.to_string(), value.trim().to_string()));
    }
    Ok(pairs)
}

/// The program and arguments to start the game with. A wrapper runs first and
/// receives the game as its first argument.
pub fn wrap_game(wrapper: &str, exe: &Path, args: Vec<String>) -> (String, Vec<String>) {
    let mut words = split_words(wrapper);
    if words.is_empty() {
        return (exe.to_string_lossy().into_owned(), args);
    }
    let program = words.remove(0);
    words.push(exe.to_string_lossy().into_owned());
    words.extend(args);
    (program, words)
}

#[cfg(test)]
mod launch_tests {
    use super::*;

    #[test]
    fn split_words_groups_quotes() {
        assert_eq!(split_words("nice -n 5"), ["nice", "-n", "5"]);
        assert_eq!(split_words("\"my tool\" --x  y"), ["my tool", "--x", "y"]);
        assert!(split_words("   ").is_empty());
    }

    #[test]
    fn env_lines_parse_and_reject_bad_names() {
        let pairs = parse_env("# comment\nMESA_DEBUG=1\n\nFOO_BAR = two\n").unwrap();
        assert_eq!(pairs[0], ("MESA_DEBUG".to_string(), "1".to_string()));
        assert_eq!(pairs[1], ("FOO_BAR".to_string(), "two".to_string()));
        assert!(parse_env("1BAD=x").is_err());
        assert!(parse_env("NOEQUALS").is_err());
    }

    #[test]
    fn wrapper_goes_in_front_of_the_game() {
        let exe = Path::new("/game/horizon-client");
        let (program, args) = wrap_game("nice -n 5", exe, vec!["--width".into()]);
        assert_eq!(program, "nice");
        assert_eq!(args, ["-n", "5", "/game/horizon-client", "--width"]);
        let (plain, plain_args) = wrap_game("", exe, vec!["--x".into()]);
        assert_eq!(plain, "/game/horizon-client");
        assert_eq!(plain_args, ["--x"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_round_trip_and_keep_other_lines() {
        let text = "# comment\nmod.alpha:true\nmod.beta:false\n";
        let switches = parse_switches(text);
        assert_eq!(switches.get("alpha"), Some(&true));
        assert_eq!(switches.get("beta"), Some(&false));

        let flipped = set_switch(text, "beta", true);
        assert!(flipped.contains("# comment"));
        assert!(flipped.contains("mod.beta:true"));
        assert!(!flipped.contains("mod.beta:false"));

        let added = set_switch(text, "gamma", true);
        assert!(added.ends_with("mod.gamma:true\n"));
    }

    #[test]
    fn display_names_and_versions() {
        assert_eq!(display_name("coords_hud"), "Coords Hud");
        assert_eq!(display_name("§6§lLumin §b16x.zip"), "Lumin 16x");
        assert_eq!(display_name("PvP Crosshair.zip"), "PvP Crosshair");
        assert_eq!(
            manifest_version(
                "[mod]\nid = \"z\"\nversion = \"2.0.0\"\n[[module]]\nversion = \"9\"\n"
            )
            .as_deref(),
            Some("2.0.0")
        );
    }

    #[test]
    fn resource_packs_switch_in_options() {
        let options = "fov:0.5\nresourcePacks:[\"vanilla\",\"file/a.zip\"]\nlang:en_us\n";
        assert_eq!(resource_pack_list(options), ["vanilla", "file/a.zip"]);
        let on = set_resource_pack(options, "b.zip", true);
        assert_eq!(
            resource_pack_list(&on),
            ["vanilla", "file/a.zip", "file/b.zip"]
        );
        assert!(on.contains("fov:0.5") && on.contains("lang:en_us"));
        let off = set_resource_pack(&on, "a.zip", false);
        assert_eq!(resource_pack_list(&off), ["vanilla", "file/b.zip"]);
        // No line yet: one is added with vanilla first.
        assert_eq!(
            resource_pack_list(&set_resource_pack("fov:1\n", "c.zip", true)),
            ["vanilla", "file/c.zip"]
        );
    }

    #[test]
    fn resource_packs_list_titles_and_remove() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path();
        std::fs::create_dir_all(game.join("resourcepacks")).unwrap();
        std::fs::write(game.join("resourcepacks/low.zip"), b"x").unwrap();
        std::fs::write(game.join("resourcepacks/other.zip"), b"x").unwrap();
        std::fs::write(
            game.join("options.txt"),
            "resourcePacks:[\"vanilla\",\"file/low.zip\"]\n",
        )
        .unwrap();
        std::fs::write(
            game.join("mod-browser.json"),
            r#"{"entries":[{"title":"Low Fire","number":"1.2","page":"https://x","file":"resourcepacks/low.zip"}]}"#,
        )
        .unwrap();
        let list = list_entries(game, ContentKind::ResourcePack).unwrap();
        assert_eq!(list[0].title, "Low Fire");
        assert_eq!(list[0].version, "1.2");
        assert_eq!(list[0].enabled, Some(true));
        assert_eq!(list[1].title, "Other");
        assert_eq!(list[1].enabled, Some(false));

        remove_entry(
            game,
            ContentKind::ResourcePack,
            &game.join("resourcepacks/low.zip"),
        )
        .unwrap();
        assert!(!game.join("resourcepacks/low.zip").exists());
        assert_eq!(
            resource_pack_list(&std::fs::read_to_string(game.join("options.txt")).unwrap()),
            ["vanilla"]
        );
        assert!(!std::fs::read_to_string(game.join("mod-browser.json"))
            .unwrap()
            .contains("low.zip"));
        // Nothing outside the kind's folder can be removed.
        assert!(remove_entry(game, ContentKind::ResourcePack, &game.join("options.txt")).is_err());
    }

    #[test]
    fn manifest_id_reads_top_level_only() {
        let toml = "id = \"my_mod\"\nname = \"My mod\"\n[capabilities]\nid = \"nested\"\n";
        assert_eq!(manifest_id(toml).as_deref(), Some("my_mod"));
        assert_eq!(manifest_id("identity = \"x\"\n"), None);
        // Native mixin bundles keep it under [mod].
        let native =
            "[mod]\nid = \"coords_hud\"\nversion = \"2.0.0\"\n[[module]]\nid = \"runtime\"\n";
        assert_eq!(manifest_id(native).as_deref(), Some("coords_hud"));
        assert_eq!(manifest_id("[table]\nid = \"late\"\n"), None);
    }

    #[test]
    fn ids_follow_horizon_rules() {
        assert!(valid_id("my_mod_2"));
        assert!(!valid_id("My-Mod"));
        assert!(!valid_id(""));
        assert!(!valid_id(&"a".repeat(65)));
    }

    #[test]
    fn folder_packs_are_listed_with_their_switch_state() {
        let game = std::env::temp_dir().join(format!("gl_horizon_content_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&game);
        let pack = game.join("horizon-mods").join("sample");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join("horizon-mod.toml"), "id = \"sample\"\n").unwrap();
        std::fs::write(game.join(SWITCH_FILE), "mod.sample:true\n").unwrap();

        let listed = list_entries(&game, ContentKind::ContentMod).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "sample");
        assert_eq!(listed[0].enabled, Some(true));

        let shaders = list_entries(&game, ContentKind::ShaderPack).unwrap();
        assert!(shaders.is_empty());
        let _ = std::fs::remove_dir_all(game);
    }
}
