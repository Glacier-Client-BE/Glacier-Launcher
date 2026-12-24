//! LeviLamina mod catalog, read from the levimc.org registry (the successor of
//! the removed `lipr` index), and the steps needed to install one mod: pick a
//! version, read its package manifest, unpack the mod folder.
//!
//! Everything here is untrusted network data: names are validated, only https
//! URLs are accepted and archive paths cannot leave the destination.

use std::collections::BTreeMap;
use std::io::{Read, Seek};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{ClientsError, Result};

/// The whole catalog in one document (no paging).
pub const INDEX_URL: &str = "https://levimc.org/api/v5/mods/index.json";

const LOADER_ID: &str = "github.com/LiteLDev/LeviLamina";

/// Written into an installed folder to remember which catalog entry it is.
pub const MARKER: &str = ".glacier-repo";

/// Most a mod may take up once unpacked.
const MAX_UNPACKED: u64 = 512 * 1024 * 1024;
const TOO_BIG: &str = "this mod is larger than 512 MB unpacked";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeviLaminaMod {
    pub repo_owner: String,
    pub repo_name: String,
    pub name: String,
    pub description: String,
    pub avatar_url: String,
    pub stars: i64,
    /// Version range of LeviLamina the newest release asks for.
    pub levilamina: String,
    /// Other mods it needs, which the launcher does not install.
    pub requires: Vec<String>,
    /// Whether `levilamina` fits the installed loader; `None` when unknown.
    #[serde(default)]
    pub compatible: Option<bool>,
}

#[derive(Deserialize)]
struct IndexEntry {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    logo: String,
    #[serde(default)]
    side: Vec<String>,
    #[serde(default)]
    platform: Vec<String>,
    #[serde(default)]
    deps: BTreeMap<String, String>,
    #[serde(default)]
    stars: i64,
}

/// A GitHub owner or repository name, safe to put in a URL path.
pub fn is_repo_part(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// `LiteLDev/LeviLamina` and `LiteLDev/LeviLamina#client` both name the loader.
fn base_id(dep: &str) -> &str {
    dep.split('#').next().unwrap_or(dep)
}

fn loader_range(deps: &BTreeMap<String, String>) -> Option<&str> {
    deps.iter()
        .find(|(k, _)| base_id(k).eq_ignore_ascii_case(LOADER_ID))
        .map(|(_, v)| v.as_str())
}

/// Lists the mods this launcher can install: a Windows x64 client build that
/// depends on LeviLamina. That drops server-only and Android mods, the old
/// pre-LeviLamina plugins (no such dependency) and LeviLamina itself.
pub fn parse_registry(body: &str) -> Result<Vec<LeviLaminaMod>> {
    let root: Value = serde_json::from_str(body)?;
    let entries = root
        .get("mods")
        .and_then(Value::as_array)
        .ok_or_else(|| ClientsError::InvalidInput("the mod list has an unknown format".into()))?;

    let mut mods = Vec::new();
    for entry in entries {
        // One malformed entry must not hide the rest.
        let Ok(e) = IndexEntry::deserialize(entry) else {
            continue;
        };
        let parts: Vec<&str> = e.id.split('/').collect();
        let [host, owner, repo] = parts[..] else {
            continue;
        };
        if host != "github.com" || !is_repo_part(owner) || !is_repo_part(repo) {
            continue;
        }
        if !e.side.iter().any(|s| s == "client") || !e.platform.iter().any(|p| p == "win-x64") {
            continue;
        }
        let Some(range) = loader_range(&e.deps) else {
            continue;
        };
        let requires = e
            .deps
            .keys()
            .map(|k| base_id(k))
            .filter(|k| !k.eq_ignore_ascii_case(LOADER_ID) && *k != "github.com/LiteLDev/minecraft")
            .map(|k| k.rsplit('/').next().unwrap_or(k).to_string())
            .collect();
        mods.push(LeviLaminaMod {
            repo_owner: owner.to_string(),
            repo_name: repo.to_string(),
            name: if e.name.is_empty() {
                repo.to_string()
            } else {
                e.name
            },
            description: e.description,
            avatar_url: if e.logo.starts_with("https://") {
                e.logo
            } else {
                String::new()
            },
            stars: e.stars,
            levilamina: range.to_string(),
            requires,
            compatible: None,
        });
    }

    mods.sort_by_key(|m| std::cmp::Reverse(m.stars));
    Ok(mods)
}

fn numbers(version: &str) -> Vec<u64> {
    version
        .trim()
        .trim_start_matches('v')
        .split(['-', '+'])
        .next()
        .unwrap_or("")
        .split('.')
        .map_while(|p| p.parse().ok())
        .collect()
}

/// Whether `version` falls in a lip version range such as `>26.60.8 <26.61.0`,
/// `26.60.*` or `1.0.x || >=2.0.0`.
pub fn version_satisfies(version: &str, range: &str) -> bool {
    let have = numbers(version);
    range.split("||").any(|alternative| {
        let mut op = "";
        alternative.split([' ', ',']).all(|token| {
            let want = token.trim_start_matches(['<', '>', '=', '^', '~']);
            let prefix = &token[..token.len() - want.len()];
            if want.is_empty() {
                // `>= 1.2.0`: keep the operator for the next token.
                if !prefix.is_empty() {
                    op = prefix;
                }
                return true;
            }
            let op_now = if prefix.is_empty() {
                std::mem::take(&mut op)
            } else {
                prefix
            };
            let fixed = numbers(want);
            // `26.60.*` is a prefix match; `>=1.9.*` compares against 1.9.
            if matches!(op_now, "" | "=") && want.split('.').any(|p| matches!(p, "*" | "x" | "X")) {
                return have.starts_with(&fixed);
            }
            let mut a = have.clone();
            let mut b = fixed.clone();
            let len = a.len().max(b.len());
            a.resize(len, 0);
            b.resize(len, 0);
            match op_now {
                ">" => a > b,
                ">=" => a >= b,
                "<" => a < b,
                "<=" => a <= b,
                "^" => a >= b && a.first() == b.first(),
                "~" => a >= b && a.iter().take(2).eq(b.iter().take(2)),
                _ => a == b,
            }
        })
    })
}

/// The per-project document listing every release.
pub fn detail_url(owner: &str, repo: &str) -> String {
    format!("https://levimc.org/api/v5/mods/github.com/{owner}/{repo}/index.json")
}

#[derive(Deserialize)]
struct Detail {
    #[serde(default)]
    versions: Vec<Value>,
}

#[derive(Deserialize)]
struct VersionEntry {
    version: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default, rename = "manifestUrl")]
    manifest_url: String,
    #[serde(default)]
    variants: BTreeMap<String, Vec<BuildEntry>>,
}

#[derive(Deserialize)]
struct BuildEntry {
    #[serde(default)]
    side: String,
    #[serde(default)]
    platform: String,
    #[serde(default)]
    deps: BTreeMap<String, String>,
}

/// The release chosen for installation.
#[derive(Debug, Clone, PartialEq)]
pub struct PickedVersion {
    pub version: String,
    /// Raw URL of the release's `lip.toml` or `tooth.json`.
    pub manifest_url: String,
}

/// Picks the newest release with a Windows client build that fits the installed
/// LeviLamina (any loader version when `loader` is `None`). Stable releases win
/// over prereleases. The catalog lists releases newest first.
pub fn pick_version(body: &str, loader: Option<&str>) -> Result<PickedVersion> {
    let detail: Detail = serde_json::from_str(body)?;
    // One odd release entry must not hide the others.
    let versions: Vec<VersionEntry> = detail
        .versions
        .into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .collect();
    let client_range = |v: &VersionEntry| {
        v.variants
            .values()
            .flatten()
            .filter(|b| b.side == "client" && b.platform == "win-x64")
            .find_map(|b| loader_range(&b.deps).map(str::to_string))
    };
    let mut newest_range = None;
    for prerelease in [false, true] {
        for v in versions.iter().filter(|v| v.prerelease == prerelease) {
            let Some(range) = client_range(v) else {
                continue;
            };
            if loader.is_some_and(|have| !version_satisfies(have, &range)) {
                newest_range.get_or_insert(range);
                continue;
            }
            return Ok(PickedVersion {
                version: v.version.clone(),
                manifest_url: raw_manifest_url(&v.manifest_url)?,
            });
        }
    }
    Err(ClientsError::NoAssetFound(match (newest_range, loader) {
        (Some(range), Some(have)) => format!(
            "This mod needs LeviLamina {range}, but you have {have}. Update LeviLamina or wait for a new version of the mod."
        ),
        _ => "This mod has no Windows client version.".into(),
    }))
}

/// `https://github.com/o/r/blob/tag/lip.toml` to its raw file address.
fn raw_manifest_url(url: &str) -> Result<String> {
    url.strip_prefix("https://github.com/")
        .filter(|rest| !rest.contains("..") && !rest.contains(['?', '#']))
        .and_then(|rest| rest.split_once("/blob/"))
        .map(|(repo, file)| format!("https://raw.githubusercontent.com/{repo}/{file}"))
        .ok_or_else(|| ClientsError::InvalidInput("unexpected mod manifest address".into()))
}

/// Finds the Windows client archive in a parsed `lip.toml` (format 4, variants
/// keyed by name) or `tooth.json` (format 3, a variant list using `label` for
/// the side) and returns its download URL.
pub fn client_asset_url(
    manifest: &Value,
    owner: &str,
    repo: &str,
    version: &str,
) -> Result<String> {
    let builds: Vec<&Value> = match manifest.get("variants") {
        Some(Value::Array(list)) => list.iter().collect(),
        // BTreeMap order puts the default "" variant first.
        Some(Value::Object(map)) => map.values().filter_map(Value::as_array).flatten().collect(),
        _ => Vec::new(),
    };
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
    let template = builds
        .iter()
        .filter(|b| {
            text(b, "side").or_else(|| text(b, "label")).as_deref() == Some("client")
                && text(b, "platform").as_deref() == Some("win-x64")
        })
        .filter_map(|b| b.get("assets").and_then(Value::as_array))
        .flatten()
        // `.mcmod` is LeviLauncher's name for the same zip layout.
        .filter(|a| matches!(text(a, "type").as_deref(), Some("zip" | "mcmod")))
        .find_map(|a| a.get("urls")?.get(0)?.as_str())
        .ok_or_else(|| {
            ClientsError::NoAssetFound(
                "This mod is packaged in a way the launcher cannot install.".into(),
            )
        })?;

    let id = format!("github.com/{owner}/{repo}");
    let url = template
        .replace("{{id}}", &id)
        .replace("{{tooth}}", &id)
        .replace("{{version}}", version);
    if !url.starts_with("https://") || url.contains("{{") {
        return Err(ClientsError::InvalidInput(
            "the mod's download address is not a usable https link".into(),
        ));
    }
    Ok(url)
}

/// The folder an unpacked mod must be installed as: LeviLamina refuses to load
/// a mod whose folder name differs from the `name` in its manifest.
pub fn mod_folder_name(dir: &Path) -> Result<String> {
    let bad =
        || ClientsError::InvalidInput("this mod's manifest.json has no usable name".to_string());
    let body = std::fs::read_to_string(dir.join("manifest.json"))?;
    let manifest: Value =
        serde_json::from_str(body.trim_start_matches('\u{feff}')).map_err(|_| bad())?;
    let name = manifest
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(bad)?;
    // Windows drops trailing dots and spaces, which also covers `.` and `..`.
    if name.is_empty() || sanitize_folder_name(name) != name || name.ends_with(['.', ' ']) {
        return Err(bad());
    }
    Ok(name.to_string())
}

/// Unpacks the mod folder (the one holding `manifest.json`) from a release
/// archive straight into `dest`, dropping any wrapper folders above it.
pub fn extract_mod<R: Read + Seek>(reader: R, dest: &Path) -> Result<()> {
    extract_mod_capped(reader, dest, MAX_UNPACKED)
}

fn extract_mod_capped<R: Read + Seek>(reader: R, dest: &Path, cap: u64) -> Result<()> {
    let mut left = cap;
    let bad = |m: &str| ClientsError::InvalidInput(m.to_string());
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|_| bad("the download is not a valid zip file"))?;

    let mut roots: Vec<PathBuf> = archive
        .file_names()
        .flatten()
        .map(|n| PathBuf::from(n.replace('\\', "/")))
        .filter(|p| p.file_name().is_some_and(|f| f == "manifest.json"))
        .filter_map(|p| p.parent().map(Path::to_path_buf))
        .collect();
    roots.sort_by_key(|p| p.components().count());
    let depth = |p: &PathBuf| p.components().count();
    if roots.len() > 1 && depth(&roots[0]) == depth(&roots[1]) {
        return Err(bad(
            "this download holds several mods and cannot be installed",
        ));
    }
    let root = roots
        .into_iter()
        .next()
        .ok_or_else(|| bad("this download does not contain a LeviLamina mod"))?;

    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|_| bad("the download is damaged"))?;
        let path = file
            .enclosed_name()
            .ok_or_else(|| bad("the download contains unsafe file paths"))?;
        let Ok(relative) = path.strip_prefix(&root) else {
            continue;
        };
        if relative
            .components()
            .any(|c| !matches!(c, Component::Normal(n) if !n.to_string_lossy().contains(':')))
        {
            return Err(bad("the download contains unsafe file paths"));
        }
        let target = dest.join(relative);
        if file.is_dir() {
            std::fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            // Counts what comes out, not the sizes the archive claims.
            let mut out = std::fs::File::create(&target)?;
            let written = std::io::copy(&mut (&mut file).take(left + 1), &mut out)?;
            left = left.checked_sub(written).ok_or_else(|| bad(TOO_BIG))?;
        }
    }
    Ok(())
}

/// A mod added from the player's own disk.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportedMod {
    pub name: String,
    pub version: Option<String>,
    pub replaced: bool,
}

fn invalid(message: &str) -> ClientsError {
    ClientsError::InvalidInput(message.to_string())
}

/// Installs a mod from a zip or a folder into `lamina_dir/plugins`. An older
/// mod of the same name is only removed once the new one is in place.
pub fn import_mod(source: &Path, lamina_dir: &Path) -> Result<ImportedMod> {
    let staging = lamina_dir.join(format!("staging_import_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    let result = stage_and_install(source, lamina_dir, &staging);
    let _ = std::fs::remove_dir_all(&staging);
    result
}

fn stage_and_install(source: &Path, lamina_dir: &Path, staging: &Path) -> Result<ImportedMod> {
    let extension = source
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if source.is_dir() {
        std::fs::create_dir_all(staging)?;
        // Copying a folder into itself would never end.
        if staging.canonicalize()?.starts_with(source.canonicalize()?) {
            return Err(invalid(
                "choose the mod's own folder, not one that holds the launcher's files",
            ));
        }
        let root = folder_mod_root(source)?;
        let mut left = MAX_UNPACKED;
        copy_folder(&root, staging, &mut left)?;
    } else if matches!(extension.as_str(), "zip" | "mcmod") {
        extract_mod(std::fs::File::open(source)?, staging)?;
    } else if extension == "dll" {
        return Err(invalid(
            "a .dll on its own is not a LeviLamina mod. LeviLamina only loads a folder with a manifest.json that names it. Import the mod's zip or folder instead.",
        ));
    } else {
        return Err(invalid(
            "choose a .zip file or a folder that holds a LeviLamina mod",
        ));
    }

    let (name, version) = check_manifest(staging)?;
    let mods = lamina_dir.join("plugins");
    let olds: Vec<PathBuf> = [
        mods.join(&name),
        lamina_dir.join("plugins_disabled").join(&name),
    ]
    .into_iter()
    .filter(|p| p.symlink_metadata().is_ok())
    .collect();

    // Only the launcher writes the marker: drop one that came with the files,
    // keep the one of the mod being replaced.
    let marker = staging.join(MARKER);
    if marker.symlink_metadata().is_ok() {
        std::fs::remove_file(&marker)?;
    }
    if let Some(repo) = olds
        .iter()
        .find_map(|old| std::fs::read_to_string(old.join(MARKER)).ok())
    {
        std::fs::write(&marker, repo)?;
    }

    replace_mod(staging, &mods.join(&name), &olds, lamina_dir)?;
    Ok(ImportedMod {
        name,
        version,
        replaced: !olds.is_empty(),
    })
}

/// The folder itself, or the only folder directly inside it, that has a
/// `manifest.json`.
fn folder_mod_root(source: &Path) -> Result<PathBuf> {
    if source.join("manifest.json").is_file() {
        return Ok(source.to_path_buf());
    }
    let mut found = Vec::new();
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() && entry.path().join("manifest.json").is_file() {
            found.push(entry.path());
        }
    }
    match found.len() {
        0 => Err(invalid(
            "this folder does not contain a LeviLamina mod (no manifest.json)",
        )),
        1 => Ok(found.remove(0)),
        _ => Err(invalid(
            "this folder holds several mods. Choose one mod's folder.",
        )),
    }
}

fn copy_folder(from: &Path, to: &Path, left: &mut u64) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let path = entry?.path();
        let Some(file_name) = path.file_name() else {
            continue;
        };
        let meta = std::fs::symlink_metadata(&path)?;
        if gl_persistence::is_link(&meta) {
            return Err(invalid(
                "this folder contains a link, which cannot be imported",
            ));
        }
        if meta.is_dir() {
            copy_folder(&path, &to.join(file_name), left)?;
        } else {
            let mut file = std::fs::File::open(&path)?.take(*left + 1);
            let written =
                std::io::copy(&mut file, &mut std::fs::File::create(to.join(file_name))?)?;
            *left = left.checked_sub(written).ok_or_else(|| invalid(TOO_BIG))?;
        }
    }
    Ok(())
}

/// Checks what LeviLamina needs to load a mod (`name`, `type`, `entry`) and
/// returns the name and version.
fn check_manifest(dir: &Path) -> Result<(String, Option<String>)> {
    if !dir.join("manifest.json").is_file() {
        return Err(invalid("this download does not contain a LeviLamina mod"));
    }
    let name = mod_folder_name(dir)?;
    if name.eq_ignore_ascii_case("LeviLamina") {
        return Err(invalid(
            "this is LeviLamina itself, not a mod. Use the version picker to install it.",
        ));
    }
    let body = std::fs::read_to_string(dir.join("manifest.json"))?;
    let manifest: Value = serde_json::from_str(body.trim_start_matches('\u{feff}'))?;
    let text = |key: &str| {
        manifest
            .get(key)
            .and_then(Value::as_str)
            .filter(|v| !v.trim().is_empty())
    };
    if text("type").is_none() {
        return Err(invalid("this mod's manifest.json does not say its type"));
    }
    let entry = text("entry")
        .ok_or_else(|| invalid("this mod's manifest.json does not say which file to load"))?;
    let entry = PathBuf::from(entry.replace('\\', "/"));
    let safe = entry.components().all(|c| match c {
        Component::Normal(n) => !n.to_string_lossy().contains(':'),
        Component::CurDir => true,
        _ => false,
    });
    if !safe {
        return Err(invalid(
            "this mod's manifest.json points outside its own folder",
        ));
    }
    if !dir.join(&entry).is_file() {
        return Err(invalid(
            "the file this mod's manifest.json wants to load is missing",
        ));
    }
    if text("platform") == Some("server") {
        return Err(invalid("this mod is made for servers, not for the game"));
    }
    Ok((name, text("version").map(str::to_string)))
}

/// Puts `staging` at `dest` in place of the `olds` folders. The old ones are set
/// aside first and put back if anything fails; only then do they go to the
/// Recycle Bin.
pub fn replace_mod(staging: &Path, dest: &Path, olds: &[PathBuf], lamina_dir: &Path) -> Result<()> {
    if dest.symlink_metadata().is_ok() && !olds.iter().any(|old| old == dest) {
        return Err(invalid(
            "another installed mod already uses this folder name",
        ));
    }
    let backups = lamina_dir.join("old_mods");
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let result = (|| -> std::io::Result<()> {
        for old in olds {
            let Some(folder) = old.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            std::fs::create_dir_all(&backups)?;
            let mut backup = backups.join(folder);
            let mut n = 1;
            while backup.symlink_metadata().is_ok() {
                n += 1;
                backup = backups.join(format!("{folder} ({n})"));
            }
            std::fs::rename(old, &backup)?;
            moved.push((old.clone(), backup));
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::rename(staging, dest)
    })();

    if let Err(error) = result {
        for (old, backup) in moved.iter().rev() {
            if let Err(e) = std::fs::rename(backup, old) {
                tracing::warn!("could not put {} back: {e}", old.display());
            }
        }
        let _ = std::fs::remove_dir(&backups);
        return Err(ClientsError::Io(error));
    }
    for (_, backup) in &moved {
        // The new mod is installed; a backup that stays behind does no harm.
        if let Err(e) = gl_persistence::recycle(backup) {
            tracing::warn!("could not recycle {}: {e}", backup.display());
        }
    }
    let _ = std::fs::remove_dir(&backups);
    Ok(())
}

/// An installed mod the catalog has no row for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LocalMod {
    pub name: String,
    pub version: Option<String>,
    pub enabled: bool,
    pub folder: String,
}

/// Installed mods the catalog does not know. `known_repos` holds the catalog's
/// repo names; with `None` (catalog unreachable) every installed mod is listed
/// so it can still be managed. A folder in both places is listed once, enabled.
pub fn list_local_mods(lamina_dir: &Path, known_repos: Option<&[String]>) -> Vec<LocalMod> {
    let mut out: Vec<LocalMod> = Vec::new();
    for (root, enabled) in [("plugins", true), ("plugins_disabled", false)] {
        let Ok(entries) = std::fs::read_dir(lamina_dir.join(root)) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            let is_folder = std::fs::symlink_metadata(&dir)
                .is_ok_and(|meta| meta.is_dir() && !gl_persistence::is_link(&meta));
            let folder = entry.file_name().to_string_lossy().into_owned();
            if !is_folder
                || folder.eq_ignore_ascii_case("LeviLamina")
                || out.iter().any(|m| m.folder.eq_ignore_ascii_case(&folder))
            {
                continue;
            }
            let Ok(body) = std::fs::read_to_string(dir.join("manifest.json")) else {
                continue;
            };
            // Same match as the catalog rows: the marker, else the folder name.
            let known =
                known_repos.is_some_and(|repos| match std::fs::read_to_string(dir.join(MARKER)) {
                    Ok(marker) => repos.contains(&marker),
                    Err(_) => repos
                        .iter()
                        .any(|repo| sanitize_folder_name(repo).eq_ignore_ascii_case(&folder)),
                });
            if known {
                continue;
            }
            let manifest: Value =
                serde_json::from_str(body.trim_start_matches('\u{feff}')).unwrap_or(Value::Null);
            let text = |key: &str| {
                manifest
                    .get(key)
                    .and_then(Value::as_str)
                    .filter(|v| !v.trim().is_empty())
                    .map(str::to_string)
            };
            out.push(LocalMod {
                name: text("name").unwrap_or_else(|| folder.clone()),
                version: text("version"),
                enabled,
                folder,
            });
        }
    }
    out.sort_by_key(|m| m.name.to_lowercase());
    out
}

/// Mirrors `LeviLaminaModsService.SearchAsync`: a case-insensitive substring
/// match against name or description.
pub fn search<'a>(all: &'a [LeviLaminaMod], query: &str) -> Vec<&'a LeviLaminaMod> {
    if query.trim().is_empty() {
        return all.iter().collect();
    }
    let q = query.to_ascii_lowercase();
    all.iter()
        .filter(|m| {
            m.name.to_ascii_lowercase().contains(&q)
                || m.description.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

/// Sanitizes a repo name into a filesystem-safe folder name, replacing any
/// character invalid in a Windows filename. Mirrors
/// `LeviLaminaModsService.SanitizeFolderName`.
pub fn sanitize_folder_name(name: &str) -> String {
    const INVALID: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    let mut sanitized: String = name
        .chars()
        .map(|c| {
            if INVALID.contains(&c) || (c as u32) < 32 {
                '_'
            } else {
                c
            }
        })
        .collect();
    sanitized = sanitized.trim().to_string();
    sanitized
}

#[cfg(test)]
mod tests {
    use super::*;

    // Trimmed from https://levimc.org/api/v5/mods/index.json
    const INDEX: &str = r#"{"stats":{"projects":4},"mods":[
      {"id":"github.com/LiteLDev/Arke","name":"Arke","description":"Shaders","logo":"https://raw.githubusercontent.com/a.png",
       "side":["client"],"platform":["android-arm64","win-x64"],"stars":140,"extra":{"new":1},
       "deps":{"github.com/LiteLDev/LeviLamina":">26.60.8 <26.61.0","github.com/LiteLDev/minecraft":">=1.26.50",
               "github.com/LordBombardir/LLPlaceholderApi":"*"}},
      {"id":"github.com/a/ServerOnly","side":["server"],"platform":["win-x64"],"deps":{"github.com/LiteLDev/LeviLamina":"*"}},
      {"id":"github.com/a/Android","side":["client"],"platform":["android-arm64"],"deps":{"github.com/LiteLDev/LeviLamina":"*"}},
      {"id":"github.com/a/OldPlugin","side":["client"],"platform":["win-x64"],"deps":{}},
      {"id":"github.com/a/..","side":["client"],"platform":["win-x64"],"deps":{"github.com/LiteLDev/LeviLamina":"*"}},
      {"id":5}
    ]}"#;

    // Trimmed from .../api/v5/mods/github.com/LiteLDev/Arke/index.json
    const DETAIL: &str = r#"{"versions":[
      {"version":"0.3.0","variants":null},
      {"version":"0.2.0","prerelease":false,"manifestUrl":"https://github.com/LiteLDev/Arke/blob/v0.2.0/lip.toml",
       "variants":{"":[{"side":"client","platform":"win-x64","deps":{"github.com/LiteLDev/LeviLamina":">26.60.8 <26.61.0"}},
                       {"side":"client","platform":"android-arm64","deps":{}}]}},
      {"version":"0.1.5","prerelease":false,"manifestUrl":"https://github.com/LiteLDev/Arke/blob/v0.1.5/tooth.json",
       "variants":{"":[{"side":"client","platform":"win-x64","deps":{"github.com/LiteLDev/LeviLamina#client":"26.60.*"}}]}}
    ]}"#;

    #[test]
    fn lists_only_windows_client_levilamina_mods() {
        let mods = parse_registry(INDEX).unwrap();
        assert_eq!(mods.len(), 1);
        let m = &mods[0];
        assert_eq!(
            (m.repo_owner.as_str(), m.repo_name.as_str()),
            ("LiteLDev", "Arke")
        );
        assert_eq!(m.levilamina, ">26.60.8 <26.61.0");
        assert_eq!(m.requires, vec!["LLPlaceholderApi"]);
        assert!(parse_registry("<html></html>").is_err());
        assert!(parse_registry("{}").is_err());
    }

    #[test]
    fn version_ranges() {
        assert!(version_satisfies("v26.60.14", ">26.60.8 <26.61.0"));
        assert!(!version_satisfies("26.60.8", ">26.60.8 <26.61.0"));
        assert!(version_satisfies("26.60.3", "26.60.*"));
        assert!(!version_satisfies("26.50.3", "26.60.x"));
        assert!(version_satisfies("2.1.0", "1.0.0 || >= 2.0.0"));
        assert!(version_satisfies("1.4.9", "~1.4.0"));
        assert!(version_satisfies("1.0.0", "*"));
        assert!(version_satisfies("26.60.14", ">=26.20.*"));
        assert!(version_satisfies("26.60.14", ">=1.9.*"));
    }

    #[test]
    fn picks_the_newest_release_that_fits_the_loader() {
        assert_eq!(pick_version(DETAIL, None).unwrap().version, "0.2.0");
        let older = pick_version(DETAIL, Some("v26.60.6")).unwrap();
        assert_eq!(older.version, "0.1.5");
        assert_eq!(
            older.manifest_url,
            "https://raw.githubusercontent.com/LiteLDev/Arke/v0.1.5/tooth.json"
        );
        let err = pick_version(DETAIL, Some("26.50.0"))
            .unwrap_err()
            .to_string();
        assert!(err.contains(">26.60.8 <26.61.0"), "{err}");
    }

    #[test]
    fn finds_the_client_archive_in_both_manifest_formats() {
        // lip.toml (format 4) as parsed, then tooth.json (format 3).
        let lip = serde_json::json!({"variants": {"": [
            {"side":"server","platform":"win-x64","assets":[{"type":"zip","urls":["https://x/server.zip"]}]},
            {"side":"client","platform":"win-x64","assets":[{"type":"zip",
              "urls":["https://{{id}}/releases/download/v{{version}}/Arke-client-windows-x64.zip"]}]}
        ]}});
        let tooth = serde_json::json!({"variants": [{"label":"client","platform":"win-x64","assets":[{"type":"zip",
            "urls":["https://{{tooth}}/releases/download/v{{version}}/Arke-client-windows-x64.zip"]}]}]});
        let want =
            "https://github.com/LiteLDev/Arke/releases/download/v0.2.0/Arke-client-windows-x64.zip";
        for manifest in [lip, tooth] {
            assert_eq!(
                client_asset_url(&manifest, "LiteLDev", "Arke", "0.2.0").unwrap(),
                want
            );
        }
        let mcmod = serde_json::json!({"variants": {"": [{"side":"client","platform":"win-x64",
            "assets":[{"type":"mcmod","urls":["https://x/a-{{version}}.mcmod"]}]}]}});
        assert_eq!(
            client_asset_url(&mcmod, "a", "b", "1").unwrap(),
            "https://x/a-1.mcmod"
        );
        let http = serde_json::json!({"variants": [{"label":"client","platform":"win-x64",
            "assets":[{"type":"zip","urls":["http://x/a.zip"]}]}]});
        assert!(client_asset_url(&http, "a", "b", "1").is_err());
    }

    fn zip_of(names: &[&str]) -> std::io::Cursor<Vec<u8>> {
        use std::io::Write;
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for name in names {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(b"x").unwrap();
        }
        let mut out = w.finish().unwrap();
        out.set_position(0);
        out
    }

    #[test]
    fn extracts_the_mod_folder_and_rejects_escapes() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("Arke");
        extract_mod(
            zip_of(&["arke/manifest.json", "arke/a/b.dll", "readme.txt"]),
            &dest,
        )
        .unwrap();
        assert!(dest.join("manifest.json").is_file());
        assert!(dest.join("a").join("b.dll").is_file());
        assert!(!dest.join("readme.txt").exists());

        // Some release zips use backslashes, directory entries included.
        let slashed = dir.path().join("Slashed");
        extract_mod(
            zip_of(&["m\\", "m\\manifest.json", "m\\a\\b.dll"]),
            &slashed,
        )
        .unwrap();
        assert!(slashed.join("a").join("b.dll").is_file());

        assert!(extract_mod(zip_of(&["manifest.json", "../evil.dll"]), &dest).is_err());
        assert!(!dir.path().join("evil.dll").exists());
        assert!(extract_mod(zip_of(&["only.dll"]), &dest).is_err());
        assert!(extract_mod(zip_of(&["a/manifest.json", "b/manifest.json"]), &dest).is_err());
    }

    #[test]
    fn reads_the_folder_name_from_the_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let write = |body: &str| std::fs::write(dir.path().join("manifest.json"), body).unwrap();
        write("\u{feff}{\"name\":\"SkinLayers3D\",\"type\":\"native\"}");
        assert_eq!(mod_folder_name(dir.path()).unwrap(), "SkinLayers3D");
        for bad in [r#"{"name":".."}"#, r#"{"name":"a/b"}"#, r#"{}"#] {
            write(bad);
            assert!(mod_folder_name(dir.path()).is_err(), "{bad}");
        }
    }

    #[test]
    fn lists_installed_mods_the_catalog_does_not_know() {
        let dir = tempfile::tempdir().unwrap();
        let add = |path: &str, manifest: &str, marker: Option<&str>| {
            let folder = dir.path().join(path);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("manifest.json"), manifest).unwrap();
            if let Some(repo) = marker {
                std::fs::write(folder.join(MARKER), repo).unwrap();
            }
        };
        add("plugins/Known", "{}", Some("KnownRepo"));
        add("plugins/arke", "{}", None);
        add("plugins/LeviLamina", "{}", None);
        add("plugins/Gone", r#"{"name":"Gone"}"#, Some("RemovedRepo"));
        add(
            "plugins_disabled/Mine",
            r#"{"name":"Mine","version":"1.2.0"}"#,
            None,
        );
        add("plugins_disabled/Gone", "{}", None);
        std::fs::create_dir_all(dir.path().join("plugins/NotAMod")).unwrap();

        let repos = vec!["KnownRepo".to_string(), "Arke".to_string()];
        let local = list_local_mods(dir.path(), Some(&repos));
        assert_eq!(
            local,
            vec![
                LocalMod {
                    name: "Gone".into(),
                    version: None,
                    enabled: true,
                    folder: "Gone".into()
                },
                LocalMod {
                    name: "Mine".into(),
                    version: Some("1.2.0".into()),
                    enabled: false,
                    folder: "Mine".into()
                },
            ]
        );
        assert_eq!(list_local_mods(dir.path(), None).len(), 4);
    }

    #[test]
    fn search_matches_name_or_description_case_insensitively() {
        let mods = vec![LeviLaminaMod {
            repo_owner: "o".into(),
            repo_name: "r".into(),
            name: "Fancy Overlay".into(),
            description: "Adds a cool HUD".into(),
            avatar_url: "".into(),
            stars: 0,
            levilamina: "*".into(),
            requires: Vec::new(),
            compatible: None,
        }];
        assert_eq!(search(&mods, "fancy").len(), 1);
        assert_eq!(search(&mods, "HUD").len(), 1);
        assert_eq!(search(&mods, "nope").len(), 0);
        assert_eq!(search(&mods, "").len(), 1);
    }

    #[test]
    fn sanitize_folder_name_replaces_invalid_chars() {
        assert_eq!(sanitize_folder_name("weird:name/here"), "weird_name_here");
        assert_eq!(sanitize_folder_name("  spaced  "), "spaced");
    }

    fn zip_with(files: &[(&str, &str)]) -> Vec<u8> {
        use std::io::Write;
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, body) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(body.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    const MANIFEST: &str =
        r#"{"name":"Cool","entry":"Cool.dll","type":"native","version":"1.2.0"}"#;

    /// A LeviLamina folder with an older "Cool" mod installed.
    fn with_old_mod() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("LeviLamina").join("plugins").join("Cool");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("old.txt"), "old").unwrap();
        std::fs::write(old.join(MARKER), "cool-repo").unwrap();
        (dir, old)
    }

    fn import_zip(dir: &Path, files: &[(&str, &str)]) -> Result<ImportedMod> {
        let zip = dir.join("mod.zip");
        std::fs::write(&zip, zip_with(files)).unwrap();
        import_mod(&zip, &dir.join("LeviLamina"))
    }

    #[test]
    fn importing_replaces_the_mod_and_keeps_its_catalog_marker() {
        let (dir, old) = with_old_mod();
        let done = import_zip(
            dir.path(),
            &[("Cool/manifest.json", MANIFEST), ("Cool/Cool.dll", "new")],
        )
        .unwrap();
        assert_eq!(
            done,
            ImportedMod {
                name: "Cool".into(),
                version: Some("1.2.0".into()),
                replaced: true
            }
        );
        assert!(old.join("Cool.dll").is_file());
        assert!(!old.join("old.txt").exists());
        assert_eq!(
            std::fs::read_to_string(old.join(MARKER)).unwrap(),
            "cool-repo"
        );
        assert!(!dir.path().join("LeviLamina").join("old_mods").exists());
    }

    #[test]
    fn a_bad_import_keeps_the_previous_mod() {
        let (dir, old) = with_old_mod();
        let no_entry = r#"{"name":"Cool","type":"native"}"#;
        let outside = r#"{"name":"Cool","type":"native","entry":"../x.dll"}"#;
        let server = r#"{"name":"Cool","type":"native","entry":"Cool.dll","platform":"server"}"#;
        let cases: [&[(&str, &str)]; 6] = [
            &[("Cool/Cool.dll", "x")],
            &[("manifest.json", MANIFEST)],
            &[("manifest.json", no_entry)],
            &[("manifest.json", outside), ("x.dll", "x")],
            &[("manifest.json", server), ("Cool.dll", "x")],
            &[
                ("manifest.json", MANIFEST),
                ("Cool.dll", "x"),
                ("../evil.dll", "x"),
            ],
        ];
        for files in cases {
            assert!(import_zip(dir.path(), files).is_err(), "{files:?}");
            assert!(old.join("old.txt").is_file(), "{files:?}");
        }
        assert!(!dir.path().join("LeviLamina").join("evil.dll").exists());
        assert!(!dir.path().join("evil.dll").exists());
    }

    #[test]
    fn a_failed_swap_puts_the_old_mod_back() {
        let (dir, old) = with_old_mod();
        let lamina = dir.path().join("LeviLamina");
        let missing = lamina.join("no_such_staging");
        assert!(replace_mod(&missing, &old, std::slice::from_ref(&old), &lamina).is_err());
        assert!(old.join("old.txt").is_file());
        assert!(!lamina.join("old_mods").exists());
    }

    #[test]
    fn imports_a_folder_and_refuses_a_bare_dll() {
        let dir = tempfile::tempdir().unwrap();
        let lamina = dir.path().join("LeviLamina");
        let source = dir.path().join("download").join("Cool");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("manifest.json"), MANIFEST).unwrap();
        std::fs::write(source.join("Cool.dll"), "x").unwrap();
        std::fs::write(source.join(MARKER), "someone-else").unwrap();

        let done = import_mod(&dir.path().join("download"), &lamina).unwrap();
        assert!(!done.replaced);
        let installed = lamina.join("plugins").join("Cool");
        assert!(installed.join("Cool.dll").is_file());
        assert!(!installed.join(MARKER).exists());

        let err = import_mod(&source.join("Cool.dll"), &lamina)
            .unwrap_err()
            .to_string();
        assert!(err.contains("not a LeviLamina mod"), "{err}");
    }

    #[test]
    fn unpacking_stops_at_the_size_cap() {
        let dir = tempfile::tempdir().unwrap();
        let zip = zip_with(&[("manifest.json", "12345"), ("a.bin", "123456")]);
        let read = || std::io::Cursor::new(zip.clone());
        assert!(extract_mod_capped(read(), &dir.path().join("a"), 10).is_err());
        assert!(extract_mod_capped(read(), &dir.path().join("b"), 11).is_ok());
    }
}
